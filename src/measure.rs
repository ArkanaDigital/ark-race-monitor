//! `--skenario BERKAS`: aplikasi mengoperasikan dirinya sendiri lewat jalur masukan yang sama dengan operator, lalu
//! memotret dan mengukur. Satu perintah per baris, baris berawalan # dilewati:
//!
//! tunggu DETIK, siap, tekan TOMBOL, klik X Y, ketik TEKS, ukuran LEBAR TINGGI, potret GAMBAR.jpg,
//! ukur DETIK LAPORAN.json [jejak], tutup
//!
//! Gambar simulasi membawa nomor sumber dan nomor urut. Keduanya dibaca dari gambar yang benar-benar diunggah ke GPU,
//! jadi gambar yang tertukar atau mundur pasti ketahuan.
use crate::{
    engine::{Link, Origin, SlotView, View},
    monitor::Wall,
    shm::{self, Picture},
    stats::{STAGES, percentiles},
    video::{Check, Mark},
};
use eframe::egui::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    time::Duration,
};

#[derive(Default)]
struct Marks {
    sources: BTreeSet<u32>,
    /// Sumber dan nomor urut yang pertama terbaca.
    first: Option<Mark>,
    last: u32,
    read: u64,
    backward: u64,
    /// Yang sumbernya berubah atau nomornya mundur: saat tiba, sumber, nomor, nomor sebelumnya.
    odd: Vec<(f64, u32, u32, u32)>,
    /// Nomor urut dan saat baris terakhirnya tiba, untuk dicocokkan dengan yang terlihat di layar.
    trail: Vec<(u32, f64)>,
}

impl Marks {
    fn take(&mut self, id: u32, n: u32, t: f64) {
        let step = n.wrapping_sub(self.last) & 0x3FFF;
        let back = self.read > 0 && (step == 0 || step > 0x2000);
        let (own, _) = *self.first.get_or_insert((id, n));
        if back || id != own {
            self.odd.push((t, id, n, self.last));
        }
        self.backward += u64::from(back);
        self.sources.insert(id);
        self.read += 1;
        self.last = n;
    }
}

fn luma(p: &Picture, px: &[u8], x: f32, y: f32) -> f32 {
    let (x, y) = (x as usize, y as usize);
    let one = |x: usize, y: usize| {
        let c = &px[(y * p.width as usize + x) * 4..][..3];
        0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2])
    };
    (0..24)
        .map(|k| one(x + k % 8 - 4, y + k / 8 - 1))
        .sum::<f32>()
        / 24.
}

/// Letak dua puluh petak penanda: tengah petak pertama, jarak antarpetak, dan tingginya, sebagai pecahan gambar.
fn cells(p: &Picture) -> [f32; 3] {
    let (w, h) = (p.width as f32, p.height as f32);
    if p.field < 0 {
        let cell = (p.width / 8 / 22 * 8) as f32;
        return [cell * 1.5 / w, cell / w, (24. + cell / 2.) / h];
    }
    let pal = p.height > 260;
    let (start, front, active) = if pal {
        (132., 10.5, 52.)
    } else {
        (122., 9.4, 52.6)
    };
    let (start, width) = (start / 13.5 - 0.49, 720. / 13.5 + 0.77);
    let first = (front + 56. / 720. * active - start) / width;
    [first, 32. / 720. * active / width, 20. / h]
}

/// Nomor sumber dan nomor urut yang tertulis di gambar simulasi. Gambar sungguhan tidak punya tanda ini.
fn mark(p: &Picture, px: &[u8]) -> Option<Mark> {
    let [first, step, y] = cells(p);
    let (w, y) = (p.width as f32, y * p.height as f32);
    let at = |i: u8| luma(p, px, (first + step * f32::from(i)) * w, y);
    let v: Vec<f32> = (0..20).map(at).collect();
    if v[0] - v[1] < 60. {
        return None;
    }
    let middle = (v[0] + v[1]) / 2.;
    let bits = v[2..]
        .iter()
        .fold(0, |all, one| (all << 1) | u32::from(*one > middle));
    Some((bits >> 14, bits & 0x3FFF))
}

/// Satu pengukuran yang sedang berjalan.
struct Run {
    begin: f64,
    counted: Vec<[u64; 2]>,
    marks: Vec<Arc<Mutex<Marks>>>,
    frames: u64,
    /// Bingkai terakhir selesai digambar, tepat sebelum ditukar ke layar.
    painted: Arc<Mutex<f64>>,
    swap: Vec<f32>,
    /// Bingkai sebelumnya dimulai kapan, dan setiap jeda di atas 100 ms: [detik, lama ms, sesudah gambar selesai ms].
    /// Selama uji selalu ada gambar ulang paling lambat setiap 50 ms.
    drawn: f64,
    stalls: Vec<[f64; 3]>,
    /// Detik saat jendelanya tertutup aplikasi lain. eframe lalu hanya menggambar sepuluh kali sedetik.
    covered: BTreeSet<usize>,
    each_second: Vec<Value>,
    before: Vec<[u64; 3]>,
}

/// Gambar yang datang dan bank yang hilang sejauh ini.
fn counts(v: &View) -> Vec<[u64; 2]> {
    let count = |l: &Link| match l {
        Link::Live(l) => [
            l.feed.last(l.tag).map_or(0, |p| p.count),
            l.signal.lost_banks,
        ],
        _ => [0; 2],
    };
    v.slots.iter().map(|s| count(&s.link)).collect()
}

/// Jendelanya sedang tertutup seluruhnya, misalnya oleh aplikasi layar penuh.
pub fn hidden(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().visible() == Some(false))
}

fn round(v: f64) -> f64 {
    (v * 100.).round() / 100.
}

impl Run {
    fn begin(now: f64, v: &View, wall: &Wall, trail: bool) -> Self {
        let marks: Vec<Arc<Mutex<Marks>>> = wall.screens.iter().map(|_| Arc::default()).collect();
        for (screen, marks) in wall.screens.iter().zip(&marks) {
            let marks = marks.clone();
            screen.stats(|s| *s = Default::default());
            let take = move |p: &Picture, (id, n): Mark| {
                let mut marks = marks.lock().unwrap();
                marks.take(id, n, p.t_last);
                if trail {
                    marks.trail.push((n, p.t_last));
                }
            };
            screen.check(Check {
                read: mark,
                take: Box::new(take),
            });
        }
        // Untuk bench/uji_layar.py: pengukuran mulai sekarang, dan di titik mana petak penanda setiap sumber terlihat.
        let place = |(i, s): (usize, &SlotView)| {
            let Link::Live(l) = &s.link else { return None };
            let (at, p) = (wall.screens[i].at()?, l.feed.last(l.tag)?.picture);
            let [first, step, y] = cells(&p);
            let x = at.left() + (first - step / 2.) * at.width();
            let y = at.top() + y * at.height();
            Some(json!([i + 1, x, y, step * at.width()]))
        };
        let places: Vec<Value> = v.slots.iter().enumerate().filter_map(place).collect();
        println!("{}", json!({ "tanda": places }));
        let counted = counts(v);
        Self {
            begin: now,
            before: counted.iter().map(|c| [0, 0, c[1]]).collect(),
            counted,
            marks,
            frames: 0,
            painted: Arc::default(),
            swap: Vec::new(),
            drawn: now,
            stalls: Vec::new(),
            covered: BTreeSet::new(),
            each_second: Vec::new(),
        }
    }

    /// Dipanggil di awal setiap bingkai.
    fn frame(&mut self, ui: &Ui, now: f64, v: &View, wall: &Wall) {
        self.frames += 1;
        let painted = self.painted.clone();
        let done = std::mem::take(&mut *painted.lock().unwrap());
        if done > 0. {
            self.swap.push(((now - done) * 1e3) as f32);
        }
        let gap = now - std::mem::replace(&mut self.drawn, now);
        if hidden(ui.ctx()) {
            // Detik berikutnya ikut, karena gambar yang menumpuk selama tertutup baru terhitung di sana.
            let second = self.each_second.len();
            self.covered.extend([second, second + 1]);
        } else if gap > 0.1 && !self.covered.contains(&self.each_second.len()) {
            let after = if done > 0. { now - done } else { 0. };
            self.stalls
                .push([now - self.begin, gap * 1e3, after * 1e3].map(round));
        }
        let last = move |_: PaintCallbackInfo, _: &eframe::egui_glow::Painter| {
            *painted.lock().unwrap() = shm::now();
        };
        // Di lapisan paling atas, jadi digambar paling akhir.
        let top = ui
            .ctx()
            .layer_painter(LayerId::new(Order::Debug, Id::unique("ukur")));
        top.add(PaintCallback {
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.)),
            callback: Arc::new(eframe::egui_glow::CallbackFn::new(last)),
        });
        if now - self.begin >= (self.each_second.len() + 1) as f64 {
            let slots = v
                .slots
                .iter()
                .enumerate()
                .filter(|(_, s)| s.setup.receiver.is_some());
            let counted = counts(v);
            let row = slots.map(|(i, s)| {
                let (shown, skipped) = wall.screens[i].stats(|s| (s.shown, s.skipped));
                let total = [shown, skipped, counted[i][1]];
                let before = std::mem::replace(&mut self.before[i], total);
                let [a, b, c] = std::array::from_fn(|k| total[k].saturating_sub(before[k]));
                json!([format!("{:?}", s.link.state(now)), a, b, c])
            });
            self.each_second.push(row.collect());
        }
    }

    fn result(&self, now: f64, v: &View, wall: &Wall) -> Value {
        let (seconds, counted) = (now - self.begin, counts(v));
        let three = |all: Vec<f32>| percentiles(all).map(|p| p.map(|v| round(v.into())));
        let slots = v
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.setup.receiver.is_some());
        let slots = slots.map(|(i, s)| {
            let (shown, skipped, all) =
                wall.screens[i].stats(|s| (s.shown, s.skipped, s.all.take().unwrap_or_default()));
            let marks = self.marks[i].lock().unwrap();
            let sent = marks
                .first
                .map(|(_, first)| marks.last.wrapping_sub(first) & 0x3FFF);
            let stage = |k: usize| three(all.iter().map(|ms| ms[k]).collect());
            let stages = STAGES
                .iter()
                .enumerate()
                .map(|(k, n)| (n.1.to_string(), json!(stage(k))));
            let signal = match &s.link {
                Link::Live(l) => l.signal.clone(),
                _ => Default::default(),
            };
            let [came, lost] =
                std::array::from_fn(|k| counted[i][k].saturating_sub(self.counted[i][k]));
            let odd = marks.odd.iter().take(50);
            let odd = odd.map(|(t, id, n, last)| (round(t - self.begin), id, n, last));
            json!({
                "slot": i + 1,
                "kanal": s.setup.channel,
                "format": signal.format,
                "usb_mb_s": signal.rate,
                "bank_hilang": lost,
                "sambungan_ulang": signal.restarts,
                "masuk": came,
                "masuk_per_detik": round(came as f64 / seconds),
                "tampil": shown,
                "tampil_per_detik": round(shown as f64 / seconds),
                "dilewati": skipped,
                "tanda": {
                    "sumber": marks.sources, "terbaca": marks.read, "mundur": marks.backward,
                    "aneh": odd.collect::<Vec<_>>(),
                    // Nomor urutnya 14 bit, jadi selisihnya hanya berarti untuk uji di bawah 3 menit.
                    "rentang": sent.filter(|_| seconds < 180.),
                },
                "jejak": marks.trail,
                "ms_p50_p95_p99": stages.collect::<serde_json::Map<_, _>>(),
            })
        });
        json!({
            "detik": round(seconds),
            "asal": format!("{:?}", v.origin),
            "bingkai_per_detik": round(self.frames as f64 / seconds),
            // Lama menunggu layar, hanya berarti selama bingkai berikutnya selalu sudah ditunggu.
            "tukar_ms_p50_p95_p99": three(self.swap.clone()),
            "sumber": slots.collect::<Vec<_>>(),
            "tersendat": self.stalls,
            "tertutup": self.covered,
            "per_detik": self.each_second,
        })
    }
}

pub struct Script {
    steps: VecDeque<String>,
    /// Masukan yang belum dikirim. Satu per bingkai, seperti jari sungguhan.
    input: VecDeque<Event>,
    since: Option<f64>,
    shooting: Arc<AtomicBool>,
    run: Option<Run>,
}

impl Script {
    pub fn read(path: &str) -> std::io::Result<Self> {
        let text = std::fs::read_to_string(path)?;
        let steps = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'));
        Ok(Self {
            steps: steps.map(Into::into).collect(),
            input: VecDeque::new(),
            since: None,
            shooting: Arc::default(),
            run: None,
        })
    }

    pub fn feed(&mut self, raw: &mut RawInput) {
        raw.events.extend(self.input.pop_front());
    }

    /// Dipanggil di awal setiap bingkai.
    pub fn step(&mut self, ui: &Ui, v: &View, wall: &Wall) {
        let (ctx, now) = (ui.ctx(), shm::now());
        ctx.request_repaint_after(Duration::from_millis(50));
        if let Some(run) = &mut self.run {
            run.frame(ui, now, v, wall);
        }
        if !self.input.is_empty() || self.shooting.load(SeqCst) {
            return;
        }
        let Some(text) = self.steps.front().cloned() else {
            return;
        };
        let since = *self.since.get_or_insert(now);
        if self.act(ctx, &text, now, now - since, v, wall) {
            self.steps.pop_front();
            self.since = None;
        }
    }

    /// Kerjakan satu perintah. Hasilnya apakah perintah itu sudah selesai.
    fn act(
        &mut self,
        ctx: &Context,
        text: &str,
        now: f64,
        past: f64,
        v: &View,
        wall: &Wall,
    ) -> bool {
        let words: Vec<&str> = text.split_whitespace().collect();
        let n = |i: usize| {
            words
                .get(i)
                .and_then(|w| w.parse::<f32>().ok())
                .unwrap_or_default()
        };
        let modifiers = Modifiers::NONE;
        match words[0] {
            "tunggu" => return past >= f64::from(n(1)),
            "siap" => {
                // Setiap sumber yang punya dongle sudah bergambar, atau setelah 20 detik apa adanya.
                let wanted = v
                    .slots
                    .iter()
                    .filter(|s| s.setup.receiver.is_some())
                    .count();
                let good = counts(v).iter().filter(|c| c[0] > 100).count();
                return v.origin == Origin::Demo || (wanted > 0 && good == wanted) || past > 20.;
            }
            "tekan" => match Key::from_name(words.get(1).unwrap_or(&"")) {
                Some(key) => self.input.extend([true, false].map(|pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                })),
                None => eprintln!("tombol tidak dikenal: {text}"),
            },
            "klik" => {
                let pos = pos2(n(1), n(2));
                let button = PointerButton::Primary;
                self.input.push_back(Event::PointerMoved(pos));
                self.input
                    .extend([true, false].map(|pressed| Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers,
                    }));
                self.input.push_back(Event::PointerGone);
            }
            "ketik" => self
                .input
                .push_back(Event::Text(text["ketik".len()..].trim().into())),
            "ukuran" => ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(n(1), n(2)))),
            "potret" => self.shoot(ctx, text["potret".len()..].trim().into()),
            "ukur" => {
                let trail = words.get(3) == Some(&"jejak");
                let run = self
                    .run
                    .get_or_insert_with(|| Run::begin(now, v, wall, trail));
                if now - run.begin < f64::from(n(1)) {
                    return false;
                }
                let report = serde_json::to_string(&run.result(now, v, wall)).unwrap_or_default();
                if let Err(e) = std::fs::write(words.get(2).unwrap_or(&"laporan.json"), report) {
                    eprintln!("laporan tidak tersimpan: {e}");
                }
                self.run = None;
            }
            "tutup" => ctx.send_viewport_cmd(ViewportCommand::Close),
            _ => eprintln!("perintah tidak dikenal: {text}"),
        }
        true
    }

    /// Simpan isi jendela sebagai JPEG.
    fn shoot(&self, ctx: &Context, path: String) {
        let (shooting, after) = (self.shooting.clone(), ctx.clone());
        shooting.store(true, SeqCst);
        ctx.send_viewport_cmd(ViewportCommand::Screenshot(ScreenshotCallback::new(
            move |shot| {
                if let Err(e) = save(&shot, &path) {
                    eprintln!("potret tidak tersimpan: {e}");
                }
                shooting.store(false, SeqCst);
                after.request_repaint();
            },
        )));
    }
}

fn save(shot: &ColorImage, path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let rgb: Vec<u8> = shot
        .pixels
        .iter()
        .flat_map(|c| [c.r(), c.g(), c.b()])
        .collect();
    let to = std::io::BufWriter::new(std::fs::File::create(path)?);
    let [w, h] = shot.size.map(|v| v as u32);
    let mut jpeg = image::codecs::jpeg::JpegEncoder::new_with_quality(to, 92);
    Ok(jpeg.encode(&rgb, w, h, image::ExtendedColorType::Rgb8)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tanda_gambar_terbaca_dan_urutan_mundur_dihitung() {
        let p = Picture {
            width: 960,
            height: 720,
            field: -1,
            ..Picture::default()
        };
        let mut px = vec![16u8; 960 * 720 * 4];
        let bits = (1u32 << 19) | (5 << 14) | 1234; // putih, hitam, sumber 5, nomor 1234
        for i in 0..20u32 {
            if bits >> (19 - i) & 1 == 1 {
                for y in 24..64usize {
                    let row = (y * 960 + 40 * (i as usize + 1)) * 4;
                    px[row..row + 160].fill(235);
                }
            }
        }
        assert_eq!(mark(&p, &px), Some((5, 1234)));
        assert_eq!(mark(&p, &vec![16; px.len()]), None);
        let mut m = Marks::default();
        for (id, n) in [(5, 16382), (5, 16383), (5, 0), (7, 2), (5, 1), (5, 1)] {
            m.take(id, n, 0.);
        }
        assert_eq!((m.backward, m.read, m.sources.len()), (2, 6, 2));
        let odd: Vec<_> = m.odd.iter().map(|o| (o.1, o.2, o.3)).collect();
        assert_eq!(odd, [(7, 2, 0), (5, 1, 2), (5, 1, 1)]);
    }
}
