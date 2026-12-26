//! One shader, one texture, one draw call: every shape is a quad into the atlas.

use crate::atlas::{self, GLYPHS, Sprite};
use miniquad::*;

const MAX_QUADS: usize = 16384;
/// Size of the snapshot shown on the end screen.
pub const PHOTO: (f32, f32) = (1024.0, 768.0);

/// Size of a shop card, and how they are laid out in their shared texture.
pub const CARD: (f32, f32) = (380.0, 280.0);
const SHEET: (usize, usize) = (5, 7);

#[derive(Clone, Copy, PartialEq)]
enum Tex {
    Atlas,
    Photo,
    Cards,
}

/// How pictures are recoloured.
#[derive(Clone, Copy, PartialEq)]
pub enum Dye {
    None,
    Gold,
    /// Everything in the hue of the first colour turns to the second, keeping its light and shade.
    /// Colours duller than the number, 0..1, are left alone.
    Paint(Rgba, Rgba, f32),
}

/// Red, green, blue, alpha.
pub type Rgba = [u8; 4];

pub const fn rgb(hex: u32) -> Rgba {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255]
}

pub fn alpha(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], (c[3] as f32 * a.clamp(0.0, 1.0)) as u8]
}

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    core::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t) as u8)
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Vertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: Rgba,
}

pub struct Gfx {
    ctx: Box<dyn RenderingBackend>,
    pipeline: Pipeline,
    bindings: Bindings,
    photo: RenderPass,
    photo_bindings: Bindings,
    cards: RenderPass,
    card_bindings: Bindings,
    /// Where drawing switches to another texture or dye: from which quad, and to which.
    runs: Vec<(usize, Tex, Dye)>,
    verts: Vec<Vertex>,
    /// Rotation (cos, sin), scale and offset applied to everything drawn.
    xf: (f32, f32, f32, f32, f32),
    pub w: f32,
    pub h: f32,
}

const VERTEX: &str = "#version 100
attribute vec2 pos; attribute vec2 uv; attribute vec4 color;
uniform vec2 screen;
varying lowp vec4 c; varying highp vec2 t;
void main() {
    gl_Position = vec4(pos.x / screen.x * 2.0 - 1.0, 1.0 - pos.y / screen.y * 2.0, 0.0, 1.0);
    lowp vec4 k = color / 255.0;
    c = vec4(k.rgb * k.a, k.a);
    t = uv;
}";
const FRAGMENT: &str = "#version 100
varying lowp vec4 c; varying highp vec2 t;
uniform sampler2D tex; uniform mediump vec4 key; uniform mediump vec4 dye;
void main() {
    lowp vec4 p = texture2D(tex, t);
    mediump vec3 grey = vec3(0.4, 0.45, 0.15);
    mediump float l = dot(p.rgb, grey);
    if (key.a > 1.5) {
        p.rgb = vec3(min(l * 1.75, p.a), l * 1.22, l * l * 0.75);
    } else if (key.a > 0.5) {
        // How close this is to the hue of the paint, and how colourful.
        mediump vec3 d = p.rgb - vec3(dot(p.rgb, vec3(0.3333)));
        mediump vec3 e = key.rgb - vec3(dot(key.rgb, vec3(0.3333)));
        mediump float same = dot(d, e) / (length(d) * length(e) + 0.0001);
        mediump float vivid = length(d) / (max(p.r, max(p.g, p.b)) + 0.0001);
        mediump float on = smoothstep(0.84 + 0.2 * dye.a, 0.9 + 0.16 * dye.a, same) * smoothstep(dye.a, dye.a + 0.12, vivid);
        mediump float v = l / max(p.a, 0.0001) / dot(key.rgb, grey);
        mediump vec3 n = v < 1.0 ? dye.rgb * v : mix(dye.rgb, vec3(1.0), min((v - 1.0) * 0.7, 0.8));
        p.rgb = mix(p.rgb, n * p.a, on);
    }
    gl_FragColor = p * c;
}";

/// Unpack the atlas: deflate, then PNG-style row filters.
pub fn load_atlas() -> Vec<u8> {
    let raw = miniz_oxide::inflate::decompress_to_vec(include_bytes!("../assets/atlas.bin")).unwrap_or_default();
    let stride = atlas::W * 4;
    let mut out = vec![0u8; stride * atlas::H];
    for (y, line) in raw.chunks_exact(stride + 1).enumerate().take(atlas::H) {
        let (done, rest) = out.split_at_mut(y * stride);
        let up = if y > 0 { &done[(y - 1) * stride..] } else { &[] };
        let row = &mut rest[..stride];
        for i in 0..stride {
            let a = if i >= 4 { row[i - 4] } else { 0 } as i32;
            let b = up.get(i).copied().unwrap_or(0) as i32;
            let c = if i >= 4 { up.get(i - 4).copied().unwrap_or(0) } else { 0 } as i32;
            let guess = match line[0] {
                0 => 0,
                1 => a,
                2 => b,
                3 => (a + b) / 2,
                _ => {
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                }
            };
            row[i] = line[i + 1].wrapping_add(guess as u8);
        }
    }
    out
}

/// The same icon as in the application menu, at 16, 32 and 64 pixels.
pub fn icon() -> Option<conf::Icon> {
    let raw = miniz_oxide::inflate::decompress_to_vec(include_bytes!("../assets/icon.bin")).ok()?;
    let (small, rest) = raw.split_first_chunk()?;
    let (medium, rest) = rest.split_first_chunk()?;
    Some(conf::Icon { small: *small, medium: *medium, big: *rest.first_chunk()? })
}

impl Gfx {
    pub fn new(pixels: &[u8]) -> Gfx {
        let mut ctx = window::new_rendering_backend();
        let texture = ctx.new_texture(
            TextureAccess::Static,
            TextureSource::Bytes(pixels),
            TextureParams {
                width: atlas::W as u32,
                height: atlas::H as u32,
                min_filter: FilterMode::Linear,
                mag_filter: FilterMode::Linear,
                ..Default::default()
            },
        );
        let vertices = ctx.new_buffer(
            BufferType::VertexBuffer,
            BufferUsage::Stream,
            BufferSource::empty::<Vertex>(MAX_QUADS * 4),
        );
        let indices: Vec<u16> = (0..MAX_QUADS as u32)
            .flat_map(|q| [0, 1, 2, 0, 2, 3].map(|k| (q * 4 + k) as u16))
            .collect();
        let indices = ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&indices));
        let shader = ctx
            .new_shader(
                ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT },
                ShaderMeta {
                    images: vec!["tex".into()],
                    uniforms: UniformBlockLayout { uniforms: vec![UniformDesc::new("screen", UniformType::Float2), UniformDesc::new("key", UniformType::Float4), UniformDesc::new("dye", UniformType::Float4)] },
                },
            )
            .expect("shader");
        let pipeline = ctx.new_pipeline(
            &[BufferLayout::default()],
            &[
                VertexAttribute::new("pos", VertexFormat::Float2),
                VertexAttribute::new("uv", VertexFormat::Float2),
                VertexAttribute::new("color", VertexFormat::Byte4),
            ],
            shader,
            PipelineParams {
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::One,
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                ..Default::default()
            },
        );
        let photo = ctx.new_render_texture(TextureParams {
            width: PHOTO.0 as u32,
            height: PHOTO.1 as u32,
            ..Default::default()
        });
        let pass = ctx.new_render_pass(photo, None);
        let cards = ctx.new_render_texture(TextureParams {
            width: CARD.0 as u32 * SHEET.0 as u32,
            height: CARD.1 as u32 * SHEET.1 as u32,
            // Cards are shown small, so they need smaller copies to stay smooth.
            mipmap_filter: MipmapFilterMode::Linear,
            allocate_mipmaps: true,
            ..Default::default()
        });
        let card_pass = ctx.new_render_pass(cards, None);
        let bind = |image| Bindings { vertex_buffers: vec![vertices], index_buffer: indices, images: vec![image] };
        Gfx {
            ctx,
            pipeline,
            bindings: bind(texture),
            photo: pass,
            photo_bindings: bind(photo),
            cards: card_pass,
            card_bindings: bind(cards),
            runs: Vec::new(),
            verts: Vec::with_capacity(MAX_QUADS * 4),
            xf: (1.0, 0.0, 1.0, 0.0, 0.0),
            w: 1.0,
            h: 1.0,
        }
    }

    pub fn begin(&mut self) {
        (self.w, self.h) = window::screen_size();
        self.verts.clear();
        self.runs.clear();
    }

    pub fn end(&mut self) {
        self.ctx.begin_default_pass(PassAction::Nothing);
        self.submit();
        self.ctx.end_render_pass();
        self.ctx.commit_frame();
    }

    /// Render `f` into the photo instead of the window. Call before `begin`.
    pub fn take_photo(&mut self, f: impl FnOnce(&mut Gfx)) {
        self.begin();
        (self.w, self.h) = PHOTO;
        f(self);
        self.ctx.begin_pass(Some(self.photo), PassAction::Nothing);
        self.submit();
        self.ctx.end_render_pass();
    }

    /// Show the last photo.
    pub fn show_photo(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.textured(Tex::Photo, |g| {
            g.push([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]], [[255; 4]; 4]);
        });
    }

    /// Draw some of the shop cards, so the carousel only has to move pictures. Call before `begin`.
    pub fn make_cards(&mut self, which: &[usize], mut f: impl FnMut(&mut Gfx, usize)) {
        for &i in which {
            self.begin();
            (self.w, self.h) = CARD;
            f(self, i);
            self.ctx.begin_pass(Some(self.cards), PassAction::Nothing);
            let (x, y) = ((i % SHEET.0) as i32 * CARD.0 as i32, (i / SHEET.0) as i32 * CARD.1 as i32);
            self.ctx.apply_viewport(x, y, CARD.0 as i32, CARD.1 as i32);
            self.ctx.apply_scissor_rect(x, y, CARD.0 as i32, CARD.1 as i32);
            self.submit();
            self.ctx.end_render_pass();
        }
        self.ctx.texture_generate_mipmaps(self.card_bindings.images[0]);
    }

    /// Show a card around the origin, its corners rounded by `r`.
    pub fn show_card(&mut self, i: usize, w: f32, h: f32, r: f32) {
        const N: usize = 5;
        // How far down each edge of a corner's slices is, and how far the side is set in there.
        let edge = |n: usize| {
            let a = n as f32 / N as f32 * core::f32::consts::FRAC_PI_2;
            (r * (1.0 - a.cos()), r * (1.0 - a.sin()))
        };
        let (cx, cy) = ((i % SHEET.0) as f32, (i / SHEET.0) as f32);
        // Half a pixel in, so a neighbour never shows.
        let uv = |x: f32, y: f32| {
            let (px, py) = ((x * CARD.0).clamp(0.5, CARD.0 - 0.5) / CARD.0, (y * CARD.1).clamp(0.5, CARD.1 - 0.5) / CARD.1);
            [(cx + px) / SHEET.0 as f32, (cy + 1.0 - py) / SHEET.1 as f32]
        };
        self.textured(Tex::Cards, |g| {
            let mut slice = |(y0, in0): (f32, f32), (y1, in1): (f32, f32)| {
                let p = [[in0, y0], [w - in0, y0], [w - in1, y1], [in1, y1]];
                g.push(p.map(|[x, y]| [x - w / 2.0, y - h / 2.0]), p.map(|[x, y]| uv(x / w, y / h)), [[255; 4]; 4]);
            };
            for n in 0..N {
                let (a, b) = (edge(n), edge(n + 1));
                slice(a, b);
                slice((h - b.0, b.1), (h - a.0, a.1));
            }
            slice((r, 0.0), (h - r, 0.0));
        });
    }

    fn textured(&mut self, tex: Tex, f: impl FnOnce(&mut Gfx)) {
        self.runs.push((self.verts.len() / 4, tex, Dye::None));
        f(self);
        self.runs.push((self.verts.len() / 4, Tex::Atlas, Dye::None));
    }

    /// Draw pictures recoloured.
    pub fn dyed(&mut self, dye: Dye, f: impl FnOnce(&mut Gfx)) {
        if dye == Dye::None {
            return f(self);
        }
        self.runs.push((self.verts.len() / 4, Tex::Atlas, dye));
        f(self);
        self.runs.push((self.verts.len() / 4, Tex::Atlas, Dye::None));
    }

    fn submit(&mut self) {
        let quads = self.verts.len() / 4;
        self.ctx.buffer_update(self.bindings.vertex_buffers[0], BufferSource::slice(&self.verts));
        self.ctx.apply_pipeline(&self.pipeline);
        for i in 0..=self.runs.len() {
            let (from, tex, dye) = if i == 0 { (0, Tex::Atlas, Dye::None) } else { self.runs[i - 1] };
            let to = self.runs.get(i).map_or(quads, |r| r.0);
            if from < to {
                let part = |c: Rgba, mode: f32| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, mode];
                let ([a, b, c, d], [e, f, g, h]) = match dye {
                    Dye::None => ([0.0; 4], [0.0; 4]),
                    Dye::Gold => ([0.0, 0.0, 0.0, 2.0], [0.0; 4]),
                    Dye::Paint(key, dye, dull) => (part(key, 1.0), part(dye, dull)),
                };
                let uniforms = [self.w, self.h, a, b, c, d, e, f, g, h];
                self.ctx.apply_bindings(match tex {
                    Tex::Atlas => &self.bindings,
                    Tex::Photo => &self.photo_bindings,
                    Tex::Cards => &self.card_bindings,
                });
                self.ctx.apply_uniforms(UniformsSource::table(&uniforms));
                self.ctx.draw(from as i32 * 6, (to - from) as i32 * 6, 1);
            }
        }
    }

    /// Draw `f` rotated by `a` radians and scaled around the point `x, y`.
    pub fn at(&mut self, x: f32, y: f32, a: f32, k: f32, f: impl FnOnce(&mut Gfx)) {
        let old = self.xf;
        let p = self.map([x, y]);
        let (s, c) = a.sin_cos();
        self.xf = (old.0 * c - old.1 * s, old.1 * c + old.0 * s, old.2 * k, p[0], p[1]);
        f(self);
        self.xf = old;
    }

    fn map(&self, p: [f32; 2]) -> [f32; 2] {
        let (c, s, k, x, y) = self.xf;
        [x + (p[0] * c - p[1] * s) * k, y + (p[0] * s + p[1] * c) * k]
    }

    fn push(&mut self, p: [[f32; 2]; 4], uv: [[f32; 2]; 4], c: [Rgba; 4]) {
        if self.verts.len() >= MAX_QUADS * 4 {
            return;
        }
        let m = p.map(|p| self.map(p));
        // Skip anything fully off screen.
        let out = |f: fn(&[f32; 2]) -> f32, lo: f32, hi: f32| m.iter().all(|p| f(p) < lo) || m.iter().all(|p| f(p) > hi);
        if out(|p| p[0], 0.0, self.w) || out(|p| p[1], 0.0, self.h) {
            return;
        }
        for i in 0..4 {
            self.verts.push(Vertex { pos: m[i], uv: uv[i], color: c[i] });
        }
    }

    /// A plain quad with a colour per corner, clockwise from the top left.
    pub fn quad(&mut self, p: [[f32; 2]; 4], c: [Rgba; 4]) {
        let s = atlas::WHITE;
        let uv = [(s[0] + 4) as f32 / atlas::W as f32, (s[1] + 4) as f32 / atlas::H as f32];
        self.push(p, [uv; 4], c);
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
        self.quad([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], [c; 4]);
    }

    pub fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba) {
        let r = r.min(w / 2.0).min(h / 2.0);
        let centre = [x + w / 2.0, y + h / 2.0];
        const N: usize = 6;
        let point = |i: usize| {
            let i = i % (4 * (N + 1));
            let (corner, k) = (i / (N + 1), i % (N + 1));
            let a = (corner as f32 + k as f32 / N as f32) * core::f32::consts::FRAC_PI_2;
            let cx = if corner == 0 || corner == 3 { x + w - r } else { x + r };
            let cy = if corner < 2 { y + h - r } else { y + r };
            [cx + a.cos() * r, cy + a.sin() * r]
        };
        for i in (0..4 * (N + 1)).step_by(2) {
            self.quad([centre, point(i), point(i + 1), point(i + 2)], [c; 4]);
        }
    }

    fn image(&mut self, s: [f32; 4], x: f32, y: f32, w: f32, h: f32, c: Rgba) {
        let (aw, ah) = (atlas::W as f32, atlas::H as f32);
        let (u0, v0, u1, v1) = (s[0] / aw, s[1] / ah, (s[0] + s[2]) / aw, (s[1] + s[3]) / ah);
        self.push(
            [[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
            [[u0, v0], [u1, v0], [u1, v1], [u0, v1]],
            [c; 4],
        );
    }

    /// Draw a sprite with its centre at `x, y`; `k` is screen pixels per sprite pixel.
    pub fn sprite(&mut self, s: Sprite, x: f32, y: f32, k: f32, c: Rgba) {
        let (w, h) = (s[2] as f32 * k, s[3] as f32 * k);
        self.image(s.map(|v| v as f32), x - w / 2.0, y - h / 2.0, w, h, c);
    }

    /// A soft-edged ellipse, for glows and shadows.
    pub fn blob(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
        self.image(atlas::SOFT.map(|v| v as f32), x - w / 2.0, y - h / 2.0, w, h, c);
    }

    /// Draw a sprite stretched to a size.
    pub fn stretch(&mut self, s: Sprite, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
        self.image(s.map(|v| v as f32), x - w / 2.0, y - h / 2.0, w, h, c);
    }

    /// Rectangle shaded from top to bottom.
    pub fn shade(&mut self, x: f32, y: f32, w: f32, h: f32, top: Rgba, low: Rgba) {
        self.quad([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], [top, top, low, low]);
    }

    pub fn text_width(&self, t: &str, size: f32) -> f32 {
        t.bytes().map(|b| glyph(b)[4] as f32 / 10.0).sum::<f32>() * size / atlas::GLYPH_PX
    }

    /// `anchor` 0 starts at x, 0.5 centres on it, 1 ends at it. `y` is the middle of the capitals.
    pub fn text(&mut self, t: &str, x: f32, y: f32, size: f32, anchor: f32, c: Rgba) {
        let k = size / atlas::GLYPH_PX;
        let mut x = x - self.text_width(t, size) * anchor;
        for b in t.bytes() {
            let g = glyph(b);
            let s = [g[0] as f32, g[1] as f32, g[2] as f32, g[3] as f32];
            if b != b' ' {
                self.image(s, x - 3.0 * k, y - size * 0.575, s[2] * k, s[3] * k, c);
            }
            x += g[4] as f32 / 10.0 * k;
        }
    }

    /// Text with a dark outline, readable on any background.
    pub fn label(&mut self, t: &str, x: f32, y: f32, size: f32, anchor: f32, c: Rgba) {
        let edge = alpha(rgb(0x17151a), c[3] as f32 / 255.0);
        let o = (size * 0.05).min(2.4);
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.5), (-0.7, -0.7), (0.7, -0.7), (-0.8, 1.0), (0.8, 1.0)] {
            self.text(t, x + dx * o, y + dy * o, size, anchor, edge);
        }
        self.text(t, x, y, size, anchor, c);
    }
}

fn glyph(b: u8) -> &'static [u16; 5] {
    GLYPHS.get(b.wrapping_sub(b' ') as usize).unwrap_or(&GLYPHS[0])
}
