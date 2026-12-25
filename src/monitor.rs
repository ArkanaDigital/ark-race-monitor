//! Dinding video: satu ubin per pilot, satu pilot layar penuh, dan tampilan bersih untuk penonton.
//! Tulisan selalu di luar gambar, jadi OSD dari drone tidak pernah tertutup.
use crate::{
    engine::{AdapterView, Link, State, User, View},
    lang::{Text, t},
    look::*,
    profile::{Aspect, SLOTS, Slot, System},
    scene, shm,
    stats::STAGES,
    tr,
    video::{Look, Screen},
};
use eframe::egui::*;
use std::time::Duration;

#[derive(Default)]
pub struct Wall {
    pub screens: [Screen; SLOTS],
    pub focus: Option<usize>,
    pub audience: bool,
}

/// Kata dan warna satu keadaan. Warnanya tidak pernah berdiri sendiri tanpa kata dan bentuk.
pub fn word(link: &Link, state: State) -> (&str, Color32) {
    match state {
        State::Empty => (t("Empty", "Kosong"), DIM),
        State::Opening => match link {
            Link::Opening(what) => (what, BLUE_INK),
            _ => (t("Opening dongle", "Membuka dongle"), BLUE_INK),
        },
        State::Searching => (t("Searching", "Mencari sinyal"), AMBER),
        State::Locked if *link == Link::Demo => (t("Demo picture", "Gambar demo"), AMBER),
        State::Locked if link.too_strong() => (t("Too close", "Terlalu dekat"), AMBER),
        State::Locked => (t("Locked", "Terkunci"), OK),
        State::Stale => (t("Old picture", "Gambar lama"), AMBER),
        State::Lost => (t("Signal lost", "Sinyal hilang"), CORAL),
        State::Unplugged => (t("USB unplugged", "USB lepas"), CORAL),
        State::Remap => (t("Reassign dongle", "Pilih ulang dongle"), CORAL),
        State::Trouble => (t("Dongle trouble", "Dongle bermasalah"), CORAL),
        State::Borrowed => (t("Used for a scan", "Dipakai memindai"), BLUE_INK),
    }
}

fn ago(seconds: f64) -> Text {
    match seconds as u64 {
        0..2 => tr!("1 second", "1 detik"),
        s @ 2..90 => tr!("{s} seconds", "{s} detik"),
        s => {
            let m = s / 60;
            let many = if m > 1 { "s" } else { "" };
            tr!("{m} minute{many}", "{m} menit")
        }
    }
}

/// Frekuensinya, atau tampilan yang diambil dari goggles.
fn place(s: &Slot) -> String {
    match s.system {
        System::Goggles => t("DJI goggles", "Goggles DJI").into(),
        System::GogglesCamera => t("DJI camera only", "Kamera DJI saja").into(),
        _ => format!("{}, {} MHz", s.channel, s.mhz()),
    }
}
fn tuned(s: &Slot) -> String {
    match s.system.goggles() {
        true => place(s),
        false => format!("{} MHz", s.mhz()),
    }
}

/// Apa yang terjadi dan apa yang bisa dilakukan operator.
fn explain(v: &View, i: usize, state: State, now: f64) -> Text {
    let slot = &v.slots[i];
    let (name, short) = (&slot.setup.name, slot.setup.label());
    let channel = place(&slot.setup);
    let goggles = slot.setup.system.goggles();
    match (&slot.link, state) {
        (Link::Live(l), State::Searching | State::Lost) if l.signal.why.is_some() => {
            l.signal.why.clone().unwrap_or_default()
        }
        (_, State::Empty) => tr!(
            "Click to choose a dongle and channel.",
            "Klik untuk memilih dongle dan kanal."
        ),
        (_, State::Opening) => tr!("Usually a few seconds.", "Biasanya beberapa detik."),
        (Link::Live(l), State::Searching) if l.signal.unsupported.is_some() => {
            let what = l.signal.unsupported.as_deref().unwrap_or_default();
            tr!(
                "The transmitter sends {what}, which can't be decoded yet.",
                "Pemancar mengirim {what}, yang belum bisa didekode."
            )
        }
        (Link::Live(l), State::Searching | State::Lost) if l.signal.stalled => tr!(
            "The dongle sends no data. Check its cable and USB hub.",
            "Dongle tidak mengirim data. Periksa kabel dan hub USB-nya."
        ),
        (_, State::Searching) if goggles => tr!(
            "Waiting for the goggles' picture.",
            "Menunggu gambar dari goggles."
        ),
        (_, State::Searching) => {
            tr!(
                "No picture yet on {channel}.",
                "Belum ada gambar di {channel}."
            )
        }
        (Link::Live(l), State::Lost) => {
            let age = ago(l.feed.last(l.tag).map_or(0., |p| now - p.picture.t_ready));
            tr!(
                "Last picture {age} ago on {channel}.",
                "Gambar terakhir {age} lalu di {channel}."
            )
        }
        (_, State::Unplugged) if goggles => tr!(
            "Connect {name}'s goggles again. Over the network, press Sync goggles in Video sources.",
            "Sambungkan lagi goggles {name}. Kalau lewat jaringan, tekan Sinkron goggles di Sumber video."
        ),
        (_, State::Remap) if goggles => tr!(
            "These are not {name}'s goggles. Choose them in Video sources.",
            "Goggles yang tersambung bukan milik {name}. Pilih goggles di Sumber video."
        ),
        (_, State::Unplugged) => {
            let mac = slot.setup.receiver.as_ref().and_then(|r| r.mac.as_ref());
            let port = match mac {
                Some(_) => t("any port", "mana pun"),
                None => t("the same port", "yang sama"),
            };
            let free = |a: &AdapterView| a.user == User::Free && !a.goggles;
            let spare = v.adapters.iter().any(free);
            let or = match spare {
                true => t(
                    ", or choose another one in Video sources",
                    ", atau pilih dongle lain di Sumber video",
                ),
                false => "",
            };
            tr!(
                "Plug {name}'s dongle back into {port}{or}.",
                "Colok lagi dongle {name} di port {port}{or}."
            )
        }
        (_, State::Remap) => tr!(
            "The dongle plugged in is not {name}'s. Choose one in Video sources.",
            "Dongle yang terpasang bukan milik {name}. Pilih dongle di Sumber video."
        ),
        (Link::Trouble(why), _) => tr!(
            "{why}. Trying again automatically.",
            "{why}. Dicoba lagi otomatis."
        ),
        (_, State::Borrowed) => tr!(
            "{name} returns to {short} after the scan.",
            "{name} kembali ke {short} setelah pemindaian."
        ),
        _ => Text::default(),
    }
}

/// Bentuk yang membedakan keadaan tanpa bergantung pada warna.
pub fn mark(p: &Painter, at: Pos2, r: f32, state: State, tone: Color32) {
    match state {
        State::Locked => {
            p.circle_filled(at, r, tone);
        }
        State::Empty | State::Opening | State::Searching | State::Borrowed => {
            p.circle_stroke(at, r * 0.85, Stroke::new(r * 0.4, tone));
        }
        State::Stale => {
            p.rect_filled(
                Rect::from_center_size(at, vec2(r * 0.7, r * 2.)).translate(vec2(-r * 0.55, 0.)),
                1,
                tone,
            );
            p.rect_filled(
                Rect::from_center_size(at, vec2(r * 0.7, r * 2.)).translate(vec2(r * 0.55, 0.)),
                1,
                tone,
            );
        }
        _ => {
            for d in [vec2(r, r), vec2(r, -r)] {
                p.line_segment([at - d * 0.8, at + d * 0.8], Stroke::new(r * 0.55, tone));
            }
        }
    }
}

pub fn aspect(v: &View, i: usize) -> f32 {
    let slot = &v.slots[i];
    let seen = match &slot.link {
        Link::Live(l) => l.feed.last(l.tag).map_or(0, |p| p.picture.aspect),
        _ => 0,
    };
    let wide = match (slot.setup.aspect, seen) {
        (Aspect::Wide, _) | (Aspect::Auto, 169) => true,
        (Aspect::Standard, _) | (Aspect::Auto, 43) => false,
        _ => slot.setup.system != System::Analog,
    };
    if wide { 16. / 9. } else { 4. / 3. }
}

/// Gambar slot ini, atau keterangan mengapa tidak ada gambar. Tidak pernah memakai gambar pengganti.
pub fn picture(ui: &Ui, r: Rect, v: &View, i: usize, screen: &Screen, corner: f32, audience: bool) {
    let link = &v.slots[i].link;
    let now = shm::now();
    let state = link.state(now);
    let p = ui.painter();
    match (link, state) {
        (Link::Demo, _) => return scene::draw(p, r, i, corner),
        (Link::Live(live), State::Locked | State::Stale) => {
            let light = if state == State::Stale { 0.45 } else { 1. };
            screen.paint(p, r, live, Look { light, corner });
            return ui.ctx().request_repaint_after(Duration::from_millis(160));
        }
        (_, State::Lost) => ui.ctx().request_repaint_after(Duration::from_secs(1)),
        _ => {}
    }
    p.rect_filled(r, corner, ARENA);
    let s = (r.height() / 330.).clamp(0.72, 2.);
    if audience {
        if state != State::Empty {
            put(
                p,
                r.center(),
                Align2::CENTER_CENTER,
                line(
                    p,
                    t("Waiting for signal", "Menunggu sinyal"),
                    medium(18. * s),
                    DIM,
                    r.width() * 0.8,
                ),
            );
        }
        return;
    }
    let (what, tone) = word(link, state);
    let wide = (r.width() * 0.84).min(340. * s);
    let more = wrapped(
        p,
        explain(v, i, state, now).to_string(),
        body(13. * s),
        DIM,
        wide,
        Align::Center,
    );
    let title = line(
        p,
        what,
        semi(19. * s),
        if state == State::Empty { INK } else { tone },
        wide,
    );
    let top = r.center().y - (title.size().y + more.size().y + 40. * s) / 2.;
    mark(p, pos2(r.center().x, top + 10. * s), 9. * s, state, tone);
    let end = put(
        p,
        pos2(r.center().x, top + 34. * s),
        Align2::CENTER_TOP,
        title,
    )
    .bottom();
    p.galley(pos2(r.center().x, end + 6. * s), more, DIM);
}

/// Pelat di samping gambar bila gambarnya jadi lebih besar, selain itu di atasnya.
/// Hasil: pelat, gambar, dan apakah pelatnya di samping.
fn split(r: Rect, aspect: f32) -> (Rect, Rect, bool) {
    let fit = |w: f32, h: f32| vec2(w.min(h * aspect), w.min(h * aspect) / aspect);
    let row = (r.height() * 0.1).clamp(34., 64.).round();
    let beside = fit(r.width() - (r.height() * 0.25).clamp(92., 200.), r.height());
    let below = fit(r.width(), r.height() - row);
    if beside.x >= below.x {
        let pic = Rect::from_min_size(
            pos2(r.right() - beside.x, r.center().y - beside.y / 2.),
            beside,
        );
        (r.with_max_x(pic.left()), pic, true)
    } else {
        let left = r.with_min_y(r.top() + row);
        (
            r.with_max_y(left.top()),
            Rect::from_center_size(left.center(), below),
            false,
        )
    }
}

struct Plate<'a> {
    p: &'a Painter,
    v: &'a View,
    i: usize,
    state: State,
    fps: Option<f32>,
    audience: bool,
}

impl Plate<'_> {
    fn band(&self, r: Rect, s: f32) {
        self.p.rect_filled(r, 7. * s, PILOTS[self.i]);
        let number =
            self.p
                .layout_no_wrap((self.i + 1).to_string(), bold((38. * s).round()), ARENA);
        put(
            self.p,
            r.left_center() + vec2(10. * s, 0.),
            Align2::LEFT_CENTER,
            number,
        );
        if !self.audience {
            let channel = self.p.layout_no_wrap(
                self.setup().label().to_owned(),
                semi((17. * s).round()),
                ARENA,
            );
            put(
                self.p,
                r.right_center() - vec2(10. * s, 0.),
                Align2::RIGHT_CENTER,
                channel,
            );
        }
    }

    fn setup(&self) -> &Slot {
        &self.v.slots[self.i].setup
    }

    /// Format, laju dan SNR. Slot kosong tidak punya angka apa pun.
    fn numbers(&self) -> Vec<String> {
        let signal = match &self.v.slots[self.i].link {
            Link::Empty => return Vec::new(),
            Link::Live(l) => l.signal.clone(),
            _ => Default::default(),
        };
        let show = |v: Option<i32>| v.map_or("—".into(), |v| v.to_string());
        let mut all = vec![
            signal.format,
            format!("{} fps", show(self.fps.map(|f| f.round() as i32))),
        ];
        if !self.setup().system.goggles() {
            all.push(format!("SNR {} dB", show(signal.snr_db)));
        }
        all.retain(|t| !t.is_empty());
        all
    }

    /// Kolom di samping gambar. Hasilnya sisa ruang di bawah nama.
    fn beside(&self, r: Rect) -> Rect {
        let p = self.p;
        let s = (r.width() / 128.).min(r.height() / 330.).clamp(0.72, 2.2);
        let r = r.shrink(8. * s);
        let band = r.with_max_y(r.top() + 46. * s);
        self.band(band, s);
        let r = r
            .with_min_y(band.bottom() + 10. * s)
            .shrink2(vec2(3. * s, 0.));
        let mut size = 21. * s;
        let longest = self
            .setup()
            .name
            .split_whitespace()
            .max_by_key(|w| w.chars().count())
            .unwrap_or_default();
        let wide = p.layout_no_wrap(longest.into(), semi(size), INK).size().x;
        size = (size * (r.width() / wide).clamp(0.62, 1.)).floor();
        let mut job =
            text::LayoutJob::simple(self.setup().name.clone(), semi(size), INK, r.width());
        job.wrap.max_rows = 2;
        let mut end = put(p, r.min, Align2::LEFT_TOP, p.layout_job(job)).bottom();
        if self.audience {
            return r.with_min_y(end);
        }
        let mhz = line(p, tuned(self.setup()), mono(12.5 * s), DIM, r.width());
        end = put(p, pos2(r.left(), end + 3. * s), Align2::LEFT_TOP, mhz).bottom();
        let mut y = r.bottom();
        let size = (11. * s).max(10.);
        for text in self.numbers().into_iter().rev() {
            y = put(
                p,
                pos2(r.left(), y),
                Align2::LEFT_BOTTOM,
                line(p, text, mono(size), DIM, r.width()),
            )
            .top()
                - 2. * s;
        }
        let (what, tone) = word(&self.v.slots[self.i].link, self.state);
        let what = wrapped(
            p,
            what,
            medium((13. * s).max(11.5)),
            tone,
            r.width() - 14. * s,
            Align::Min,
        );
        let text = put(
            p,
            pos2(r.left() + 14. * s, y - 2. * s),
            Align2::LEFT_BOTTOM,
            what,
        );
        mark(
            p,
            pos2(r.left() + 4.5 * s, text.top() + 8.5 * s),
            4. * s,
            self.state,
            tone,
        );
        Rect::from_min_max(pos2(r.left(), end), pos2(r.right(), text.top()))
    }

    /// Baris di atas gambar. Hasilnya sisa ruang di tengah.
    fn above(&self, r: Rect) -> Rect {
        let (p, s) = (self.p, r.height() / 46.);
        let r = r.shrink2(vec2(6. * s, 5. * s));
        let band = r.with_max_x(r.left() + if self.audience { 40. * s } else { 80. * s });
        self.band(band, s * 0.8);
        let y = r.center().y;
        let mut left = band.right() + 10. * s;
        let mut right = r.right() - 4. * s;
        if !self.audience {
            let (what, tone) = word(&self.v.slots[self.i].link, self.state);
            if r.width() > 430. * s {
                for text in self.numbers().into_iter().rev() {
                    let g = line(p, text, mono((11.5 * s).max(10.)), DIM, 160. * s);
                    right = put(p, pos2(right, y), Align2::RIGHT_CENTER, g).left() - 14. * s;
                }
            }
            let g = line(p, what, medium((13.5 * s).max(11.)), tone, 150. * s);
            right = put(p, pos2(right, y), Align2::RIGHT_CENTER, g).left() - 9. * s;
            mark(p, pos2(right, y), 4. * s, self.state, tone);
            right -= 16. * s;
        }
        let name = line(
            p,
            self.setup().name.as_str(),
            semi((21. * s).round()),
            INK,
            right - left,
        );
        left = put(p, pos2(left, y), Align2::LEFT_CENTER, name).right() + 12. * s;
        let mhz = p.layout_no_wrap(tuned(self.setup()), mono((12.5 * s).max(10.)), DIM);
        if !self.audience && left + mhz.size().x < right {
            left = put(p, pos2(left, y + 1.), Align2::LEFT_CENTER, mhz).right() + 16. * s;
        }
        Rect::from_min_max(pos2(left, r.top()), pos2(right, r.bottom()))
    }
}

impl Wall {
    fn tile(&self, ui: &Ui, r: Rect, v: &View, i: usize, solo: bool) -> Option<usize> {
        let slot = &v.slots[i];
        let now = shm::now();
        let state = slot.link.state(now);
        if self.audience && state == State::Empty {
            return None;
        }
        let res = ui.interact(r, Id::unique(("ubin", i, solo)), Sense::click());
        let name = format!("{} {}", i + 1, slot.setup.name);
        res.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        let (p, corner) = (ui.painter(), if solo { 0. } else { 8. });
        p.rect_filled(r, corner, if solo { ARENA } else { PANEL });
        let fps = self.screens[i].stats(|s| s.fps(now));
        let (plate, pic, beside) = split(r, aspect(v, i));
        picture(ui, pic, v, i, &self.screens[i], corner, self.audience);
        let draw = Plate {
            p: &p.with_clip_rect(plate),
            v,
            i,
            state,
            fps,
            audience: self.audience,
        };
        let spare = if beside {
            draw.beside(plate)
        } else {
            draw.above(plate)
        };
        let mut picked = res.clicked().then_some(i);
        if solo && !self.audience {
            picked = roster(ui, spare, v, i, beside).or(picked);
        } else if !solo && (res.hovered() || res.has_focus()) && !self.audience {
            p.rect_stroke(r, corner, Stroke::new(2., PILOTS[i]), StrokeKind::Inside);
        }
        picked
    }

    /// Hasilnya slot yang diklik.
    pub fn show(&self, ui: &Ui, area: Rect, v: &View) -> Option<usize> {
        if let Some(i) = self.focus {
            return self.tile(ui, area, v, i, true);
        }
        let (side, gap) = (usize::from(v.side), 6.);
        let size = (area.size() - Vec2::splat(gap * (side - 1) as f32)) / side as f32;
        (0..side * side).fold(None, |picked, i| {
            let at = vec2((i % side) as f32, (i / side) as f32) * (size + Vec2::splat(gap));
            self.tile(ui, Rect::from_min_size(area.min + at, size), v, i, false)
                .or(picked)
        })
    }

    /// Tabel angka per sumber. Tahapnya dipisah supaya jelas di mana waktunya habis.
    pub fn numbers(&self, ui: &mut Ui, r: Rect, v: &View) {
        panel(
            ui,
            r,
            t("Performance", "Performa"),
            |ui| {
                caption(
                    ui,
                    t(
                        "p50 / p95 / p99 in milliseconds, until the picture is handed to macOS. Not camera-to-screen latency.",
                        "p50 / p95 / p99 dalam milidetik, sampai gambar diserahkan ke macOS. Bukan latensi kamera ke layar.",
                    ),
                )
            },
            |ui| self.table(ui, v),
        );
    }

    fn table(&self, ui: &mut Ui, v: &View) {
        let heads = [
            ("Source", "Sumber"),
            ("State", "Keadaan"),
            ("USB", "USB"),
            ("Load", "Beban"),
            ("Lost", "Hilang"),
            ("In", "Masuk"),
            ("Shown", "Tampil"),
            ("Skipped", "Lewat"),
        ];
        let now = shm::now();
        let wide = [110., 130., 70., 52., 58., 58., 58., 58.];
        let rest =
            ((ui.available_width() - wide.iter().sum::<f32>()) / STAGES.len() as f32).max(96.);
        let (p, at) = (ui.painter().clone(), ui.max_rect().min);
        let cell = |x: f32, y: f32, w: f32, text: String, font: FontId, color, left: bool| {
            let g = line(&p, text, font, color, w - 8.);
            let (x, side) = if left {
                (x, Align2::LEFT_CENTER)
            } else {
                (x + w - 8., Align2::RIGHT_CENTER)
            };
            put(&p, pos2(x, y), side, g);
        };
        let mut x = at.x;
        for (n, (en, id)) in heads.into_iter().chain(STAGES).enumerate() {
            let w = wide.get(n).copied().unwrap_or(rest);
            cell(x, at.y + 6., w, t(en, id).into(), body(12.), DIM, n < 2);
            x += w;
        }
        for (row, i) in (0..usize::from(v.side).pow(2)).enumerate() {
            let slot = &v.slots[i];
            let y = at.y + 30. + row as f32 * 22.;
            let state = slot.link.state(now);
            let (what, tone) = word(&slot.link, state);
            number(
                &p,
                Rect::from_min_size(pos2(at.x, y - 8.), Vec2::splat(16.)),
                i,
            );
            cell(
                at.x + 22.,
                y,
                wide[0] - 22.,
                slot.setup.name.clone(),
                medium(12.5),
                INK,
                true,
            );
            cell(
                at.x + wide[0],
                y,
                wide[1],
                what.into(),
                body(12.5),
                tone,
                true,
            );
            let dash = || "—".to_owned();
            let live = if let Link::Live(l) = &slot.link {
                Some(l)
            } else {
                None
            };
            let (fps, shown, skipped, stages) = self.screens[i].stats(|s| {
                (
                    s.fps(now),
                    s.shown,
                    s.skipped,
                    s.stages.each_ref().map(|w| w.percentiles()),
                )
            });
            let seen = shown > 0 && live.is_some();
            let mut row = vec![
                live.and_then(|l| l.signal.rate)
                    .map_or_else(dash, |r| format!("{r:.0} MB/s")),
                live.and_then(|l| l.signal.load)
                    .map_or_else(dash, |l| format!("{l} %")),
                live.map_or_else(dash, |l| l.signal.lost_banks.to_string()),
                live.and_then(|l| l.feed.last(l.tag))
                    .map_or_else(dash, |l| l.count.to_string()),
                fps.filter(|_| seen)
                    .map_or_else(dash, |f| format!("{f:.1}")),
                if seen { skipped.to_string() } else { dash() },
            ];
            row.extend(stages.map(|ms| match ms.filter(|_| seen) {
                Some([a, b, c]) => format!("{a:.1} / {b:.1} / {c:.1}"),
                None => dash(),
            }));
            let mut x = at.x + wide[0] + wide[1];
            for (n, text) in row.into_iter().enumerate() {
                let w = wide.get(n + 2).copied().unwrap_or(rest);
                cell(x, y, w, text, mono(11.5), INK, false);
                x += w;
            }
        }
    }
}

/// Pilot lain selama satu pilot memenuhi layar, supaya sinyal yang hilang tetap terlihat.
fn roster(ui: &Ui, r: Rect, v: &View, now_on: usize, column: bool) -> Option<usize> {
    let others: Vec<_> = (0..usize::from(v.side).pow(2))
        .filter(|i| *i != now_on)
        .collect();
    let (row, gap) = (
        if column {
            vec2(r.width(), 30.)
        } else {
            vec2(48., 28.)
        },
        4.,
    );
    let n = others.len() as f32;
    let size = if column {
        vec2(row.x, n * (row.y + gap))
    } else {
        vec2(n * (row.x + gap), row.y)
    };
    if size.x > r.width() + 1. || size.y > r.height() - 24. * f32::from(column) {
        return None;
    }
    let start = if column {
        pos2(r.left(), r.top() + 24.)
    } else {
        pos2(r.right() - size.x, r.center().y - 14.)
    };
    let mut picked = None;
    for (k, i) in others.into_iter().enumerate() {
        let step = if column {
            vec2(0., row.y + gap)
        } else {
            vec2(row.x + gap, 0.)
        };
        let cell = Rect::from_min_size(start + step * k as f32, row);
        let res = ui
            .interact(cell, Id::unique(("lain", i)), Sense::click())
            .on_hover_text(&v.slots[i].setup.name);
        let p = ui.painter();
        p.rect_filled(
            cell,
            6,
            if res.hovered() || res.has_focus() {
                RISE
            } else {
                PANEL
            },
        );
        number(
            p,
            Rect::from_center_size(cell.left_center() + vec2(15., 0.), Vec2::splat(18.)),
            i,
        );
        let state = v.slots[i].link.state(shm::now());
        let tone = word(&v.slots[i].link, state).1;
        mark(p, cell.right_center() - vec2(12., 0.), 4., state, tone);
        if column {
            let name = line(
                p,
                v.slots[i].setup.name.as_str(),
                medium(13.),
                INK,
                cell.width() - 56.,
            );
            put(
                p,
                cell.left_center() + vec2(32., 0.),
                Align2::LEFT_CENTER,
                name,
            );
        }
        if res.clicked() {
            picked = Some(i);
        }
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pelat_tidak_pernah_menimpa_gambar_dan_rasionya_tetap() {
        for (w, h) in [
            (629., 376.),
            (418., 250.),
            (1512., 982.),
            (1920., 1080.),
            (900., 560.),
            (300., 700.),
        ] {
            for aspect in [4. / 3., 16. / 9.] {
                let r = Rect::from_min_size(pos2(6., 50.), vec2(w, h));
                let (plate, pic, _) = split(r, aspect);
                assert!(
                    (pic.width() / pic.height() - aspect).abs() < 0.01,
                    "{w}x{h} {pic:?}"
                );
                assert!(
                    r.expand(0.1).contains_rect(pic) && r.contains_rect(plate),
                    "{w}x{h}"
                );
                assert!(
                    plate.intersect(pic).area() < 1. || !plate.intersect(pic).is_positive(),
                    "{w}x{h}"
                );
                assert!(
                    plate.width() >= 91. && plate.height() >= 33.,
                    "{w}x{h} {plate:?}"
                );
            }
        }
        // Analog 4:3 di kisi 2x2: pelatnya di samping, tinggi gambar tidak berkurang sama sekali.
        let r = Rect::from_min_size(Pos2::ZERO, vec2(629., 376.));
        assert!(split(r, 4. / 3.).2 && split(r, 4. / 3.).1.height() == 376.);
        assert!(!split(r, 16. / 9.).2);
    }
}
