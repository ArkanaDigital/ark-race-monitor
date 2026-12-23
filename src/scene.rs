//! Gambar lintasan sintetis untuk meninjau layout tanpa penerima USB.
use eframe::egui::{
    Color32, ColorImage, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions, epaint::RectShape,
    pos2,
};

const SCENES: [&[u8]; 9] = [
    include_bytes!("../design/demo/0.jpg"),
    include_bytes!("../design/demo/1.jpg"),
    include_bytes!("../design/demo/2.jpg"),
    include_bytes!("../design/demo/3.jpg"),
    include_bytes!("../design/demo/4.jpg"),
    include_bytes!("../design/demo/5.jpg"),
    include_bytes!("../design/demo/6.jpg"),
    include_bytes!("../design/demo/7.jpg"),
    include_bytes!("../design/demo/8.jpg"),
];

fn load(index: usize) -> ColorImage {
    let image = image::load_from_memory(SCENES[index])
        .expect("Gambar demo harus bisa dibaca")
        .into_rgb8();
    ColorImage::from_rgb(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    )
}

pub fn draw(p: &Painter, rect: Rect, index: usize, corner: f32) {
    let id = Id::unique(("lintasan-demo", index));
    let ctx = p.ctx();
    let cached = ctx.data_mut(|d| d.get_temp::<TextureHandle>(id));
    let tex = cached.unwrap_or_else(|| {
        let tex = ctx.load_texture(format!("demo-{index}"), load(index), TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
        tex
    });
    let size = tex.size_vec2();
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    let dest = Rect::from_center_size(rect.center(), size * scale);
    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    p.add(RectShape::filled(dest, corner, Color32::WHITE).with_texture(tex.id(), whole));
}

#[test]
fn semua_gambar_demo_berukuran_lebar() {
    for i in 0..SCENES.len() {
        assert_eq!(load(i).size, [960, 540]);
    }
}
