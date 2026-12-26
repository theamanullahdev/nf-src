//! Draws the world: sky, hills, ground, pickups, the car and effects.

use crate::atlas;
use crate::backdrop::{self, Eye};
use crate::content::{ART, COLOURS, HEAD, OUTFIT, PAINT, RIMS, WHEELS, still, Landscape, MAGNET, Surface, NITRO, Prop, Scene, VEHICLES, Vehicle, Weather};
use crate::gfx::{Dye, Gfx, Rgba, alpha, mix, rgb};
use crate::sim::{Body, Sim, V, v};
use crate::track::{Kind, STEP, noise, rand};
use crate::water::Water;

pub const WHITE: Rgba = [255; 4];
const OUTLINE: Rgba = rgb(0x2b1418);

pub struct Particle {
    pub p: V,
    pub v: V,
    pub life: f32,
    pub max: f32,
    pub size: f32,
    pub color: Rgba,
    /// A drop falls and stretches along its path; anything else floats as a puff.
    pub drop: bool,
}

pub struct Float {
    pub p: V,
    pub text: String,
    pub age: f32,
    pub color: Rgba,
    pub size: f32,
}

pub struct Camera {
    pub p: V,
    pub zoom: f32,
}

impl Camera {
    pub fn follow(&mut self, s: &Sim, dt: f32) {
        let b = &s.b[0];
        let want = v(b.p.x + (b.v.x * 0.3).clamp(-2.0, 5.0), b.p.y + (b.v.y * 0.1).clamp(-1.5, 1.5));
        let k = 1.0 - (-dt * 7.0).exp();
        self.p.x += (want.x - self.p.x) * k;
        self.p.y += (want.y - self.p.y) * k;
        let speed = (b.v.len() / 16.0).min(1.0);
        // Pull back in long jumps so the landing stays in view.
        let up = ((b.p.y - s.ground - 2.5) / 14.0).clamp(0.0, 0.26);
        self.zoom += (1.0 - 0.24 * speed - up - self.zoom) * (1.0 - (-dt * 1.5).exp());
    }

    pub fn snap(s: &Sim) -> Camera {
        Camera { p: s.b[0].p, zoom: 1.0 }
    }
}

pub struct View {
    cam: V,
    /// Screen pixels per metre.
    pub k: f32,
    w: f32,
    h: f32,
}

impl View {
    pub fn new(g: &Gfx, c: &Camera) -> View {
        View { cam: c.p, k: g.h / 10.5 * c.zoom, w: g.w, h: g.h }
    }

    pub fn at(&self, p: V) -> [f32; 2] {
        [self.w * 0.38 + (p.x - self.cam.x) * self.k, self.h * 0.55 - (p.y - self.cam.y) * self.k]
    }
}

pub fn draw(g: &mut Gfx, s: &mut Sim, view: &View, lead: f32, time: f32, fx: &[Particle], floats: &[Float], water: &Water) {
    backdrop::draw(g, s.track.land, Eye { x: view.cam.x, y: view.cam.y, time });
    let left = view.cam.x - view.w * 0.38 / view.k;
    let right = left + view.w / view.k;
    scenery(g, s, view, left, right, time);
    items(g, s, view, time);
    for o in &s.track.obstacles {
        let [x, y] = view.at(v(o.x, o.y));
        let (sprite, r) = if o.log { (atlas::LOG, 43.0) } else { (atlas::ROCK, 52.0) };
        g.sprite(sprite, x, y, o.r / r * view.k, if o.log { WHITE } else { mix(s.track.land.stone, WHITE, 0.55) });
    }
    rails(g, s, view, left, right);
    shadow(g, s, view);
    let b = &s.b;
    let pose = |b: &Body| (view.at(b.p + b.v * lead), -(b.a + b.w * lead));
    let rig = Rig {
        neck: s.neck * if s.end.is_some() { 1.7 } else { 1.0 },
        sway: s.sway,
        bob: s.bob,
        wind: b[0].v.x,
        time,
        scared: s.scared(),
    };
    if s.active[NITRO] > 0.0 {
        let flick = 0.85 + 0.25 * (time * 47.0).sin() + 0.12 * (time * 83.0).cos();
        let long = flick * (s.active[NITRO] * 4.0).min(1.0);
        let e = s.car.exhaust();
        let ([x, y], a) = pose(&b[0]);
        g.at(x, y, a, view.k / 100.0, |g| {
            g.blob(e.x * 100.0 - 50.0, -e.y * 100.0, 330.0, 200.0, alpha(rgb(0xff8a2a), 0.55));
            g.stretch(atlas::FLAME, e.x * 100.0 - 95.0 * long, -e.y * 100.0, 200.0 * long, 74.0, WHITE);
        });
    }
    if s.active[MAGNET] > 0.0 {
        // Rings closing in on the car.
        let [x, y] = view.at(b[0].p + b[0].v * lead);
        for i in 0..3 {
            let t = (time * 0.9 + i as f32 / 3.0).fract();
            let r = (1.0 - t) * 3.4 * view.k;
            let c = alpha(rgb(0xff6a5a), 0.55 * t * (s.active[MAGNET] * 2.0).min(1.0));
            for n in 0..28 {
                let p = |n: i32, r: f32| {
                    let a = n as f32 * core::f32::consts::TAU / 28.0;
                    [x + a.cos() * r, y + a.sin() * r]
                };
                g.quad([p(n, r), p(n + 1, r), p(n + 1, r - 5.0), p(n, r - 5.0)], [c; 4]);
            }
        }
    }
    vehicle(g, &s.car, view.k / 100.0, pose(&b[0]), [pose(&b[1]), pose(&b[2])], rig, WHITE);
    ground(g, s, view, left, right, time, water);
    for p in fx {
        let [x, y] = view.at(p.p);
        let t = p.life / p.max;
        if p.drop {
            let long = (1.1 + p.v.len() * 0.07).min(1.8);
            let size = p.size * (0.5 + 0.5 * t) * view.k;
            g.at(x, y, -p.v.y.atan2(p.v.x) + core::f32::consts::PI, 1.0, |g| g.stretch(atlas::DROP, 0.0, 0.0, size * long, size, alpha(p.color, t * 3.0)));
            continue;
        }
        g.sprite(atlas::SOFT, x, y, p.size * (1.6 - 0.6 * t) * view.k / 48.0, alpha(p.color, t));
    }
    weather(g, s.track.land, view, time);
    let (w, h) = (g.w, g.h);
    let (dark, clear) = (alpha(OUTLINE, 0.3), alpha(OUTLINE, 0.0));
    g.shade(0.0, 0.0, w, h * 0.16, alpha(OUTLINE, 0.16), clear);
    g.quad([[0.0, 0.0], [w * 0.09, 0.0], [w * 0.09, h], [0.0, h]], [dark, clear, clear, dark]);
    g.quad([[w * 0.91, 0.0], [w, 0.0], [w, h], [w * 0.91, h]], [clear, dark, dark, clear]);
    if s.active[NITRO] > 0.0 {
        // Air rushing past.
        let fade = (s.active[NITRO] * 3.0).min(1.0);
        for i in 0..14 {
            let r = |salt| rand(15, i, salt);
            let long = w * (0.08 + 0.12 * r(1));
            let x = (r(2) * w - time * w * (2.2 + r(3))).rem_euclid(w + long) - long;
            let y = r(4) * h;
            let (near, far) = (alpha(WHITE, 0.32 * fade), alpha(WHITE, 0.0));
            g.quad([[x, y], [x + long, y], [x + long, y + 3.0], [x, y + 3.0]], [near, far, far, near]);
        }
    }
    for f in floats {
        let [x, y] = view.at(f.p + v(0.0, f.age * 1.3));
        g.label(&f.text, x, y, f.size * g.h / 900.0, 0.5, alpha(f.color, (1.4 - f.age) * 3.0));
    }
}

/// The turning blades of a windmill whose foot is at `x, y`.
fn sails(g: &mut Gfx, x: f32, y: f32, k: f32, time: f32, tint: Rgba) {
    g.at(x, y - 212.0 * k, time * 0.8, k, |g| g.sprite(atlas::SAILS, 0.0, 0.0, 1.0, tint));
}

/// Which prop, if any, a roll of 0..1 lands on, and its place in the list.
fn pick(land: &Landscape, roll: f32) -> Option<(usize, &Prop)> {
    let mut slot = (roll * 100.0) as u32;
    for (i, p) in land.props.iter().enumerate() {
        if slot < p.share {
            return Some((i, p));
        }
        slot -= p.share;
    }
    None
}

/// Things drifting through the air, placed by time alone so nothing is stored.
fn weather(g: &mut Gfx, land: &Landscape, view: &View, time: f32) {
    let (w, h) = (g.w, g.h);
    let u = h / 900.0;
    let (count, wind, fall, size) = match land.weather {
        Weather::Clear => return,
        Weather::Leaves => (12, -50.0, 42.0, 9.0),
        Weather::Dust => (26, -260.0, 12.0, 7.0),
        Weather::Snow => (90, -60.0, 95.0, 10.0),
        Weather::Embers => (46, 26.0, -80.0, 8.0),
        Weather::Confetti => (34, -30.0, 60.0, 8.0),
        Weather::Bubbles => (30, 8.0, -70.0, 13.0),
        Weather::Glow => (34, 10.0, -14.0, 8.0),
    };
    for i in 0..count {
        let depth = 0.5 + 0.5 * rand(6, i, 1);
        let sway = (time * (0.8 + depth) + i as f32 * 1.7).sin() * 34.0 * u;
        let x = (rand(6, i, 2) * w + (time * wind * depth - view.cam.x * 60.0 * depth) * u + sway).rem_euclid(w + 40.0) - 20.0;
        let y = (rand(6, i, 3) * h + (time * fall * depth + view.cam.y * 60.0 * depth) * u).rem_euclid(h + 40.0) - 20.0;
        let s = size * depth * u;
        match land.weather {
            Weather::Leaves => {
                let c = mix(land.top[0], rgb(0xf0a030), rand(6, i, 4));
                g.at(x, y, time * (1.0 + depth) + i as f32, 1.0, |g| g.blob(0.0, 0.0, s * 1.9, s * 0.9, c));
            }
            Weather::Dust => g.blob(x, y, s * 7.0, s * 0.8, alpha(land.dust, 0.35 * depth)),
            Weather::Confetti => {
                let c = [rgb(0xffc93a), rgb(0xef4a6a), rgb(0x4ac8e8), rgb(0x8ae07a)][i as usize % 4];
                let flat = (time * 4.0 * depth + i as f32).sin();
                g.at(x, y, time * depth + i as f32, 1.0, |g| g.rect(-s * 0.6, -s * 0.4 * flat, s * 1.2, s * 0.8 * flat.abs() + 1.0, alpha(c, 0.9 * depth)));
            }
            Weather::Bubbles => {
                g.stretch(atlas::DISK, x, y, s, s, alpha(WHITE, 0.2));
                g.stretch(atlas::DISK, x - s * 0.18, y - s * 0.2, s * 0.32, s * 0.32, alpha(WHITE, 0.75));
            }
            Weather::Glow => {
                let c = mix(rgb(0x7ae8ff), rgb(0xd0a0ff), rand(6, i, 4));
                let on = 0.4 + 0.6 * (time * 1.5 + i as f32 * 2.3).sin().max(0.0);
                g.blob(x, y, s * 4.0, s * 4.0, alpha(c, 0.22 * on));
                g.blob(x, y, s, s, alpha(mix(c, WHITE, 0.5), on));
            }
            Weather::Snow => g.blob(x, y, s, s, alpha(WHITE, 0.95 * depth)),
            _ => {
                let c = mix(rgb(0xff5a1c), rgb(0xffd070), rand(6, i, 4));
                g.blob(x, y, s * 2.6, s * 2.6, alpha(c, 0.25));
                g.blob(x, y, s * 0.9, s * 0.9, alpha(c, 0.6 + 0.4 * (time * 9.0 + i as f32).sin()));
            }
        }
    }
}

/// A shadow that stays on the ground and fades as the car climbs.
fn shadow(g: &mut Gfx, s: &mut Sim, view: &View) {
    let p = s.b[0].p;
    let up = (p.y - s.ground - 0.8).max(0.0);
    let half = (s.car.wheels[1].x - s.car.wheels[0].x) * 0.95 * (1.0 + up * 0.05);
    let slope = ((s.track.height(p.x + 0.8) - s.track.height(p.x - 0.8)) / 1.6).atan();
    let [x, y] = view.at(v(p.x, s.ground + 0.03));
    let c = alpha(OUTLINE, 0.55 / (1.0 + up * 0.7));
    g.at(x, y, -slope, view.k, |g| g.blob(0.0, 0.0, half * 2.0, 0.42, c));
}

fn scenery(g: &mut Gfx, s: &mut Sim, view: &View, left: f32, right: f32, time: f32) {
    let seed = s.track.land.seed;
    const GAP: f32 = 1.8;
    // Each stretch of about 42 m keeps to a few kinds of tall scenery, in clumps with open
    // ground between, so it reads as a wood, a farm or a clearing instead of an even mix.
    const ZONE: f32 = 42.0;
    for i in ((left - 4.0) / GAP) as i32 - 1..=((right + 4.0) / GAP) as i32 {
        let wx = i as f32 * GAP + 1.3 * rand(seed, i, 61);
        let Some((n, p)) = pick(s.track.land, rand(seed, i, 60)) else { continue };
        let (sprite, k, sink) = (p.sprite, p.size, p.sink);
        if sprite[3] as f32 * k > 90.0 {
            let zone = (wx / ZONE).floor() as i32;
            let kinds = s.track.land.props.len() as i32;
            let here = (0..3).any(|j| (rand(seed, zone * 3 + j, 63) * kinds as f32) as usize == n);
            if !here && rand(seed, i, 64) > 0.12 || noise(seed, wx / 13.0, 65) < 0.36 {
                continue;
            }
        }
        let k = k * (0.85 + 0.3 * rand(seed, i, 62));
        // Nothing tall right behind the starting spot, where the garage shows the car.
        let blocks = wx.abs() < 4.0 && sprite[3] as f32 * k > 170.0;
        // Asking for the height first makes the patches and bridges here known.
        let y = s.track.height(wx) - sink;
        if blocks || s.track.bridge((wx / STEP) as i32).is_some() || s.track.patch_at(wx).is_some() {
            continue;
        }
        let [x, y] = view.at(v(wx, y));
        let px = k * view.k / 100.0;
        let wide = sprite[2] as f32 * px;
        g.blob(x, y - sink * view.k * 0.8, wide * 1.1, 0.35 * view.k, alpha(OUTLINE, 0.28));
        // Trees lean a little in the wind.
        let tall = sprite[3] as f32 * px;
        let sway = if tall > view.k * 1.4 && s.track.land.props[0].sprite != atlas::ROCK && wide < tall { (time * 1.3 + wx).sin() * 0.012 } else { 0.0 };
        g.at(x, y, sway, 1.0, |g| g.sprite(sprite, 0.0, -tall / 2.0, px, WHITE));
        if sprite == atlas::WINDMILL {
            sails(g, x, y, px, time, WHITE);
        }
    }
    // A signpost every 100 metres.
    for n in ((left - 2.0) / 100.0).ceil().max(1.0) as i32..=((right + 2.0) / 100.0) as i32 {
        let wx = n as f32 * 100.0;
        if s.track.bridge((wx / STEP) as i32).is_some() {
            continue;
        }
        let [x, y] = view.at(v(wx, s.track.height(wx) - 0.1));
        let px = view.k * 1.25 / 100.0;
        g.sprite(atlas::SIGN, x, y - 60.0 * px, px, WHITE);
        g.at(x, y - 83.0 * px, -0.035, px, |g| g.text(&format!("{}", n * 100), 0.0, 0.0, 38.0, 0.5, rgb(0x5a2a18)));
    }
}

fn items(g: &mut Gfx, s: &Sim, view: &View, time: f32) {
    for it in &s.track.items {
        let bob = (time * 3.0 + it.x * 0.7).sin() * 0.06;
        let [x, y] = view.at(v(it.x, it.y + bob));
        let (sprite, k) = match it.kind {
            Kind::Coin => (atlas::COIN, 1.05),
            Kind::Gem => (atlas::GEM, 1.25),
            Kind::Fuel => (atlas::FUEL, 1.2),
        };
        if it.kind != Kind::Coin {
            g.sprite(atlas::SOFT, x, y, view.k * 0.052, alpha(rgb(0xfff4c4), 0.6));
        }
        // Copper, silver, gold, then purple and the big red one.
        let (sprite, k, ink) = match (it.kind, it.value) {
            (Kind::Coin, ..25) => (atlas::COPPER, k, rgb(0x5c2a14)),
            (Kind::Coin, 25..100) => (atlas::SILVER, k * 1.06, rgb(0x34404e)),
            (Kind::Coin, 5000..) => (atlas::JACKPOT, k * 1.75, WHITE),
            (Kind::Coin, 1000..) => (atlas::ROYAL, k * 1.5, WHITE),
            (Kind::Coin, 500..) => (atlas::COIN, k * 1.4, rgb(0x7a4308)),
            (Kind::Coin, _) => (atlas::COIN, k * 1.14, rgb(0x7a4308)),
            _ => (sprite, k, WHITE),
        };
        if it.value >= 1000 {
            g.sprite(atlas::SOFT, x, y, view.k * 0.06, alpha(rgb(0xffd45a), 0.8));
        }
        g.sprite(sprite, x, y, k * view.k / 100.0, WHITE);
        if it.kind == Kind::Coin {
            let size = [0.27, 0.27, 0.2, 0.155][it.value.to_string().len().min(4) - 1];
            g.text(&it.value.to_string(), x, y - 0.01 * view.k, size * k * view.k, 0.5, ink);
        }
    }
}

type Pose = ([f32; 2], f32);

/// How the driver is moving.
#[derive(Clone, Copy, Default)]
pub struct Rig {
    pub neck: f32,
    pub sway: f32,
    pub bob: f32,
    /// Air speed along the car, for the scarf.
    pub wind: f32,
    pub time: f32,
    pub scared: bool,
}

/// Draw a part of the driver by its joint. `mid` is the centre of the sprite seen from there.
fn part(g: &mut Gfx, s: atlas::Sprite, mid: [f32; 2], at: V, a: f32, tint: Rgba) {
    g.at(at.x, at.y, a, 1.0, |g| g.sprite(s, mid[0], mid[1], 1.0 / ART, tint));
}

/// Two bones from `a` towards `b`. Returns both angles and the joint; `bend` picks the side.
fn reach(a: V, b: V, l1: f32, l2: f32, bend: f32) -> (f32, f32, V) {
    let d = b - a;
    let len = d.len().clamp((l1 - l2).abs() + 1.0, l1 + l2 - 0.5);
    let base = d.y.atan2(d.x);
    let a1 = base + bend * ((l1 * l1 + len * len - l2 * l2) / (2.0 * l1 * len)).clamp(-1.0, 1.0).acos();
    let joint = a + v(l1, 0.0).rot(a1);
    let e = b - joint;
    (a1, e.y.atan2(e.x), joint)
}

/// The title screen: the vehicle up close on an endless road, with a flip now and then.
pub fn poster(g: &mut Gfx, c: &Vehicle, land: &'static Landscape, time: f32) {
    const SPEED: f32 = 7.0;
    const EVERY: f32 = 8.0;
    const AIR: f32 = 1.5;
    let (w, h) = (g.w, g.h);
    let long = c.body[2] as f32 / ART / 100.0;
    let k = (h * 0.23).min(w * 0.4 / long).min(h * 0.5 / (c.head().y - c.wheels[0].y + 0.9));
    let x0 = time * SPEED;
    backdrop::draw(g, land, Eye { x: x0, y: 0.0, time });
    let road = |x: f32| 0.2 * (x * 0.35).sin() + 0.09 * (x * 0.83 + 1.0).sin();
    let level = road(x0) * 0.6;
    let at = |p: V| [w * 0.71 + (p.x - x0) * k, h * 0.8 - (p.y - level) * k];

    // Small things along the road, behind the vehicle.
    let (left, right) = (x0 - w * 0.71 / k, x0 + w * 0.29 / k);
    for i in (left / 1.3) as i32 - 2..=(right / 1.3) as i32 + 2 {
        let Some((_, p)) = pick(land, rand(land.seed, i, 60)) else { continue };
        let tall = p.sprite[3] as f32 * p.size / 100.0;
        if tall > 1.0 {
            continue;
        }
        let wx = i as f32 * 1.3 + rand(land.seed, i, 61);
        let [x, y] = at(v(wx, road(wx) - p.sink));
        g.sprite(p.sprite, x, y - tall * k / 2.0, p.size * k / 100.0, WHITE);
    }

    // Both wheels stand on the road and the body follows them.
    let (cycle, turn) = ((time + 4.5) % EVERY, core::f32::consts::TAU);
    let mean = (c.wheels[0] + c.wheels[1]) * 0.5;
    let foot = |i: usize| {
        let x = x0 + c.wheels[i].x - mean.x;
        v(x, road(x) + c.wheel_r[i])
    };
    let (d, d0) = (foot(1) - foot(0), c.wheels[1] - c.wheels[0]);
    let tilt = d.y.atan2(d.x) - d0.y.atan2(d0.x);
    let mut mid = (foot(0) + foot(1)) * 0.5 - mean.rot(tilt);
    let (mut a, mut dip) = (tilt, 0.012 * (time * 9.0).sin());
    let flying = cycle < AIR;
    if flying {
        let s = cycle / AIR;
        mid.y += 5.8 * s * (1.0 - s);
        a += turn * s * s * (3.0 - 2.0 * s);
    } else {
        let t = cycle - AIR;
        dip -= 0.16 * (-t * 4.5).exp() * (t * 13.0).sin();
    }
    let body = mid + v(0.0, dip);
    let height = (mid.y - road(x0) - 0.5).max(0.0);
    let [sx, sy] = at(v(x0, road(x0) - 0.04));

    // The road, in the same layers as while driving.
    let [lit, grass, shade, under] = land.top;
    let [soil, deep, dark] = land.soil;
    let bands = [(0.03, OUTLINE, OUTLINE), (0.045, lit, lit), (0.17, grass, shade), (0.025, under, under), (0.5, soil, mix(soil, deep, 0.5)), (2.0, mix(soil, deep, 0.5), dark)];
    const STEP: f32 = 0.25;
    let ground = |g: &mut Gfx| {
        for i in (left / STEP).floor() as i32..=(right / STEP).ceil() as i32 {
            let (p, q) = (at(v(i as f32 * STEP, road(i as f32 * STEP))), at(v((i + 1) as f32 * STEP, road((i + 1) as f32 * STEP))));
            let (mut ya, mut yb) = (p[1], q[1]);
            for (size, top, low) in bands {
                let (na, nb) = (ya + size * k, yb + size * k);
                g.quad([[p[0], ya], [q[0], yb], [q[0], nb], [p[0], na]], [top, top, low, low]);
                (ya, yb) = (na, nb);
            }
            let size = (0.03 + 0.07 * rand(9, i, 50)) * k;
            let speck = if i % 3 == 0 { alpha(mix(soil, WHITE, 0.4), 0.55) } else { alpha(dark, 0.45) };
            g.round_rect(p[0], p[1] + (0.36 + 0.6 * rand(9, i, 40)) * k, size * 1.4, size, size / 2.0, speck);
            if land.grassy {
                let size = (0.34 + 0.12 * rand(9, i, 60)) * k / 100.0;
                g.sprite(atlas::GRASS, p[0], p[1] - 15.0 * size, size, mix(under, OUTLINE, 0.25));
                g.sprite(atlas::GRASS, p[0], p[1] - 10.0 * size, size * 0.92, mix(grass, lit, 0.5 * (i % 2).abs() as f32));
            } else if !land.grassy && rand(9, i, 61) < 0.12 {
                let size = 0.08 + 0.1 * rand(9, i, 62);
                g.sprite(atlas::ROCK, p[0], p[1] - size * 0.2 * k, size * k / 100.0, mix(land.stone, WHITE, 0.3));
            }
        }
    };
    ground(g);
    g.blob(sx, sy + 0.05 * k, long * k * (1.0 - 0.25 * height).max(0.4), 0.3 * k, alpha(OUTLINE, 0.6 - 0.25 * height.min(1.6)));
    // Dust thrown up by the rear wheel, and a burst on landing.
    let kick = if flying { 0.0 } else { 0.4 + 0.6 * (-(cycle - AIR) * 3.0).exp() };
    for i in 0..9 {
        let t = (time * 1.7 + i as f32 / 9.0).fract();
        let x = foot(0).x - 0.2 - 1.7 * t;
        let [px, py] = at(v(x, road(x) + 0.1 + (0.25 + 0.4 * rand(3, i, 1)) * t));
        let size = (0.25 + 0.6 * t) * k;
        g.blob(px, py, size, size * 0.8, alpha(land.dust, kick * 0.7 * (1.0 - t)));
    }
    let wheels = [0, 1].map(|i| (at(if flying { mid + c.wheels[i].rot(a) } else { foot(i) }), x0 / c.wheel_r[i]));
    let rig = Rig {
        neck: 0.05 * (time * 7.0).sin() + if flying { 0.18 * (time * 15.0).sin() } else { 0.0 },
        sway: if flying { -0.25 } else { 0.1 },
        bob: dip,
        wind: 11.0,
        time,
        scared: flying && cycle > 0.35,
    };
    vehicle(g, c, k / 100.0, (at(body), -a), wheels, rig, WHITE);
    weather(g, land, &View::new(g, &Camera { p: v(x0, 0.0), zoom: 1.0 }), time);
}

/// Draw a vehicle with its driver. Poses are screen position and rotation.
fn vehicle(g: &mut Gfx, c: &Vehicle, px: f32, body: Pose, wheels: [Pose; 2], rig: Rig, tint: Rgba) {
    let ([x, y], a) = body;
    let (tilt, look) = (a, c.gains.look);
    // The driver's cap and scarf.
    let team = look[OUTFIT].checked_sub(1).map(|n| COLOURS[n as usize]);
    let far = {
        let d = mix(WHITE, OUTLINE, 0.42);
        [d[0], d[1], d[2], tint[3]]
    };
    // Everything below is in centimetres around the body, y down.
    let hub = wheels.map(|(p, _)| (v(p[0] - x, p[1] - y) * (1.0 / px)).rot(-a));
    let to = |p: [f32; 2]| v(p[0], p[1]);
    let bob = rig.bob * 100.0;
    let (hip, neck, grip) = (to(c.hip), to(c.neck), to(c.hold));
    let riding = c.peg.is_some();
    // Riders move their whole body, drivers are held by the seat.
    let hip = if riding { hip + v(-13.0 * rig.sway, bob * 0.9) } else { hip + v(0.0, bob * 0.4) };
    let rest = to(c.neck) - to(c.hip);
    let spine = rest.rot(-rig.sway * if riding { 0.34 } else { 0.2 });
    let neck = hip + spine + v(0.0, bob * 0.25) + (neck - to(c.hip) - rest);
    let up = spine * (1.0 / spine.len());
    let shoulder = neck - up * 13.0;
    let bones = |g: &mut Gfx, from: V, hand: V, tint: Rgba| {
        let (a1, a2, elbow) = reach(from, hand, 27.0, 31.0, 1.0);
        part(g, atlas::HAND, [17.0, 0.0], elbow, a2, tint);
        part(g, atlas::ARM, [14.0, 0.0], from, a1, tint);
    };
    let leg = |g: &mut Gfx, from: V, foot: V, tint: Rgba| {
        let (a1, a2, knee) = reach(from, foot, 43.0, 47.0, -1.0);
        part(g, atlas::SHIN, [23.0, -7.0], knee, a2, tint);
        part(g, atlas::THIGH, [22.0, 0.0], from, a1, tint);
    };
    let torso = |g: &mut Gfx| {
        let a = spine.x.atan2(-spine.y);
        g.at(hip.x, hip.y, a, spine.len() / 58.0, |g| g.sprite(atlas::TORSO, 0.0, -30.0, 1.0 / ART, tint));
    };
    let head = |g: &mut Gfx| {
        // A scarf streaming behind, livelier the faster it goes: one ribbon along a smooth curve.
        const N: usize = 18;
        let drive = (rig.wind / 12.0).clamp(0.0, 1.0);
        // In a car it is shorter and lies over the seat, or it would hang out underneath.
        let (long, hang) = if riding { (5.2, 1.25) } else { (3.7, 0.6) };
        let mut spine = [neck + v(-7.0, 2.0); N + 1];
        for i in 0..N {
            let n = i as f32 / N as f32;
            let flap = (rig.time * (7.0 + 9.0 * drive) - n * 7.0).sin() * (0.08 + 0.5 * n) * (0.4 + drive);
            // Hangs down when still, blows back when moving. Never through the driver.
            let a = core::f32::consts::PI - hang * (1.0 - drive) + flap - rig.neck * 0.8;
            spine[i + 1] = spine[i] + v(long, 0.0).rot(a);
        }
        // Neighbouring pieces share their edges, so there is nothing to see between them.
        let side: [V; N + 1] = core::array::from_fn(|i| {
            let d = spine[(i + 1).min(N)] - spine[i.saturating_sub(1)];
            v(-d.y, d.x) * (1.0 / d.len().max(0.01))
        });
        let fade = tint[3] as f32 / 255.0;
        let edge = |i: usize, w: f32, end: f32| {
            let half = 3.8 + 3.4 * i as f32 / N as f32 + w;
            let along = v(side[i].y, -side[i].x) * if i == N { end } else { 0.0 };
            [spine[i] + along - side[i] * half, spine[i] + along + side[i] * half].map(|p| [p.x, p.y])
        };
        for i in 0..N {
            let ([a, b], [d, c]) = (edge(i, 1.7, 1.7), edge(i + 1, 1.7, 1.7));
            g.quad([a, d, c, b], [alpha(OUTLINE, fade); 4]);
        }
        for i in 0..N {
            let ([a, b], [d, c]) = (edge(i, 0.0, 0.0), edge(i + 1, 0.0, 0.0));
            let (lit, dim) = if (13..15).contains(&i) { (0xfff2d4, 0xe2cda4) } else { (0xe8434a, 0xb3252e) };
            let (lit, dim) = match team {
                Some(c) if lit == 0xe8434a => (mix(c, WHITE, 0.08), mix(c, OUTLINE, 0.25)),
                _ => (rgb(lit), rgb(dim)),
            };
            let (lit, dim) = (alpha(lit, fade), alpha(dim, fade));
            g.quad([a, d, c, b], [lit, lit, dim, dim]);
        }
        let cap = team.map_or(Dye::None, |c| Dye::Paint(rgb(0xd0353a), c, 0.42));
        let face = if rig.scared { atlas::YELL } else { atlas::HEAD };
        g.at(neck.x, neck.y + 5.0, rig.neck, HEAD, |g| g.dyed(cap, |g| g.sprite(face, 14.0, -54.0, 1.0 / ART, tint)));
    };
    let links = |g: &mut Gfx| {
        for l in c.links {
            let (from, end) = (to(l.from), hub[l.wheel]);
            let d = end - from;
            let [_, _, w, h] = l.sprite.map(|n| n as f32 / 1.3);
            g.at(from.x + d.x / 2.0, from.y + d.y / 2.0, d.y.atan2(d.x), 1.0, |g| g.stretch(l.sprite, 0.0, 0.0, d.len() * w / 100.0, h, tint));
        }
    };
    let wheel = |g: &mut Gfx| {
        for (i, ([x, y], a)) in wheels.into_iter().enumerate() {
            let s = c.wheel[i];
            if still(s) {
                let bob = if s == atlas::PAD { 2.0 * (rig.time * 5.0 + i as f32 * 2.0).sin() } else { 0.0 };
                // The middle of these pictures is not where the hub is.
                let at = if s == atlas::SKI { [10.0, -4.0] } else if s == atlas::PAD { [0.0, 5.0 + bob] } else { [0.0, 1.0] };
                g.at(x, y, tilt, px, |g| g.sprite(s, at[0], at[1], 1.0 / 1.4, tint));
                continue;
            }
            let s = if look[RIMS] > 0 { WHEELS[look[RIMS] as usize - 1] } else { s };
            g.at(x, y, a, px, |g| g.sprite(s, 0.0, 0.0, c.wheel_r[i] * 200.0 / (s[2] as f32 * 48.0 / 49.0), tint));
        }
    };
    let body = |g: &mut Gfx| {
        let dye = match look[PAINT] {
            0 if c.gains.gold => Dye::Gold,
            0 => Dye::None,
            n => Dye::Paint(c.coat, COLOURS[n as usize - 1], 0.12),
        };
        g.dyed(dye, |g| g.sprite(c.body, c.body_at[0], c.body_at[1], 1.0 / ART, tint));
    };
    if let Some(peg) = c.peg {
        let peg = to(peg);
        wheel(g);
        g.at(x, y, a, px, |g| {
            leg(g, hip + v(3.0, 0.0), peg + v(7.0, -1.0), far);
            bones(g, shoulder + v(4.0, 0.0), grip + v(5.0, -2.0), far);
            links(g);
            body(g);
            torso(g);
            leg(g, hip, peg, tint);
            head(g);
            bones(g, shoulder, grip, tint);
        });
    } else {
        g.at(x, y, a, px, |g| {
            links(g);
            bones(g, shoulder + v(4.0, 0.0), grip + v(2.0, -7.0), far);
            torso(g);
            head(g);
            g.at(grip.x, grip.y, 0.12 * rig.sway, 1.0, |g| g.sprite(atlas::STEER, 0.0, 0.0, 1.0 / ART, tint));
            bones(g, shoulder, grip + v(-1.0, 5.0), tint);
            body(g);
        });
        wheel(g);
    }
}

/// A picture of a landscape for its shop card: the real thing, seen from the start.
pub fn postcard(g: &mut Gfx, land: &'static Landscape) {
    let mut s = Sim::new(VEHICLES[0].clone(), land);
    let zoom = 0.95;
    let x = 13.0;
    let y = s.track.height(x) + 0.2 * 10.5 / zoom;
    let view = View::new(g, &Camera { p: v(x, y), zoom });
    backdrop::draw(g, land, Eye { x: 4.0, y: 0.0, time: 2.0 });
    let left = view.cam.x - view.w * 0.38 / view.k;
    let right = left + view.w / view.k;
    scenery(g, &mut s, &view, left, right, 0.0);
    rails(g, &mut s, &view, left, right);
    ground(g, &mut s, &view, left, right, 0.0, &Water::default());
}

/// A vehicle on a coloured stage, for the shop. Fills a w x h box around the origin.
pub fn showcase(g: &mut Gfx, c: &Vehicle, color: Rgba, w: f32, h: f32, time: f32) {
    let (x0, y0) = (-w / 2.0, -h / 2.0);
    let floor = y0 + h * 0.84;
    g.shade(x0, y0, w, h, mix(color, WHITE, 0.45), color);
    // Broad beams fanning out behind the vehicle, cut to the box.
    let beam = alpha(WHITE, 0.16);
    for i in -3..=3 {
        let x = |t: f32| (t * w * 0.17).clamp(x0, -x0);
        let i = i as f32 * 2.0 + 0.5 * (time * 0.25).sin();
        g.quad([[x(i * 1.35 - 0.8), y0], [x(i * 1.35 + 0.8), y0], [x(i * 0.12 + 0.07), floor], [x(i * 0.12 - 0.07), floor]], [beam; 4]);
    }
    g.shade(x0, floor, w, y0 + h - floor, mix(color, OUTLINE, 0.45), mix(color, OUTLINE, 0.6));
    g.rect(x0, floor, w, h * 0.012, alpha(WHITE, 0.45));
    // Fit the whole vehicle, driver included.
    let feet = c.wheels[0].y - c.wheel_r[0];
    let tall = c.head().y + 0.5 - feet;
    let px = (h * 0.74 / (tall * 100.0)).min(w * 0.84 * ART / c.body[2] as f32).min(h / 290.0);
    let stand = floor + h * 0.05;
    let spot = |p: V| [(p.x * 100.0 - c.body_at[0]) * px, stand - (p.y - feet) * 100.0 * px];
    g.blob(0.0, stand, c.body[2] as f32 / ART * px * 1.1, h * 0.1, alpha(OUTLINE, 0.75));
    let bounce = (time * 5.0).sin() * 0.01;
    vehicle(g, c, px, (spot(v(0.0, bounce)), 0.0), c.wheels.map(|p| (spot(p), 0.0)), Rig { neck: bounce * 3.0, bob: bounce * 0.6, time, wind: 5.0, ..Rig::default() }, WHITE);
}

/// A line of even thickness with a dark edge.
fn rope(g: &mut Gfx, a: [f32; 2], b: [f32; 2], w: f32, c: Rgba) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx.hypot(dy).max(0.01);
    for (w, c) in [(w * 1.9, OUTLINE), (w, c)] {
        let (nx, ny) = (-dy / len * w / 2.0, dx / len * w / 2.0);
        g.quad([[a[0] - nx, a[1] - ny], [b[0] - nx, b[1] - ny], [b[0] + nx, b[1] + ny], [a[0] + nx, a[1] + ny]], [c; 4]);
    }
}

/// The rope railing behind the car on every bridge in view.
fn rails(g: &mut Gfx, s: &mut Sim, view: &View, left: f32, right: f32) {
    let (i0, i1) = ((left / STEP) as i32 - 2, (right / STEP) as i32 + 2);
    let spans: Vec<(i32, i32)> = s.track.bridges.iter().filter(|b| b.from < i1 && b.to > i0).map(|b| (b.from, b.to)).collect();
    let k = view.k;
    for (from, to) in spans {
        let top = |s: &mut Sim, i: i32| {
            let t = (i - from) as f32 / (to - from) as f32;
            view.at(v(i as f32 * STEP, s.track.point(i) + 1.35 - 2.4 * t * (1.0 - t)))
        };
        for i in from.max(i0)..to.min(i1) {
            let (a, b) = (top(s, i), top(s, i + 1));
            if (i - from) % 3 == 0 && i > from {
                let foot = view.at(v(i as f32 * STEP, s.track.point(i)));
                rope(g, a, foot, 0.035 * k, rgb(0xc9a86a));
            }
            rope(g, a, b, 0.07 * k, rgb(0xe9cf96));
        }
        for i in [from, to] {
            let [x, y] = view.at(v(i as f32 * STEP, s.track.point(i)));
            g.sprite(atlas::POST, x, y - 0.6 * k, k / 100.0, WHITE);
        }
    }
}

fn ground(g: &mut Gfx, s: &mut Sim, view: &View, left: f32, right: f32, time: f32, water: &Water) {
    let k = view.k;
    let land = s.track.land;
    let [lit, grass, _, under] = land.top;
    let [soil, deep, dark] = land.soil;
    let (i0, i1) = ((left / STEP).floor() as i32, (right / STEP).ceil() as i32);
    // Layers from the surface down: thickness in metres, colour at the top and bottom.
    let bands = |[lit, grass, shade, under]: [Rgba; 4]| [
        (0.07, OUTLINE, OUTLINE),
        (0.09, lit, lit),
        (0.26, grass, shade),
        (0.05, under, under),
        (1.3, soil, soil),
        (2.6, mix(soil, deep, 0.35), deep),
        (5.0, deep, dark),
    ];
    for i in i0..i1 {
        let patch = s.track.patch(i).map(|p| (p.surface, p.level));
        // Other ground has its own colours, so you can see it coming.
        let top = match patch.map(|p| p.0) {
            Some(Surface::Road) => [if i % 6 < 3 { rgb(0xffd45a) } else { rgb(0x8a8c98) }, rgb(0x50525e), rgb(0x3a3c46), rgb(0x24252c)],
            Some(Surface::Mud) => [rgb(0x9a6a44), rgb(0x5c3a24), rgb(0x46291a), rgb(0x2c1810)],
            Some(Surface::Ice) => [WHITE, rgb(0xa6e2f8), rgb(0x6fb8e0), rgb(0x3f82b4)],
            Some(Surface::Sand) => [mix(land.top[0], WHITE, 0.3), mix(land.top[1], rgb(0x9a6434), 0.35), mix(land.top[2], rgb(0x7a4a28), 0.4), under],
            Some(Surface::Water) => [mix(soil, WHITE, 0.25), soil, soil, under],
            _ => land.top,
        };
        let gorge = s.track.bridge(i).map(|b| b.floor);
        let a = view.at(v(i as f32 * STEP, s.track.soil(i)));
        let b = view.at(v((i + 1) as f32 * STEP, s.track.soil(i + 1)));
        let (mut ya, mut yb) = (a[1] - 0.03 * k, b[1] - 0.03 * k);
        for (n, (size, top, bottom)) in bands(top).into_iter().enumerate() {
            // The grass edge and the soil line wander a little.
            let wave = |i: i32| if n == 2 || n == 4 { size * (0.75 + 0.5 * rand(9, i, n as u32)) } else { size } * k;
            let (na, nb) = (ya + wave(i), yb + wave(i + 1));
            g.quad([[a[0], ya], [b[0], yb], [b[0], nb], [a[0], na]], [top, top, bottom, bottom]);
            (ya, yb) = (na, nb);
        }
        if ya.min(yb) < g.h {
            g.quad([[a[0], ya], [b[0], yb], [b[0], g.h.max(yb)], [a[0], g.h.max(ya)]], [dark; 4]);
        }
        // Lighter seams running through the soil.
        for (n, depth) in [1.15, 2.3, 3.5].into_iter().enumerate() {
            let y = |i: i32, p: f32| p + (depth + 0.22 * noise(9, i as f32 / 7.0, 70 + n as u32)) * k;
            let thick = (0.05 + 0.05 * rand(9, i / 5, 75 + n as u32)) * k;
            let c = alpha(mix(soil, WHITE, 0.35), 0.3);
            g.quad([[a[0], y(i, a[1])], [b[0], y(i + 1, b[1])], [b[0], y(i + 1, b[1]) + thick], [a[0], y(i, a[1]) + thick]], [c; 4]);
        }
        // Pebbles and specks.
        for n in 0..3 {
            let (r, d) = (rand(9, i, 30 + n), rand(9, i, 40 + n));
            let size = (0.05 + 0.1 * rand(9, i, 50 + n)) * k;
            let c = if n == 0 { alpha(mix(soil, WHITE, 0.4), 0.55) } else { alpha(dark, 0.4) };
            g.round_rect(a[0] + r * STEP * k, a[1] + (0.6 + 4.2 * d) * k, size * 1.4, size, size / 2.0, c);
        }
        let roll = rand(9, i, 8);
        if roll < 0.13 {
            let depth = 1.0 + 3.2 * rand(9, i, 7);
            let what = land.buried[(roll / 0.13 * land.buried.len() as f32) as usize];
            let size = if what == atlas::ROCK { 0.3 + 0.35 * rand(9, i, 6) } else { 0.62 };
            let tint = if what == atlas::ROCK { land.stone } else { mix(soil, WHITE, 0.72) };
            let turn = (rand(9, i, 5) - 0.5) * 1.6;
            g.at(a[0], a[1] + depth * k, turn, size * k / 100.0, |g| g.sprite(what, 0.0, 0.0, 1.0, tint));
        }
        if let Some(floor) = gorge {
            // A stream, or mist where there is no water, along the bottom.
            let wet = matches!(land.scene, Scene::Alps | Scene::Mesas | Scene::Sea | Scene::Bayou | Scene::Falls | Scene::Sweets | Scene::Park | Scene::Cave);
            let c = if wet { rgb(0x4fb4de) } else { land.sky[2] };
            let y = |i: i32| view.at(v(0.0, floor + 0.95 + 0.05 * (i as f32 * 0.9 + time * 2.2).sin()))[1];
            let (ya, yb) = (y(i), y(i + 1));
            if ya < a[1] || yb < b[1] {
                let (na, nb) = (a[1].max(ya), b[1].max(yb));
                g.quad([[a[0], ya], [b[0], yb], [b[0], nb], [a[0], na]], [alpha(c, 0.8), alpha(c, 0.8), alpha(mix(c, OUTLINE, 0.35), 0.9), alpha(mix(c, OUTLINE, 0.35), 0.9)]);
                g.quad([[a[0], ya], [b[0], yb], [b[0], yb + 0.05 * k], [a[0], ya + 0.05 * k]], [alpha(WHITE, 0.7); 4]);
            }
            // The plank above, tilted with the deck.
            let a = view.at(v(i as f32 * STEP, s.track.point(i)));
            let b = view.at(v((i + 1) as f32 * STEP, s.track.point(i + 1)));
            rope(g, [a[0], a[1] + 0.17 * k], [b[0], b[1] + 0.17 * k], 0.06 * k, rgb(0xb98f55));
            let shade = 0.82 + 0.18 * rand(9, i, 90);
            g.at((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0 + 0.06 * k, (b[1] - a[1]).atan2(b[0] - a[0]), k / 100.0, |g| {
                g.stretch(atlas::PLANK, 0.0, 0.0, 55.0, 25.0, mix(OUTLINE, WHITE, shade));
            });
            continue;
        }
        if let Some((surface, level)) = patch {
            if surface == Surface::Water {
                const N: i32 = 4;
                let light = mix(rgb(0x7ad4f0), land.sky[1], 0.22);
                let (clear, deep) = (alpha(light, 0.5), alpha(mix(rgb(0x1f6aa8), land.sky[0], 0.2), 0.84));
                // Gentle swell, with the waves the wheels made on top.
                let top = |n: i32| {
                    let x = (i as f32 + n as f32 / N as f32) * STEP;
                    let (h, lively) = water.at(x);
                    let swell = 0.028 * (x * 1.9 + time * 2.1).sin() + 0.014 * (x * 4.3 - time * 3.2).sin();
                    (view.at(v(x, level + swell + h)), lively)
                };
                for n in 0..N {
                    let (([x0, y0], l0), ([x1, y1], l1)) = (top(n), top(n + 1));
                    let bed = |n: i32| a[1] + (b[1] - a[1]) * n as f32 / N as f32;
                    let (b0, b1) = (bed(n), bed(n + 1));
                    if y0 >= b0 && y1 >= b1 {
                        continue;
                    }
                    let (b0, b1) = (b0.max(y0), b1.max(y1));
                    // Lit from above, darker with depth.
                    let mid = |y: f32, b: f32| y + (b - y).min(0.22 * k);
                    let (m0, m1) = (mid(y0, b0), mid(y1, b1));
                    let half = mix(clear, deep, 0.55);
                    g.quad([[x0, y0], [x1, y1], [x1, m1], [x0, m0]], [clear, clear, half, half]);
                    g.quad([[x0, m0], [x1, m1], [x1, b1], [x0, b0]], [half, half, deep, deep]);
                    // A thin bright line that breaks into foam where the water is stirred.
                    let foam = |l: f32| (0.03 + 0.045 * (l / 2.0).min(1.0)) * k;
                    let c = |l: f32| alpha(WHITE, 0.62 + 0.38 * l.min(1.0));
                    g.quad([[x0, y0 - foam(l0) * 0.4], [x1, y1 - foam(l1) * 0.4], [x1, y1 + foam(l1)], [x0, y0 + foam(l0)]], [c(l0), c(l1), c(l1), c(l0)]);
                }
                // Glints drifting below the surface.
                let shine = (time * 1.1 + rand(9, i, 64) * 6.3).sin();
                if shine > 0.2 && i % 2 == 0 {
                    let ([x, y], _) = top(1);
                    let y = y + (0.1 + 0.16 * rand(9, i, 65)) * k;
                    if y < a[1].min(b[1]) - 0.06 * k {
                        g.round_rect(x, y, 0.34 * k * shine, 0.03 * k, 0.015 * k, alpha(WHITE, 0.5 * shine));
                    }
                }
            } else if surface == Surface::Mud && i % 2 == 0 {
                // Bubbles that swell and pop.
                let t = (time * 0.6 + rand(9, i, 63) * 5.0).fract();
                let r = 0.13 * t.sqrt() * k;
                g.blob(a[0], a[1], 2.6 * r, 1.6 * r, alpha(rgb(0xc08a5c), 1.0 - t * t));
            }
            continue;
        }
        // Turf hanging over the edge, or loose stones where nothing grows.
        if land.grassy {
            let a_ = (a[1] - b[1]).atan2(b[0] - a[0]);
            let px = k / 100.0;
            g.at((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, -a_, px, |g| {
                let size = 0.5 + 0.1 * rand(9, i, 60);
                g.sprite(atlas::GRASS, 0.0, -34.0 * size / 2.0 - 1.0, size, mix(under, OUTLINE, 0.25));
                g.sprite(atlas::GRASS, 4.0, -34.0 * size / 2.0 + 5.0, size * 0.92, if i % 2 == 0 { grass } else { mix(grass, lit, 0.5) });
            });
        } else if rand(9, i, 61) < 0.3 {
            let size = 0.1 + 0.12 * rand(9, i, 62);
            g.sprite(atlas::ROCK, a[0], a[1] - size * 0.2 * k, size * k / 100.0, mix(land.stone, WHITE, 0.3));
        }
    }
}
