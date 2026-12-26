//! Rasterises art/sprites.txt and packs everything into one compressed atlas.
//!
//! Run from the project root:
//!   cargo run --manifest-path tools/atlas/Cargo.toml -- [font.ttf] [preview.png]
//!
//! sprites.txt holds SVG fragments. `== name width height [scale]` starts a sprite and
//! `== defs` starts the shared definitions. `[[x y size anchor|TEXT|attributes]]`
//! becomes a path, so sprites never depend on installed fonts.

use resvg::{tiny_skia, usvg};
use std::fmt::Write;
use ttf_parser::{Face, OutlineBuilder, Tag};

const WIDTH: usize = 1024;
const PAD: usize = 3;
const GLYPH_PX: f32 = 52.0;

struct Sprite {
    name: String,
    w: usize,
    h: usize,
    rgba: Vec<u8>,
    x: usize,
    y: usize,
}

struct PathOut {
    d: String,
    x: f32,
    y: f32,
    k: f32,
}

impl OutlineBuilder for PathOut {
    fn move_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.d, "M{} {}", self.x + x * self.k, self.y - y * self.k);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.d, "L{} {}", self.x + x * self.k, self.y - y * self.k);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        let (k, ox, oy) = (self.k, self.x, self.y);
        let _ = write!(self.d, "Q{} {} {} {}", ox + a * k, oy - b * k, ox + x * k, oy - y * k);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, e: f32, x: f32, y: f32) {
        let (k, ox, oy) = (self.k, self.x, self.y);
        let _ = write!(
            self.d,
            "C{} {} {} {} {} {}",
            ox + a * k, oy - b * k, ox + c * k, oy - e * k, ox + x * k, oy - y * k
        );
    }
    fn close(&mut self) {
        self.d.push('Z');
    }
}

fn advance(face: &Face, c: char, size: f32) -> f32 {
    let g = face.glyph_index(c).unwrap_or_else(|| panic!("font lacks {c:?}"));
    face.glyph_hor_advance(g).unwrap() as f32 * size / face.units_per_em() as f32
}

fn text_path(face: &Face, text: &str, x: f32, y: f32, size: f32, anchor: f32) -> String {
    let width: f32 = text.chars().map(|c| advance(face, c, size)).sum();
    let k = size / face.units_per_em() as f32;
    let mut out = PathOut { d: String::new(), x: x - width * anchor, y, k };
    for c in text.chars() {
        face.outline_glyph(face.glyph_index(c).unwrap(), &mut out);
        out.x += advance(face, c, size);
    }
    out.d
}

fn expand(face: &Face, src: &str) -> String {
    let mut out = String::new();
    let mut rest = src;
    while let Some(i) = rest.find("[[") {
        out.push_str(&rest[..i]);
        let end = rest[i..].find("]]").expect("unclosed [[") + i;
        let parts: Vec<&str> = rest[i + 2..end].splitn(3, '|').collect();
        let n: Vec<f32> = parts[0].split_whitespace().map(|v| v.parse().unwrap()).collect();
        let d = text_path(face, parts[1], n[0], n[1], n[2], n[3]);
        let _ = write!(out, "<path d=\"{d}\" {}/>", parts[2]);
        rest = &rest[end + 2..];
    }
    out + rest
}

fn render(defs: &str, body: &str, w: usize, h: usize, k: f32) -> Vec<u8> {
    let (w, h) = ((w as f32 * k).round() as usize, (h as f32 * k).round() as usize);
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\"><defs>{defs}</defs><g transform=\"scale({k})\">{body}</g></svg>"
    );
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default(), &usvg::Resolvers::default())
        .unwrap_or_else(|e| panic!("{e}\n{body}"));
    let mut pm = tiny_skia::Pixmap::new(w as u32, h as u32).unwrap();
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pm.as_mut());
    pm.take() // premultiplied RGBA, which is what the game blends with
}

/// PNG-style row filtering, picking the filter with the smallest residual per row.
fn filter(rgba: &[u8], w: usize) -> Vec<u8> {
    let stride = w * 4;
    let zero = vec![0u8; stride];
    let mut out = Vec::with_capacity(rgba.len() + rgba.len() / stride);
    for (y, row) in rgba.chunks(stride).enumerate() {
        let up = if y == 0 { &zero[..] } else { &rgba[(y - 1) * stride..y * stride] };
        let best = (0u8..5)
            .map(|f| {
                let mut line = vec![f];
                for i in 0..stride {
                    let a = if i >= 4 { row[i - 4] } else { 0 };
                    let c = if i >= 4 { up[i - 4] } else { 0 };
                    let b = up[i];
                    let p = match f {
                        0 => 0,
                        1 => a,
                        2 => b,
                        3 => ((a as u16 + b as u16) / 2) as u8,
                        _ => paeth(a, b, c),
                    };
                    line.push(row[i].wrapping_sub(p));
                }
                line
            })
            .min_by_key(|l| l[1..].iter().map(|&v| (v as i8).unsigned_abs() as u32).sum::<u32>())
            .unwrap();
        out.extend(best);
    }
    out
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let (pa, pb, pc) = ((p - a as i32).abs(), (p - b as i32).abs(), (p - c as i32).abs());
    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
}

fn pack(sprites: &mut [Sprite]) -> usize {
    let mut order: Vec<usize> = (0..sprites.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse((sprites[i].h, sprites[i].w)));
    let mut sky = vec![0usize; WIDTH];
    for i in order {
        let (w, h) = (sprites[i].w + PAD, sprites[i].h + PAD);
        let (y, x) = (0..=WIDTH - w)
            .map(|x| (*sky[x..x + w].iter().max().unwrap(), x))
            .min()
            .unwrap();
        sky[x..x + w].fill(y + h);
        sprites[i].x = x;
        sprites[i].y = y;
    }
    sky.iter().max().unwrap().next_multiple_of(64)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let font = args
        .next()
        .unwrap_or("/usr/share/fonts/truetype/ubuntu/Ubuntu[wdth,wght].ttf".into());
    let data = std::fs::read(font).expect("font");
    let mut face = Face::parse(&data, 0).unwrap();
    face.set_variation(Tag::from_bytes(b"wght"), 800.0);

    let src = std::fs::read_to_string("art/sprites.txt").unwrap();
    let mut defs = String::new();
    let mut sprites = Vec::new();
    for section in src.split("\n== ").skip(1) {
        let (head, body) = section.split_once('\n').unwrap();
        let body = expand(&face, body);
        let h: Vec<&str> = head.split_whitespace().collect();
        if h[0] == "defs" {
            defs = body;
            continue;
        }
        let (w, hh) = (h[1].parse().unwrap(), h[2].parse().unwrap());
        // A fourth field draws the sprite that many times larger, for sharper close-ups.
        let k: f32 = h.get(3).map_or(1.0, |k| k.parse().unwrap());
        let rgba = render(&defs, &body, w, hh, k);
        let big = |v: usize| (v as f32 * k).round() as usize;
        sprites.push(Sprite { name: h[0].into(), w: big(w), h: big(hh), rgba, x: 0, y: 0 });
    }

    // The interface uses the condensed cut of the same typeface.
    face.set_variation(Tag::from_bytes(b"wdth"), 75.0);
    let named = sprites.len();
    let mut advances = Vec::new();
    let height = (GLYPH_PX * 1.2) as usize;
    for c in ' '..='~' {
        let adv = advance(&face, c, GLYPH_PX);
        advances.push(adv);
        let w = adv.ceil() as usize + 6;
        let d = text_path(&face, &c.to_string(), 3.0, GLYPH_PX * 0.92, GLYPH_PX, 0.0);
        let rgba = render("", &format!("<path fill=\"#fff\" d=\"{d}\"/>"), w, height, 1.0);
        sprites.push(Sprite { name: c.into(), w, h: height, rgba, x: 0, y: 0 });
    }

    let h = pack(&mut sprites);
    let mut atlas = vec![0u8; WIDTH * h * 4];
    for s in &sprites {
        for row in 0..s.h {
            let to = ((s.y + row) * WIDTH + s.x) * 4;
            atlas[to..to + s.w * 4].copy_from_slice(&s.rgba[row * s.w * 4..(row + 1) * s.w * 4]);
        }
    }

    let mut out = Vec::new();
    let raw = filter(&atlas, WIDTH);
    // ATLAS_DRAFT=1 skips the slow compressor while iterating on art.
    if std::env::var_os("ATLAS_DRAFT").is_some() {
        out = miniz_oxide::deflate::compress_to_vec(&raw, 6);
    } else {
        zopfli::compress(zopfli::Options::default(), zopfli::Format::Deflate, &raw[..], &mut out)
            .unwrap();
    }
    std::fs::write("assets/atlas.bin", &out).unwrap();

    let mut code = String::from("// Generated by tools/atlas. Do not edit.\n\n");
    let _ = writeln!(code, "pub const W: usize = {WIDTH};\npub const H: usize = {h};");
    let _ = writeln!(code, "pub const GLYPH_PX: f32 = {GLYPH_PX:.1};\n");
    let _ = writeln!(code, "/// x, y, width, height in atlas pixels.\npub type Sprite = [u16; 4];\n");
    for s in &sprites[..named] {
        let _ = writeln!(code, "pub const {}: Sprite = [{}, {}, {}, {}];", s.name, s.x, s.y, s.w, s.h);
    }
    let _ = writeln!(code, "\n/// Printable ASCII from space: x, y, width, height, advance in tenths of a pixel.\npub static GLYPHS: [[u16; 5]; {}] = [", advances.len());
    for (s, a) in sprites[named..].iter().zip(&advances) {
        let _ = writeln!(code, "    [{}, {}, {}, {}, {}],", s.x, s.y, s.w, s.h, (a * 10.0).round());
    }
    code.push_str("];\n");
    std::fs::write("src/atlas.rs", code).unwrap();

    if let Some(p) = args.next() {
        let mut pm = tiny_skia::Pixmap::new(WIDTH as u32, h as u32).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(120, 170, 200, 255));
        let size = tiny_skia::IntSize::from_wh(WIDTH as u32, h as u32).unwrap();
        let img = tiny_skia::Pixmap::from_vec(atlas, size).unwrap();
        pm.draw_pixmap(0, 0, img.as_ref(), &Default::default(), Default::default(), None);
        pm.save_png(p).unwrap();
    }
    println!("{WIDTH}x{h}, {} sprites, {} bytes compressed", sprites.len(), out.len());
}
