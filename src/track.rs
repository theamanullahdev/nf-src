//! The landscape: an endless track computed from a fixed seed, so it is the same every time.

use crate::content::{Hurdle, Landscape, Surface};

/// Distance between terrain points, in metres.
pub const STEP: f32 = 0.5;
const HURDLE_CELL: f32 = 95.0;
/// Metres between neighbouring coins.
const COIN_GAP: f32 = 1.15;
const ITEM_CELL: f32 = 18.0;

pub const COINS: [u32; 7] = [5, 25, 50, 100, 500, 1000, 5000];

/// The best coin in a row at `x`; the row climbs up to it. Each further step takes about twice the distance,
/// and luck moves it a little either way.
fn tier(x: f32, luck: f32) -> usize {
    let far = (1.0 + x / 120.0).log2();
    let shift = match luck {
        ..0.25 => -1.0,
        0.25..0.7 => 0.0,
        0.7..0.92 => 1.0,
        _ => 2.0,
    };
    (far + shift).clamp(1.0, 5.0) as usize
}

/// Integer hash mapped to 0..1. `salt` separates independent uses.
pub fn rand(seed: u32, i: i32, salt: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9E37_79B1) ^ seed.wrapping_mul(0x85EB_CA77) ^ salt.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1 << 24) as f32
}

/// Smooth 1D value noise in -1..1.
pub fn noise(seed: u32, x: f32, salt: u32) -> f32 {
    let i = x.floor();
    let t = x - i;
    let t = t * t * (3.0 - 2.0 * t);
    let a = rand(seed, i as i32, salt);
    let b = rand(seed, i as i32 + 1, salt);
    (a + (b - a) * t) * 2.0 - 1.0
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Coin,
    Gem,
    Fuel,
}

#[derive(Clone, Copy)]
pub struct Item {
    pub kind: Kind,
    pub x: f32,
    pub y: f32,
    pub value: u32,
}

/// A round obstacle half buried in the ground.
#[derive(Clone, Copy)]
pub struct Obstacle {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub log: bool,
}

/// A hanging wooden bridge over a gorge. Its planks are terrain points that swing under load.
pub struct Bridge {
    /// First and last terrain point.
    pub from: i32,
    pub to: i32,
    /// Bottom of the gorge.
    pub floor: f32,
    rest: Vec<f32>,
    /// Offset, speed and load of each plank.
    swing: Vec<[f32; 3]>,
    moving: bool,
}

impl Bridge {
    pub fn has(&self, i: i32) -> bool {
        (self.from..self.to).contains(&i)
    }
}

/// A stretch of mud, water, road, sand or ice.
pub struct Patch {
    pub from: i32,
    pub to: i32,
    pub surface: Surface,
    /// Top of the water.
    pub level: f32,
}

pub struct Track {
    pub patches: Vec<Patch>,
    /// Where the last bridge or patch ended, and how high.
    bank: (i32, f32),
    pub bridges: Vec<Bridge>,
    pub land: &'static Landscape,
    points: Vec<f32>,
    pub items: Vec<Item>,
    pub obstacles: Vec<Obstacle>,
    next_item: i32,
    next_hurdle: i32,
    next_fuel: f32,
    fuel_gap: f32,
}

impl Track {
    pub fn new(land: &'static Landscape) -> Track {
        Track {
            land,
            patches: Vec::new(),
            bank: (-100, 0.0),
            points: Vec::new(),
            bridges: Vec::new(),
            items: Vec::new(),
            obstacles: Vec::new(),
            next_item: 1,
            next_hurdle: 1,
            next_fuel: 80.0,
            fuel_gap: 95.0,
        }
    }

    /// Which hurdle, if any, lives in a cell, and where it starts.
    fn hurdle(&self, cell: i32) -> (Hurdle, f32) {
        if cell < 0 {
            return (Hurdle::None, 0.0);
        }
        let roll = rand(self.land.seed, cell, 22);
        // The first few cells show everything this landscape has to offer.
        let early = matches!(cell, 0 | 2 | 4);
        if early || (cell > 1 && roll > 0.62) {
            let surface = self.land.patches[if early { cell as usize / 2 } else { (rand(self.land.seed, cell, 25) * 3.0) as usize }];
            let start = cell as f32 * HURDLE_CELL;
            let first = if cell == 0 { 40.0 } else { 14.0 };
            // Water and mud gather in the lowest spot around.
            let low = matches!(surface, Surface::Water | Surface::Mud);
            let at = (0..if low { 7 } else { 1 }).map(|i| start + first + i as f32 * 4.0).min_by(|a, b| self.hills(*a).total_cmp(&self.hills(*b)));
            return (Hurdle::Patch(surface), at.unwrap_or(start));
        }
        if cell == 1 || roll < 0.28 {
            return (Hurdle::Bridge, (cell as f32 + 0.15 + 0.28 * rand(self.land.seed, cell, 21)) * HURDLE_CELL);
        }
        let kind = self.land.hurdles[(rand(self.land.seed, cell, 20) * 4.0) as usize];
        let x = (cell as f32 + 0.15 + 0.5 * rand(self.land.seed, cell, 21)) * HURDLE_CELL;
        (kind, x)
    }

    /// The shape of the land by itself.
    fn hills(&self, x: f32) -> f32 {
        let s = self.land.seed;
        // Difficulty climbs quickly over the first kilometre, then never quite stops.
        let hard = (x / 900.0).clamp(0.0, 1.0) + ((x - 900.0) / 6000.0).clamp(0.0, 0.8);
        let ease = ((x - 5.0) / 30.0).clamp(0.0, 1.0);
        let size = self.land.hills.map(|(start, grow)| start + grow * hard);
        // Ridged noise gives the short hills sharp crests that throw the car.
        let crest = 1.0 - 2.0 * noise(s, x / 21.0, 2).abs().powf(0.8);
        let mut h = size[0] * noise(s, x / 31.0, 1) + size[1] * crest + size[2] * noise(s, x / 5.0, 3);
        h *= ease * ease;
        h
    }

    /// The hills with their hurdles, before climbs are capped.
    fn raw(&self, x: f32) -> f32 {
        let mut h = self.hills(x);
        if x < -7.0 {
            let d = -7.0 - x;
            h += d * d * 0.9; // the slope that closes off the start
        }
        let (kind, at) = self.hurdle((x / HURDLE_CELL).floor() as i32);
        let d = x - at;
        match kind {
            Hurdle::Ramp if (0.0..9.0).contains(&d) => h += 1.7 * (d / 9.0) * (d / 9.0),
            Hurdle::Ramp if (9.0..12.0).contains(&d) => h += 1.7 * (1.0 - (d - 9.0) / 3.0),
            Hurdle::Cliff if (0.0..16.0).contains(&d) => h += 1.5 * (1.0 - (d / 16.0 * core::f32::consts::PI).cos()),
            Hurdle::Cliff if (16.0..18.5).contains(&d) => h += 3.0 * (1.0 - (d - 16.0) / 2.5),
            Hurdle::Crater if (0.0..18.0).contains(&d) => {
                let t = (d - 9.0) / 9.0;
                // A raised rim around a bowl.
                h += if t.abs() > 0.75 { (1.0 - t.abs()) * 3.2 } else { 0.8 - 2.4 * (1.0 - t * t / 0.5625) };
            }
            Hurdle::Bumps if (0.0..18.0).contains(&d) => {
                let fade = (d.min(18.0 - d) / 3.0).min(1.0);
                h += 0.2 * fade * (d * core::f32::consts::TAU / 3.0).sin();
            }
            _ => {}
        }
        h
    }

    /// Height of a terrain point. Climbs are capped, so every hill can be beaten with a good
    /// run-up: the cap follows the grip of the ground and rises over the first 900 m.
    pub fn point(&mut self, i: i32) -> f32 {
        if i < 0 {
            return self.raw(i as f32 * STEP);
        }
        while self.points.len() <= i as usize {
            let n = self.points.len() as i32;
            let x = n as f32 * STEP;
            let cell = (x / HURDLE_CELL).floor() as i32;
            let (kind, at) = self.hurdle(cell);
            if n == (at / STEP) as i32 {
                match kind {
                    Hurdle::Bridge => self.build(cell),
                    Hurdle::Patch(surface) => self.lay(cell, surface),
                    _ => {}
                }
                if self.points.len() as i32 > n {
                    self.bank = (self.points.len() as i32 - 1, self.points[self.points.len() - 1]);
                    continue;
                }
            }
            let climb = (0.62 + 0.24 * (x / 900.0).min(1.0)) * self.land.grip.min(1.05) * STEP;
            let mut y = self.raw(x);
            if self.bank.0 >= 0 {
                // Ease from the far bank back into the hills.
                let (to, end) = self.bank;
                let t = ((n - to) as f32 * STEP / 14.0).min(1.0);
                y = end + (y - end) * t * t * (3.0 - 2.0 * t);
            }
            let y = y.min(self.points.last().map_or(f32::MAX, |y| y + climb));
            self.points.push(y);
        }
        self.points[i as usize]
    }

    /// Make a stretch of other ground, all its points at once.
    fn lay(&mut self, cell: i32, surface: Surface) {
        let from = self.points.len() as i32;
        let r = rand(self.land.seed, cell, 26);
        // Lengths in terrain points, two to the metre.
        let (short, long, steep) = match surface {
            Surface::Road => (80.0, 98.0, 0.2),
            Surface::Ice => (52.0, 72.0, 0.18),
            Surface::Sand => (40.0, 60.0, 0.15),
            Surface::Mud => (30.0, 44.0, 0.08),
            _ => (34.0, 44.0, 0.0),
        };
        let count = (short + (long - short) * r) as i32;
        let start = self.points[from as usize - 1];
        let reach = steep * count as f32 * STEP;
        let end = self.raw((from + count) as f32 * STEP).clamp(start - reach, start + reach);
        for i in 0..=count {
            let t = i as f32 / count as f32;
            let x = i as f32 * STEP;
            // 0 at the edges, 1 a few metres in.
            let deep = (x.min(count as f32 * STEP - x) / 5.0).min(1.0);
            let deep = deep * deep * (3.0 - 2.0 * deep);
            let rough = noise(self.land.seed, x / 1.6, 27);
            let dip = match surface {
                Surface::Water => 0.95 + 0.08 * rough,
                Surface::Mud => 0.3 + 0.07 * rough,
                Surface::Sand => 0.08 * rough,
                _ => 0.0,
            };
            self.points.push(start + (end - start) * t * t * (3.0 - 2.0 * t) - dip * deep);
        }
        self.patches.push(Patch { from, to: from + count, surface, level: start - 0.15 });
    }

    /// A level test track covered in one thing.
    #[cfg(test)]
    pub fn flat(&mut self, surface: Surface, y: f32) {
        self.points = vec![y; 400];
        self.bridges.clear();
        let level = y + 0.65;
        self.patches = vec![Patch { from: 4, to: 390, surface, level }];
    }

    /// The patch of other ground at a terrain point, if there is one.
    pub fn patch(&self, i: i32) -> Option<&Patch> {
        self.patches.iter().rev().find(|p| (p.from..p.to).contains(&i))
    }

    /// The patch below `x`.
    pub fn patch_at(&self, x: f32) -> Option<&Patch> {
        self.patch((x / STEP).floor() as i32)
    }

    /// Lay the planks of the bridge in a cell. All its points are made at once.
    fn build(&mut self, cell: i32) {
        let from = self.points.len() as i32;
        let count = 40 + (rand(self.land.seed, cell, 23) * 13.0) as i32;
        let start = self.points[from as usize - 1];
        let reach = 0.2 * count as f32 * STEP;
        let end = self.raw((from + count) as f32 * STEP).clamp(start - reach, start + reach * 0.7);
        let rest: Vec<f32> = (0..=count)
            .map(|i| {
                let t = i as f32 / count as f32;
                start + (end - start) * t - 1.6 * t * (1.0 - t)
            })
            .collect();
        self.points.extend(&rest);
        self.bridges.push(Bridge { from, to: from + count, floor: start.min(end) - 5.6, swing: vec![[0.0; 3]; rest.len()], rest, moving: false });
    }

    /// The bridge over a terrain segment, if there is one.
    pub fn bridge(&self, i: i32) -> Option<&Bridge> {
        self.bridges.iter().rev().find(|b| b.has(i))
    }

    /// The solid ground at a terrain point: under a bridge, that is the gorge.
    pub fn soil(&mut self, i: i32) -> f32 {
        let y = self.point(i);
        let Some(b) = self.bridge(i) else { return y };
        let n = i - b.from;
        let t = (n.min(b.to - i) as f32 / 6.0).min(1.0);
        let rest = b.rest[n as usize];
        rest + (b.floor + 0.35 * noise(self.land.seed, i as f32 / 4.0, 24) - rest) * t * t * (3.0 - 2.0 * t)
    }

    /// Press on the ground with a force in newtons. Only bridges give way.
    pub fn press(&mut self, x: f32, force: f32) {
        let i = (x / STEP).floor() as i32;
        if let Some(b) = self.bridges.iter_mut().rev().find(|b| b.has(i)) {
            b.swing[(i - b.from) as usize][2] += force;
            b.moving = true;
        }
    }

    /// Let the bridges swing: planks on a taut rope, pulled back to rest by their neighbours.
    pub fn swing(&mut self, h: f32) {
        for b in self.bridges.iter_mut().filter(|b| b.moving) {
            let last = b.swing.len() - 1;
            let mut lively = 0.0f32;
            let mut before = 0.0;
            for i in 1..last {
                let [d, speed, load] = b.swing[i];
                let pull = 3600.0 * (before - 2.0 * d + b.swing[i + 1][0]) - 6.0 * d - 2.2 * speed - load / 42.0;
                let speed = speed + pull * h;
                before = d;
                let next = (d + speed * h).clamp(-1.1, 0.6);
                b.swing[i] = [next, speed, 0.0];
                self.points[b.from as usize + i] = b.rest[i] + next;
                lively = lively.max(speed.abs()).max(next.abs() * 0.2 + load);
            }
            b.swing[0][2] = 0.0;
            b.moving = lively > 0.002;
        }
    }

    /// Where the next fuel can past `x` stands.
    pub fn next_can(&self, x: f32) -> f32 {
        self.items.iter().filter(|i| i.kind == Kind::Fuel && i.x > x).map(|i| i.x).fold(self.next_fuel, f32::min)
    }

    pub fn height(&mut self, x: f32) -> f32 {
        let i = (x / STEP).floor();
        let t = x / STEP - i;
        let (a, b) = (self.point(i as i32), self.point(i as i32 + 1));
        a + (b - a) * t
    }

    /// Where near `x0` a dead straight row of coins fits the ground best: its start, how many
    /// coins fit within reach, and the line that just touches the ground below them.
    fn straight(&mut self, x0: f32, mut count: i32) -> (f32, i32, f32, f32) {
        loop {
            let mut best = (f32::MAX, x0, 0.0, 0.0);
            for step in 0..6 {
                let x = x0 + step as f32 * 0.7;
                let span = (count - 1) as f32 * COIN_GAP;
                let from = self.height(x);
                let slope = (self.height(x + span) - from) / span;
                let (mut low, mut high) = (0.0f32, 0.0f32);
                for i in 1..count * 2 - 2 {
                    let run = i as f32 * COIN_GAP * 0.5;
                    let over = from + slope * run - self.height(x + run);
                    (low, high) = (low.min(over), high.max(over));
                }
                if high - low < best.0 {
                    best = (high - low, x, from - low, slope);
                }
            }
            if best.0 < 1.0 || count <= 3 {
                return (best.1, count, best.2, best.3);
            }
            count -= 1;
        }
    }

    /// Create everything up to `ahead` and forget what is far `behind`.
    pub fn stream(&mut self, behind: f32, ahead: f32) {
        while self.next_hurdle as f32 * HURDLE_CELL < ahead {
            let (kind, at) = self.hurdle(self.next_hurdle);
            self.next_hurdle += 1;
            let log = kind == Hurdle::Logs;
            let (count, r, sunk) = match kind {
                Hurdle::Logs => (3, 0.42, 0.2),
                Hurdle::Rocks => (2, 0.53, 0.27),
                _ => continue,
            };
            for i in 0..count {
                let x = at + i as f32 * 4.5;
                let y = self.height(x) - sunk;
                self.obstacles.push(Obstacle { x, y, r, log });
            }
        }
        while self.next_fuel < ahead {
            let x = self.next_fuel;
            let y = self.height(x) + 0.75;
            self.items.push(Item { kind: Kind::Fuel, x, y, value: 0 });
            self.next_fuel += self.fuel_gap;
            self.fuel_gap = (self.fuel_gap + 11.0).min(230.0);
        }
        while self.next_item as f32 * ITEM_CELL < ahead {
            let (cell, s) = (self.next_item, self.land.seed);
            self.next_item += 1;
            let x0 = cell as f32 * ITEM_CELL;
            let roll = rand(s, cell, 10);
            if roll < 0.55 {
                let count = 5 + (rand(s, cell, 11) * 4.0) as i32;
                let lift = if rand(s, cell, 12) < 0.35 { 1.35 } else { 0.75 };
                let tier = tier(x0, rand(s, cell, 13));
                let (x, count, y, slope) = self.straight(x0, count);
                for i in 0..count {
                    let run = i as f32 * COIN_GAP;
                    // Every row climbs: 5, 25, 50 and so on, as far as this part of the track goes.
                    let climb = tier.min(3) as i32;
                    let value = COINS[tier - climb as usize + ((i * (climb + 1)) / count) as usize];
                    self.items.push(Item { kind: Kind::Coin, x: x + run, y: y + lift + slope * run, value });
                }
            } else if roll < 0.585 && x0 > 150.0 {
                // The big one hangs alone, high enough to need a jump.
                let y = self.height(x0) + 2.7;
                let value = COINS[4 + (x0 > 800.0) as usize + (x0 > 2000.0) as usize];
                self.items.push(Item { kind: Kind::Coin, x: x0, y, value });
            } else if roll > 0.8 && x0 > 40.0 {
                let y = self.height(x0) + 1.6;
                self.items.push(Item { kind: Kind::Gem, x: x0, y, value: 1 });
            }
        }
        self.items.retain(|i| i.x > behind);
        self.obstacles.retain(|o| o.x > behind);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_climb_can_be_beaten() {
        for land in &crate::content::LANDSCAPES {
            let mut t = Track::new(land);
            let steepest = (20..10_000).map(|i| (t.height(i as f32 * STEP) - t.height((i - 1) as f32 * STEP)) / STEP).fold(0.0, f32::max);
            assert!(steepest < 0.92, "{}: {steepest}", land.name);
        }
    }

    #[test]
    fn bridges_swing_and_settle() {
        for land in &crate::content::LANDSCAPES {
            let mut t = Track::new(land);
            t.height(4000.0);
            assert!((4..30).contains(&t.bridges.len()), "{}: {} bridges", land.name, t.bridges.len());
            let (from, to) = (t.bridges[0].from, t.bridges[0].to);
            let middle = (from + to) / 2;
            let (ends, rest) = ((t.point(from), t.point(to)), t.point(middle));
            for _ in 0..900 {
                t.press(middle as f32 * STEP, 4000.0);
                t.swing(1.0 / 300.0);
            }
            let dip = rest - t.point(middle);
            assert!((0.15..0.8).contains(&dip), "{}: dips {dip} m under a car", land.name);
            assert_eq!(ends, (t.point(from), t.point(to)), "the banks stay put");
            for _ in 0..6000 {
                t.swing(1.0 / 300.0);
            }
            assert!((rest - t.point(middle)).abs() < 0.02 && !t.bridges[0].moving);
        }
    }

    #[test]
    fn gems_turn_up_regularly() {
        for land in &crate::content::LANDSCAPES {
            let mut t = Track::new(land);
            t.stream(-10.0, 2000.0);
            let gems = t.items.iter().filter(|i| i.kind == Kind::Gem).count();
            println!("gems {:<15}{gems} in 2 km", land.name);
            assert!((12..40).contains(&gems), "{}: {gems} gems in 2 km", land.name);
        }
    }

    #[test]
    fn coins_form_straight_rows_above_the_ground() {
        for land in &crate::content::LANDSCAPES {
            let mut t = Track::new(land);
            t.stream(-10.0, 1500.0);
            let coins: Vec<(f32, f32)> = t.items.iter().filter(|i| i.kind == Kind::Coin).map(|i| (i.x, i.y)).collect();
            assert!(coins.len() > 150);
            for c in coins.windows(3) {
                if c[2].0 - c[0].0 < COIN_GAP * 2.05 && c[1].0 - c[0].0 > COIN_GAP * 0.95 {
                    assert!((c[0].1 + c[2].1 - 2.0 * c[1].1).abs() < 0.02, "{} bends at {:?}", land.name, c[1]);
                }
            }
            for (x, y) in coins {
                let above = y - t.height(x);
                assert!(above > 0.6 && above < 4.5, "{}: {above} m above the ground at {x}", land.name);
            }
        }
    }

    #[test]
    fn coins_grow_with_distance_and_every_kind_turns_up() {
        for land in &crate::content::LANDSCAPES {
            let mut t = Track::new(land);
            t.stream(-10.0, 5000.0);
            let coins = |from: f32, to: f32| t.items.iter().filter(|i| i.kind == Kind::Coin && i.x >= from && i.x < to).map(|i| i.value).collect::<Vec<_>>();
            let mean = |v: Vec<u32>| v.iter().sum::<u32>() as f32 / v.len() as f32;
            let all = [coins(0.0, 300.0), coins(300.0, 1000.0), coins(1000.0, 2500.0), coins(2500.0, 5000.0)].map(mean);
            let first = t.items.iter().find(|i| i.value == 500).map(|i| i.x);
            println!("coins {:<15}{all:>5.0?}  first 500 at {first:.0?}", land.name);
            assert!(all.windows(2).all(|w| w[1] > w[0]), "{}: {all:?}", land.name);
            let seen = coins(0.0, 5000.0);
            assert!(COINS.iter().all(|c| seen.contains(c)), "{}", land.name);
        }
    }

    #[test]
    fn every_landscape_shows_its_ground() {
        for land in &crate::content::LANDSCAPES {
            let mut t = Track::new(land);
            t.height(3000.0);
            println!("ground {:<15}{:?}", land.name, t.patches.iter().take(8).map(|p| (p.from / 2, p.surface)).collect::<Vec<_>>());
            assert!(t.patches[0].surface == land.patches[0] && t.patches.len() > 6);
            for p in &t.patches {
                assert!(t.bridges.iter().all(|b| b.to < p.from || b.from > p.to));
            }
        }
    }
}
