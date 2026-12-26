//! The view behind the track. Each landscape is one scene with one thing to look at, drawn as
//! flat shapes in a few calm layers that move at different speeds. Nothing here is an image.

use crate::atlas;
use crate::content::{Landscape, Scene};
use crate::gfx::{Gfx, Rgba, alpha, mix, rgb};
use crate::track::{noise, rand};

const WHITE: Rgba = [255; 4];

/// Where the scene is seen from.
pub struct Eye {
    /// Camera position in metres, and the clock.
    pub x: f32,
    pub y: f32,
    pub time: f32,
}

struct Bg<'a> {
    g: &'a mut Gfx,
    eye: Eye,
    seed: u32,
    /// Screen size, and one unit of a 900 high design.
    w: f32,
    h: f32,
    u: f32,
}

impl Bg<'_> {
    /// Call `f(index, x)` for things `gap` apart on a layer that moves at `par` of the track's speed.
    fn each(&mut self, par: f32, gap: f32, margin: f32, mut f: impl FnMut(&mut Self, i32, f32)) {
        let (off, gap, margin) = (self.eye.x * par * 95.0 * self.u, gap * self.u, margin * self.u);
        for i in ((off - margin) / gap).floor() as i32..=((off + self.w + margin) / gap).ceil() as i32 {
            f(self, i, i as f32 * gap - off);
        }
    }

    fn r(&self, i: i32, salt: u32) -> f32 {
        rand(self.seed, i, 900 + salt)
    }

    /// A height on the design grid, moved a little as the camera climbs.
    fn y(&self, at: f32, par: f32) -> f32 {
        (at - 0.045) * self.h + (self.eye.y * par * 20.0 * self.u).clamp(-60.0 * self.u, 60.0 * self.u)
    }

    fn tri(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2], col: Rgba) {
        self.g.quad([a, b, c, c], [col; 4]);
    }

    fn disc(&mut self, x: f32, y: f32, r: f32, c: Rgba) {
        if r < 46.0 {
            return self.g.stretch(atlas::DISK, x, y, r * 2.05, r * 2.05, c);
        }
        let n = ((r * 0.4) as usize).clamp(24, 80) & !1;
        let p = |i: usize| {
            let a = i as f32 / n as f32 * core::f32::consts::TAU;
            [x + a.cos() * r, y + a.sin() * r]
        };
        for i in (0..n).step_by(2) {
            self.g.quad([[x, y], p(i), p(i + 1), p(i + 2)], [c; 4]);
        }
    }

    /// Rolling land filling everything below its crest. Returns the crest's height at an x.
    fn land(&mut self, at: f32, amp: f32, size: f32, par: f32, salt: u32, top: Rgba, low: Rgba) -> impl Fn(f32) -> f32 + use<> {
        let (u, w, seed) = (self.u, self.w, self.seed);
        let (base, off) = (self.y(at, par), self.eye.x * par * 95.0 * u);
        let crest = move |x: f32| {
            let t = (x + off) / (size * u);
            base - amp * u * (0.8 * noise(seed, t, salt) + 0.2 * noise(seed, t * 2.7, salt + 1))
        };
        // Sample on a grid fixed to the land, so the outline does not shimmer.
        let step = (w / 110.0).max(7.0);
        let mut x = -off.rem_euclid(step);
        let fade = 230.0 * u;
        while x < w {
            let (a, b) = (crest(x), crest(x + step));
            let deep = a.max(b) + fade;
            self.g.quad([[x, a], [x + step, b], [x + step, deep], [x, deep]], [top, top, low, low]);
            if deep < self.h {
                self.g.rect(x, deep, step, self.h - deep, low);
            }
            x += step;
        }
        crest
    }

    /// A mountain lit from the right, with snow above `snow` of its height.
    #[allow(clippy::too_many_arguments)]
    fn peak(&mut self, i: i32, x: f32, base: f32, w: f32, h: f32, lit: Rgba, shade: Rgba, haze: Rgba, snow: f32) {
        const N: usize = 9;
        let jag = |n: usize, s: u32| self.r(i * 16 + n as i32, s) - 0.5;
        let rows: [[[f32; 2]; 3]; N + 1] = core::array::from_fn(|n| {
            let t = n as f32 / N as f32;
            let y = base - h * (1.0 - t);
            let wide = w * 0.5 * t.powf(0.9);
            let rough = w * 0.07 * (t * 4.0).min(1.0) * (1.0 - t);
            let mid = x + w * 0.05 * t * (1.0 + 2.0 * jag(n, 3)) - w * 0.1 * t * t;
            [[x - wide + rough * jag(n, 1), y], [mid + rough * jag(n, 4), y], [x + wide + rough * jag(n, 2), y]]
        });
        for n in 0..N {
            let (a, b) = (rows[n], rows[n + 1]);
            let t = |n: usize| (n as f32 / N as f32).powi(2) * 0.85;
            let white = (n as f32 + 0.5) / (N as f32) < snow;
            let (l, s) = if white { (WHITE, mix(rgb(0xb8cfe8), shade, 0.25)) } else { (lit, shade) };
            let (l0, l1, s0, s1) = (mix(l, haze, t(n)), mix(l, haze, t(n + 1)), mix(s, haze, t(n)), mix(s, haze, t(n + 1)));
            self.g.quad([a[0], a[1], b[1], b[0]], [s0, s0, s1, s1]);
            self.g.quad([a[1], a[2], b[2], b[1]], [l0, l0, l1, l1]);
        }
        for n in 0..N {
            let white = |n: usize| (n as f32 + 0.5) / (N as f32) < snow;
            if white(n) && !white(n + 1) {
                let b = rows[n + 1];
                let t = ((n + 1) as f32 / N as f32).powi(2) * 0.85;
                let (l1, s1) = (mix(WHITE, haze, t), mix(mix(rgb(0xb8cfe8), shade, 0.25), haze, t));
                // The snow ends in ragged teeth.
                let drop = h / N as f32;
                for k in 0..8 {
                    let at = |k: f32| b[0][0] + (b[2][0] - b[0][0]) * k / 8.0;
                    let c = if at(k as f32 + 0.5) < b[1][0] { s1 } else { l1 };
                    let deep = drop * (0.3 + 1.7 * self.r(i * 8 + k, 6));
                    self.tri([at(k as f32), b[0][1]], [at(k as f32 + 1.0), b[0][1]], [at(k as f32 + 0.5), b[0][1] + deep], c);
                }
            }
        }
    }

    /// A flat-topped rock in layers.
    #[allow(clippy::too_many_arguments)]
    fn mesa(&mut self, i: i32, x: f32, base: f32, w: f32, h: f32, lit: Rgba, shade: Rgba, haze: Rgba) {
        const N: i32 = 7;
        let edge = |s: &Self, n: i32, side: f32| {
            let t = n as f32 / N as f32;
            let out = if n < 4 { 0.36 + 0.03 * t } else { 0.36 + 0.5 * (t - 0.5) };
            x + side * w * (out + 0.035 * (s.r(i * 8 + n, if side > 0.0 { 1 } else { 2 }) - 0.5))
        };
        for n in 0..N {
            let y = |n: i32| base - h * (1.0 - n as f32 / N as f32);
            let (l, r) = (edge(self, n, -1.0), edge(self, n, 1.0));
            let (l2, r2) = (edge(self, n + 1, -1.0), edge(self, n + 1, 1.0));
            let split = |l: f32, r: f32| l + (r - l) * (0.42 + 0.1 * self.r(i, 5));
            let (m, m2) = (split(l, r), split(l2, r2));
            let t = (n as f32 / N as f32).powi(2) * 0.8;
            let band = if n % 2 == 0 { 0.0 } else { 0.12 };
            let c = |c: Rgba| mix(mix(c, shade, band), haze, t);
            self.g.quad([[l, y(n)], [m, y(n)], [m2, y(n + 1)], [l2, y(n + 1)]], [c(shade); 4]);
            self.g.quad([[m, y(n)], [r, y(n)], [r2, y(n + 1)], [m2, y(n + 1)]], [c(lit); 4]);
        }
    }

    /// A fir standing at `x, y`.
    fn fir(&mut self, x: f32, y: f32, h: f32, c: Rgba) {
        for (top, low, half) in [(1.0, 0.55, 0.17), (0.78, 0.28, 0.24), (0.52, 0.0, 0.31)] {
            self.tri([x, y - h * top], [x + h * half, y - h * low], [x - h * half, y - h * low], c);
        }
    }

    /// A round tree.
    fn tree(&mut self, i: i32, x: f32, y: f32, h: f32, c: Rgba, lit: Rgba) {
        self.g.rect(x - h * 0.035, y - h * 0.5, h * 0.07, h * 0.52, mix(c, rgb(0x3a2620), 0.5));
        let k = self.r(i, 9) * 0.1;
        self.disc(x - h * 0.17, y - h * 0.5, h * 0.2, c);
        self.disc(x + h * 0.18, y - h * (0.48 + k), h * 0.21, c);
        self.disc(x, y - h * 0.7, h * 0.27, c);
        self.disc(x + h * 0.08, y - h * 0.76, h * 0.16, lit);
    }

    /// Clumps of trees on a crest, with clearings between.
    fn wood(&mut self, crest: &impl Fn(f32) -> f32, par: f32, gap: f32, size: f32, fir: bool, c: Rgba, lit: Rgba) {
        self.each(par, gap, 60.0, |s, i, x| {
            let thick = noise(s.seed, i as f32 / 7.0, 940);
            if thick < 0.45 {
                return;
            }
            let x = x + (s.r(i, 10) - 0.5) * gap * 0.8 * s.u;
            let tall = size * s.u * (0.6 + 0.4 * s.r(i, 11)) * (0.55 + thick * 0.6);
            let y = crest(x) + 3.0 * s.u;
            if fir { s.fir(x, y, tall, c) } else { s.tree(i, x, y, tall, c, lit) }
        });
    }

    fn sprite(&mut self, s: atlas::Sprite, x: f32, foot: f32, k: f32, c: Rgba) {
        self.g.sprite(s, x, foot - s[3] as f32 * k * self.u / 2.0, k * self.u, c);
    }

    fn sun(&mut self, x: f32, y: f32, r: f32, core: Rgba, glow: Rgba) {
        let (x, y, r) = (x * self.w, y * self.h, r * self.u);
        self.g.blob(x, y, r * 13.0, r * 13.0, alpha(glow, 0.45));
        self.g.blob(x, y, r * 5.0, r * 5.0, alpha(glow, 0.7));
        self.disc(x, y, r, core);
    }

    fn moon(&mut self, x: f32, y: f32, r: f32) {
        self.sun(x, y, r, rgb(0xfdf3dc), rgb(0xcfc0ff));
        let (x, y, r) = (x * self.w, y * self.h, r * self.u);
        for (dx, dy, k) in [(-0.38, -0.3, 0.2), (0.3, 0.16, 0.26), (-0.2, 0.42, 0.14), (0.4, -0.42, 0.1), (-0.58, 0.12, 0.09)] {
            self.disc(x + dx * r, y + dy * r, k * r, rgb(0xecdcc0));
        }
    }

    fn stars(&mut self, down_to: f32) {
        for i in 0..90 {
            let r = |s| rand(4, i, s);
            let glow = 0.45 + 0.55 * (self.eye.time * (0.6 + 1.6 * r(4)) + i as f32).sin().abs();
            let size = (1.2 + 2.4 * r(3) * r(3)) * self.u;
            let (x, y) = (r(1) * self.w, r(2) * down_to * self.h);
            self.g.round_rect(x, y, size, size, size / 2.0, alpha(WHITE, glow * (1.0 - r(2) * 0.6)));
        }
    }

    /// Few, large clouds with flat undersides.
    fn clouds(&mut self, count: i32, lit: Rgba, shade: Rgba, size: f32) {
        let span = self.w + 700.0 * self.u;
        for i in 0..count {
            let far = i % 2 == 0;
            let k = size * self.u * if far { 0.6 } else { 1.0 } * (0.8 + 0.4 * rand(3, i, 4));
            let drift = (self.eye.x * if far { 2.0 } else { 4.0 } + self.eye.time * if far { 3.0 } else { 5.0 }) * self.u;
            let x = ((i as f32 + 0.5 * rand(3, i, 2)) * span / count as f32 - drift).rem_euclid(span) - 350.0 * self.u;
            let y = (105.0 + 185.0 * rand(3, i, 3)) * self.u;
            let puffs = [(-88.0, -14.0, 30.0), (-46.0, -36.0, 44.0), (8.0, -54.0, 58.0), (62.0, -32.0, 42.0), (100.0, -12.0, 26.0)];
            for (c, dy, grow) in [(shade, 0.0, 1.0), (lit, -7.0, 0.93)] {
                self.g.round_rect(x - 122.0 * k, y - 24.0 * k + dy * k, 250.0 * k * grow, 26.0 * k * grow, 13.0 * k, c);
                for (px, py, r) in puffs {
                    self.disc(x + px * k, y + (py + dy) * k, r * k * grow, c);
                }
            }
        }
    }

    /// A band of mist across the screen.
    fn mist(&mut self, at: f32, tall: f32, c: Rgba, a: f32) {
        let (y, t) = (at * self.h, tall * self.h);
        let (clear, thick) = (alpha(c, 0.0), alpha(c, a));
        self.g.shade(0.0, y - t, self.w, t, clear, thick);
        self.g.shade(0.0, y, self.w, t, thick, clear);
    }

    /// Birds in a loose line, gone for a while between visits.
    fn birds(&mut self, c: Rgba) {
        let t = self.eye.time * 34.0 - self.eye.x * 5.0;
        for i in 0..5 {
            let n = i as f32;
            let x = (t + n * 44.0).rem_euclid(self.w / self.u * 2.6) * self.u - 200.0 * self.u;
            let y = (190.0 + (n - 2.0).abs() * 18.0 + 10.0 * (self.eye.time * 0.6 + n).sin()) * self.u;
            let flap = (self.eye.time * 6.5 + n * 1.3).sin();
            self.g.stretch(atlas::BIRD, x, y, 32.0 * self.u, (5.0 + 10.0 * flap.abs()) * self.u * flap.signum(), c);
        }
    }

    /// A tower of a castle with a pointed roof and lit windows.
    fn tower(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgba, glow: Rgba) {
        self.g.rect(x - w / 2.0, y - h, w, h, c);
        self.g.rect(x - w * 0.62, y - h - w * 0.12, w * 1.24, w * 0.24, c);
        self.tri([x, y - h - w * 1.9], [x + w * 0.7, y - h], [x - w * 0.7, y - h], c);
        for n in 0..(h / (w * 1.5)) as i32 {
            let s = w * 0.2;
            self.g.round_rect(x - s / 2.0, y - h + w * (0.5 + 1.5 * n as f32), s, s * 1.9, s / 2.0, glow);
        }
    }

    /// Rows of buildings with lit windows.
    fn blocks(&mut self, at: f32, par: f32, gap: f32, tall: f32, c: Rgba, glow: f32, salt: u32) {
        let foot = self.y(at, par);
        self.each(par, gap, gap, |s, i, x| {
            let r: [f32; 3] = core::array::from_fn(|n| s.r(i, salt + n as u32));
            let (w, h) = (gap * s.u * (0.62 + 0.42 * r[0]), tall * s.u * (0.4 + 0.6 * r[1] * (0.6 + 0.6 * noise(s.seed, i as f32 / 4.0, salt))));
            let top = foot - h;
            s.g.rect(x, top, w, s.h - top, c);
            match (r[2] * 4.0) as i32 {
                0 => s.g.rect(x + w * 0.25, top - h * 0.08, w * 0.5, h * 0.09, c),
                1 => {
                    s.g.rect(x + w * 0.48, top - h * 0.2, 3.0 * s.u, h * 0.2, c);
                    let blink = (s.eye.time * 1.4 + i as f32).sin().max(0.0);
                    s.g.blob(x + w * 0.49, top - h * 0.2, 16.0 * s.u, 16.0 * s.u, alpha(rgb(0xff5a6a), blink * glow));
                }
                2 => s.g.quad([[x, top], [x + w, top - h * 0.12], [x + w, top + 1.0], [x, top + 1.0]], [c; 4]),
                _ => {}
            }
            let cell = 17.0 * s.u;
            let cols = ((w - cell * 0.6) / cell) as i32;
            for row in 0..((h / cell) as i32 - 1).min(16) {
                for col in 0..cols {
                    let pick = rand(s.seed, i * 640 + row * 20 + col, salt + 7);
                    if pick < 0.36 {
                        let c = [rgb(0xffd98a), rgb(0xffb46a), rgb(0x8ad8ff)][(pick * 8.0) as usize % 3];
                        let pad = (w - cols as f32 * cell) / 2.0;
                        s.g.rect(x + pad + col as f32 * cell + 3.0 * s.u, top + (row as f32 + 0.7) * cell, cell * 0.5, cell * 0.55, alpha(c, glow));
                    }
                }
            }
        });
    }
}

/// Draw the whole view of a landscape.
pub fn draw(g: &mut Gfx, land: &Landscape, eye: Eye) {
    let (w, h) = (g.w, g.h);
    let [top, mid, low] = land.sky;
    g.shade(0.0, 0.0, w, h * 0.36, top, mid);
    g.shade(0.0, h * 0.36, w, h * 0.3, mid, low);
    g.rect(0.0, h * 0.66, w, h * 0.34, low);
    let time = eye.time;
    let mut s = Bg { g, eye, seed: land.seed, w, h, u: h / 900.0 };
    let u = s.u;
    let [(c1, f1), (c2, f2), (c3, f3)] = land.ridges;
    match land.scene {
        Scene::Alps => {
            s.sun(0.76, 0.2, 40.0, rgb(0xfffbe6), rgb(0xfff0b8));
            s.clouds(5, WHITE, mix(low, rgb(0xb8d4ea), 0.6), 1.0);
            s.birds(alpha(rgb(0x3a4a66), 0.55));
            let base = s.y(0.66, 0.04);
            s.each(0.035, 470.0, 420.0, |s, i, x| {
                let tall = (250.0 + 120.0 * s.r(i, 20)) * u;
                s.peak(i + 90, x + 200.0 * u, base, 640.0 * u, tall * 0.72, mix(c1, WHITE, 0.25), c1, f1, 0.3);
                s.peak(i, x, base, 760.0 * u, tall, mix(c1, WHITE, 0.12), mix(c1, rgb(0x5a6a9a), 0.45), f1, 0.42);
            });
            let hill = s.land(0.635, 80.0, 420.0, 0.1, 10, c2, f2);
            s.wood(&hill, 0.1, 19.0, 58.0, true, mix(c2, rgb(0x3f7060), 0.42), c2);
            // Now and then a balloon.
            s.each(0.06, 2300.0, 200.0, |s, i, x| {
                let y = (250.0 + 60.0 * s.r(i, 30) + 12.0 * (time * 0.5 + i as f32).sin()) * u;
                s.sprite(atlas::BALLOON, x + 900.0 * u, y + 75.0 * u, 0.85, mix(WHITE, low, 0.12));
            });
            let near = s.land(0.71, 90.0, 520.0, 0.22, 20, c3, f3);
            s.wood(&near, 0.22, 46.0, 84.0, false, mix(c3, rgb(0x3f6f34), 0.45), mix(c3, rgb(0xd8e070), 0.25));
            s.each(0.22, 1500.0, 260.0, |s, i, x| {
                let tint = mix(WHITE, c3, 0.28);
                let (a, b) = (x + 520.0 * u, x + 700.0 * u);
                s.sprite(atlas::BARN, a, near(a) + 14.0 * u, 0.44, tint);
                if s.r(i, 31) < 0.7 {
                    let foot = near(b) + 10.0 * u;
                    s.sprite(atlas::WINDMILL, b, foot, 0.5, tint);
                    s.g.at(b, foot - 106.0 * u, time * 0.7, 0.5 * u, |g| g.sprite(atlas::SAILS, 0.0, 0.0, 1.0, tint));
                }
            });
        }
        Scene::Mesas => {
            s.sun(0.7, 0.3, 78.0, rgb(0xfff4cc), rgb(0xffd088));
            s.clouds(3, mix(low, WHITE, 0.5), mix(low, c1, 0.3), 0.7);
            let base = s.y(0.67, 0.05);
            s.each(0.05, 620.0, 420.0, |s, i, x| {
                let (w, h) = ((360.0 + 260.0 * s.r(i, 20)) * u, (170.0 + 150.0 * s.r(i, 21)) * u);
                s.mesa(i, x, base, w, h, mix(c1, low, 0.25), c1, f1);
                s.mesa(i + 70, x + w * 0.72, base, w * 0.32, h * 0.62, mix(c1, low, 0.25), c1, f1);
            });
            let _ = s.land(0.65, 46.0, 520.0, 0.09, 10, mix(c1, c2, 0.5), f2);
            let base = s.y(0.71, 0.14);
            s.each(0.14, 1150.0, 460.0, |s, i, x| {
                let x = x + 380.0 * u * s.r(i, 22);
                s.mesa(i + 30, x, base, 520.0 * u, (190.0 + 70.0 * s.r(i, 23)) * u, mix(c2, rgb(0xffc070), 0.3), mix(c2, rgb(0x7a2a2a), 0.25), f2);
            });
            let near = s.land(0.725, 74.0, 600.0, 0.24, 20, c3, f3);
            s.each(0.24, 330.0, 100.0, |s, i, x| {
                if s.r(i, 24) < 0.6 {
                    let x = x + 200.0 * u * s.r(i, 25);
                    s.sprite(atlas::CACTUS, x, near(x) + 8.0 * u, 0.32 + 0.16 * s.r(i, 26), mix(c3, rgb(0x5a2a2a), 0.5));
                }
            });
        }
        Scene::Sea => {
            let line = s.y(0.6, 0.02);
            s.clouds(4, mix(mid, rgb(0xffd8c0), 0.65), mix(mid, top, 0.2), 0.85);
            s.sun(0.64, 0.545, 96.0, rgb(0xfff0b0), rgb(0xffc070));
            let sea = [mix(low, rgb(0xff9a6a), 0.35), rgb(0x3a4a8c)];
            s.g.shade(0.0, line, w, h * 0.2, sea[0], sea[1]);
            s.g.rect(0.0, line + h * 0.2, w, h, sea[1]);
            // The sun's path on the water.
            for i in 0..26 {
                let t = i as f32 / 26.0;
                let y = line + (4.0 + 190.0 * t * t) * u;
                let wide = (60.0 + 190.0 * t) * u * (0.35 + 0.65 * (time * (1.1 + 0.3 * rand(8, i, 1)) + i as f32 * 2.1).sin().abs());
                let x = 0.64 * w + 26.0 * u * (time * 0.8 + i as f32 * 1.7).sin();
                s.g.round_rect(x - wide / 2.0, y, wide, (2.0 + 5.0 * t) * u, 3.0 * u, alpha(rgb(0xfff0b0), 0.8 - 0.55 * t));
            }
            s.each(0.03, 1050.0, 500.0, |s, i, x| {
                let c = mix(c1, top, 0.35);
                let (x, k) = (x + 160.0 * u, 0.7 + 0.5 * s.r(i, 20));
                for n in 0..14 {
                    let hump = |n: i32| {
                        let t = n as f32 / 14.0;
                        ((t * core::f32::consts::PI).sin().powf(0.8) * 74.0 + 26.0 * (t * 9.0 + i as f32).sin().max(0.0) * (1.0 - (2.0 * t - 1.0).abs())) * u * k
                    };
                    let at = |n: i32| x + (n as f32 / 14.0 - 0.5) * 420.0 * u * k;
                    s.g.quad([[at(n), line - hump(n)], [at(n + 1), line - hump(n + 1)], [at(n + 1), line + 2.0], [at(n), line + 2.0]], [c, c, mix(c, sea[0], 0.4), mix(c, sea[0], 0.4)]);
                }
                for n in 0..3 {
                    let px = x + (n as f32 - 0.8) * 74.0 * u * k;
                    s.sprite(atlas::PALM, px, line - 48.0 * u * k, (0.26 + 0.05 * n as f32) * k, c);
                }
            });
            // A sail crossing slowly.
            s.each(0.05, 1500.0, 100.0, |s, i, x| {
                let (x, y) = (x + 760.0 * u + 30.0 * u * (time * 0.05 + i as f32).sin(), line + 16.0 * u + 1.5 * u * (time * 1.1).sin());
                s.tri([x, y - 74.0 * u], [x + 34.0 * u, y - 9.0 * u], [x, y - 9.0 * u], rgb(0xfff4e0));
                s.tri([x - 4.0 * u, y - 62.0 * u], [x - 4.0 * u, y - 9.0 * u], [x - 26.0 * u, y - 9.0 * u], rgb(0xffb89a));
                s.g.quad([[x - 32.0 * u, y - 6.0 * u], [x + 38.0 * u, y - 6.0 * u], [x + 26.0 * u, y + 7.0 * u], [x - 22.0 * u, y + 7.0 * u]], [rgb(0x6a2f52); 4]);
            });
            s.birds(alpha(rgb(0x4a2450), 0.6));
            let near = s.land(0.74, 70.0, 560.0, 0.24, 20, c3, f3);
            s.each(0.24, 640.0, 260.0, |s, i, x| {
                for n in 0..(1 + (s.r(i, 25) * 3.0) as i32) {
                    let x = x + (70.0 * n as f32 + 120.0 * s.r(i, 26)) * u;
                    s.sprite(atlas::PALM, x, near(x) + 12.0 * u, 0.5 + 0.16 * s.r(i * 5 + n, 27), mix(c3, rgb(0x3a1c4a), 0.55));
                }
            });
        }
        Scene::Glacier => {
            s.stars(0.5);
            aurora(&mut s);
            let base = s.y(0.67, 0.04);
            s.each(0.04, 390.0, 420.0, |s, i, x| {
                let tall = (270.0 + 170.0 * s.r(i, 20)) * u;
                s.peak(i, x, base, 560.0 * u, tall, mix(c1, WHITE, 0.45), mix(c1, rgb(0x3a5a9a), 0.4), f1, 0.72);
            });
            let hill = s.land(0.655, 76.0, 420.0, 0.11, 10, c2, f2);
            s.wood(&hill, 0.11, 21.0, 74.0, true, mix(c2, rgb(0x24406a), 0.5), c2);
            let near = s.land(0.73, 84.0, 540.0, 0.23, 20, c3, f3);
            s.wood(&near, 0.23, 42.0, 120.0, true, mix(c3, rgb(0x2a4a78), 0.55), c3);
            s.each(0.23, 1700.0, 260.0, |s, _, x| {
                // One warm window in all that cold.
                let x = x + 640.0 * u;
                let foot = near(x) + 14.0 * u;
                s.g.blob(x, foot - 50.0 * u, 340.0 * u, 240.0 * u, alpha(rgb(0xffb45a), 0.35));
                s.sprite(atlas::CABIN, x, foot, 0.5, mix(WHITE, c3, 0.3));
            });
        }
        Scene::Bayou => {
            s.sun(0.7, 0.26, 62.0, mix(low, WHITE, 0.6), mix(low, WHITE, 0.3));
            for (n, (par, gap, wide, c)) in [(0.05, 170.0, 26.0, mix(c1, low, 0.35)), (0.11, 260.0, 42.0, c1), (0.2, 430.0, 66.0, mix(c2, rgb(0x1c3830), 0.3))].into_iter().enumerate() {
                let foot = s.y(0.68 + 0.035 * n as f32, par);
                s.each(par, gap, 160.0, |s, i, x| {
                    // Trunks that go up out of sight, wide at the root, hung with moss.
                    let i = i * 3 + n as i32;
                    let (x, wide) = (x + gap * 0.6 * u * s.r(i, 20), wide * u * (0.6 + 0.6 * s.r(i, 21)));
                    let lean = (s.r(i, 22) - 0.5) * 60.0 * u;
                    s.g.quad([[x + lean - wide * 0.3, 0.0], [x + lean + wide * 0.3, 0.0], [x + wide * 0.5, foot], [x - wide * 0.5, foot]], [c; 4]);
                    s.g.quad([[x - wide * 0.45, foot - wide * 2.0], [x + wide * 0.45, foot - wide * 2.0], [x + wide * 1.5, foot + 8.0 * u], [x - wide * 1.5, foot + 8.0 * u]], [c; 4]);
                    let y = h * (0.1 + 0.22 * s.r(i, 23));
                    let side = if s.r(i, 24) < 0.5 { -1.0 } else { 1.0 };
                    let end = x + side * wide * 4.2;
                    s.g.quad([[x, y], [end, y - wide * 0.9], [end, y - wide * 0.75], [x, y + wide * 0.45]], [c; 4]);
                    for k in 0..5 {
                        let t = 0.3 + 0.16 * k as f32;
                        let (mx, my) = (x + (end - x) * t, y - wide * 0.8 * t);
                        let sway = 5.0 * u * (time * 0.8 + k as f32 + i as f32).sin();
                        let long = wide * (1.2 + 1.8 * s.r(i * 9 + k, 25));
                        s.g.quad([[mx - wide * 0.22, my], [mx + wide * 0.22, my], [mx + sway + 1.0, my + long], [mx + sway - 1.0, my + long]], [c, c, alpha(c, 0.5), alpha(c, 0.5)]);
                    }
                });
                s.mist(0.62 + 0.03 * n as f32, 0.16, low, 0.42);
            }
            let near = s.land(0.74, 50.0, 520.0, 0.26, 20, c3, f3);
            s.each(0.26, 240.0, 100.0, |s, i, x| {
                let x = x + 160.0 * u * s.r(i, 26);
                s.sprite(atlas::REEDS, x, near(x) + 8.0 * u, 0.5 + 0.3 * s.r(i, 27), mix(c3, rgb(0x1a3028), 0.5));
            });
            // Fireflies.
            for i in 0..18 {
                let n = i as f32;
                let x = (rand(8, i, 1) * w + 60.0 * u * (time * 0.3 + n).sin() - s.eye.x * 14.0 * u).rem_euclid(w);
                let y = h * (0.36 + 0.3 * rand(8, i, 2)) + 26.0 * u * (time * 0.5 + n * 2.0).sin();
                let glow = (time * 1.3 + n * 1.9).sin().max(0.0);
                s.g.blob(x, y, 26.0 * u, 26.0 * u, alpha(rgb(0xe8ff8a), glow * 0.8));
                s.disc(x, y, 2.4 * u, alpha(rgb(0xfaffd0), glow));
            }
        }
        Scene::Falls => {
            s.sun(0.74, 0.17, 44.0, rgb(0xfffbe0), rgb(0xf4ffb8));
            s.clouds(3, mix(low, WHITE, 0.75), mix(low, mid, 0.5), 0.9);
            s.birds(alpha(rgb(0x1f4a44), 0.6));
            let base = s.y(0.68, 0.05);
            s.each(0.05, 760.0, 520.0, |s, i, x| {
                let (wide, tall) = ((470.0 + 180.0 * s.r(i, 20)) * u, (260.0 + 110.0 * s.r(i, 21)) * u);
                s.mesa(i, x, base, wide, tall, mix(c1, WHITE, 0.22), c1, f1);
                // Forest along the top.
                for n in 0..19 {
                    let t = n as f32 / 18.0 - 0.5;
                    s.disc(x + t * wide * 0.74, base - tall + 9.0 * u, (13.0 + 19.0 * s.r(i * 19 + n, 22)) * u, mix(c1, c2, 0.55));
                }
                // A waterfall, sliding.
                let (fx, fw) = (x + wide * 0.13, 40.0 * u);
                let c = mix(WHITE, f1, 0.12);
                s.g.shade(fx, base - tall + 6.0 * u, fw, tall, c, mix(c, f1, 0.35));
                for n in 0..12 {
                    let t = (n as f32 / 12.0 + time * 0.35 + rand(5, n, 1)).fract();
                    let sx = fx + fw * (0.08 + 0.8 * rand(5, n, 2));
                    s.g.round_rect(sx, base - tall + 8.0 * u + t * tall * 0.86, 3.0 * u, 34.0 * u, 1.5 * u, alpha(mix(c1, rgb(0x7ac8d8), 0.6), 0.55));
                }
                s.g.blob(fx + fw / 2.0, base - 8.0 * u, 260.0 * u, 100.0 * u, alpha(WHITE, 0.75));
            });
            s.mist(0.64, 0.07, low, 0.5);
            // An old step pyramid above the trees.
            let hill = s.land(0.665, 60.0, 460.0, 0.12, 10, c2, f2);
            s.each(0.12, 1900.0, 400.0, |s, _, x| {
                let x = x + 1000.0 * u;
                let foot = hill(x) + 40.0 * u;
                let c = mix(c2, rgb(0xd8c890), 0.4);
                for n in 0..6 {
                    let (half, y) = ((165.0 - 24.0 * n as f32) * u, foot - n as f32 * 30.0 * u);
                    s.g.rect(x - half, y - 30.0 * u, half * 2.0, 31.0 * u, mix(c, c2, 0.32));
                    s.g.rect(x + half * 0.1, y - 30.0 * u, half * 0.9, 31.0 * u, c);
                    s.g.rect(x - half, y - 30.0 * u, half * 2.0, 4.0 * u, mix(c, WHITE, 0.3));
                }
                s.g.rect(x - 24.0 * u, foot - 218.0 * u, 48.0 * u, 40.0 * u, c);
                s.g.rect(x - 8.0 * u, foot - 206.0 * u, 16.0 * u, 28.0 * u, rgb(0x2a4a40));
                s.g.rect(x - 14.0 * u, foot - 180.0 * u, 28.0 * u, 180.0 * u, mix(c, WHITE, 0.18));
            });
            s.wood(&hill, 0.12, 40.0, 92.0, false, mix(c2, rgb(0x1f5a48), 0.45), mix(c2, rgb(0xb8d870), 0.3));
            let near = s.land(0.735, 80.0, 540.0, 0.24, 20, c3, f3);
            s.each(0.24, 520.0, 260.0, |s, i, x| {
                let x = x + 260.0 * u * s.r(i, 25);
                s.sprite(atlas::PALM, x, near(x) + 12.0 * u, 0.56 + 0.2 * s.r(i, 26), mix(c3, rgb(0x123a30), 0.55));
            });
        }
        Scene::Sweets => {
            s.sun(0.74, 0.19, 46.0, rgb(0xfffbe6), rgb(0xffe8f0));
            s.clouds(5, WHITE, rgb(0xffcfe4), 1.05);
            // Scoops of ice cream for mountains, with sauce running down.
            let base = s.y(0.69, 0.05);
            s.each(0.05, 420.0, 420.0, |s, i, x| {
                let r = (150.0 + 90.0 * s.r(i, 20)) * u;
                let c = [rgb(0xffc4d8), rgb(0xfff0d0), rgb(0xc8ecd8), rgb(0xd8c8f4)][(s.r(i, 21) * 4.0) as usize % 4];
                let y = base - r * 0.5;
                s.disc(x, y, r, mix(c, mid, 0.3));
                s.disc(x + r * 0.09, y - r * 0.05, r * 0.88, mix(c, WHITE, 0.25));
                let sauce = mix([rgb(0xe8709a), rgb(0xc98a5c), rgb(0xfff4e4)][i.rem_euclid(3) as usize], mid, 0.25);
                s.disc(x, y - r * 0.4, r * 0.61, sauce);
                for n in 0..5 {
                    let (dx, long) = ((n as f32 - 2.0) * 0.23 * r, r * (0.3 + 0.32 * s.r(i * 6 + n, 23)));
                    s.g.round_rect(x + dx - r * 0.09, y - r * 0.3, r * 0.18, long, r * 0.095, sauce);
                }
                s.disc(x + r * 0.2, y - r * 0.66, r * 0.12, alpha(WHITE, 0.5));
                s.disc(x, y - r * 1.08, r * 0.13, rgb(0xe0384a));
            });
            let hill = s.land(0.67, 70.0, 440.0, 0.12, 10, c2, f2);
            s.each(0.12, 210.0, 100.0, |s, i, x| {
                if s.r(i, 24) < 0.65 {
                    // Lollipops with a swirl.
                    let (r, y) = ((20.0 + 13.0 * s.r(i, 25)) * u, hill(x));
                    let c = [rgb(0xff7aa8), rgb(0x7ac8e8), rgb(0xffc85a)][(s.r(i, 26) * 3.0) as usize % 3];
                    s.g.rect(x - 2.5 * u, y - r * 3.0, 5.0 * u, r * 3.2, WHITE);
                    s.disc(x, y - r * 3.4, r, mix(c, c2, 0.2));
                    s.disc(x + r * 0.1, y - r * 3.4, r * 0.66, mix(WHITE, c2, 0.15));
                    s.disc(x + r * 0.05, y - r * 3.45, r * 0.36, mix(c, c2, 0.2));
                }
            });
            let near = s.land(0.74, 84.0, 540.0, 0.24, 20, c3, f3);
            s.each(0.24, 560.0, 200.0, |s, i, x| {
                let x = x + 240.0 * u * s.r(i, 27);
                let (what, k) = if s.r(i, 28) < 0.5 { (atlas::CANE, 0.62) } else { (atlas::CUPCAKE, 0.6) };
                s.sprite(what, x, near(x) + 10.0 * u, k, mix(WHITE, c3, 0.4));
            });
        }
        Scene::Castle => {
            s.stars(0.45);
            s.moon(0.68, 0.33, 128.0);
            for i in 0..7 {
                // Bats crossing the moon.
                let n = i as f32;
                let t = (time * (0.05 + 0.02 * rand(6, i, 1)) + rand(6, i, 2)).fract();
                let (x, y) = (w * (0.95 - 0.6 * t), h * (0.42 - 0.24 * t + 0.03 * (time * 2.0 + n * 2.0).sin()));
                let flap = (time * 11.0 + n * 1.7).sin();
                s.g.stretch(atlas::BIRD, x, y, 34.0 * u, (8.0 + 9.0 * flap.abs()) * u * flap.signum(), alpha(rgb(0x1c1030), 0.85));
            }
            let base = s.y(0.68, 0.05);
            s.each(0.05, 430.0, 420.0, |s, i, x| {
                s.peak(i, x, base, 620.0 * u, (150.0 + 130.0 * s.r(i, 20)) * u, mix(c1, rgb(0x9a80c8), 0.2), c1, f1, 0.0);
            });
            s.each(0.06, 1700.0, 620.0, |s, i, x| {
                let (x, c) = (x + 860.0 * u, mix(c1, rgb(0x140c26), 0.62));
                let y = base - 215.0 * u;
                s.peak(i + 40, x, base + 30.0 * u, 760.0 * u, 270.0 * u, c, c, mix(c, f1, 0.4), 0.0);
                s.g.rect(x - 86.0 * u, y - 62.0 * u, 172.0 * u, 110.0 * u, c);
                for n in 0..9 {
                    s.g.rect(x + (n as f32 * 20.0 - 88.0) * u, y - 72.0 * u, 11.0 * u, 12.0 * u, c);
                }
                let flicker = 0.75 + 0.25 * (time * 3.0 + (time * 7.0).sin()).sin();
                let glow = alpha(rgb(0xffc45a), flicker);
                for (dx, wide, tall) in [(-92.0, 34.0, 118.0), (92.0, 34.0, 100.0), (-34.0, 30.0, 150.0), (26.0, 44.0, 196.0)] {
                    s.tower(x + dx * u, y + 40.0 * u, wide * u, tall * u, c, glow);
                }
            });
            s.mist(0.63, 0.08, f1, 0.5);
            let hill = s.land(0.68, 70.0, 440.0, 0.13, 10, c2, f2);
            s.wood(&hill, 0.13, 26.0, 84.0, true, mix(c2, rgb(0x140c26), 0.45), c2);
            let near = s.land(0.74, 80.0, 540.0, 0.24, 20, c3, f3);
            s.each(0.24, 480.0, 260.0, |s, i, x| {
                let x = x + 240.0 * u * s.r(i, 25);
                let dark = mix(c3, rgb(0x0f081c), 0.6);
                if s.r(i, 26) < 0.55 { s.sprite(atlas::DEADTREE, x, near(x) + 10.0 * u, 0.85, dark) } else { s.sprite(atlas::TOMB, x, near(x) + 10.0 * u, 0.5, dark) }
            });
        }
        Scene::City => {
            s.stars(0.35);
            s.moon(0.72, 0.24, 66.0);
            // Searchlights.
            for i in 0..3 {
                let a = 0.5 * (time * 0.22 + i as f32 * 2.1).sin();
                let x = w * (0.2 + 0.3 * i as f32) - (s.eye.x * 3.0 * u) % (w * 0.3);
                let end = |a: f32| [x + a.sin() * h, h * 0.66 - a.cos() * h];
                let (near, far) = (alpha(rgb(0xb0a0ff), 0.2), alpha(rgb(0xb0a0ff), 0.0));
                s.g.quad([[x - 3.0, h * 0.66], [x + 3.0, h * 0.66], end(a + 0.05), end(a - 0.05)], [near, near, far, far]);
            }
            s.blocks(0.7, 0.05, 92.0, 330.0, mix(c1, low, 0.25), 0.3, 20);
            s.mist(0.64, 0.12, low, 0.45);
            s.blocks(0.72, 0.12, 150.0, 330.0, mix(c2, top, 0.35), 0.8, 40);
            // A raised road with traffic.
            let y = s.y(0.655, 0.2);
            let c = mix(c3, rgb(0x0c0a1e), 0.55);
            s.each(0.2, 260.0, 60.0, |s, _, x| s.g.rect(x - 11.0 * u, y, 22.0 * u, h * 0.3, c));
            s.g.rect(0.0, y - 5.0 * u, w, 24.0 * u, c);
            s.g.rect(0.0, y - 7.0 * u, w, 2.5 * u, alpha(rgb(0x8a7ae8), 0.7));
            for i in 0..16 {
                let right = i % 2 == 0;
                let pace = (150.0 + 90.0 * rand(6, i, 5)) * if right { 1.0 } else { -1.0 };
                let x = (rand(6, i, 6) * w + (time * pace - s.eye.x * 19.0) * u).rem_euclid(w + 80.0) - 40.0;
                let c = if right { rgb(0xff5a5a) } else { rgb(0xfff0c0) };
                s.g.blob(x, y - 9.0 * u, 56.0 * u, 14.0 * u, alpha(c, 0.6));
                s.g.round_rect(x - 5.0 * u, y - 11.0 * u, 10.0 * u, 4.0 * u, 2.0 * u, c);
            }
            let _ = s.land(0.76, 26.0, 640.0, 0.26, 20, mix(c3, rgb(0x0c0a1e), 0.3), f3);
        }
        Scene::Volcano => {
            let base = s.y(0.69, 0.04);
            s.each(0.04, 520.0, 420.0, |s, i, x| {
                s.peak(i, x, base, 620.0 * u, (130.0 + 100.0 * s.r(i, 20)) * u, mix(c1, low, 0.2), c1, f1, 0.0);
            });
            s.each(0.05, 1600.0, 700.0, |s, i, x| {
                let (x, tall, half) = (x + 900.0 * u, 330.0 * u, 400.0 * u);
                let (dark, lit) = (mix(c1, rgb(0x1c0c14), 0.55), mix(c1, rgb(0xa03a2a), 0.4));
                let y = base - tall;
                // Smoke leaning with the wind.
                for n in 0..12 {
                    let t = (n as f32 / 12.0 + time * 0.03).fract();
                    let r = (34.0 + 130.0 * t) * u;
                    let c = mix(mix(rgb(0xff7a3a), rgb(0x4a2630), (t * 3.0).min(1.0)), mid, t * 0.8);
                    s.disc(x - 230.0 * u * t * t + 16.0 * u * (n as f32 * 2.0).sin(), y - 235.0 * u * t, r, alpha(c, (1.0 - t) * 0.9));
                }
                s.g.blob(x, y, 520.0 * u, 320.0 * u, alpha(rgb(0xff6a2a), 0.5 + 0.12 * (time * 1.7).sin()));
                let side = |t: f32| 52.0 * u + (half - 52.0 * u) * t.powf(1.35);
                for n in 0..12 {
                    let (a, b) = (n as f32 / 12.0, (n + 1) as f32 / 12.0);
                    let (ya, yb) = (y + tall * a, y + tall * b);
                    let c = |c: Rgba, t: f32| mix(c, f1, t * t * 0.7);
                    s.g.quad([[x - side(a), ya], [x + side(a) * 0.2, ya], [x + side(b) * 0.2, yb], [x - side(b), yb]], [c(dark, a), c(dark, a), c(dark, b), c(dark, b)]);
                    s.g.quad([[x + side(a) * 0.2, ya], [x + side(a), ya], [x + side(b), yb], [x + side(b) * 0.2, yb]], [c(lit, a), c(lit, a), c(lit, b), c(lit, b)]);
                    // Lava down three gullies.
                    for (k, (lean, to, wide)) in [(-0.35, 0.8, 11.0), (0.12, 1.0, 17.0), (0.6, 0.62, 9.0)].into_iter().enumerate() {
                        if b <= to {
                            let at = |t: f32| x + side(t) * lean * (0.6 + 0.4 * t) + 14.0 * u * (t * 11.0 + k as f32 * 2.0 + i as f32).sin() * t;
                            let wide = |t: f32| wide * u * (1.0 - 0.5 * t / to);
                            let hot = |t: f32| mix(rgb(0xffe07a), rgb(0xf0481c), (t * 1.2 + 0.25 * (t * 20.0 - time * 2.0).sin()).clamp(0.0, 1.0));
                            s.g.quad([[at(a) - wide(a), ya], [at(a) + wide(a), ya], [at(b) + wide(b), yb], [at(b) - wide(b), yb]], [hot(a), hot(a), hot(b), hot(b)]);
                        }
                    }
                }
                s.g.round_rect(x - 54.0 * u, y - 7.0 * u, 108.0 * u, 15.0 * u, 7.0 * u, rgb(0xffd06a));
            });
            let hill = s.land(0.685, 90.0, 300.0, 0.13, 10, c2, f2);
            s.each(0.13, 74.0, 60.0, |s, i, x| {
                // Jagged rock.
                let tall = (24.0 + 56.0 * s.r(i, 25)) * u;
                let y = hill(x) + 16.0 * u;
                s.tri([x + 8.0 * u, y - tall], [x + 40.0 * u, y], [x - 34.0 * u, y], c2);
            });
            let _ = s.land(0.75, 80.0, 420.0, 0.25, 20, c3, f3);
        }
        Scene::Craters => {
            s.stars(0.62);
            let (x, y) = (0.72 * w, 0.27 * h);
            s.g.blob(x, y, 620.0 * u, 620.0 * u, alpha(rgb(0x6fb4ff), 0.4));
            s.g.sprite(atlas::PLANET, x, y, 1.15 * u, WHITE);
            let base = s.y(0.68, 0.04);
            s.each(0.04, 560.0, 460.0, |s, i, x| {
                s.peak(i, x, base, 720.0 * u, (120.0 + 150.0 * s.r(i, 20)) * u, mix(c1, WHITE, 0.4), mix(c1, rgb(0x14141f), 0.45), f1, 0.0);
            });
            for (at, par, salt, crest, foot) in [(0.67, 0.11, 10, c2, f2), (0.735, 0.23, 20, c3, f3)] {
                let hill = s.land(at, 60.0, 560.0, par, salt, crest, foot);
                s.each(par, 300.0, 200.0, |s, i, x| {
                    // Craters seen flat, lit on the far rim.
                    let i = i + salt as i32 * 50;
                    let (x, r) = (x + 160.0 * u * s.r(i, 24), (26.0 + 60.0 * s.r(i, 25)) * u * (0.6 + par * 2.0));
                    let y = hill(x) + r * 0.5 + 40.0 * u * s.r(i, 26);
                    s.g.at(x, y, 0.0, 1.0, |g| {
                        g.stretch(atlas::DISK, 0.0, 2.0 * u, r * 2.2, r * 0.66, mix(crest, WHITE, 0.4));
                        g.stretch(atlas::DISK, 0.0, 0.0, r * 2.0, r * 0.52, mix(foot, rgb(0x14141f), 0.42));
                    });
                });
            }
        }
        Scene::Mars => {
            s.sun(0.72, 0.22, 34.0, rgb(0xfff4e0), rgb(0xffd8b0));
            s.disc(w * 0.26, h * 0.15, 17.0 * u, mix(mid, WHITE, 0.35));
            s.disc(w * 0.4, h * 0.09, 8.0 * u, mix(mid, WHITE, 0.3));
            let base = s.y(0.68, 0.04);
            s.each(0.04, 700.0, 560.0, |s, i, x| {
                let wide = (520.0 + 260.0 * s.r(i, 20)) * u;
                s.mesa(i, x, base, wide, (110.0 + 110.0 * s.r(i, 21)) * u, mix(c1, low, 0.35), c1, f1);
            });
            s.mist(0.64, 0.09, low, 0.5);
            let hill = s.land(0.68, 66.0, 480.0, 0.12, 10, c2, f2);
            s.each(0.12, 1500.0, 420.0, |s, _, x| {
                // A settlement: three domes and a mast.
                for (dx, r) in [(560.0, 74.0), (668.0, 48.0), (486.0, 38.0)] {
                    let (x, r) = (x + dx * u, r * u);
                    let y = hill(x) + 10.0 * u;
                    s.g.blob(x, y - r * 0.5, r * 4.0, r * 3.0, alpha(rgb(0xffe0a0), 0.3));
                    s.disc(x, y, r, mix(rgb(0xdfeaf0), c2, 0.3));
                    s.disc(x + r * 0.14, y - r * 0.08, r * 0.78, mix(rgb(0xa8dce8), c2, 0.2));
                    s.disc(x + r * 0.34, y - r * 0.48, r * 0.16, alpha(WHITE, 0.7));
                    s.g.rect(x - r * 1.1, y, r * 2.2, r * 1.1, mix(c2, f2, 0.1));
                }
                let (mx, my) = (x + 740.0 * u, hill(x + 740.0 * u));
                s.g.rect(mx, my - 130.0 * u, 4.0 * u, 134.0 * u, mix(rgb(0xdfeaf0), c2, 0.4));
                s.g.blob(mx + 2.0 * u, my - 130.0 * u, 22.0 * u, 22.0 * u, alpha(rgb(0xff4a4a), (time * 2.0).sin().max(0.0)));
            });
            let _ = s.land(0.745, 74.0, 520.0, 0.24, 20, c3, f3);
        }
        Scene::Park => {
            s.stars(0.3);
            s.sun(0.24, 0.5, 60.0, rgb(0xfff0c0), rgb(0xffb070));
            s.clouds(3, mix(mid, rgb(0xffb8a0), 0.6), mix(mid, top, 0.25), 0.8);
            let far = s.land(0.64, 60.0, 520.0, 0.04, 10, c1, f1);
            let bulb = |i: i32| [rgb(0xffe08a), rgb(0xff8aa8), rgb(0x8ae0ff)][i.rem_euclid(3) as usize];
            // The big wheel, always turning.
            s.each(0.05, 1500.0, 420.0, |s, _, x| {
                let (x, r) = (x + 1000.0 * u, 185.0 * u);
                let y = far(x) - r - 26.0 * u;
                let c = mix(c1, rgb(0x241a4a), 0.45);
                s.g.blob(x, y, r * 3.4, r * 3.4, alpha(rgb(0xff9ac0), 0.28));
                for d in [-1.0, 1.0] {
                    s.g.quad([[x - 5.0 * u, y], [x + 5.0 * u, y], [x + d * 92.0 * u + 7.0 * u, y + r + 60.0 * u], [x + d * 92.0 * u - 7.0 * u, y + r + 60.0 * u]], [c; 4]);
                }
                const N: i32 = 16;
                let at = |i: f32, r: f32| {
                    let a = i / N as f32 * core::f32::consts::TAU + time * 0.16;
                    [x + a.cos() * r, y + a.sin() * r]
                };
                for i in 0..N {
                    let n = i as f32;
                    for k in 0..3 {
                        let (p, q) = (n + k as f32 / 3.0, n + (k + 1) as f32 / 3.0);
                        for (r, w) in [(r, 7.0), (r * 0.8, 4.0)] {
                            s.g.quad([at(p, r), at(q, r), at(q, r - w * u), at(p, r - w * u)], [c; 4]);
                        }
                    }
                    let (p, m) = (at(n, r), at(n, 0.0));
                    let (dx, dy) = ((p[1] - m[1]) / r * 1.6 * u, (m[0] - p[0]) / r * 1.6 * u);
                    s.g.quad([[m[0] - dx, m[1] - dy], [m[0] + dx, m[1] + dy], [p[0] + dx, p[1] + dy], [p[0] - dx, p[1] - dy]], [c; 4]);
                    let lit = 0.55 + 0.45 * (time * 3.0 + n).sin();
                    s.g.blob(p[0], p[1], 26.0 * u, 26.0 * u, alpha(bulb(i), 0.7 * lit));
                    s.disc(p[0], p[1], 4.0 * u, mix(bulb(i), WHITE, 0.4 * lit));
                    if i % 2 == 0 {
                        // Cabins hang straight down.
                        s.g.round_rect(p[0] - 13.0 * u, p[1] + 5.0 * u, 26.0 * u, 22.0 * u, 7.0 * u, mix(bulb(i / 2), c, 0.25));
                        s.g.rect(p[0] - 9.0 * u, p[1] + 9.0 * u, 18.0 * u, 7.0 * u, rgb(0xfff0c0));
                    }
                }
                s.disc(x, y, 15.0 * u, rgb(0xffd98a));
            });
            // A roller coaster on trestles, with a train on it.
            let par = 0.12;
            let off = s.eye.x * par * 95.0;
            let foot = s.y(0.74, par);
            let track = |x: f32| {
                let t = (x / u + off) / 210.0;
                foot - (150.0 + 92.0 * t.sin() + 46.0 * (t * 0.53 + 1.0).sin()) * u
            };
            let c = mix(c2, rgb(0x1a1440), 0.5);
            s.each(par, 34.0, 40.0, |s, i, x| {
                let (a, b) = (track(x), track(x + 34.0 * u));
                s.g.rect(x - 1.5 * u, a, 3.0 * u, h - a, c);
                if i % 2 == 0 {
                    let deep = a + 60.0 * u;
                    s.g.quad([[x, a + 10.0 * u], [x + 2.0 * u, a + 10.0 * u], [x + 34.0 * u, deep + 40.0 * u], [x + 32.0 * u, deep + 40.0 * u]], [c; 4]);
                }
                s.g.quad([[x, a - 5.0 * u], [x + 34.0 * u, b - 5.0 * u], [x + 34.0 * u, b + 4.0 * u], [x, a + 4.0 * u]], [rgb(0xef5a6a); 4]);
                if i % 3 == 0 {
                    s.g.blob(x, a - 8.0 * u, 16.0 * u, 16.0 * u, alpha(bulb(i / 3), 0.5 + 0.5 * (time * 4.0 + i as f32).sin().max(0.0)));
                }
            });
            let head = (time * 210.0 * u - off * u).rem_euclid(w * 1.8) - w * 0.2;
            for n in 0..5 {
                let x = head - n as f32 * 36.0 * u;
                let slope = (track(x + 8.0 * u) - track(x - 8.0 * u)).atan2(16.0 * u);
                let c = if n == 0 { rgb(0xffc93a) } else { rgb(0x4ac0e8) };
                s.g.at(x, track(x) - 5.0 * u, slope, u, |g| {
                    g.round_rect(-15.0, -17.0, 31.0, 17.0, 5.0, c);
                    for d in [-7.0, 6.0] {
                        g.round_rect(d - 4.0, -26.0, 9.0, 10.0, 4.5, rgb(0x2a1a3a));
                    }
                });
            }
            let near = s.land(0.725, 60.0, 540.0, 0.23, 20, c3, f3);
            s.each(0.23, 420.0, 200.0, |s, i, x| {
                // Big tops with a flag.
                if s.r(i, 25) < 0.7 {
                    let (x, k) = (x + 120.0 * u, (0.8 + 0.5 * s.r(i, 26)) * u);
                    let y = near(x) + 14.0 * u;
                    for n in 0..6 {
                        let t = |n: i32| (n as f32 / 3.0 - 1.0) * 82.0 * k;
                        let c = mix(if n % 2 == 0 { rgb(0xef5a6a) } else { rgb(0xfff0d8) }, c3, 0.42);
                        s.tri([x, y - 118.0 * k], [x + t(n + 1), y - 56.0 * k], [x + t(n), y - 56.0 * k], c);
                        s.g.rect(x + t(n) * 0.9, y - 57.0 * k, 82.0 / 3.0 * 0.9 * k, 60.0 * k, mix(c, c3, 0.25));
                    }
                    s.tri([x, y - 140.0 * k], [x + 24.0 * k, y - 132.0 * k], [x, y - 124.0 * k], rgb(0xffc93a));
                    s.g.rect(x - 1.0 * k, y - 140.0 * k, 2.0 * k, 24.0 * k, c3);
                }
            });
        }
        Scene::Cave => {
            // A shaft of daylight from a hole far above.
            s.g.blob(w * 0.68, h * 0.02, 700.0 * u, 420.0 * u, alpha(rgb(0x9ad8ff), 0.45));
            let (near_, far_) = (alpha(rgb(0xb8e4ff), 0.34), alpha(rgb(0xb8e4ff), 0.0));
            s.g.quad([[w * 0.65, 0.0], [w * 0.71, 0.0], [w * 0.8, h * 0.72], [w * 0.52, h * 0.72]], [near_, near_, far_, far_]);
            for (n, (par, gap, size, c)) in [(0.04, 120.0, 0.75, c1), (0.1, 190.0, 1.0, c2)].into_iter().enumerate() {
                let n = n as i32 + 1;
                // Teeth from the roof.
                s.g.rect(0.0, 0.0, w, 44.0 * u * n as f32, c);
                s.each(par, gap, 120.0, |s, i, x| {
                    let (i, x) = (i * 5 + n, x + gap * 0.5 * u * s.r(i, 20 + n as u32));
                    let (half, long) = ((34.0 + 40.0 * s.r(i, 21)) * size * u, (60.0 + 190.0 * s.r(i, 22) * s.r(i, 23)) * size * u);
                    let y = 42.0 * u * n as f32;
                    s.tri([x - half, y], [x + half, y], [x + half * 0.2, y + long], c);
                    s.tri([x + half * 0.1, y], [x + half, y], [x + half * 0.2, y + long], mix(c, rgb(0x8a9ae8), 0.14));
                });
                let hill = s.land(0.66 + 0.025 * n as f32, 80.0, 380.0, par, 10 * n as u32, c, if n == 1 { f1 } else { f2 });
                s.each(par, gap * 1.3, 120.0, |s, i, x| {
                    let i = i * 7 + n;
                    let x = x + gap * 0.6 * u * s.r(i, 24);
                    let (half, tall) = ((20.0 + 26.0 * s.r(i, 25)) * size * u, (70.0 + 150.0 * s.r(i, 26)) * size * u);
                    let y = hill(x) + 20.0 * u;
                    if s.r(i, 27) < 0.45 {
                        // Crystals, lit from inside.
                        let tint = if s.r(i, 28) < 0.5 { rgb(0x5ae0ff) } else { rgb(0xc07aff) };
                        let glow = 0.75 + 0.25 * (time * 1.2 + i as f32).sin();
                        s.g.blob(x, y - tall * 0.4, tall * 2.0, tall * 1.7, alpha(tint, 0.34 * glow));
                        for (dx, k, lean) in [(-0.9, 0.6, -0.5), (0.9, 0.7, 0.5), (0.0, 1.0, 0.05)] {
                            let (x, half, tall) = (x + dx * half * 0.8, half * 0.5, tall * k * 0.8);
                            let tip = x + lean * half * 2.0;
                            let (lit, dim) = (mix(tint, WHITE, 0.35 * glow), mix(tint, c, 0.45));
                            s.g.quad([[tip, y - tall], [tip + half * 0.3, y - tall * 0.8], [x + half, y], [x, y]], [lit; 4]);
                            s.g.quad([[tip, y - tall], [x, y], [x - half, y], [tip - half * 0.7, y - tall * 0.78]], [dim; 4]);
                        }
                    } else {
                        s.tri([x, y - tall], [x + half, y], [x - half, y], c);
                        s.tri([x, y - tall], [x + half, y], [x + half * 0.2, y], mix(c, rgb(0x8a9ae8), 0.16));
                    }
                });
                s.mist(0.66, 0.1, low, 0.35);
            }
            let _ = s.land(0.755, 70.0, 420.0, 0.24, 30, c3, f3);
        }
        Scene::Reef => {
            // Light from the surface, swaying.
            s.g.blob(w * 0.66, -h * 0.02, 1100.0 * u, 460.0 * u, alpha(rgb(0xd8fff4), 0.65));
            for i in 0..7 {
                let n = i as f32;
                let x = w * (0.3 + 0.12 * n) + 26.0 * u * (time * 0.4 + n * 1.7).sin();
                let (wide, lean) = ((26.0 + 34.0 * rand(5, i, 1)) * u, (n - 3.0) * 74.0 * u);
                let a = 0.17 + 0.1 * (time * 0.7 + n * 2.3).sin();
                let (on, off) = (alpha(rgb(0xd8fff4), a), alpha(rgb(0xd8fff4), 0.0));
                s.g.quad([[x - wide, 0.0], [x + wide, 0.0], [x + lean + wide * 3.0, h * 0.72], [x + lean - wide * 3.0, h * 0.72]], [on, on, off, off]);
            }
            let far = s.land(0.63, 110.0, 460.0, 0.05, 10, c1, f1);
            // A sunken ship.
            s.each(0.06, 1700.0, 420.0, |s, _, x| {
                let x = x + 1050.0 * u;
                let y = far(x) + 26.0 * u;
                let (c, lit) = (mix(c1, rgb(0x0c2a4c), 0.55), mix(c1, rgb(0x0c2a4c), 0.35));
                s.g.at(x, y, -0.16, u, |g| {
                    g.quad([[-190.0, -78.0], [170.0, -58.0], [128.0, 34.0], [-150.0, 40.0]], [lit, lit, c, c]);
                    g.quad([[-200.0, -122.0], [-96.0, -112.0], [-100.0, -60.0], [-190.0, -64.0]], [c; 4]);
                    g.quad([[160.0, -64.0], [250.0, -104.0], [252.0, -96.0], [160.0, -48.0]], [c; 4]);
                    for (x, tall) in [(-34.0, 250.0), (74.0, 180.0)] {
                        g.rect(x, -60.0 - tall, 9.0, tall, c);
                        g.rect(x - 52.0, -30.0 - tall, 112.0, 6.0, c);
                        g.quad([[x - 46.0, -24.0 - tall], [x + 50.0, -24.0 - tall], [x + 26.0, tall * 0.35 - tall], [x - 40.0, tall * 0.22 - tall]], [alpha(lit, 0.7); 4]);
                    }
                    for i in 0..5 {
                        g.round_rect(-128.0 + i as f32 * 52.0, -38.0 + i as f32 * 3.0, 14.0, 14.0, 7.0, mix(c, rgb(0x04101f), 0.5));
                    }
                });
            });
            let fish = |s: &mut Bg, x: f32, y: f32, k: f32, c: Rgba, beat: f32| {
                s.g.stretch(atlas::DISK, x, y, 30.0 * k, 15.0 * k, c);
                s.tri([x - 11.0 * k, y], [x - 25.0 * k, y - (8.0 + 3.0 * beat) * k], [x - 25.0 * k, y + (8.0 - 3.0 * beat) * k], c);
                s.disc(x + 8.0 * k, y - 2.0 * k, 1.7 * k, rgb(0x14304c));
            };
            // Shoals turning together.
            for n in 0..3 {
                let pace = 26.0 + 14.0 * n as f32;
                let at = (time * pace - s.eye.x * (7.0 + 3.0 * n as f32) + n as f32 * 900.0).rem_euclid(w / u + 700.0) - 350.0;
                let c = [rgb(0xffc85a), rgb(0xff8a7a), rgb(0xc8f0ff)][n];
                for i in 0..11 {
                    let (dx, dy) = (rand(12 + n as u32, i, 1) * 240.0, rand(12 + n as u32, i, 2) * 90.0);
                    let y = 230.0 + 105.0 * n as f32 + dy + 14.0 * (time * 0.8 + i as f32 * 0.5).sin();
                    fish(&mut s, (at - dx) * u, y * u, (0.7 + 0.2 * n as f32) * u, mix(c, mid, 0.3), (time * 9.0 + i as f32 * 1.3).sin());
                }
            }
            // Jellyfish, pulsing upwards.
            for i in 0..4 {
                let n = i as f32;
                let beat = (time * 1.8 + n * 1.9).sin();
                let x = (rand(14, i, 1) * w - s.eye.x * 9.0 * u + 30.0 * u * (time * 0.2 + n).sin()).rem_euclid(w + 120.0 * u) - 60.0 * u;
                let y = h * (0.62 - ((time * 0.012 + rand(14, i, 2)).fract()) * 0.55);
                let (r, c) = ((22.0 + 12.0 * rand(14, i, 3)) * u, mix(rgb(0xff9ad8), rgb(0xb8a0ff), rand(14, i, 4)));
                s.g.blob(x, y, r * 5.0, r * 5.0, alpha(c, 0.25));
                for k in 0..5 {
                    let dx = (k as f32 - 2.0) * r * 0.36;
                    let sway = r * 0.3 * (time * 2.0 + k as f32 + n).sin();
                    s.g.quad([[x + dx - 1.5 * u, y], [x + dx + 1.5 * u, y], [x + dx + sway, y + r * 2.3], [x + dx + sway - 1.0, y + r * 2.3]], [alpha(c, 0.7), alpha(c, 0.7), alpha(c, 0.0), alpha(c, 0.0)]);
                }
                s.g.round_rect(x - r * (1.0 + 0.1 * beat), y - r * 0.95, r * (2.0 + 0.2 * beat), r * (1.2 - 0.12 * beat), r * 0.6, alpha(c, 0.8));
                s.g.round_rect(x - r * 0.5, y - r * 0.75, r * 0.5, r * 0.22, r * 0.1, alpha(WHITE, 0.6));
            }
            for (at, par, gap, size, c, f) in [(0.68, 0.12, 74.0, 0.42, c2, f2), (0.745, 0.24, 150.0, 0.72, c3, f3)] {
                let hill = s.land(at, 80.0, 480.0, par, (at * 100.0) as u32, c, f);
                s.each(par, gap, 160.0, |s, i, x| {
                    let x = x + gap * 0.6 * u * s.r(i, 25);
                    let sprite = if s.r(i, 26) < 0.45 { atlas::CORAL } else { atlas::KELP };
                    let sway = if sprite == atlas::KELP { 0.07 * (time * 0.9 + i as f32).sin() } else { 0.0 };
                    let (k, y) = (size * (0.7 + 0.6 * s.r(i, 27)) * u, hill(x) + 10.0 * u);
                    s.g.at(x, y, sway, k, |g| g.sprite(sprite, 0.0, -(sprite[3] as f32) / 2.0, 1.0, mix(WHITE, c, 0.72)));
                });
            }
        }
        Scene::Sky => {
            s.sun(0.78, 0.18, 46.0, rgb(0xfffbe6), rgb(0xfff0c8));
            // A faint rainbow.
            let (cx, cy) = (w * 0.42, h * 0.86);
            for (n, c) in [0xff6a6a, 0xffb04a, 0xffe86a, 0x7ae07a, 0x6ab0ff, 0xb08aff].into_iter().enumerate() {
                let r = |n: f32| (560.0 - 17.0 * n) * u;
                let at = |a: f32, r: f32| [cx + a.cos() * r, cy - a.sin() * r];
                for i in 0..36 {
                    let (a, b) = (i as f32 / 36.0 * core::f32::consts::PI, (i + 1) as f32 / 36.0 * core::f32::consts::PI);
                    s.g.quad([at(a, r(n as f32)), at(b, r(n as f32)), at(b, r(n as f32 + 1.0)), at(a, r(n as f32 + 1.0))], [alpha(rgb(c), 0.3); 4]);
                }
            }
            s.clouds(5, WHITE, rgb(0xdcd0f0), 0.95);
            s.birds(alpha(rgb(0x4a4a8a), 0.55));
            // Islands adrift, some with a waterfall over the edge.
            for (salt, par, gap, size, haze) in [(20, 0.04, 520.0, 0.62, 0.42), (40, 0.1, 1050.0, 1.2, 0.1)] {
                s.each(par, gap, 420.0, |s, i, x| {
                    let id = i * 9 + salt;
                    let wide = (150.0 + 90.0 * s.r(id, 21)) * size * u;
                    let x = x + gap * 0.4 * u * s.r(id, 22);
                    let y = h * (0.36 + 0.2 * s.r(id, 23)) + 8.0 * u * (time * 0.5 + id as f32).sin();
                    let fog = |c: Rgba| mix(c, low, haze);
                    let (rock, dark, turf) = (fog(rgb(0xb08aa8)), fog(rgb(0x7c5f92)), fog(rgb(0x86cc62)));
                    if s.r(id, 24) < 0.6 {
                        let (fx, fw) = (x + wide * 0.5, 22.0 * size * u);
                        s.g.shade(fx, y, fw, 330.0 * size * u, alpha(WHITE, 0.85), alpha(WHITE, 0.0));
                        for n in 0..5 {
                            let t = (time * 0.5 + n as f32 / 5.0).fract();
                            s.g.round_rect(fx + fw * rand(5, n, 2) * 0.8, y + 250.0 * size * u * t, 2.5 * u, 26.0 * size * u, u, alpha(rgb(0x7ac0f0), 0.7 * (1.0 - t)));
                        }
                    }
                    // Hanging rock, lit on the right.
                    const N: i32 = 8;
                    let edge = |s: &Bg, n: i32| {
                        let t = n as f32 / N as f32 * 2.0 - 1.0;
                        [x + t * wide, y + (1.0 - t.abs().powf(1.5)) * wide * (0.62 + 0.4 * s.r(id * 9 + n, 25))]
                    };
                    for n in 0..N {
                        let (a, b) = (edge(s, n), edge(s, n + 1));
                        let c = mix(dark, rock, n as f32 / (N - 1) as f32);
                        s.g.quad([[a[0], y], [b[0], y], b, a], [mix(c, rock, 0.3), mix(c, rock, 0.3), c, c]);
                    }
                    let thick = 15.0 * size * u;
                    s.g.round_rect(x - wide * 1.04, y - thick * 0.6, wide * 2.08, thick, thick / 2.0, turf);
                    s.g.round_rect(x - wide * 1.0, y - thick * 0.6, wide * 2.0, thick * 0.35, thick * 0.17, mix(turf, WHITE, 0.35));
                    let tint = mix(WHITE, low, haze);
                    if s.r(id, 26) < 0.4 {
                        let k = 0.42 * size * u;
                        s.g.sprite(atlas::WINDMILL, x - wide * 0.3, y - 165.0 * k, k, tint);
                        s.g.at(x - wide * 0.3, y - 212.0 * k, time * 0.7, k, |g| g.sprite(atlas::SAILS, 0.0, 0.0, 1.0, tint));
                    }
                    for n in 0..4 {
                        let tx = x + wide * (0.1 + 0.2 * n as f32) * if n == 3 { -1.1 } else { 1.0 };
                        s.tree(id * 4 + n, tx, y - thick * 0.3, (46.0 + 34.0 * s.r(id * 4 + n, 27)) * size * u, fog(rgb(0x5aa85a)), fog(rgb(0xb0dc70)));
                    }
                });
                s.mist(0.66, 0.16, WHITE, 0.4);
            }
            // The sea of clouds below everything.
            for (at, par, gap, c) in [(0.71, 0.14, 92.0, mix(f2, WHITE, 0.45)), (0.78, 0.25, 130.0, c3)] {
                let y = s.y(at, par);
                s.each(par, gap, 160.0, |s, i, x| {
                    let r = gap * (0.62 + 0.5 * s.r(i, 28)) * u;
                    s.disc(x, y + r * 0.35 + 5.0 * u * (time * 0.4 + i as f32).sin(), r, c);
                    s.disc(x + r * 0.15, y + r * 0.28, r * 0.8, mix(c, WHITE, 0.5));
                });
                s.g.rect(0.0, y + 40.0 * u, w, h, mix(c, WHITE, 0.4));
            }
        }
    }
}

fn aurora(s: &mut Bg) {
    let (u, w, time) = (s.u, s.w, s.eye.time);
    for (n, c) in [rgb(0x5cf0b0), rgb(0x58c8f0), rgb(0xb48cf0)].into_iter().enumerate() {
        let n = n as f32;
        let y = |x: f32| {
            let t = x / (240.0 * u) + n * 1.7;
            (190.0 + n * 48.0 + 42.0 * (t + time * 0.35).sin() + 18.0 * (t * 2.3 - time * 0.5).sin()) * u
        };
        let step = 24.0 * u;
        for i in 0..(w / step) as i32 + 1 {
            let x = i as f32 * step;
            let (a, b) = (y(x), y(x + step));
            // Curtains: each strip reaches up differently.
            let tall = |i: i32| (120.0 + 70.0 * noise(7, i as f32 / 3.0 + time * 0.25, 50 + n as u32)) * u;
            let (clear, lit) = (alpha(c, 0.0), alpha(c, 0.4));
            s.g.quad([[x, a - tall(i)], [x + step, b - tall(i + 1)], [x + step, b], [x, a]], [clear, clear, lit, lit]);
            let end = 22.0 * u;
            s.g.quad([[x, a], [x + step, b], [x + step, b + end], [x, a + end]], [lit, lit, clear, clear]);
        }
    }
}
