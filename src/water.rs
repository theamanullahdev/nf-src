//! Moving water: a row of columns that pull on their neighbours, so a wheel makes waves.

use crate::content::Surface;
use crate::track::{STEP, Track};

/// Columns per metre.
const FINE: f32 = 4.0;
const TICK: f32 = 1.0 / 120.0;

struct Pool {
    from: i32,
    to: i32,
    /// Height above rest and upward speed of each column.
    h: Vec<f32>,
    v: Vec<f32>,
}

#[derive(Default)]
pub struct Water {
    pools: Vec<Pool>,
    rest: f32,
}

impl Water {
    /// Move all water near `x` forward in time.
    pub fn update(&mut self, track: &Track, x: f32, dt: f32) {
        let near = |from: i32, to: i32| (to as f32 * STEP) > x - 40.0 && (from as f32 * STEP) < x + 60.0;
        self.pools.retain(|p| near(p.from, p.to) && track.patches.iter().any(|q| q.surface == Surface::Water && (q.from, q.to) == (p.from, p.to)));
        for p in track.patches.iter().filter(|p| p.surface == Surface::Water && near(p.from, p.to)) {
            if !self.pools.iter().any(|q| q.from == p.from) {
                let n = ((p.to - p.from) as f32 * STEP * FINE) as usize + 1;
                self.pools.push(Pool { from: p.from, to: p.to, h: vec![0.0; n], v: vec![0.0; n] });
            }
        }
        self.rest = (self.rest + dt).min(0.1);
        while self.rest >= TICK {
            self.rest -= TICK;
            for p in &mut self.pools {
                let n = p.h.len();
                for i in 0..n {
                    // The banks hold the ends like a wall, so waves bounce back.
                    let (l, r) = (p.h[i.saturating_sub(1)], p.h[(i + 1).min(n - 1)]);
                    p.v[i] += ((l + r - 2.0 * p.h[i]) * 190.0 - p.h[i] * 9.0 - p.v[i] * 1.5) * TICK;
                }
                for i in 0..n {
                    p.h[i] = (p.h[i] + p.v[i] * TICK).clamp(-0.45, 0.6);
                }
            }
        }
    }

    /// Give the surface around `x` an upward speed.
    pub fn push(&mut self, x: f32, wide: f32, speed: f32) {
        for p in &mut self.pools {
            let at = (x - p.from as f32 * STEP) * FINE;
            let reach = (wide * FINE).max(1.0);
            for i in (at - reach).floor().max(0.0) as usize..=((at + reach).ceil().max(0.0) as usize).min(p.v.len() - 1) {
                let t = (i as f32 - at) / reach;
                p.v[i] = (p.v[i] + speed * (1.0 - t * t).max(0.0)).clamp(-5.0, 5.0);
            }
        }
    }

    /// Height above rest and how lively the water is at `x`.
    pub fn at(&self, x: f32) -> (f32, f32) {
        let i = (x / STEP).floor() as i32;
        let Some(p) = self.pools.iter().find(|p| (p.from..=p.to).contains(&i)) else { return (0.0, 0.0) };
        let t = ((x - p.from as f32 * STEP) * FINE).clamp(0.0, (p.h.len() - 1) as f32);
        let (a, b) = (t as usize, (t as usize + 1).min(p.h.len() - 1));
        let k = t.fract();
        (p.h[a] + (p.h[b] - p.h[a]) * k, (p.v[a].abs() + p.h[a].abs() * 4.0).min(3.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::LANDSCAPES;

    #[test]
    fn waves_spread_and_settle() {
        let mut track = Track::new(&LANDSCAPES[2]);
        track.height(200.0);
        let p = track.patches.iter().find(|p| p.surface == Surface::Water).unwrap();
        let mid = (p.from + p.to) as f32 * 0.5 * STEP;
        let mut w = Water::default();
        w.update(&track, mid, 0.0);
        w.push(mid, 0.5, -4.0);
        for _ in 0..30 {
            w.update(&track, mid, 1.0 / 60.0);
        }
        assert!(w.at(mid + 2.0).0.abs() > 0.003, "waves should reach 2 m away: {:?}", w.at(mid + 2.0));
        for _ in 0..900 {
            w.update(&track, mid, 1.0 / 60.0);
        }
        assert!(w.at(mid).0.abs() < 0.01 && w.at(mid + 2.0).0.abs() < 0.01);
    }
}
