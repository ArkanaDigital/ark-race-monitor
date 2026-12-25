//! Monitor lomba FPV. Setiap penerima berjalan di prosesnya sendiri, dan jendela ini hanya menyajikan gambar terbarunya.
mod channels;
mod demo;
mod engine;
mod lang;
mod look;
mod measure;
mod monitor;
mod profile;
mod scene;
mod shm;
mod sources;
mod stats;
mod video;

use eframe::egui::*;
use engine::{Engine, Link, Msg, Origin, State, View, Wake};
use lang::{CREDIT, Lang, Text, t};
use look::*;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

const BAR: f32 = 42.;
/// Jarak terpendek antara dua gambar ulang, dalam detik. Sembilan sumber mengirim sekitar 500 gambar per detik,
/// jauh di atas yang bisa ditampilkan layar.
const PACE: f64 = 0.004;
/// Kapan gambar ulang terakhir dimulai (f64 sebagai bit).
static DRAWN: AtomicU64 = AtomicU64::new(0);

struct App {
    engine: Engine,
    wake: Wake,
    wall: monitor::Wall,
    page: sources::Page,
    editing: bool,
    /// Tabel kinerja di bawah video.
    numbers: bool,
    /// Keadaan jendela sebelum satu pilot dibuat layar penuh.
    was_fullscreen: bool,
    audience_since: f64,
    /// Catatan yang sudah ditutup operator.
    read: Option<Text>,
    script: Option<measure::Script>,
}

fn fullscreen(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
}

/// Tulisan yang harus dilihat operator, misalnya profil yang dipulihkan dari cadangan.
fn notice(v: &View) -> Option<Text> {
    if v.helper_missing {
        return Some(tr!(
            "The receiver helper ark-rx was not found. Run receiver/bangun.sh, or use the app bundle.",
            "Pembantu penerima ark-rx tidak ditemukan. Jalankan receiver/bangun.sh, atau pakai paket aplikasi."
        ));
    }
    v.note.clone()
}

impl App {
    fn new(wake: Wake, demo: bool, script: Option<measure::Script>) -> Self {
        let engine = Self::engine(&wake, demo);
        Self {
            engine,
            wake,
            wall: monitor::Wall::default(),
            page: sources::Page::default(),
            editing: false,
            numbers: false,
            was_fullscreen: false,
            audience_since: 0.,
            read: None,
            script,
        }
    }

    fn engine(wake: &Wake, demo: bool) -> Engine {
        if demo {
            demo::start(wake.clone())
        } else {
            Engine::live(
                engine::helper(),
                engine::goggles_helper(),
                profile::path(),
                wake.clone(),
            )
        }
    }

    /// Mode demo menggantikan seluruh mesin penerima, jadi gambar contoh tidak pernah bercampur dengan sumber nyata.
    fn switch_demo(&mut self, on: bool) {
        self.engine = Self::engine(&self.wake, on);
        self.engine.send(Msg::Language(lang::chosen()));
        self.wall = monitor::Wall::default();
        self.page = sources::Page::default();
    }

    fn open(&mut self, slot: usize) {
        self.page.slot = slot;
        self.editing = true;
    }

    fn back(&mut self, ctx: &Context) {
        if self.page.back() {
            // pertanyaan jeda sudah ditutup
        } else if self.wall.focus.take().is_some() {
            if fullscreen(ctx) != self.was_fullscreen {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.was_fullscreen));
            }
        } else if self.editing {
            self.editing = false;
        } else if self.wall.audience {
            self.wall.audience = false;
        } else if fullscreen(ctx) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
    }

    /// Pilih satu pilot. Hanya tampilannya yang berganti, semua penerima tetap berjalan.
    fn choose(&mut self, ctx: &Context, v: &View, slot: usize) {
        if v.slots[slot].link == Link::Empty {
            if !self.wall.audience {
                if self.wall.focus.is_some() {
                    self.back(ctx);
                }
                self.open(slot);
            }
        } else if self.wall.focus == Some(slot) {
            self.back(ctx);
        } else {
            if self.wall.focus.is_none() {
                self.was_fullscreen = fullscreen(ctx);
                if !self.was_fullscreen {
                    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
                }
            }
            self.wall.focus = Some(slot);
        }
    }

    fn audience(&mut self, ctx: &Context) {
        self.wall.audience = !self.wall.audience;
        self.editing = false;
        self.audience_since = ctx.input(|i| i.time);
    }

    fn keys(&mut self, ctx: &Context, v: &View) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            return self.back(ctx);
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let pressed = |key| ctx.input(|i| i.key_pressed(key) && i.modifiers.is_none());
        let digits = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        if let Some(i) = digits.into_iter().position(pressed) {
            if self.editing {
                self.page.slot = i;
            } else if i < usize::from(v.side).pow(2) {
                self.choose(ctx, v, i);
            }
        }
        if pressed(Key::F) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen(ctx)));
        }
        if pressed(Key::A) {
            self.audience(ctx);
        }
        if pressed(Key::P) {
            self.numbers = !self.numbers;
        }
        if pressed(Key::S) && !self.wall.audience && self.wall.focus.is_none() {
            self.editing = !self.editing;
        }
    }

    fn bar(&mut self, ui: &mut Ui, r: Rect, v: &View) {
        ui.painter().rect_filled(r, 0, SLATE);
        ui.painter()
            .hline(r.x_range(), r.bottom(), Stroke::new(1., PANEL));
        let ctx = ui.ctx().clone();
        let full = fullscreen(&ctx);
        let grip = ui
            .interact(r, Id::unique("bar"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::Default);
        if grip.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if grip.double_clicked() {
            let big = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!big));
        }
        // Tombol jendela macOS berada di dalam bar ini kecuali saat layar penuh.
        let start = if cfg!(target_os = "macos") && !full {
            80.
        } else {
            14.
        };
        let wide = r.width() - start;
        let key = |k: &'static str| if wide > 960. { k } else { "" };
        let across = Rect::from_min_max(
            pos2(r.left() + start, r.top()),
            pos2(r.right() - 8., r.bottom()),
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(across)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                let (m, _) = ui.allocate_exact_size(vec2(24., 28.), Sense::hover());
                for x in [6., 14.] {
                    let a = m.left_center() + vec2(x - 5., 8.);
                    ui.painter()
                        .line_segment([a, a + vec2(9., -16.)], Stroke::new(4.5, PILOTS[0]));
                }
                if wide > 1140. {
                    let p = ui.painter().clone();
                    let name = p.layout_no_wrap("Ark Race Monitor".into(), semi(14.), INK);
                    let credit = p.layout_no_wrap(CREDIT.into(), body(10.5), DIM);
                    let size = vec2(name.size().x.max(credit.size().x), 32.);
                    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                    put(&p, r.left_top(), Align2::LEFT_TOP, name);
                    put(&p, r.left_bottom(), Align2::LEFT_BOTTOM, credit);
                    ui.add_space(8.);
                }
                let tone = |on| if on { Tone::On } else { Tone::Quiet };
                if button(ui, tone(!self.editing), "Monitor", "").clicked() {
                    self.editing = false;
                }
                if button(
                    ui,
                    tone(self.editing),
                    t("Video sources", "Sumber video"),
                    key("S"),
                )
                .clicked()
                {
                    self.editing = true;
                }
            },
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(across)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                let text = match full {
                    true => t("Window", "Jendela"),
                    false => t("Full screen", "Layar penuh"),
                };
                if button(ui, Tone::Quiet, text, key("F")).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
                }
                let tip = t(
                    "Clean view: only the pictures with pilot numbers and names",
                    "Tampilan bersih: hanya gambar, nomor dan nama pilot",
                );
                if button(ui, Tone::Quiet, t("Audience", "Audiens"), key("A"))
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.audience(&ctx);
                }
                let on = if self.numbers { Tone::On } else { Tone::Quiet };
                let tip = t(
                    "Rates, picture age and skipped pictures",
                    "Laju, umur gambar dan yang terlewat",
                );
                if button(ui, on, t("Performance", "Performa"), key("P"))
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.numbers = !self.numbers;
                }
                if let Some(side) = segmented(ui, v.side, &[(2, "2 × 2"), (3, "3 × 3")]) {
                    self.engine.send(Msg::Side(side));
                }
                // Keterangannya dalam bahasa yang dituju, supaya terbaca oleh yang membutuhkannya.
                let (now, tip, to) = match lang::chosen() {
                    Lang::English => ("EN", "Ganti ke Bahasa Indonesia", Lang::Indonesian),
                    Lang::Indonesian => ("ID", "Switch to English", Lang::English),
                };
                if button(ui, Tone::Quiet, now, "")
                    .on_hover_text(tip)
                    .clicked()
                {
                    lang::choose(to);
                    self.engine.send(Msg::Language(to));
                }
                ui.add_space(6.);
                self.chips(ui, v, wide);
            },
        );
    }

    fn chips(&mut self, ui: &mut Ui, v: &View, wide: f32) {
        match v.origin {
            Origin::Demo => {
                if button(ui, Tone::Plain, t("Leave demo", "Keluar dari demo"), "").clicked() {
                    self.switch_demo(false);
                }
                pill(ui, "DEMO", AMBER).on_hover_text(t(
                    "Sample pictures, no receiver is open",
                    "Gambar contoh, tidak ada penerima yang dibuka",
                ));
                return;
            }
            Origin::Simulated => {
                let text = match wide > 960. {
                    true => t("SIMULATION", "SIMULASI"),
                    false => "SIM",
                };
                pill(ui, text, AMBER).on_hover_text(t(
                    "Simulated dongles and transmitters, real decoders",
                    "Dongle dan pemancarnya maya, dekodernya asli",
                ));
            }
            Origin::Live => {}
        }
        let now = shm::now();
        let on_wall = v.slots[..usize::from(v.side).pow(2)]
            .iter()
            .filter(|s| s.link != Link::Empty);
        let states: Vec<_> = on_wall.map(|s| s.link.state(now)).collect();
        if states.is_empty() {
            if v.adapters.is_empty() {
                let tip = t(
                    "See the app with sample pictures, no dongle needed",
                    "Lihat tampilannya dengan gambar contoh, tanpa dongle",
                );
                if button(ui, Tone::Plain, t("Try the demo", "Coba demo"), "")
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.switch_demo(true);
                }
            }
            return;
        }
        let good = states.iter().filter(|s| **s == State::Locked).count();
        let all = states.len();
        let tone = if good == all { OK } else { AMBER };
        let text = tr!("{good} of {all} locked", "{good} dari {all} terkunci");
        pill(ui, &text.to_string(), tone);
        let rate: f32 = v.adapters.iter().filter_map(|a| a.rate).sum();
        if wide > 1250. && rate > 0. {
            pill(ui, &format!("USB {rate:.0} MB/s"), DIM);
        }
    }

    fn notice(&mut self, ui: &mut Ui, area: &mut Rect, v: &View) {
        let Some(text) = notice(v).filter(|t| self.read.as_ref() != Some(t)) else {
            return;
        };
        let r = area.with_max_y(area.top() + 38.);
        area.min.y = r.bottom() + 8.;
        ui.painter().rect_filled(r, 8, fade(AMBER, 0.16));
        let inner = r.shrink2(vec2(12., 0.));
        put(ui.painter(), inner.left_center(), Align2::LEFT_CENTER, {
            line(
                ui.painter(),
                text.to_string(),
                body(13.),
                AMBER,
                inner.width() - 80.,
            )
        });
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                if button(ui, Tone::Quiet, t("Close", "Tutup"), "").clicked() {
                    self.read = Some(text);
                }
            },
        );
    }

    /// Petunjuk singkat setelah masuk ke tampilan penonton, lalu layar benar-benar bersih dan penunjuknya hilang.
    fn clean(&self, ui: &Ui, window: Rect) {
        let (now, still) = ui.input(|i| (i.time, i.pointer.time_since_last_movement()));
        if still > 2. {
            ui.set_cursor_icon(CursorIcon::None);
        } else {
            ui.request_repaint_after(Duration::from_secs(2));
        }
        if self.wall.audience && now - self.audience_since < 3. {
            ui.request_repaint_after(Duration::from_millis(500));
            let p = ui.painter();
            let text = t("Press A to return", "Tekan A untuk kembali");
            let g = p.layout_no_wrap(text.into(), medium(14.), INK);
            let r = Rect::from_center_size(
                window.center_top() + vec2(0., 40.),
                g.size() + vec2(28., 16.),
            );
            p.rect_filled(r, 8, SLATE);
            put(p, r.center(), Align2::CENTER_CENTER, g);
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        ARENA.to_normalized_gamma_f32()
    }

    fn raw_input_hook(&mut self, _: &Context, raw: &mut RawInput) {
        if let Some(s) = &mut self.script {
            s.feed(raw);
        }
    }

    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        // Jendela yang tertutup aplikasi lain tidak digambar, padahal skenario uji hanya maju bersama gambarnya.
        if self.script.is_some() && measure::hidden(ctx) {
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        DRAWN.store(shm::now().to_bits(), Relaxed);
        let ctx = ui.ctx().clone();
        let v = self.engine.view();
        if let Some(s) = &mut self.script {
            s.step(ui, &v, &self.wall);
        }
        self.keys(&ctx, &v);
        let window = ui.max_rect();
        ui.painter().rect_filled(window, 0, ARENA);
        let bare = self.wall.audience || self.wall.focus.is_some();
        let mut area = if self.wall.focus.is_some() {
            window
        } else {
            window.shrink(6.)
        };
        if !bare {
            let bar = window.with_max_y(window.top() + BAR);
            self.bar(ui, bar, &v);
            area.min.y = bar.bottom() + 8.;
            self.notice(ui, &mut area, &v);
        }
        if self.editing && !bare {
            return self.page.show(ui, area, &v, &self.engine, &self.wall);
        }
        if self.wall.audience && self.wall.focus.is_none() {
            let high = (window.height() * 0.032).clamp(22., 44.);
            let strip = area.with_min_y(area.bottom() - high);
            area.max.y = strip.top();
            let p = ui.painter();
            let text = p.layout_no_wrap(CREDIT.into(), medium(high * 0.52), DIM);
            put(p, strip.center(), Align2::CENTER_CENTER, text);
        }
        if self.numbers && !bare {
            let rows = usize::from(v.side).pow(2) as f32;
            let low = area.with_min_y(area.bottom() - 84. - 22. * rows);
            self.wall.numbers(ui, low, &v);
            area.max.y = low.top() - 6.;
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        if let Some(i) = self.wall.show(ui, area, &v) {
            self.choose(&ctx, &v, i);
        }
        if bare {
            self.clean(ui, window);
        }
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let demo = args.iter().any(|a| a == "--demo");
    let script = args.iter().position(|a| a == "--skenario").map(|i| {
        let path = args.get(i + 1).map_or("", |p| p);
        measure::Script::read(path).unwrap_or_else(|e| panic!("skenario {path}: {e}"))
    });
    if cfg!(target_os = "macos") && !demo {
        // Layar dan komputer tidak boleh tidur selama lomba. Berakhir sendiri bersama aplikasi ini.
        let me = std::process::id().to_string();
        let _ = std::process::Command::new("/usr/bin/caffeinate")
            .args(["-d", "-i", "-w", &me])
            .spawn();
    }
    lang::choose(profile::language());
    let window = ViewportBuilder::default()
        .with_inner_size([1280., 810.])
        .with_min_inner_size([900., 620.])
        .with_title_shown(false)
        .with_titlebar_shown(false)
        .with_fullsize_content_view(true);
    let mut options = eframe::NativeOptions {
        viewport: window,
        centered: true,
        ..Default::default()
    };
    if script.is_some() {
        // Uji otomatis tidak boleh merebut papan ketik dari orang yang sedang memakai komputer ini.
        options.viewport = options.viewport.with_active(false).with_always_on_top();
        #[cfg(target_os = "macos")]
        {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            options.event_loop_builder = Some(Box::new(|builder| {
                builder.with_activate_ignoring_other_apps(false);
            }));
        }
    }
    // Di macOS semua jendela lewat penyusun layar, yang selalu mengambil gambar utuh terbaru. Menunggu giliran layar
    // sendiri di sini hanya menambah sekitar 10 ms, lihat docs/pengukuran.md.
    options.glow_options.vsync = !cfg!(target_os = "macos") || args.iter().any(|a| a == "--vsync");
    eframe::run_native(
        "Ark Race Monitor",
        options,
        Box::new(move |cc| {
            install(&cc.egui_ctx);
            let ctx = cc.egui_ctx.clone();
            // Jeda nol diartikan egui sebagai dua kali gambar ulang, jadi dipakai yang terkecil di atas nol.
            let wake: Wake = Arc::new(move || {
                let next = f64::from_bits(DRAWN.load(Relaxed)) + PACE;
                let wait = (next - shm::now()).clamp(1e-6, PACE);
                ctx.request_repaint_after(Duration::from_secs_f64(wait));
            });
            Ok(Box::new(App::new(wake, demo, script)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> (Context, App, Arc<View>) {
        let app = App::new(Arc::new(|| {}), true, None);
        let v = app.engine.view();
        (Context::default(), app, v)
    }

    #[test]
    fn ganti_pilot_dan_kembali_ke_kisi_semula() {
        let (ctx, mut app, v) = app();
        assert_eq!((v.side, app.wall.focus), (2, None));
        app.choose(&ctx, &v, 3);
        assert_eq!(app.wall.focus, Some(3));
        app.choose(&ctx, &v, 2);
        assert_eq!(app.wall.focus, Some(2));
        app.choose(&ctx, &v, 2);
        assert_eq!(app.wall.focus, None, "klik lagi kembali ke kisi");
        assert!(!app.editing);
    }

    #[test]
    fn slot_kosong_membuka_pengaturan_sumber_yang_benar() {
        let (ctx, mut app, v) = app();
        let mut v = (*v).clone();
        v.slots[1].link = Link::Empty;
        app.choose(&ctx, &v, 0);
        app.choose(&ctx, &v, 1);
        assert_eq!(
            (app.editing, app.page.slot, app.wall.focus),
            (true, 1, None)
        );
        app.back(&ctx);
        assert!(!app.editing);
        app.wall.audience = true;
        app.choose(&ctx, &v, 1);
        assert!(!app.editing, "penonton tidak pernah melihat pengaturan");
    }
}
