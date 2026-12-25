//! Halaman Sumber video: daftar slot, pratinjau, kanal, dongle dan pemindaian. Semua perubahan dikerjakan di salinan
//! dan baru berlaku setelah Terapkan, jadi slot yang sedang tampil tidak pernah terganggu isian yang belum selesai.
use crate::{
    channels::{self, BANDS},
    engine::{AdapterView, Engine, Hit, Kind, Link, Msg, Phase, ScanView, User, View},
    lang::t,
    look::*,
    monitor::{Wall, aspect, mark, picture, word},
    profile::{Aspect, Receiver, SLOTS, Slot, System},
    shm, tr,
};
use eframe::egui::*;
use std::collections::HashMap;

pub struct Page {
    pub slot: usize,
    drafts: HashMap<usize, Slot>,
    kind: Kind,
    /// Slot yang dijeda untuk memindai bila semua dongle terpakai.
    lend: Option<usize>,
    asking: bool,
    /// Nomor permintaan terapkan yang ditunggu jawabannya.
    waiting: Option<u32>,
    /// Slot yang menunggu goggles dari Sinkron.
    sync: Option<usize>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            slot: 0,
            drafts: HashMap::new(),
            kind: Kind::Analog,
            lend: None,
            asking: false,
            waiting: None,
            sync: None,
        }
    }
}

/// Batas waktu satu pemindaian dalam detik, sama dengan yang ditegakkan pengawas.
fn limit(kind: Kind) -> u32 {
    if kind == Kind::Analog { 20 } else { 35 }
}

/// Ujung alamat MAC, cukup untuk membedakan dongle sejenis tanpa menampilkan seluruhnya.
fn short(mac: &str) -> String {
    if mac.contains('.') {
        return mac.into(); // goggles di jaringan dikenali dari alamat IP-nya
    }
    format!(
        "…{}",
        mac.chars().skip(12).collect::<String>().to_uppercase()
    )
}

fn tag(a: &AdapterView) -> String {
    a.mac
        .as_deref()
        .map_or_else(|| format!("port {}.{}", a.at.bus, a.at.path), short)
}

fn mine(s: &Slot, a: &AdapterView) -> bool {
    let same = |r: &Receiver| r.same(a.mac.as_ref(), [&a.at]);
    s.receiver.as_ref().is_some_and(same)
}

fn receiver(a: &AdapterView) -> Receiver {
    Receiver::at(a.at.clone(), a.mbps, a.mac.clone())
}

/// Pilot lain yang kanalnya sama atau terlalu dekat.
fn near(v: &View, i: usize, mhz: u16) -> Option<(usize, u16)> {
    let others = v
        .slots
        .iter()
        .enumerate()
        .filter(|(j, s)| *j != i && s.setup.receiver.is_some() && !s.setup.system.goggles());
    let gaps = others.map(|(j, s)| (j, s.setup.mhz().abs_diff(mhz)));
    gaps.filter(|g| g.1 < 20).min_by_key(|g| g.1)
}

impl Page {
    fn draft(&self, v: &View) -> Slot {
        self.drafts
            .get(&self.slot)
            .unwrap_or(&v.slots[self.slot].setup)
            .clone()
    }

    fn edit(&mut self, v: &View, change: impl FnOnce(&mut Slot)) {
        let mut d = self.draft(v);
        change(&mut d);
        if d == v.slots[self.slot].setup {
            self.drafts.remove(&self.slot);
        } else {
            self.drafts.insert(self.slot, d);
        }
    }

    /// Pengawas mencatat MAC dan port baru dengan sendirinya. Salinan yang belum menyentuh dongle ikut diperbarui.
    fn follow(&mut self, v: &View) {
        let done = v
            .apply
            .as_ref()
            .filter(|a| self.waiting.is_some_and(|n| a.n >= n));
        if let Some((slot, result)) = done.and_then(|a| Some((a.slot, a.result.as_ref()?))) {
            self.waiting = None;
            if result.is_ok() {
                self.drafts.remove(&slot);
            }
        }
        self.drafts.retain(|i, d| {
            let now = &v.slots[*i].setup;
            if let (Some(a), Some(b)) = (&d.receiver, &now.receiver)
                && a.same(b.mac.as_ref(), b.ports())
            {
                d.receiver = now.receiver.clone();
            }
            *d != *now
        });
    }

    /// Goggles bebas pertama untuk slot yang menekan Sinkron. Yang sudah punya goggles tidak diganti.
    fn synced(&mut self, v: &View) {
        let Some(slot) = self.sync else { return };
        let d = self.drafts.get(&slot).unwrap_or(&v.slots[slot].setup);
        if slot != self.slot || !d.system.goggles() || d.receiver.is_some() {
            self.sync = None;
            return;
        }
        let taken = |a: &&AdapterView| self.drafts.values().any(|d| mine(d, a));
        let mut free = v
            .adapters
            .iter()
            .filter(|a| a.goggles && a.user == User::Free);
        if let Some(a) = free.find(|a| !taken(a)) {
            self.sync = None;
            self.edit(v, |s| s.receiver = Some(receiver(a)));
        }
    }

    fn apply(&mut self, v: &View, engine: &Engine) {
        if let Some(d) = self
            .drafts
            .get(&self.slot)
            .filter(|_| self.waiting.is_none())
        {
            self.waiting = Some(v.apply.as_ref().map_or(0, |a| a.n) + 1);
            engine.send(Msg::Apply(self.slot, d.clone()));
        }
    }

    pub fn show(&mut self, ui: &mut Ui, area: Rect, v: &View, engine: &Engine, wall: &Wall) {
        self.follow(v);
        self.synced(v);
        let gap = 8.;
        let (left, right) = (
            (area.width() * 0.19).clamp(212., 260.),
            (area.width() * 0.27).clamp(254., 380.),
        );
        let list = area.with_max_x(area.left() + left);
        let side = area.with_min_x(area.right() - right);
        let middle = Rect::from_min_max(
            pos2(list.right() + gap, area.top()),
            pos2(side.left() - gap, area.bottom()),
        );
        self.list(ui, list, v);
        self.form(ui, middle, v, engine, wall);
        let buses = loads(v);
        let low = 62. + 24. * buses.len().max(1) as f32;
        self.scan(ui, side.with_max_y(side.bottom() - low - gap), v, engine);
        panel(
            ui,
            side.with_min_y(side.bottom() - low),
            t("USB load", "Beban USB"),
            |_| {},
            |ui| usb(ui, &buses),
        );
        self.confirm(ui.ctx(), v, engine);
    }

    fn list(&mut self, ui: &mut Ui, r: Rect, v: &View) {
        panel(
            ui,
            r,
            t("Slots", "Slot"),
            |_| {},
            |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                ScrollArea::vertical().show(ui, |ui| {
                    for i in 0..SLOTS {
                        if i == usize::from(v.side).pow(2) {
                            ui.add_space(8.);
                            caption(ui, t("Shown in the 3 × 3 grid", "Tampil di kisi 3 × 3"));
                        }
                        if self.row(ui, v, i).clicked() {
                            self.slot = i;
                        }
                    }
                });
            },
        );
    }

    fn row(&self, ui: &mut Ui, v: &View, i: usize) -> Response {
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 46.), Sense::click());
        let (p, slot, on) = (ui.painter(), &v.slots[i], i == self.slot);
        if on || res.hovered() || res.has_focus() {
            p.rect_filled(r, 7, if on { BLUE_BACK } else { RISE });
        }
        number(
            p,
            Rect::from_center_size(r.left_center() + vec2(21., 0.), Vec2::splat(26.)),
            i,
        );
        let (x, wide) = (r.left() + 43., r.width() - 66.);
        let shown = self.drafts.get(&i).unwrap_or(&slot.setup);
        let state = slot.link.state(shm::now());
        let (what, tone) = word(&slot.link, state);
        put(
            p,
            pos2(x, r.center().y - 1.),
            Align2::LEFT_BOTTOM,
            line(p, shown.name.as_str(), medium(14.), INK, wide),
        );
        let (text, ink) = if self.drafts.contains_key(&i) {
            (t("Not applied yet", "Belum diterapkan").to_owned(), AMBER)
        } else {
            (format!("{}  {what}", shown.label()), DIM)
        };
        put(
            p,
            pos2(x, r.center().y + 2.),
            Align2::LEFT_TOP,
            line(p, text, body(12.), ink, wide),
        );
        mark(p, r.right_center() - vec2(14., 0.), 4., state, tone);
        res.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, &shown.name));
        res
    }

    fn form(&mut self, ui: &mut Ui, r: Rect, v: &View, engine: &Engine, wall: &Wall) {
        let slot = &v.slots[self.slot];
        let (what, tone) = word(&slot.link, slot.link.state(shm::now()));
        let title = format!("{}. {}", self.slot + 1, slot.setup.name);
        let state = |ui: &mut Ui| {
            pill(ui, what, tone);
        };
        panel(ui, r, &title, state, |ui| {
            let whole = ui.max_rect();
            let foot = whole.with_min_y(whole.bottom() - 32.);
            ui.scope_builder(
                UiBuilder::new().max_rect(whole.with_max_y(foot.top() - 8.)),
                |ui| {
                    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        self.basics(ui, v, engine, wall);
                        ui.add_space(6.);
                        if slot.link.too_strong() {
                            let text = t(
                                "The transmitter is too close to the dongle, so the picture breaks up. Move it away or lower its power.",
                                "Pemancar terlalu dekat dengan dongle, jadi gambarnya rusak. Jauhkan atau kecilkan dayanya.",
                            );
                            ui.label(RichText::new(text).color(AMBER));
                        }
                        if self.draft(v).system.goggles() {
                            self.goggles(ui, v, engine);
                        } else {
                            self.matrix(ui, v);
                            ui.add_space(6.);
                            self.dongles(ui, v, engine);
                        }
                    });
                },
            );
            let across = Layout::right_to_left(Align::Center);
            ui.scope_builder(UiBuilder::new().max_rect(foot).layout(across), |ui| {
                self.foot(ui, v, engine)
            });
        });
    }

    fn basics(&mut self, ui: &mut Ui, v: &View, engine: &Engine, wall: &Wall) {
        let wide = (ui.available_width() * 0.46).clamp(180., 330.);
        let height = (wide * 0.75).max(196.);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let shot = r.with_max_x(r.left() + wide);
        ui.painter().rect_filled(shot, 8, ARENA);
        let ratio = aspect(v, self.slot);
        let w = shot.width().min(shot.height() * ratio);
        let pic = Rect::from_center_size(shot.center(), vec2(w, w / ratio));
        picture(ui, pic, v, self.slot, &wall.screens[self.slot], 8., false);
        let fields = r.with_min_x(shot.right() + 16.);
        ui.scope_builder(UiBuilder::new().max_rect(fields), |ui| {
            ui.set_min_height(height); // tabel kanal mulai di bawah pratinjaunya, bukan di bawah isian ini
            ui.spacing_mut().item_spacing.y = 5.;
            let mut d = self.draft(v);
            caption(ui, t("Pilot name", "Nama pilot"));
            let field = TextEdit::singleline(&mut d.name)
                .char_limit(24)
                .desired_width(f32::INFINITY);
            let res = ui.add(field.margin(Margin::symmetric(9, 6)).font(medium(14.)));
            if res.changed() {
                self.edit(v, |s| s.name = d.name);
            }
            if res.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.apply(v, engine);
            }
            ui.add_space(3.);
            caption(ui, t("Video type", "Jenis video"));
            let kinds = [
                (System::Analog, "Analog"),
                (System::Hdzero, "HDZero"),
                (System::Goggles, "DJI"),
            ];
            let goggles = d.system.goggles();
            let kind = if goggles { System::Goggles } else { d.system };
            if let Some(system) = segmented(ui, kind, &kinds) {
                let now = &v.slots[self.slot].setup;
                self.edit(v, |s| {
                    if system.goggles() != goggles {
                        // Dongle dan goggles tidak bisa saling menggantikan.
                        s.receiver = now.receiver.clone();
                        if now.system.goggles() != system.goggles() {
                            s.receiver = None;
                        }
                    } else if goggles {
                        return;
                    }
                    s.system = system;
                    if system == System::Hdzero && !channels::hdzero(&s.channel) {
                        s.channel = "R1".into();
                    }
                });
            }
            ui.add_space(3.);
            caption(ui, t("Aspect ratio", "Rasio gambar"));
            let ratios = [
                (Aspect::Auto, t("Automatic", "Otomatis")),
                (Aspect::Standard, "4:3"),
                (Aspect::Wide, "16:9"),
            ];
            if let Some(to) = segmented(ui, d.aspect, &ratios) {
                self.edit(v, |s| s.aspect = to);
            }
            ui.add_space(4.);
            let signal = if let Link::Live(l) = &v.slots[self.slot].link {
                l.signal.clone()
            } else {
                Default::default()
            };
            let db = |v: Option<i32>| v.map_or("—".into(), |v| format!("{v} dB"));
            let format = if signal.format.is_empty() {
                "—".into()
            } else {
                signal.format
            };
            let all = [
                ("Format", format),
                ("SNR", db(signal.snr_db)),
                ("Gain", db(signal.gain_db)),
            ];
            let all = if goggles { &all[..1] } else { &all[..] };
            ui.horizontal(|ui| {
                for (name, value) in all {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        caption(ui, name);
                        ui.label(RichText::new(value).font(mono(12.5)));
                    });
                    ui.add_space(6.);
                }
            });
        });
    }

    /// Semua kanal sekaligus: yang dipilih, yang dipakai pilot lain, dan yang terdengar saat memindai.
    fn matrix(&mut self, ui: &mut Ui, v: &View) {
        let d = self.draft(v);
        ui.horizontal(|ui| {
            caption(ui, t("Channel", "Kanal"));
            ui.label(RichText::new(channels::names(d.mhz()).join(" = ")).font(medium(13.)));
            ui.label(RichText::new(format!("{} MHz", d.mhz())).font(mono(12.5)));
        });
        let hits: &[Hit] = v.scan.as_ref().map_or(&[], |s| &s.hits);
        let (label, gap) = (76., 3.);
        let cell = vec2((ui.available_width() - label) / 8. - gap, 26.);
        ui.spacing_mut().item_spacing.y = gap;
        let (heads, _) = ui.allocate_exact_size(vec2(ui.available_width(), 14.), Sense::hover());
        for n in 0..8 {
            let x = heads.left() + label + n as f32 * (cell.x + gap) + cell.x / 2.;
            let text = line(ui.painter(), (n + 1).to_string(), body(11.5), DIM, cell.x);
            put(
                ui.painter(),
                pos2(x, heads.center().y),
                Align2::CENTER_CENTER,
                text,
            );
        }
        let has = |c: &str| d.system == System::Analog || channels::hdzero(c);
        let bands = BANDS
            .iter()
            .filter(|b| (1..=8).any(|n| has(&format!("{}{n}", b.0))));
        for (band, name, row) in bands {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), cell.y), Sense::hover());
            put(
                ui.painter(),
                r.left_center(),
                Align2::LEFT_CENTER,
                line(ui.painter(), *name, body(12.), DIM, label),
            );
            for (n, mhz) in row.iter().copied().enumerate() {
                let at = pos2(r.left() + label + n as f32 * (cell.x + gap), r.top());
                let c = Rect::from_min_size(at, cell);
                let channel = format!("{band}{}", n + 1);
                if !has(&channel) {
                    continue;
                }
                let res = ui.interact(c, ui.scope_id().with(("kanal", &channel)), Sense::click());
                let user = v.slots.iter().enumerate().find(|(j, s)| {
                    let s = &s.setup;
                    let used = s.receiver.is_some() && !s.system.goggles();
                    *j != self.slot && used && s.mhz() == mhz
                });
                let (on, same) = (d.channel == channel, d.mhz() == mhz);
                let p = ui.painter();
                let fill = match on {
                    true => BLUE,
                    false if res.hovered() || res.has_focus() => RISE,
                    false => SLATE,
                };
                let edge = if on || !same {
                    Color32::TRANSPARENT
                } else {
                    BLUE_INK
                };
                // Tepi kirinya memakai warna pilot yang sudah menempati frekuensi ini.
                let strip = if user.is_some() { 4. } else { 0. };
                if let Some((j, _)) = user {
                    p.rect_filled(c, 5, PILOTS[j]);
                }
                let left = if user.is_some() { 0 } else { 5 };
                let round = CornerRadius {
                    nw: left,
                    sw: left,
                    ne: 5,
                    se: 5,
                };
                let inside = c.with_min_x(c.left() + strip);
                p.rect(
                    inside,
                    round,
                    fill,
                    Stroke::new(1., edge),
                    StrokeKind::Inside,
                );
                let ink = if on { Color32::WHITE } else { INK };
                put(
                    p,
                    inside.center(),
                    Align2::CENTER_CENTER,
                    p.layout_no_wrap(mhz.to_string(), mono(11.5), ink),
                );
                if hits.iter().any(|h| h.mhz == mhz) {
                    let under = Rect::from_center_size(
                        c.center_bottom() - vec2(0., 3.),
                        vec2(c.width() * 0.5, 2.),
                    );
                    p.rect_filled(under, 1, OK);
                }
                let mut tip = channels::names(mhz).join(" = ");
                if let Some((_, s)) = user {
                    let name = &s.setup.name;
                    tip += &tr!(", used by {name}", ", dipakai {name}").to_string();
                }
                if res.on_hover_text(tip).clicked() {
                    self.edit(v, |s| s.channel = channel);
                }
            }
        }
        if let Some((j, gap)) = near(v, self.slot, d.mhz()).filter(|_| d.receiver.is_some()) {
            let (name, channel) = (&v.slots[j].setup.name, &v.slots[j].setup.channel);
            let mhz = d.mhz();
            let text = match gap {
                0 => tr!(
                    "{name} is also on {mhz} MHz. The two pictures will clash.",
                    "{mhz} MHz juga dipakai {name}. Gambarnya akan bertabrakan."
                ),
                _ => tr!(
                    "Only {gap} MHz from {name} on {channel}. They can disturb each other.",
                    "Hanya {gap} MHz dari {name} di {channel}. Gambarnya bisa saling ganggu."
                ),
            };
            let text = text.to_string();
            ui.label(RichText::new(text).color(AMBER));
        }
    }

    /// Goggles DJI di USB dan di jaringan, dan tampilan mana yang diambil darinya.
    fn goggles(&mut self, ui: &mut Ui, v: &View, engine: &Engine) {
        let d = self.draft(v);
        caption(ui, t("Picture", "Gambar"));
        let views = [
            (System::Goggles, t("With OSD", "Dengan OSD")),
            (System::GogglesCamera, t("Camera only", "Kamera saja")),
        ];
        if let Some(to) = segmented(ui, d.system, &views) {
            self.edit(v, |s| s.system = to);
        }
        let chosen = v.adapters.iter().find(|a| a.goggles && mine(&d, a));
        if d.system == System::GogglesCamera && chosen.is_none_or(|a| !a.twglass) {
            let text = t(
                "Camera only needs TWGlass on the goggles. With OSD works on any goggles that share their view over USB.",
                "Kamera saja memerlukan TWGlass di goggles. Dengan OSD jalan di goggles apa pun yang berbagi gambar lewat USB.",
            );
            ui.label(RichText::new(text).color(AMBER));
        }
        ui.add_space(6.);
        ui.horizontal(|ui| {
            caption(ui, "Goggles");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if v.syncing {
                    ui.label(RichText::new(t("Searching…", "Mencari…")).color(BLUE_INK));
                } else if button(ui, Tone::Quiet, t("Sync goggles", "Sinkron goggles"), "")
                    .on_hover_text(t(
                        "Find goggles on USB and on this network, and give this pilot the first free one",
                        "Cari goggles di USB dan di jaringan ini, lalu berikan yang pertama bebas ke pilot ini",
                    ))
                    .clicked()
                {
                    engine.send(Msg::Sync);
                    self.sync = Some(self.slot);
                }
            });
        });
        ui.spacing_mut().item_spacing.y = 3.;
        let none = t("No goggles", "Tanpa goggles");
        if dongle(ui, d.receiver.is_none(), true, none, "", DIM, "").clicked() {
            self.edit(v, |s| s.receiver = None);
        }
        if let (Some(r), None) = (&d.receiver, chosen) {
            let name = &v.slots[self.slot].setup.name;
            let name = tr!("{name}'s goggles", "Goggles {name}").to_string();
            let tag = r.mac.as_deref().map(short).unwrap_or_default();
            let note = t("Not connected", "Tidak tersambung");
            dongle(ui, true, true, &name, &tag, CORAL, note);
        }
        for a in v.adapters.iter().filter(|a| a.goggles) {
            let other = match a.user {
                User::Slot(j) if j != self.slot => Some(&v.slots[j].setup.name),
                _ => None,
            };
            let path = match (a.at.bus < 0, a.twglass) {
                (true, _) => t("network, TWGlass", "jaringan, TWGlass"),
                (false, true) => "USB, TWGlass",
                (false, false) => "USB",
            };
            let (note, ink) = match (&a.trouble, other) {
                (Some(why), _) => (why.to_string(), CORAL),
                (None, Some(name)) => (tr!("used by {name}", "dipakai {name}").to_string(), DIM),
                _ => (path.into(), DIM),
            };
            if dongle(
                ui,
                mine(&d, a),
                other.is_none(),
                &a.name,
                &tag(a),
                ink,
                &note,
            )
            .clicked()
            {
                self.edit(v, |s| s.receiver = Some(receiver(a)));
            }
        }
        let text = if v.goggles_missing {
            t(
                "The goggles receiver ark-goggles was not found. Run goggles/bangun.sh, or use the app bundle.",
                "Penerima goggles ark-goggles tidak ditemukan. Jalankan goggles/bangun.sh, atau pakai paket aplikasi.",
            )
        } else if !v.adapters.iter().any(|a| a.goggles) {
            t(
                "No goggles yet. Connect them over USB and turn on Share Liveview, then press Sync goggles.",
                "Belum ada goggles. Sambungkan lewat USB dan nyalakan Share Liveview, lalu tekan Sinkron goggles.",
            )
        } else {
            return;
        };
        ui.label(RichText::new(text).color(AMBER));
    }

    fn dongles(&mut self, ui: &mut Ui, v: &View, engine: &Engine) {
        let d = self.draft(v);
        ui.horizontal(|ui| {
            caption(ui, "Dongle");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, Tone::Quiet, t("Detect USB", "Deteksi USB"), "")
                    .on_hover_text(t(
                        "Read the list of dongles again",
                        "Baca ulang daftar dongle",
                    ))
                    .clicked()
                {
                    engine.send(Msg::Detect);
                }
            });
        });
        ui.spacing_mut().item_spacing.y = 3.;
        if dongle(
            ui,
            d.receiver.is_none(),
            true,
            t("No dongle", "Tanpa dongle"),
            "",
            DIM,
            "",
        )
        .clicked()
        {
            self.edit(v, |s| s.receiver = None);
        }
        if let Some(r) = d
            .receiver
            .as_ref()
            .filter(|_| !v.adapters.iter().any(|a| !a.goggles && mine(&d, a)))
        {
            let name = &v.slots[self.slot].setup.name;
            let name = tr!("{name}'s dongle", "Dongle {name}").to_string();
            let tag = r.mac.as_deref().map(short).unwrap_or_default();
            let note = t("Not plugged in", "Tidak terpasang");
            dongle(ui, true, true, &name, &tag, CORAL, note);
        }
        for a in v.adapters.iter().filter(|a| !a.goggles) {
            let on = mine(&d, a);
            let other = match a.user {
                User::Slot(j) if j != self.slot => Some(&v.slots[j].setup.name),
                _ => None,
            };
            let rate = a.rate.map(|r| format!("{r:.0} MB/s"));
            let user = match other {
                Some(name) => Some(tr!("used by {name}", "dipakai {name}").to_string()),
                None => (a.user == User::Scan).then(|| t("scanning", "memindai").into()),
            };
            let (note, ink) = match &a.trouble {
                Some(why) => (why.to_string(), CORAL),
                None if a.mbps < 5000 => (
                    t("Move it to a USB 3 port", "Pindahkan ke port USB 3").into(),
                    AMBER,
                ),
                None => {
                    let all: Vec<_> = rate.into_iter().chain(user).collect();
                    (all.join("  "), DIM)
                }
            };
            let speed = if a.mbps < 5000 { "USB 2" } else { "USB 3" };
            let name = format!("{}  {speed}", a.name);
            if dongle(ui, on, other.is_none(), &name, &tag(a), ink, &note).clicked() {
                self.edit(v, |s| s.receiver = Some(receiver(a)));
            }
        }
        if v.adapters.iter().all(|a| a.goggles) {
            let text = if v.helper_missing {
                t(
                    "The receiver helper ark-rx was not found, so USB can't be read.",
                    "Pembantu penerima ark-rx tidak ditemukan, jadi USB tidak bisa dibaca.",
                )
            } else {
                t(
                    "No dongle yet. Plug an Archer T3U Plus into a USB 3 port.",
                    "Belum ada dongle. Colok Archer T3U Plus ke port USB 3.",
                )
            };
            ui.label(RichText::new(text).color(AMBER));
        }
    }

    fn foot(&mut self, ui: &mut Ui, v: &View, engine: &Engine) {
        let (dirty, busy) = (self.drafts.contains_key(&self.slot), self.waiting.is_some());
        ui.add_enabled_ui(dirty && !busy, |ui| {
            if button(ui, Tone::Main, t("Apply", "Terapkan"), "").clicked() {
                self.apply(v, engine);
            }
            if button(ui, Tone::Plain, t("Cancel", "Batal"), "").clicked() {
                self.drafts.remove(&self.slot);
            }
        });
        let last = v.apply.as_ref().filter(|a| a.slot == self.slot && !busy);
        let (text, ink) = match last.and_then(|a| a.result.as_ref()) {
            _ if busy => (
                tr!("Trying the new setup…", "Mencoba susunan baru…"),
                BLUE_INK,
            ),
            Some(Err(why)) if dirty => (why.clone(), CORAL),
            _ if dirty => (tr!("Not applied yet", "Belum diterapkan"), AMBER),
            Some(Ok(())) => (tr!("Applied", "Sudah diterapkan"), OK),
            _ => return,
        };
        let text = text.to_string();
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add(Label::new(RichText::new(&text).color(ink)).truncate())
                .on_hover_text(text);
        });
    }

    // ---- pemindaian

    fn scan(&mut self, ui: &mut Ui, r: Rect, v: &View, engine: &Engine) {
        let running = v.scan.as_ref().filter(|s| s.active());
        let done = v.scan.is_some() && running.is_none();
        let clear = |ui: &mut Ui| {
            if done
                && button(ui, Tone::Quiet, t("Clear", "Bersihkan"), "")
                    .on_hover_text(t("Discard these results", "Buang hasil pindaian ini"))
                    .clicked()
            {
                engine.send(Msg::ForgetScan);
            }
        };
        panel(ui, r, t("Find channels", "Cari kanal"), clear, |ui| {
            let kinds = [
                (Kind::Analog, "Analog"),
                (Kind::Low, "Low Band"),
                (Kind::Hdzero, "HDZero"),
            ];
            ui.add_enabled_ui(running.is_none(), |ui| {
                if let Some(kind) = segmented(ui, self.kind, &kinds) {
                    self.kind = kind;
                }
            });
            match running {
                Some(s) => self.progress(ui, s, v, engine),
                None => self.start(ui, v, engine),
            }
            if let Some(s) = &v.scan {
                ui.add_space(4.);
                self.results(ui, s, v);
            }
        });
    }

    fn start(&mut self, ui: &mut Ui, v: &View, engine: &Engine) {
        let dongles = || v.adapters.iter().filter(|a| !a.goggles);
        let free = dongles().find(|a| a.user == User::Free);
        let busy = dongles().filter_map(|a| {
            if let User::Slot(i) = a.user {
                Some(i)
            } else {
                None
            }
        });
        let lenders: Vec<usize> = busy.collect();
        let text = match (free.map(tag), lenders.is_empty()) {
            (Some(tag), _) => tr!(
                "Uses the free dongle {tag}. The other sources keep running.",
                "Memakai dongle bebas {tag}. Sumber lain tetap berjalan."
            ),
            (_, false) => tr!(
                "Every dongle is in use. Choose a source to pause during the scan.",
                "Semua dongle sedang dipakai. Pilih sumber yang dijeda selama memindai."
            ),
            _ => tr!(
                "Plug in a dongle to scan.",
                "Colok dongle dulu untuk memindai."
            ),
        };
        ui.label(RichText::new(text.to_string()).color(DIM));
        if free.is_some() {
            if button(ui, Tone::Plain, t("Scan", "Pindai"), "").clicked() {
                engine.send(Msg::Scan(self.kind, None));
            }
            return;
        }
        let Some(first) = lenders.first() else { return };
        let wanted = self.lend.unwrap_or(self.slot);
        let chosen = if lenders.contains(&wanted) {
            wanted
        } else {
            *first
        };
        self.lend = Some(chosen);
        ui.horizontal_wrapped(|ui| {
            for i in lenders {
                let (r, res) = ui.allocate_exact_size(Vec2::splat(28.), Sense::click());
                number(ui.painter(), r.shrink(4.), i);
                if i == chosen || res.has_focus() {
                    ui.painter()
                        .rect_stroke(r, 7, Stroke::new(2., BLUE_INK), StrokeKind::Inside);
                }
                if res.on_hover_text(&v.slots[i].setup.name).clicked() {
                    self.lend = Some(i);
                }
            }
        });
        let name = &v.slots[chosen].setup.name;
        let text = tr!("Pause {name} and scan", "Jeda {name} dan pindai").to_string();
        if button(ui, Tone::Plain, &text, "").clicked() {
            self.asking = true;
        }
    }

    fn progress(&self, ui: &mut Ui, s: &ScanView, v: &View, engine: &Engine) {
        let who = match s.borrowed.map(|i| &v.slots[i].setup.name) {
            Some(name) => tr!(
                "{name} is paused and returns by itself afterwards.",
                "{name} dijeda dan kembali sendiri setelah ini."
            ),
            None => tr!(
                "The other sources keep running.",
                "Sumber lain tetap berjalan."
            ),
        };
        ui.label(RichText::new(who.to_string()).color(DIM));
        bar(ui, s.progress, BLUE);
        ui.horizontal(|ui| {
            if button(ui, Tone::Plain, t("Stop", "Batalkan"), "").clicked() {
                engine.send(Msg::StopScan);
            }
            let text = match s.phase {
                Phase::Opening => t("Opening dongle", "Membuka dongle").to_owned(),
                _ => format!("{:.0} %", s.progress * 100.),
            };
            ui.label(RichText::new(text).font(mono(12.)));
            let time = limit(s.kind);
            let text = tr!("At most {time} seconds", "Paling lama {time} detik");
            caption(ui, &text.to_string());
        });
    }

    fn results(&mut self, ui: &mut Ui, s: &ScanView, v: &View) {
        let text = match &s.phase {
            Phase::Failed(why) => Some((tr!("{why}.", "{why}."), CORAL)),
            Phase::Cancelled => Some((tr!("Scan stopped.", "Pemindaian dibatalkan."), DIM)),
            Phase::Done if s.hits.is_empty() => Some((
                tr!(
                    "No video was found. Turn the transmitter on, then scan again.",
                    "Tidak ada video yang terkunci. Nyalakan pemancarnya, lalu pindai lagi."
                ),
                AMBER,
            )),
            Phase::Done => Some((
                tr!(
                    "Click a channel to use it.",
                    "Klik satu kanal untuk memakainya."
                ),
                DIM,
            )),
            _ => None,
        };
        if let Some((text, ink)) = text {
            ui.label(RichText::new(text.to_string()).color(ink));
        }
        ui.spacing_mut().item_spacing.y = 3.;
        ScrollArea::vertical().id_salt("hasil").show(ui, |ui| {
            for h in &s.hits {
                if self.hit(ui, h, v).clicked() {
                    let system = if s.kind == Kind::Hdzero {
                        System::Hdzero
                    } else {
                        System::Analog
                    };
                    let channel = channels::names(h.mhz)
                        .into_iter()
                        .next()
                        .unwrap_or_default();
                    self.edit(v, |d| (d.system, d.channel) = (system, channel));
                }
            }
        });
    }

    fn hit(&self, ui: &mut Ui, h: &Hit, v: &View) -> Response {
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::click());
        let p = ui.painter();
        p.rect_filled(
            r,
            7,
            if res.hovered() || res.has_focus() {
                RISE
            } else {
                SLATE
            },
        );
        let (x, right) = (r.left() + 12., r.right() - 12.);
        let names = channels::names(h.mhz).join(" = ");
        let g = put(
            p,
            pos2(x, r.center().y - 1.),
            Align2::LEFT_BOTTOM,
            line(p, names, semi(14.), INK, 120.),
        );
        let mhz = line(p, format!("{} MHz", h.mhz), mono(12.), DIM, 90.);
        put(
            p,
            pos2(g.right() + 8., r.center().y - 2.),
            Align2::LEFT_BOTTOM,
            mhz,
        );
        let format = &h.format;
        let (what, ink) = match h.unsupported {
            true => (
                tr!("{format}, not supported yet", "{format}, belum didukung"),
                AMBER,
            ),
            false => (tr!("{format}", "{format}"), DIM),
        };
        let what = what.to_string();
        put(
            p,
            pos2(x, r.center().y + 3.),
            Align2::LEFT_TOP,
            line(p, what, body(12.), ink, r.width() * 0.55),
        );
        // Kestabilan sinkronisasi video untuk analog, SNR untuk HDZero.
        let part = h
            .lock
            .unwrap_or_else(|| (h.snr_db.unwrap_or(0) as f32 / 30.).clamp(0., 1.));
        for n in 0..5 {
            let b = Rect::from_min_size(
                pos2(right - 44. + n as f32 * 9., r.center().y - 12.),
                vec2(6., 11.),
            );
            p.rect_filled(
                b,
                2,
                if part * 5. > n as f32 + 0.25 {
                    OK
                } else {
                    RISE
                },
            );
        }
        let snr = h.snr_db.map_or("— dB".into(), |s| format!("{s} dB"));
        put(
            p,
            pos2(right, r.center().y + 3.),
            Align2::RIGHT_TOP,
            line(p, snr, mono(11.5), DIM, 70.),
        );
        let user = v
            .slots
            .iter()
            .map(|s| &s.setup)
            .position(|s| s.receiver.is_some() && !s.system.goggles() && s.mhz() == h.mhz);
        if let Some(i) = user {
            number(
                p,
                Rect::from_center_size(pos2(right - 66., r.center().y - 6.), Vec2::splat(18.)),
                i,
            );
        }
        let part = h.lock.unwrap_or_default() * 100.;
        let tip = match h.lock {
            Some(_) => tr!(
                "Video sync was locked for {part:.0} % of the scan",
                "Sinkronisasi video terkunci {part:.0} % dari waktu pindai"
            ),
            None => tr!(
                "A digital picture was decoded here",
                "Gambar digital sudah berhasil didekode"
            ),
        };
        let tip = tip.to_string();
        res.on_hover_text(tip)
    }

    fn confirm(&mut self, ctx: &Context, v: &View, engine: &Engine) {
        let Some(i) = self.lend.filter(|_| self.asking) else {
            return;
        };
        let (name, channel) = (&v.slots[i].setup.name, &v.slots[i].setup.channel);
        let frame = Frame::popup(&ctx.global_style())
            .inner_margin(20.)
            .corner_radius(10.);
        let shown = Modal::new(Id::unique("jeda")).frame(frame).show(ctx, |ui| {
            ui.set_width(360.);
            let title = tr!("Pause {name} to scan?", "Jeda {name} untuk memindai?");
            ui.label(RichText::new(title.to_string()).font(semi(16.)));
            ui.add_space(2.);
            let time = limit(self.kind);
            let text = tr!(
                "{name}'s picture stops for at most {time} seconds, then returns to {channel} by itself.",
                "Gambar {name} berhenti paling lama {time} detik, lalu kembali ke {channel} dengan sendirinya."
            );
            ui.label(RichText::new(text.to_string()).color(DIM));
            ui.add_space(10.);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, Tone::Main, t("Pause and scan", "Jeda dan pindai"), "").clicked() {
                    engine.send(Msg::Scan(self.kind, Some(i)));
                    ui.close();
                }
                if button(ui, Tone::Plain, t("Cancel", "Batal"), "").clicked() {
                    ui.close();
                }
            });
        });
        self.asking = !shown.should_close();
    }

    /// Esc pertama menutup pertanyaan yang sedang terbuka. Hasilnya apakah ada yang ditutup.
    pub fn back(&mut self) -> bool {
        std::mem::take(&mut self.asking)
    }
}

fn dongle(
    ui: &mut Ui,
    on: bool,
    free: bool,
    name: &str,
    tag: &str,
    ink: Color32,
    note: &str,
) -> Response {
    let sense = if free { Sense::click() } else { Sense::hover() };
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), sense);
    let p = ui.painter();
    let fill = match on {
        true => BLUE_BACK,
        false if free && (res.hovered() || res.has_focus()) => RISE,
        false => SLATE,
    };
    p.rect_filled(r, 6, fill);
    let at = r.left_center() + vec2(16., 0.);
    p.circle_stroke(at, 6., Stroke::new(1.5, if on { BLUE_INK } else { SEAM }));
    if on {
        p.circle_filled(at, 3., BLUE_INK);
    }
    let note = line(p, note, body(12.), ink, r.width() * 0.5);
    let left = put(
        p,
        r.right_center() - vec2(12., 0.),
        Align2::RIGHT_CENTER,
        note,
    )
    .left();
    let tag = line(p, tag, mono(11.5), DIM, 90.);
    let room = left - r.left() - 48. - tag.size().x;
    let text = if free { INK } else { DIM };
    let end = put(
        p,
        r.left_center() + vec2(32., 0.),
        Align2::LEFT_CENTER,
        line(p, name, medium(13.), text, room),
    )
    .right();
    put(p, pos2(end + 8., r.center().y), Align2::LEFT_CENTER, tag);
    res.widget_info(|| WidgetInfo::selected(Role::RadioButton, free, on, name));
    res
}

/// Pengendali USB, jumlah dongle yang mengalir, dan jumlah lajunya.
fn loads(v: &View) -> Vec<(i32, usize, f32)> {
    let mut all: Vec<(i32, usize, f32)> = Vec::new();
    for a in v.adapters.iter().filter(|a| a.at.bus >= 0) {
        let k = all.iter().position(|b| b.0 == a.at.bus).unwrap_or_else(|| {
            all.push((a.at.bus, 0, 0.));
            all.len() - 1
        });
        if let Some(rate) = a.rate.filter(|r| *r > 0.) {
            all[k] = (a.at.bus, all[k].1 + 1, all[k].2 + rate);
        }
    }
    all.sort_by_key(|b| b.0);
    all
}

fn usb(ui: &mut Ui, all: &[(i32, usize, f32)]) {
    ui.spacing_mut().item_spacing.y = 4.;
    for (bus, count, rate) in all {
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 20.), Sense::hover());
        let (p, idle) = (ui.painter(), *count == 0);
        let name = format!("{} {bus}", t("Controller", "Pengendali"));
        let name = line(p, name, body(12.5), INK, 90.);
        put(p, r.left_center(), Align2::LEFT_CENTER, name);
        let text = if idle {
            "—".into()
        } else {
            format!("{rate:.0} MB/s")
        };
        let text = line(p, text, mono(12.), if idle { DIM } else { INK }, 76.);
        put(p, r.right_center(), Align2::RIGHT_CENTER, text);
        let track = Rect::from_x_y_ranges(
            r.left() + 92. ..=r.right() - 80.,
            r.center().y - 3. ..=r.center().y + 3.,
        );
        // Jalur 5 Gbps membawa paling banyak 500 MB/s setelah pengodean 8b/10b.
        meter(
            p,
            track,
            rate / 500.,
            if *rate > 400. { AMBER } else { BLUE },
        );
        let tip = match count {
            0 => tr!(
                "No dongle is streaming here yet",
                "Belum ada dongle yang mengalir di sini"
            ),
            1 => tr!(
                "1 dongle uses this controller",
                "1 dongle memakai pengendali ini"
            ),
            n => tr!(
                "{n} dongles share this controller",
                "{n} dongle berbagi pengendali ini"
            ),
        };
        res.on_hover_text(tip.to_string());
    }
    if all.is_empty() {
        caption(ui, t("No dongle yet", "Belum ada dongle"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ApplyView;
    use std::sync::Arc;

    fn demo() -> Arc<View> {
        crate::demo::start(Arc::new(|| {})).view()
    }

    #[test]
    fn isian_yang_belum_diterapkan_tidak_hilang_saat_pindah_slot() {
        let v = demo();
        let mut page = Page::default();
        page.edit(&v, |s| s.name = "Baru".into());
        page.slot = 3;
        page.edit(&v, |s| s.channel = "R2".into());
        page.follow(&v);
        assert_eq!(page.drafts.len(), 2);
        page.slot = 0;
        assert_eq!(page.draft(&v).name, "Baru");
        page.edit(&v, |s| s.name = v.slots[0].setup.name.clone());
        assert_eq!(
            page.drafts.len(),
            1,
            "isian yang kembali seperti semula bukan perubahan"
        );
    }

    #[test]
    fn dongle_lain_di_port_milik_slot_tetap_bisa_dipilih() {
        let port = |bus| crate::profile::Port {
            bus,
            path: "1".into(),
        };
        let mut v = (*demo()).clone();
        let own = |bus| Some(Receiver::at(port(bus), 5000, Some("a".into())));
        v.slots[0].setup.receiver = own(1);
        let mut page = Page::default();
        let other = Some(Receiver::at(port(1), 5000, Some("b".into())));
        page.edit(&v, |s| s.receiver = other.clone());
        page.follow(&v);
        assert_eq!(page.draft(&v).receiver, other);
        // Dongle miliknya sendiri pindah port: isian yang belum menyentuh dongle ikut.
        page.drafts.clear();
        page.edit(&v, |s| s.name = "Baru".into());
        v.slots[0].setup.receiver = own(2);
        page.follow(&v);
        assert_eq!(page.draft(&v).receiver, own(2));
    }

    #[test]
    fn sinkron_memberi_goggles_bebas_pertama() {
        let mut v = (*demo()).clone();
        for a in &mut v.adapters {
            a.goggles = true;
            a.user = User::Free;
        }
        v.adapters[0].user = User::Slot(5);
        let mut page = Page::default();
        for (slot, bus) in [(0, 1), (1, 2)] {
            page.slot = slot;
            page.edit(&v, |s| (s.system, s.receiver) = (System::Goggles, None));
            page.sync = Some(slot);
            page.synced(&v);
            let r = page.draft(&v).receiver.unwrap();
            assert_eq!(r, receiver(&v.adapters[bus]), "yang terpakai dilewati");
        }
        page.sync = Some(1);
        page.synced(&v);
        let kept = page.draft(&v).receiver.unwrap();
        assert_eq!(kept, receiver(&v.adapters[2]), "pilihan lama tidak diganti");
        assert_eq!(page.sync, None);
    }

    #[test]
    fn jawaban_terapkan_yang_lama_tidak_menghapus_isian_baru() {
        let mut v = (*demo()).clone();
        v.apply = Some(ApplyView {
            n: 4,
            slot: 0,
            result: Some(Ok(())),
        });
        let mut page = Page {
            waiting: Some(5),
            ..Page::default()
        };
        page.edit(&v, |s| s.name = "Baru".into());
        page.follow(&v);
        assert!(page.waiting.is_some() && page.drafts.contains_key(&0));
        v.apply = Some(ApplyView {
            n: 5,
            slot: 0,
            result: Some(Err(tr!("no", "tidak"))),
        });
        page.follow(&v);
        assert!(
            page.waiting.is_none() && page.drafts.contains_key(&0),
            "isian tetap ada setelah gagal"
        );
    }

    #[test]
    fn kanal_yang_sama_atau_terlalu_dekat_diperingatkan() {
        let v = demo();
        assert_eq!(near(&v, 1, 5658), Some((0, 0)));
        assert_eq!(near(&v, 0, 5733), Some((1, 1)), "B1 hanya 1 MHz dari R3");
        assert_eq!(near(&v, 0, 5658), None);
    }
}
