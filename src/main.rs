//! Referensi monitor lomba. Seluruh gambar dan sumber berasal dari simulasi lokal.
mod config;
mod scene;

use config::Pilot;
use eframe::egui::*;

const BAR: Color32 = Color32::from_rgb(17, 23, 31);
const MUTED: Color32 = Color32::from_rgb(167, 184, 202);
const LIGHT: Color32 = Color32::from_rgb(237, 245, 251);
const CYAN: Color32 = Color32::from_rgb(100, 221, 255);

fn accent(i: usize) -> Color32 {
    let [r, g, b] = [
        [100, 221, 255],
        [255, 171, 101],
        [185, 238, 108],
        [196, 164, 255],
        [251, 128, 156],
        [255, 215, 88],
        [122, 241, 211],
        [110, 164, 255],
        [234, 205, 170],
    ][i % 9];
    Color32::from_rgb(r, g, b)
}

struct App {
    pilots: [Pilot; 9],
    config: config::Settings,
    editing: bool,
    side: usize,
    focus: Option<usize>,
    grid_fullscreen: bool,
}

impl Default for App {
    fn default() -> Self {
        Self {
            pilots: config::defaults(),
            config: config::Settings::default(),
            editing: false,
            side: 2,
            focus: None,
            grid_fullscreen: false,
        }
    }
}

fn fullscreen(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
}

fn tile(ui: &Ui, rect: Rect, index: usize, pilot: &Pilot, solo: bool) -> bool {
    let response = ui
        .interact(rect, Id::unique(("pilot", index, solo)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect, 4, Color32::from_rgb(10, 15, 22));
    let w = rect.width().min(rect.height() * 16. / 9.);
    let view = Rect::from_center_size(rect.center(), vec2(w, w * 9. / 16.));
    let color = accent(index);
    let compact = rect.width() < 445.;
    let gap = if compact { 9. } else { 14. };
    let size = if compact { 12. } else { 14. };
    let shade = Color32::from_black_alpha(182);
    let label = |origin: Pos2, text: &str, ink, align: Align2| {
        let galley = p.layout_no_wrap(text.to_owned(), FontId::proportional(size), ink);
        let area = align.anchor_size(origin, galley.size() + vec2(16., 9.));
        p.rect_filled(area, 4, shade);
        p.galley(area.min + vec2(8., 4.5), galley, ink);
    };
    if pilot.device.is_some() {
        scene::draw(&p.with_clip_rect(view), view, index);
        let channel = format!("{}   {} MHz", pilot.channel, pilot.mhz());
        label(
            rect.left_bottom() + vec2(gap, -gap),
            &channel,
            color,
            Align2::LEFT_BOTTOM,
        );
        label(
            rect.right_bottom() - vec2(gap, gap),
            if pilot.hd {
                "HDZero   720p60"
            } else {
                "Analog   NTSC"
            },
            LIGHT,
            Align2::RIGHT_BOTTOM,
        );
    } else {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "+  Atur sumber",
            FontId::proportional(16.),
            CYAN,
        );
    }
    let origin = rect.min + vec2(gap, gap);
    let badge = Rect::from_min_size(origin, vec2(32., size + 9.));
    p.rect_filled(badge, 4, color);
    p.text(
        badge.center(),
        Align2::CENTER_CENTER,
        format!("{:02}", index + 1),
        FontId::monospace(size),
        BAR,
    );
    let name = p.layout_no_wrap(pilot.name.clone(), FontId::proportional(size + 1.), LIGHT);
    let name_box = Rect::from_min_size(
        origin + vec2(35., 0.),
        vec2(
            (name.size().x + 18.).min(rect.width() - 153.),
            badge.height(),
        ),
    );
    p.rect_filled(name_box, 4, shade);
    p.with_clip_rect(name_box).galley(
        name_box.left_center() + vec2(9., -name.size().y / 2.),
        name,
        LIGHT,
    );
    label(
        rect.right_top() + vec2(-gap, gap),
        "SIMULASI",
        Color32::from_rgb(255, 211, 137),
        Align2::RIGHT_TOP,
    );
    if solo {
        label(
            rect.center_top() + vec2(0., gap),
            "Klik atau Esc untuk kembali",
            LIGHT,
            Align2::CENTER_TOP,
        );
    } else {
        let hot = response.hovered() || response.has_focus();
        p.rect_stroke(
            rect,
            4,
            if hot {
                Stroke::new(2., color)
            } else {
                Stroke::new(1., Color32::from_gray(47))
            },
            StrokeKind::Inside,
        );
    }
    response.clicked()
}

impl App {
    fn open_settings(&mut self, index: usize) {
        self.config = config::Settings::default();
        self.config.selected = index;
        self.editing = true;
    }
    fn back(&mut self, ctx: &Context) {
        if self.focus.take().is_some() {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.grid_fullscreen));
        } else if self.editing {
            self.editing = false;
        } else if fullscreen(ctx) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
    }

    fn choose(&mut self, ctx: &Context, index: usize) {
        self.config.selected = index;
        if self.pilots[index].device.is_none() {
            if self.focus.is_some() {
                self.back(ctx);
            }
            self.open_settings(index);
        } else if self.focus == Some(index) {
            self.back(ctx);
        } else {
            if self.focus.is_none() {
                self.grid_fullscreen = fullscreen(ctx);
                if !self.grid_fullscreen {
                    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
                }
            }
            self.focus = Some(index);
        }
    }

    fn header(&mut self, ui: &Ui, r: Rect) {
        let p = ui.painter();
        let y = r.center().y;
        p.rect_filled(r, 0, BAR);
        for i in [0., 10.] {
            let a = pos2(r.left() + 18. + i, y + 10.);
            p.line_segment([a, a + vec2(12., -21.)], Stroke::new(6., CYAN));
        }
        p.text(
            pos2(r.left() + 55., y),
            Align2::LEFT_CENTER,
            "Ark Race Monitor",
            FontId::proportional(19.),
            LIGHT,
        );
        let button = |x, width, title: &str, active| {
            let rect = Rect::from_min_size(pos2(x, y - 16.), vec2(width, 32.));
            let res = ui
                .interact(rect, Id::unique(title), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let hot = res.hovered() || res.has_focus();
            let bg = if active {
                Color32::from_rgb(26, 56, 75)
            } else if hot {
                Color32::from_rgb(45, 58, 72)
            } else {
                Color32::from_rgb(27, 35, 45)
            };
            p.rect_filled(rect, 5, bg);
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                title,
                FontId::proportional(14.),
                if active { CYAN } else { LIGHT },
            );
            res.clicked()
        };
        if button(r.left() + 237., 90., "Monitor", !self.editing) {
            self.editing = false;
        }
        if button(r.left() + 332., 122., "Sumber video", self.editing) && !self.editing {
            self.open_settings(self.config.selected);
        }
        let right = r.right() - 15.;
        if !self.editing {
            for (side, title) in [(2, "2 × 2"), (3, "3 × 3")] {
                if button(
                    right - 253. + (side - 2) as f32 * 65.,
                    60.,
                    title,
                    self.side == side,
                ) {
                    self.side = side
                }
            }
            let full = fullscreen(ui.ctx());
            if button(
                right - 123.,
                123.,
                if full {
                    "Jendela  [F]"
                } else {
                    "Layar penuh  [F]"
                },
                full,
            ) {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::Fullscreen(!full));
            }
        }
        let x = if self.editing { right } else { right - 273. };
        p.text(
            pos2(x, y),
            Align2::RIGHT_CENTER,
            "SIMULASI",
            FontId::monospace(13.),
            Color32::from_rgb(255, 204, 124),
        );
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx();
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.back(ctx);
        } else if !self.editing {
            let keys = [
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
            if let Some(index) = ctx.input(|i| {
                keys[..self.side * self.side]
                    .iter()
                    .position(|&key| i.key_pressed(key) && i.modifiers.is_none())
            }) {
                self.choose(ctx, index);
            }
            if ctx.input(|i| i.key_pressed(Key::F) && i.modifiers.is_none()) {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen(ctx)));
            }
        }
        let window = ui.max_rect();
        ui.painter()
            .rect_filled(window, 0, Color32::from_rgb(6, 10, 15));
        if let Some(i) = self.focus {
            if tile(ui, window, i, &self.pilots[i], true) {
                self.back(ctx)
            }
            return;
        }
        self.header(ui, window.with_max_y(window.top() + 58.));
        let bottom = window.with_min_y(window.bottom() - 30.);
        ui.painter().rect_filled(bottom, 0, BAR);
        let area = window
            .with_min_y(window.top() + 58.)
            .with_max_y(bottom.top());
        let count = self.side * self.side;
        let active = self.pilots[..count]
            .iter()
            .filter(|p| p.device.is_some())
            .count();
        let y = bottom.center().y;
        ui.painter()
            .circle_filled(pos2(bottom.left() + 18., y), 3., CYAN);
        ui.painter().text(
            pos2(bottom.left() + 30., y),
            Align2::LEFT_CENTER,
            format!("{active} / {count} sumber simulasi"),
            FontId::proportional(12.),
            LIGHT,
        );
        if self.editing {
            let mut child = ui.new_child(UiBuilder::new().max_rect(area));
            child.set_clip_rect(area);
            self.config.grid = count;
            if self.config.show(&mut child, &mut self.pilots) {
                self.editing = false
            }
            return;
        }
        ui.painter().text(
            pos2(bottom.right() - 18., y),
            Align2::RIGHT_CENTER,
            format!("Klik atau 1–{count}   Pilih pilot       Esc   Kembali       F   Layar penuh"),
            FontId::proportional(12.),
            MUTED,
        );
        let gap = Vec2::splat(6.);
        let size = (area.size() - gap) / self.side as f32;
        for i in 0..count {
            let cell = vec2((i % self.side) as f32, (i / self.side) as f32);
            let rect = Rect::from_min_size(area.min + gap + cell * size, size - gap);
            if tile(ui, rect, i, &self.pilots[i], false) {
                self.choose(ctx, i)
            }
        }
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1280., 810.])
            .with_min_inner_size([900., 620.]),
        ..Default::default()
    };
    eframe::run_native(
        "Ark Race Monitor",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_theme(Theme::Dark);
            Ok(Box::new(App::default()))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empat_sumber_awal_dan_sembilan_penerima_berbeda() {
        let app = App::default();
        assert_eq!(app.side, 2);
        assert_eq!(app.focus, None);
        for (i, p) in app.pilots.iter().enumerate() {
            assert_eq!(p.device, Some(i + 1));
            assert!(p.mhz() > 5000);
            assert!(!p.hd || p.channel.starts_with('R'));
        }
        assert_eq!(app.pilots[0].mhz(), 5658);
    }

    #[test]
    fn ganti_pilot_dan_kembali_ke_kisi_semula() {
        let ctx = Context::default();
        let mut app = App {
            side: 3,
            ..App::default()
        };
        app.choose(&ctx, 8);
        assert_eq!(app.focus, Some(8));
        app.choose(&ctx, 2);
        assert_eq!(app.focus, Some(2));
        app.back(&ctx);
        assert_eq!(app.focus, None);
        assert_eq!(app.side, 3);
        assert!(!app.editing);
    }

    #[test]
    fn slot_kosong_membuka_pengaturan_sumber_yang_benar() {
        let ctx = Context::default();
        let mut app = App::default();
        app.pilots[1].device = None;
        app.choose(&ctx, 0);
        app.choose(&ctx, 1);
        assert!(app.editing);
        assert_eq!(app.config.selected, 1);
        assert_eq!(app.focus, None);
        app.back(&ctx);
        assert!(!app.editing);
    }
}
