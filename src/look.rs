//! Palet, huruf dan kontrol kecil. Acuannya tema gelap SolidCraft: panel batu tulis membulat, kontrol setinggi 28 px
//! dan angka dengan huruf mono. Ikon digambar sendiri karena gambar SolidCraft punya lisensi merek.
use eframe::egui::{
    epaint::text::VariationCoords,
    text::{LayoutJob, TextWrapping},
    *,
};
use std::sync::Arc;

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Di belakang video, paling gelap supaya gambarnya yang menonjol.
pub const ARENA: Color32 = hex(0x14171C);
pub const SLATE: Color32 = hex(0x1C1F26);
pub const PANEL: Color32 = hex(0x272B34);
pub const RISE: Color32 = hex(0x343A46);
pub const SEAM: Color32 = hex(0x434A58);
pub const INK: Color32 = hex(0xDEE2E8);
pub const DIM: Color32 = hex(0xA3ABB9);
pub const BLUE: Color32 = hex(0x2F78DB);
pub const BLUE_BACK: Color32 = hex(0x2A466E);
pub const BLUE_INK: Color32 = hex(0x9CC7F5);
pub const OK: Color32 = hex(0x7FD1AE);
pub const AMBER: Color32 = hex(0xECAA46);
pub const CORAL: Color32 = hex(0xF58B76);

/// Hanya untuk mengenali pilot, tidak pernah untuk keadaan sinyal.
pub const PILOTS: [Color32; 9] = [
    hex(0x64DDFF),
    hex(0xFFAB65),
    hex(0xB9EE6C),
    hex(0xC4A4FF),
    hex(0xFB809C),
    hex(0xFFD758),
    hex(0x7AF1D3),
    hex(0x6EA4FF),
    hex(0xEACDAA),
];

const WEIGHTS: [(&str, f32); 4] = [
    ("plex-400", 400.),
    ("plex-500", 500.),
    ("plex-600", 600.),
    ("plex-700", 700.),
];

pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(WEIGHTS[1].0.into()))
}
pub fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(WEIGHTS[2].0.into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(WEIGHTS[3].0.into()))
}
pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let spare = fonts.families[&FontFamily::Proportional].clone();
    for (name, weight) in WEIGHTS {
        let mut data =
            FontData::from_static(include_bytes!("../design/huruf/IBMPlexSans-Variable.ttf"));
        data.tweak.coords = VariationCoords::new([(b"wght", weight)]);
        fonts.font_data.insert(name.into(), Arc::new(data));
        let list = std::iter::once(name.to_owned())
            .chain(spare.iter().cloned())
            .collect::<Vec<_>>();
        if weight == 400. {
            fonts.families.insert(FontFamily::Proportional, list);
        } else {
            fonts.families.insert(FontFamily::Name(name.into()), list);
        }
    }
    let plain = FontData::from_static(include_bytes!("../design/huruf/IBMPlexMono-Regular.ttf"));
    fonts.font_data.insert("plex-mono".into(), Arc::new(plain));
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "plex-mono".into());
    ctx.set_fonts(fonts);

    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, |s| {
        s.text_styles = [
            (TextStyle::Small, body(11.5)),
            (TextStyle::Body, body(13.)),
            (TextStyle::Button, medium(13.)),
            (TextStyle::Heading, semi(17.)),
            (TextStyle::Monospace, mono(12.)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8., 8.);
        s.spacing.interact_size.y = 28.;
        s.spacing.button_padding = vec2(10., 5.);
        s.spacing.scroll = style::ScrollStyle::thin();
        s.interaction.tooltip_delay = 0.4;
        let v = &mut s.visuals;
        v.override_text_color = Some(INK);
        v.panel_fill = ARENA;
        v.extreme_bg_color = SLATE;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1., SEAM);
        v.window_corner_radius = 10.into();
        v.menu_corner_radius = 8.into();
        v.selection.bg_fill = BLUE_BACK;
        v.selection.stroke = Stroke::new(1., BLUE_INK);
        v.interact_cursor = Some(CursorIcon::PointingHand);
        for (w, fill, line) in [
            (&mut v.widgets.noninteractive, PANEL, SEAM),
            (&mut v.widgets.inactive, SLATE, SEAM),
            (&mut v.widgets.hovered, RISE, DIM),
            (&mut v.widgets.active, RISE, BLUE_INK),
            (&mut v.widgets.open, RISE, SEAM),
        ] {
            (w.bg_fill, w.weak_bg_fill) = (fill, fill);
            w.bg_stroke = Stroke::new(1., line);
            w.fg_stroke = Stroke::new(1., INK);
            w.corner_radius = 6.into();
            w.expansion = 0.;
        }
    });
}

/// Satu baris yang dipotong dengan elipsis bila tidak muat.
pub fn line(
    p: &Painter,
    text: impl Into<String>,
    font: FontId,
    color: Color32,
    width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(8.));
    p.layout_job(job)
}

/// Beberapa baris rata tengah atau kiri, tidak pernah lebih lebar dari `width`.
pub fn wrapped(
    p: &Painter,
    text: impl Into<String>,
    font: FontId,
    color: Color32,
    width: f32,
    side: Align,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text.into(), font, color, width.max(8.));
    job.halign = side;
    p.layout_job(job)
}

pub fn put(p: &Painter, at: Pos2, side: Align2, g: Arc<Galley>) -> Rect {
    let r = side.anchor_size(at, g.size());
    p.galley(r.min, g, INK);
    r
}

pub fn fade(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a)
}

fn ring(p: &Painter, r: Rect, res: &Response, corner: f32) {
    if res.has_focus() {
        p.rect_stroke(r, corner, Stroke::new(2., BLUE_INK), StrokeKind::Outside);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    /// Tindakan utama di layar itu, paling banyak satu.
    Main,
    Plain,
    /// Tanpa bingkai sampai disentuh.
    Quiet,
    /// Pilihan yang sedang menyala.
    On,
}

/// Tombol setinggi 28 px. `key` adalah pintasan keyboard yang ikut ditampilkan, boleh kosong.
pub fn button(ui: &mut Ui, tone: Tone, text: &str, key: &str) -> Response {
    let ink = match tone {
        Tone::Main => Color32::WHITE,
        Tone::On => BLUE_INK,
        _ => INK,
    };
    let label = ui.painter().layout_no_wrap(text.into(), medium(13.), ink);
    let cap = (!key.is_empty()).then(|| ui.painter().layout_no_wrap(key.into(), mono(10.5), DIM));
    let extra = cap.as_ref().map_or(0., |c| (c.size().x + 9.).max(18.) + 8.);
    let size = vec2(
        label.size().x + extra + if key.is_empty() { 22. } else { 16. },
        28.,
    );
    let (r, res) = ui.allocate_exact_size(size, Sense::click());
    let (p, hot) = (ui.painter(), res.hovered() || res.has_focus());
    let (fill, edge) = match tone {
        Tone::Main => (if hot { hex(0x3A88EE) } else { BLUE }, Color32::TRANSPARENT),
        Tone::On => (BLUE_BACK, Color32::TRANSPARENT),
        Tone::Plain => (if hot { RISE } else { SLATE }, SEAM),
        Tone::Quiet => (
            if hot { RISE } else { Color32::TRANSPARENT },
            Color32::TRANSPARENT,
        ),
    };
    p.rect(r, 6, fill, Stroke::new(1., edge), StrokeKind::Inside);
    let left = r.left() + if key.is_empty() { 11. } else { 10. };
    let end = put(p, pos2(left, r.center().y), Align2::LEFT_CENTER, label).right();
    if let Some(cap) = cap {
        let b = Rect::from_min_size(pos2(end + 8., r.center().y - 9.), vec2(extra - 8., 18.));
        p.rect(
            b,
            4,
            fade(ARENA, 0.6),
            Stroke::new(1., SEAM),
            StrokeKind::Inside,
        );
        put(p, b.center(), Align2::CENTER_CENTER, cap);
    }
    ring(p, r, &res, 6.);
    res.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    res
}

/// Beberapa pilihan yang berdampingan, satu menyala.
pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, now: T, items: &[(T, &str)]) -> Option<T> {
    let ink = |on| if on { BLUE_INK } else { INK };
    let labels: Vec<_> = items
        .iter()
        .map(|(v, t)| {
            ui.painter()
                .layout_no_wrap((*t).into(), medium(13.), ink(*v == now))
        })
        .collect();
    let wide = labels.iter().map(|g| g.size().x + 22.).sum::<f32>();
    let (r, _) = ui.allocate_exact_size(vec2(wide, 28.), Sense::hover());
    ui.painter()
        .rect(r, 6, SLATE, Stroke::new(1., SEAM), StrokeKind::Inside);
    let (mut x, mut picked) = (r.left(), None);
    for ((value, text), g) in items.iter().zip(labels) {
        let cell = Rect::from_min_size(pos2(x, r.top()), vec2(g.size().x + 22., 28.));
        x = cell.right();
        let res = ui.interact(
            cell,
            ui.scope_id().with(("pilihan", r.min.x as i32, *text)),
            Sense::click(),
        );
        if *value == now {
            ui.painter().rect_filled(cell.shrink(2.), 4, BLUE_BACK);
        } else if res.hovered() {
            ui.painter().rect_filled(cell.shrink(2.), 4, RISE);
        }
        put(ui.painter(), cell.center(), Align2::CENTER_CENTER, g);
        ring(ui.painter(), cell, &res, 6.);
        res.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, *value == now, *text));
        if res.clicked() {
            picked = Some(*value);
        }
    }
    picked.filter(|v| *v != now)
}

/// Keterangan kecil berwarna, misalnya "3 dari 4 terkunci".
pub fn pill(ui: &mut Ui, text: &str, ink: Color32) -> Response {
    let g = ui.painter().layout_no_wrap(text.into(), medium(12.), ink);
    let (r, res) = ui.allocate_exact_size(vec2(g.size().x + 16., 22.), Sense::hover());
    ui.painter().rect_filled(r, 11, fade(ink, 0.16));
    put(ui.painter(), r.center(), Align2::CENTER_CENTER, g);
    res
}

/// Nomor pilot dalam warnanya.
pub fn number(p: &Painter, r: Rect, i: usize) {
    p.rect_filled(r, r.height() * 0.22, PILOTS[i]);
    let g = p.layout_no_wrap((i + 1).to_string(), bold((r.height() * 0.7).round()), ARENA);
    put(p, r.center(), Align2::CENTER_CENTER, g);
}

/// Panel melayang dengan judul. `right` mengisi ujung kanan judulnya.
pub fn panel(
    ui: &mut Ui,
    r: Rect,
    title: &str,
    right: impl FnOnce(&mut Ui),
    content: impl FnOnce(&mut Ui),
) {
    ui.painter().rect(
        r,
        10,
        PANEL,
        Stroke::new(1., fade(SEAM, 0.7)),
        StrokeKind::Inside,
    );
    let head = r.with_max_y(r.top() + 42.).shrink2(vec2(14., 0.));
    put(
        ui.painter(),
        head.left_center(),
        Align2::LEFT_CENTER,
        line(ui.painter(), title, semi(14.), INK, head.width()),
    );
    let layout = Layout::right_to_left(Align::Center);
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(head)
            .layout(layout)
            .id_salt((title, "judul")),
        right,
    );
    ui.painter().hline(
        r.x_range().shrink(1.),
        r.top() + 42.,
        Stroke::new(1., fade(SEAM, 0.7)),
    );
    let inner = Rect::from_min_max(pos2(r.left() + 14., r.top() + 54.), r.max - vec2(14., 12.));
    let layout = Layout::top_down(Align::Min);
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(inner)
            .layout(layout)
            .id_salt((title, "isi")),
        content,
    );
}

pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(body(12.5)).color(DIM));
}

pub fn bar(ui: &mut Ui, part: f32, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.), Sense::hover());
    meter(ui.painter(), r, part, color);
}

pub fn meter(p: &Painter, r: Rect, part: f32, color: Color32) {
    p.rect_filled(r, 3, SLATE);
    let part = part.clamp(0., 1.);
    if part > 0. {
        let done = r.with_max_x(r.left() + (r.width() * part).max(6.));
        p.rect_filled(done, 3, color);
    }
}
