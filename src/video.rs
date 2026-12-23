//! Gambar dari memori bersama ke layar tanpa salinan di CPU. Video analog datang sebagai bidang selang-seling:
//! baris yang belum ada diambil dari bidang sebelumnya bila bagian itu diam, dan ditafsir dari baris tetangganya bila
//! bergerak. Tidak ada bidang yang ditunggu, jadi tidak menambah latensi.
use crate::{
    engine::{Feed, Live},
    shm::{self, Picture},
    stats::Stats,
};
use eframe::{
    egui::{PaintCallback, Painter, Rect},
    egui_glow::CallbackFn,
    glow::{self, HasContext, PixelUnpackData},
};
use std::sync::{Arc, Mutex, OnceLock};

const VERTEX: &str = "#version 330 core
out vec2 uv;
void main() {
    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    uv = vec2(p.x, 1.0 - p.y);
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}";

/// Mengikuti cara yadif: tafsiran dari baris tetangga dibatasi sejauh perubahan yang terlihat di empat bidang
/// terakhir. Bagian diam, termasuk OSD, mendapat resolusi vertikal penuh tanpa kedip.
const JOIN: &str = "#version 330 core
uniform sampler2D f0, f1, f2, f3; // bidang terbaru, lalu yang makin lama
uniform int lower, still;
out vec4 color;
vec3 at(sampler2D t, int x, int y) {
    return texelFetch(t, clamp(ivec2(x, y), ivec2(0), textureSize(t, 0) - 1), 0).rgb;
}
float apart(vec3 a, vec3 b) { return dot(abs(a - b), vec3(0.3, 0.6, 0.1)); }
void main() {
    ivec2 p = ivec2(gl_FragCoord.xy);
    int row = p.y >> 1;
    if ((p.y & 1) == lower) {
        color = vec4(at(f0, p.x, row), 1.0);
        return;
    }
    int a = row - lower, b = a + 1;
    vec3 up[7], down[7];
    for (int i = 0; i < 7; i++) {
        up[i] = at(f0, p.x + i - 3, a);
        down[i] = at(f0, p.x + i - 3, b);
    }
    int lean = 0;
    float best = apart(up[2], down[2]) + apart(up[3], down[3]) + apart(up[4], down[4]) - 0.02;
    for (int side = -1; side <= 1; side += 2) {
        float one = apart(up[2 + side], down[2 - side]) + apart(up[3 + side], down[3 - side]) + apart(up[4 + side], down[4 - side]);
        if (one >= best) continue;
        best = one;
        lean = side;
    }
    vec3 guess = 0.5 * (up[3 + lean] + down[3 - lean]);
    if (still == 0) {
        color = vec4(guess, 1.0);
        return;
    }
    vec3 moved = vec3(0.0), old = at(f1, p.x, row);
    for (int x = -1; x <= 1; x++) {
        vec3 self = abs(at(f1, p.x + x, row) - at(f3, p.x + x, row));
        vec3 near = max(abs(up[3 + x] - at(f2, p.x + x, a)), abs(down[3 + x] - at(f2, p.x + x, b)));
        moved += max(self, near) / 3.0;
    }
    color = vec4(clamp(guess, old - moved, old + moved), 1.0);
}";

const SHOW: &str = "#version 330 core
uniform sampler2D src;
uniform vec2 view;
uniform float light, corner;
in vec2 uv;
out vec4 color;
vec3 larger(vec2 size) { // Catmull-Rom
    vec2 at = uv * size, c = floor(at - 0.5) + 0.5, f = at - c;
    vec2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f)), w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    vec2 w2 = f * (0.5 + f * (2.0 - 1.5 * f)), w3 = f * f * (-0.5 + 0.5 * f), w12 = w1 + w2;
    vec2 x[3] = vec2[3]((c - 1.0) / size, (c + w2 / w12) / size, (c + 2.0) / size);
    vec2 w[3] = vec2[3](w0, w12, w3);
    vec3 sum = vec3(0.0);
    for (int j = 0; j < 3; j++)
        for (int i = 0; i < 3; i++) sum += textureLod(src, vec2(x[i].x, x[j].y), 0.0).rgb * w[i].x * w[j].y;
    return clamp(sum, 0.0, 1.0);
}
vec3 smaller(int n) { // rata-rata bidang yang tertutup satu piksel layar
    vec3 sum = vec3(0.0);
    for (int j = 0; j < n; j++)
        for (int i = 0; i < n; i++) sum += textureLod(src, uv + ((vec2(i, j) + 0.5) / float(n) - 0.5) / view, 0.0).rgb;
    return sum / float(n * n);
}
void main() {
    vec2 size = vec2(textureSize(src, 0)), ratio = size / view;
    float most = max(ratio.x, ratio.y);
    vec3 c = most > 1.1 ? smaller(int(clamp(ceil(most), 2.0, 4.0))) : larger(size);
    c = mix(vec3(dot(c, vec3(0.299, 0.587, 0.114))), c, light) * light; // gambar lama: redup dan pucat
    vec2 q = abs((uv - 0.5) * view) - (0.5 * view - corner);
    float edge = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - corner;
    float alpha = clamp(0.5 - edge, 0.0, 1.0);
    color = vec4(c * alpha, alpha);
}";

struct Programs {
    join: glow::Program,
    show: glow::Program,
    empty: glow::VertexArray,
}

fn programs(gl: &glow::Context) -> Option<&'static Programs> {
    static MADE: OnceLock<Option<Programs>> = OnceLock::new();
    let made = MADE.get_or_init(|| {
        unsafe { build(gl) }
            .map_err(|e| eprintln!("GPU tidak bisa menyiapkan jalur video: {e}"))
            .ok()
    });
    made.as_ref()
}

unsafe fn build(gl: &glow::Context) -> Result<Programs, String> {
    let program = |fragment: &str, samplers: &[&str]| unsafe {
        let p = gl.create_program()?;
        for (kind, text) in [
            (glow::VERTEX_SHADER, VERTEX),
            (glow::FRAGMENT_SHADER, fragment),
        ] {
            let s = gl.create_shader(kind)?;
            gl.shader_source(s, text);
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) {
                return Err(gl.get_shader_info_log(s));
            }
            gl.attach_shader(p, s);
        }
        gl.link_program(p);
        if !gl.get_program_link_status(p) {
            return Err(gl.get_program_info_log(p));
        }
        gl.use_program(Some(p));
        for (unit, name) in samplers.iter().enumerate() {
            gl.uniform_1_i32(gl.get_uniform_location(p, name).as_ref(), unit as i32);
        }
        Ok(p)
    };
    Ok(Programs {
        join: program(JOIN, &["f0", "f1", "f2", "f3"])?,
        show: program(SHOW, &["src"])?,
        empty: unsafe { gl.create_vertex_array()? },
    })
}

#[derive(Clone, Copy)]
struct Texture {
    id: glow::Texture,
    size: [i32; 2],
}

/// Tekstur berukuran ini. Yang sudah ada dipakai lagi selama ukurannya sama.
unsafe fn sized(gl: &glow::Context, slot: &mut Option<Texture>, size: [i32; 2]) -> Option<Texture> {
    if slot.is_none_or(|t| t.size != size) {
        unsafe {
            if let Some(old) = slot.take() {
                gl.delete_texture(old.id);
            }
            let id = gl.create_texture().ok()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(id));
            for (k, v) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
            let (format, kind, none) = (
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                PixelUnpackData::Slice(None),
            );
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                size[0],
                size[1],
                0,
                format,
                kind,
                none,
            );
            *slot = Some(Texture { id, size });
        }
    }
    *slot
}

#[derive(Clone, Copy)]
pub struct Look {
    /// 1 untuk gambar baru, kurang dari itu untuk gambar yang sudah kedaluwarsa.
    pub light: f32,
    pub corner: f32,
}

/// Nomor sumber dan nomor urut yang tertulis di gambar simulasi.
pub type Mark = (u32, u32);
pub type Take = Box<dyn FnMut(&Picture, Mark) + Send>;

/// Membaca tanda di setiap gambar yang dipakai. Hanya untuk mode ukur.
pub struct Check {
    pub read: fn(&Picture, &[u8]) -> Option<Mark>,
    pub take: Take,
}

/// Satu sumber di GPU.
#[derive(Default)]
struct Gpu {
    feed: Option<Arc<Feed>>,
    tag: u32,
    textures: [Option<Texture>; 4],
    /// Nomor dan bidang yang ada di `textures`, yang terbaru di belakang.
    have: Vec<(u64, i32)>,
    shape: [u32; 2],
    joined: Option<Texture>,
    target: Option<glow::Framebuffer>,
    ready: Option<Texture>,
    stats: Stats,
    check: Option<Check>,
    at: Option<Rect>,
}

#[derive(Clone, Default)]
pub struct Screen(Arc<Mutex<Gpu>>);

impl Screen {
    pub fn paint(&self, p: &Painter, rect: Rect, live: &Live, look: Look) {
        let (gpu, feed, tag) = (self.0.clone(), live.feed.clone(), live.tag);
        gpu.lock().unwrap().at = Some(rect);
        let draw = CallbackFn::new(move |info, painter| {
            let view = info.viewport_in_pixels();
            let mut gpu = gpu.lock().unwrap();
            unsafe {
                let gl = painter.gl();
                let Some(p) = programs(gl) else { return };
                let fresh = gpu.update(gl, p, &feed, tag);
                if fresh.is_some() {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                    gl.viewport(
                        view.left_px,
                        view.from_bottom_px,
                        view.width_px,
                        view.height_px,
                    );
                    gl.enable(glow::SCISSOR_TEST);
                    gl.enable(glow::BLEND);
                }
                let Some(t) = gpu.ready else { return };
                let set = |name: &str| gl.get_uniform_location(p.show, name);
                gl.use_program(Some(p.show));
                gl.uniform_2_f32(
                    set("view").as_ref(),
                    view.width_px as f32,
                    view.height_px as f32,
                );
                gl.uniform_1_f32(set("light").as_ref(), look.light);
                gl.uniform_1_f32(set("corner").as_ref(), look.corner * info.pixels_per_point);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(t.id));
                gl.bind_vertex_array(Some(p.empty));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                if let Some((picture, taken, uploaded, skipped)) = fresh {
                    gpu.stats.shown(
                        picture.t_last,
                        [picture.t_ready, taken, uploaded, shm::now()],
                        skipped,
                    );
                }
            }
        });
        p.add(PaintCallback {
            rect,
            callback: Arc::new(draw),
        });
    }

    pub fn stats<R>(&self, read: impl FnOnce(&mut Stats) -> R) -> R {
        read(&mut self.0.lock().unwrap().stats)
    }

    /// Letak terakhirnya di jendela, dalam titik.
    pub fn at(&self) -> Option<Rect> {
        self.0.lock().unwrap().at
    }

    pub fn check(&self, check: Check) {
        let mut gpu = self.0.lock().unwrap();
        gpu.check = Some(check);
        gpu.stats.all = Some(Vec::new());
    }
}

impl Gpu {
    /// Unggah yang belum ada dan siapkan gambar terbaru. None bila tidak ada yang baru.
    unsafe fn update(
        &mut self,
        gl: &glow::Context,
        programs: &Programs,
        feed: &Arc<Feed>,
        tag: u32,
    ) -> Option<(Picture, f64, f64, u64)> {
        if self.tag != tag || self.feed.as_ref().is_none_or(|f| !Arc::ptr_eq(f, feed)) {
            (self.feed, self.tag, self.ready) = (Some(feed.clone()), tag, None);
            self.have.clear();
        }
        let before = self.have.last().map_or(0, |h| h.0);
        let latest = feed.ring.latest();
        if latest == before {
            return None;
        }
        let taken = shm::now();
        // Gambar utuh cukup yang terbaru. Bidang selang-seling memerlukan riwayat pendek.
        let (whole, shape) = feed
            .ring
            .with(latest, |p, _| (p.field < 0, [p.width, p.height]))?;
        if self.shape != shape {
            self.shape = shape; // NTSC menjadi PAL: bidang lama tidak bisa dipasangkan
            self.have.clear();
        }
        let first = if whole {
            latest
        } else {
            (before + 1).max(latest.saturating_sub(3))
        };
        let mut newest = None;
        for n in first..=latest {
            let slot = &mut self.textures[(n % 4) as usize];
            let read = self.check.as_ref().map(|c| c.read);
            let got = feed.ring.with(n, |p, px| {
                if p.tag != tag {
                    return None;
                }
                let size = [p.width as i32, p.height as i32];
                unsafe {
                    let t = sized(gl, slot, size)?;
                    gl.bind_texture(glow::TEXTURE_2D, Some(t.id));
                    let (format, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
                    let data = PixelUnpackData::Slice(Some(px));
                    gl.tex_sub_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        0,
                        0,
                        size[0],
                        size[1],
                        format,
                        kind,
                        data,
                    );
                }
                Some((*p, read.and_then(|read| read(p, px))))
            });
            if let Some(Some((p, seen))) = got {
                if let (Some(check), Some(seen)) = (&mut self.check, seen) {
                    (check.take)(&p, seen);
                }
                self.have.push((n, p.field));
                newest = Some((n, p));
            }
        }
        let keep = self.have.len().saturating_sub(4);
        self.have.drain(..keep);
        let (n, picture) = newest?;
        let uploaded = shm::now();
        self.ready = if picture.field < 0 {
            self.textures[(n % 4) as usize]
        } else {
            unsafe { self.join(gl, programs, n, &picture) }
        };
        let skipped = if before == 0 { 0 } else { n - before - 1 };
        Some((picture, taken, uploaded, skipped))
    }

    unsafe fn join(
        &mut self,
        gl: &glow::Context,
        p: &Programs,
        n: u64,
        picture: &Picture,
    ) -> Option<Texture> {
        let size = [picture.width as i32, picture.height as i32 * 2];
        unsafe {
            let to = sized(gl, &mut self.joined, size)?;
            if self.target.is_none() {
                self.target = Some(gl.create_framebuffer().ok()?);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, self.target);
            let (kind, side) = (glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0);
            gl.framebuffer_texture_2d(kind, side, glow::TEXTURE_2D, Some(to.id), 0);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.viewport(0, 0, size[0], size[1]);
            gl.use_program(Some(p.join));
            let set = |name: &str, v: bool| {
                gl.uniform_1_i32(gl.get_uniform_location(p.join, name).as_ref(), v.into())
            };
            set("lower", picture.field == 0);
            set("still", usable(&self.have));
            for back in (0..4u64).rev() {
                let t = self.textures[((n + 4 - back) % 4) as usize]
                    .or(self.textures[(n % 4) as usize])?;
                gl.active_texture(glow::TEXTURE0 + back as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(t.id));
            }
            gl.bind_vertex_array(Some(p.empty));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            Some(to)
        }
    }
}

/// Empat bidang terakhir berurutan dan berselang-seling. Kamera yang mengirim bidang sejenis terus-menerus tidak
/// punya baris antara, jadi riwayatnya tidak boleh dicampur.
fn usable(have: &[(u64, i32)]) -> bool {
    have.len() == 4
        && have
            .windows(2)
            .all(|w| w[1].0 == w[0].0 + 1 && w[1].1 != w[0].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riwayat_bidang_hanya_dipakai_bila_rapat_dan_berselang_seling() {
        assert!(usable(&[(4, 0), (5, 1), (6, 0), (7, 1)]));
        assert!(!usable(&[(5, 1), (6, 0), (7, 1)]));
        assert!(
            !usable(&[(3, 0), (5, 1), (6, 0), (7, 1)]),
            "satu bidang hilang"
        );
        assert!(!usable(&[(4, 1), (5, 1), (6, 1), (7, 1)]), "240p");
    }
}
