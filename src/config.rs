//! Pengaturan dalam memori. Semua penerima dan sinyal di halaman ini simulasi.
use crate::{accent, scene};
use eframe::egui::*;
use std::time::{Duration, Instant};

const SKY: Color32 = Color32::from_rgb(110, 220, 255);
const DIM: Color32 = Color32::from_rgb(166, 181, 198);
const DARK: Color32 = Color32::from_rgb(9, 15, 22);
const BORDER: Color32 = Color32::from_rgb(48, 60, 74);
#[rustfmt::skip]
const CHANNELS: &[(&str, u16)] = &[
    ("R1", 5658), ("R2", 5695), ("R3", 5732), ("R4", 5769),
    ("R5", 5806), ("R6", 5843), ("R7", 5880), ("R8", 5917),
    ("A1", 5865), ("A2", 5845), ("A3", 5825), ("A4", 5805),
    ("A5", 5785), ("A6", 5765), ("A7", 5745), ("A8", 5725),
    ("B1", 5733), ("B2", 5752), ("B3", 5771), ("B4", 5790),
    ("B5", 5809), ("B6", 5828), ("B7", 5847), ("B8", 5866),
    ("E1", 5705), ("E2", 5685), ("E3", 5665), ("E4", 5645),
    ("E5", 5885), ("E6", 5905), ("E7", 5925), ("E8", 5945),
    ("F1", 5740), ("F2", 5760), ("F3", 5780), ("F4", 5800),
    ("F5", 5820), ("F6", 5840), ("F7", 5860), ("F8", 5880),
    ("L1", 5362), ("L2", 5399), ("L3", 5436), ("L4", 5473),
    ("L5", 5510), ("L6", 5547), ("L7", 5584), ("L8", 5621),
];

#[derive(Clone)]
pub struct Pilot {
    pub name: String,
    pub device: Option<usize>,
    pub hd: bool,
    pub channel: &'static str,
}

impl Pilot {
    pub fn mhz(&self) -> u16 {
        CHANNELS.iter().find(|c| c.0 == self.channel).unwrap().1
    }

    fn system(&self) -> &'static str {
        if self.hd { "HDZero" } else { "Analog" }
    }
}

pub fn defaults() -> [Pilot; 9] {
    let names = [
        "Vector", "Orbit", "Nova", "Blitz", "Volt", "Ember", "Glide", "Zenith", "Atlas",
    ];
    let channels = ["R1", "R3", "R6", "R8", "R2", "R4", "R5", "R7", "L5"];
    std::array::from_fn(|i| Pilot {
        name: names[i].into(),
        device: Some(i + 1),
        hd: matches!(i, 1 | 3 | 4 | 7),
        channel: channels[i],
    })
}

#[derive(Default)]
pub struct Settings {
    pub selected: usize,
    pub grid: usize,
    draft: Option<(usize, Pilot)>,
    discover: Option<Instant>,
    scan: Option<Instant>,
    note: String,
}

fn card(margin: i8) -> Frame {
    Frame::new()
        .fill(Color32::from_rgb(16, 21, 28))
        .stroke((1., BORDER))
        .inner_margin(margin)
        .corner_radius(10)
}

fn station(n: usize) -> String {
    format!("RX {n:02}  ·  USB 3  ·  Bus {}", n.div_ceil(2))
}

fn outline(label: &str) -> Button<'_> {
    Button::new(label)
        .stroke((1., BORDER))
        .corner_radius(7)
        .min_size(vec2(116., 34.))
}

fn pilot_row(ui: &mut Ui, i: usize, p: &Pilot, active: bool, standby: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::click());
    let paint = ui.painter_at(r);
    if active || response.hovered() || response.has_focus() {
        paint.rect_filled(
            r,
            6,
            if active {
                Color32::from_rgb(24, 48, 67)
            } else {
                BORDER
            },
        );
    }
    let id = Rect::from_center_size(r.left_center() + vec2(24., 0.), vec2(32., 32.));
    paint.rect_filled(id, 5, accent(i));
    paint.text(
        id.center(),
        Align2::CENTER_CENTER,
        format!("{:02}", i + 1),
        FontId::monospace(14.),
        DARK,
    );
    let start = r.left_center() + vec2(51., -8.);
    paint.text(
        start,
        Align2::LEFT_CENTER,
        &p.name,
        FontId::proportional(15.),
        if active { SKY } else { Color32::WHITE },
    );
    let mut label = if p.device.is_some() {
        format!("{} · {}", p.system(), p.channel)
    } else {
        "Kosong".into()
    };
    if standby {
        label.push_str(" · Siaga");
    }
    paint.text(
        start + vec2(0., 17.),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.),
        DIM,
    );
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn preview(ui: &mut Ui, i: usize, connected: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 154.), Sense::hover());
    let p = ui.painter_at(rect);
    if connected {
        scene::draw(&p, rect, i);
    } else {
        p.rect_filled(rect, 6, DARK);
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Tanpa sumber",
            FontId::proportional(15.),
            DIM,
        );
    }
    let tag = Rect::from_min_size(rect.min + vec2(10., 10.), vec2(166., 26.));
    p.rect_filled(tag, 5, Color32::from_black_alpha(200));
    p.text(
        tag.center(),
        Align2::CENTER_CENTER,
        format!("SIMULASI   /   Profil {:02}", i + 1),
        FontId::monospace(12.),
        SKY,
    );
}

// egui dapat bangun sedikit sebelum tenggat. Jadwalkan ulang jika masih menunggu.
fn waiting(ui: &Ui, end: Instant) -> bool {
    let remaining = end.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return false;
    }
    ui.ctx()
        .request_repaint_after(remaining.max(Duration::from_millis(16)));
    true
}

fn scan_results(
    ui: &mut Ui,
    pilots: &[Pilot],
    grid: usize,
    draft: &mut Pilot,
    scan: &mut Option<Instant>,
) {
    let spare = (1..=10).find(|&n| !pilots.iter().any(|p| p.device == Some(n)));
    let busy = scan.is_some_and(|t| waiting(ui, t));
    ui.horizontal_wrapped(|ui| {
        let label = if draft.hd {
            "Verifikasi kanal"
        } else {
            "Pindai analog"
        };
        if ui
            .add_enabled(!busy && spare.is_some(), outline(label))
            .clicked()
        {
            let delay = Duration::from_millis(if draft.hd { 1050 } else { 780 });
            *scan = Some(Instant::now() + delay);
            ui.ctx().request_repaint();
        }
        ui.colored_label(
            DIM,
            if draft.hd {
                "40 MS/s  ·  Raceband R1–R8"
            } else {
                "20 MS/s  ·  NTSC / PAL"
            },
        );
    });
    let Some(rx) = spare else {
        ui.colored_label(DIM, "Tidak ada penerima bebas.");
        return;
    };
    let mut air = pilots.iter().take(grid).filter(|p| p.device.is_some());
    if scan.is_none() {
        ui.colored_label(
            DIM,
            format!(
                "RX {rx:02} cadangan siap memeriksa sinyal simulasi tanpa mengganggu pilot lain."
            ),
        );
    } else if busy {
        let action = if draft.hd {
            "Memeriksa frame HDZero…"
        } else {
            "Memindai 5,8 GHz…"
        };
        ui.colored_label(SKY, format!("RX {rx:02}  ·  {action}"));
    } else if draft.hd {
        let found = air.any(|p| p.hd && p.channel == draft.channel);
        let result = if found {
            "Video terkunci  ·  720p60"
        } else {
            "Belum ada frame HDZero valid"
        };
        ui.colored_label(SKY, format!("Simulasi {}  ·  {result}", draft.channel));
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(DIM, "Simulasi");
            let mut seen = Vec::new();
            for p in air.filter(|p| !p.hd) {
                if seen.contains(&p.mhz()) {
                    continue;
                }
                seen.push(p.mhz());
                if ui
                    .button(format!("{} · {} MHz", p.channel, p.mhz()))
                    .clicked()
                {
                    draft.channel = p.channel;
                    *scan = None;
                }
            }
            if seen.is_empty() {
                ui.colored_label(DIM, "Tidak ada sinyal analog.");
            }
        });
    }
}

impl Settings {
    pub fn show(&mut self, ui: &mut Ui, pilots: &mut [Pilot; 9]) -> bool {
        let mut back = false;
        ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| {
            let width = (ui.available_width() - 30.).clamp(718., 1050.);
            ui.vertical_centered(|ui| {
                ui.add_space(14.);
                ui.allocate_ui_with_layout(vec2(width, 0.), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = vec2(14., 8.);
                    ui.horizontal(|ui| {
                        ui.heading(RichText::new("Sumber video").size(24.).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(outline("Deteksi USB")).on_hover_text("Hanya menelusuri penerima simulasi").clicked() {
                                let delay = Duration::from_millis(520);
                                self.discover = Some(Instant::now() + delay);
                            }
                        });
                    });
                    ui.colored_label(DIM, match self.discover {
                        None => "10 penerima simulasi  ·  Satu dongle per sumber  ·  Tidak terhubung ke perangkat asli",
                        Some(t) if waiting(ui, t) => "Mencari penerima USB simulasi…",
                        Some(_) => "Ditemukan 10 penerima simulasi di 5 bus USB  ·  Tidak ada perangkat fisik yang dibuka",
                    });
                    ui.add_space(4.);
                    let grid = if self.grid == 9 { 9 } else { 4 };
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            card(7).show(ui, |ui| {
                                ui.set_width(if width >= 880. { 222. } else { 176. });
                                ui.spacing_mut().item_spacing.y = 2.;
                                for (i, p) in pilots.iter().enumerate() {
                                    if pilot_row(ui, i, p, self.selected == i, i >= grid) {
                                        self.selected = i;
                                    }
                                }
                            });
                        });
                        ui.vertical(|ui| {
                            card(17).show(ui, |ui| {
                                back = self.edit(ui, pilots, grid);
                            });
                        });
                    });
                    ui.add_space(10.);
                });
            });
        });
        if back {
            self.draft = None;
        }
        back
    }

    fn edit(&mut self, ui: &mut Ui, pilots: &mut [Pilot; 9], grid: usize) -> bool {
        let i = self.selected;
        if self.draft.as_ref().is_none_or(|(index, _)| *index != i) {
            self.draft = Some((i, pilots[i].clone()));
            self.scan = None;
            self.note.clear();
        }
        let (_, p) = self.draft.as_mut().unwrap();
        let busy = |d| {
            pilots
                .iter()
                .enumerate()
                .any(|(j, q)| j != i && q.device == Some(d))
        };
        preview(ui, i, p.device.is_some());
        ui.add_space(4.);
        ui.spacing_mut().interact_size.y = 32.;
        let old = (p.device, p.hd, p.channel);
        ui.columns(2, |cols| {
            cols[0].colored_label(DIM, "Nama pilot");
            if cols[0]
                .add(TextEdit::singleline(&mut p.name).char_limit(14).margin(8))
                .changed()
            {
                self.note.clear();
            }
            let right = &mut cols[1];
            right.colored_label(DIM, "Penerima USB");
            ComboBox::from_id_salt("usb")
                .width(right.available_width())
                .selected_text(p.device.map_or_else(|| "Lepas penerima".into(), station))
                .show_ui(right, |ui| {
                    ui.selectable_value(&mut p.device, None, "Lepas penerima");
                    for n in 1..=10 {
                        let used = busy(n);
                        let suffix = if used { "  ·  Dipakai" } else { "" };
                        ui.add_enabled_ui(!used, |ui| {
                            ui.selectable_value(
                                &mut p.device,
                                Some(n),
                                format!("{}{suffix}", station(n)),
                            );
                        });
                    }
                });
        });
        ui.columns(2, |cols| {
            let left = &mut cols[0];
            left.colored_label(DIM, "Sistem video");
            ComboBox::from_id_salt("system")
                .width(left.available_width())
                .selected_text(p.system())
                .show_ui(left, |ui| {
                    ui.selectable_value(&mut p.hd, false, "Analog");
                    ui.selectable_value(&mut p.hd, true, "HDZero");
                });
            if p.hd && !p.channel.starts_with('R') {
                p.channel = "R1";
            }
            let right = &mut cols[1];
            right.colored_label(DIM, "Kanal dan frekuensi");
            ComboBox::from_id_salt("channel")
                .width(right.available_width())
                .selected_text(format!("{}  ·  {} MHz", p.channel, p.mhz()))
                .show_ui(right, |ui| {
                    for &(ch, mhz) in if p.hd { &CHANNELS[..8] } else { CHANNELS } {
                        ui.selectable_value(&mut p.channel, ch, format!("{ch}  ·  {mhz} MHz"));
                    }
                });
        });
        if old != (p.device, p.hd, p.channel) {
            self.scan = None;
            self.note.clear();
        }
        scan_results(ui, pilots, grid, p, &mut self.scan);
        ui.separator();
        let occupied = p.device.is_some_and(busy);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 36.),
            Layout::right_to_left(Align::Center),
            |ui| {
                let button = Button::new(RichText::new("Terapkan").strong().color(DARK))
                    .min_size(vec2(112., 36.))
                    .corner_radius(7)
                    .fill(SKY);
                if ui.add(button).clicked() {
                    self.note = if p.name.trim().is_empty() {
                        "Isi nama pilot.".into()
                    } else if occupied {
                        "Penerima sedang digunakan.".into()
                    } else {
                        p.name = p.name.trim().to_owned();
                        pilots[i] = p.clone();
                        self.scan = None;
                        if p.device.is_some()
                            && pilots.iter().enumerate().any(|(j, other)| {
                                j != i && other.device.is_some() && other.mhz() == p.mhz()
                            })
                        {
                            format!("Periksa kanal ganda di {} MHz.", p.mhz())
                        } else {
                            format!("Profil {:02} diperbarui.", i + 1)
                        }
                    };
                }
                let back = ui.add(outline("Monitor")).clicked();
                ui.colored_label(SKY, &self.note);
                back
            },
        )
        .inner
    }
}
