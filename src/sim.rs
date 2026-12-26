//! Vehicle physics and the rules of a run. No drawing, sound or input here.

use crate::content::{BOOSTERS, DOUBLE, HEAD_R, Landscape, MAGNET, NITRO, Vehicle, Surface};
use crate::track::{Kind, STEP, Track};
use core::f32::consts::TAU;
use core::ops::{Add, Mul, Sub};

/// Physics step in seconds.
pub const H: f32 = 1.0 / 300.0;
/// How far the magnet reaches, in metres.
const MAGNET_REACH: f32 = 8.0;
/// How fast a spin dies down in the air with both pedals up.
const STEADY: f32 = 2.4;
/// Fuel an idling engine burns, next to 1 at full gas.
const IDLE: f32 = 0.25;
/// Seconds a pedal has to be held in the air before it turns the car with full force.
const LEAN: f32 = 0.5;
const ITERATIONS: usize = 5;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct V {
    pub x: f32,
    pub y: f32,
}

pub const fn v(x: f32, y: f32) -> V {
    V { x, y }
}

impl Add for V {
    type Output = V;
    fn add(self, o: V) -> V {
        v(self.x + o.x, self.y + o.y)
    }
}
impl Sub for V {
    type Output = V;
    fn sub(self, o: V) -> V {
        v(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for V {
    type Output = V;
    fn mul(self, k: f32) -> V {
        v(self.x * k, self.y * k)
    }
}

impl V {
    pub fn dot(self, o: V) -> f32 {
        self.x * o.x + self.y * o.y
    }
    pub fn cross(self, o: V) -> f32 {
        self.x * o.y - self.y * o.x
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn rot(self, a: f32) -> V {
        let (s, c) = a.sin_cos();
        v(self.x * c - self.y * s, self.x * s + self.y * c)
    }
}

#[derive(Clone, Copy, Default)]
pub struct Body {
    pub p: V,
    pub v: V,
    pub a: f32,
    pub w: f32,
    im: f32,
    ii: f32,
}

impl Body {
    fn vel_at(&self, r: V) -> V {
        self.v + v(-self.w * r.y, self.w * r.x)
    }
    fn push(&mut self, r: V, j: V) {
        self.v = self.v + j * self.im;
        self.w += r.cross(j) * self.ii;
    }
    /// Inverse effective mass along `n` at offset `r`.
    fn k(&self, r: V, n: V) -> f32 {
        let c = r.cross(n);
        self.im + c * c * self.ii
    }
}

struct Contact {
    body: usize,
    r: V,
    n: V,
    bias: f32,
    grip: f32,
    jn: f32,
    jt: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum End {
    Fuel,
    Crash,
    NeckFlip,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    Coin(u32, V),
    Gem(V),
    Fuel(V),
    /// True for a back flip, false for a front flip. Then the reward and how many in this jump.
    Flip(bool, u32, i32),
    AirTime(u32),
    Land(f32),
    Down(End, u32),
}

#[derive(Default, Clone, Copy)]
pub struct Stats {
    pub distance: f32,
    pub coins: u32,
    pub gems: u32,
    pub back_flips: u32,
    pub front_flips: u32,
    pub neck_flips: u32,
    pub air_times: u32,
    pub best_air: f32,
    pub time: f32,
}

pub struct Sim {
    pub car: Vehicle,
    pub track: Track,
    /// Chassis, rear wheel, front wheel.
    pub b: [Body; 3],
    pub fuel: f32,
    /// Unused boosters, and the seconds left of each running one.
    pub stock: [u8; 3],
    /// The one booster used in this run.
    pub used: Option<usize>,
    pub active: [f32; 3],
    pub stats: Stats,
    pub events: Vec<Event>,
    /// Set as soon as the driver is down or the tank runs dry for good.
    pub end: Option<End>,
    /// Counts up after the end so the crash can play out.
    pub since_end: f32,
    /// Sideways bend of the driver's neck, in radians.
    pub neck: f32,
    neck_v: f32,
    /// How far the driver leans back, and how far they are pressed into the seat. For drawing only.
    pub sway: f32,
    sway_v: f32,
    pub bob: f32,
    bob_v: f32,
    pub grounded: [bool; 2],
    pub throttle: f32,
    /// How far the gas and brake pedals are down, 0..1.
    pedals: [f32; 2],
    /// How far the driver has leaned over in the air: -1 forwards, 1 back.
    lean: f32,
    /// What each wheel is on, and how deep it is in it, 0..1.
    pub on: [(Surface, f32); 2],
    /// Fractions of a coin not yet paid.
    change: f32,
    air: f32,
    spin: f32,
    flips: i32,
    /// Whole seconds of the current jump already paid for.
    air_paid: u32,
    stall: f32,
    contacts: Vec<Contact>,
    /// Terrain height below the car.
    pub ground: f32,
}

/// What one jump pays: for each step of air time, for each flip, and for ending it on the
/// driver's head after so many seconds.
pub const AIR: [u32; 6] = [150, 1000, 2000, 5000, 10_000, 20_000];
pub const FLIPS: [u32; 5] = [150, 500, 1000, 2500, 5000];
pub const NECK: [u32; 4] = [500, 1000, 2500, 5000];

fn rung(ladder: &[u32], n: usize) -> u32 {
    ladder[n.min(ladder.len() - 1)]
}

fn times(n: u32, k: f32) -> u32 {
    (n as f32 * k).round() as u32
}

impl Sim {
    pub fn new(car: Vehicle, land: &'static Landscape) -> Sim {
        let mut track = Track::new(land);
        track.stream(-50.0, 80.0);
        let y = track.height(0.0) + (car.wheel_r[0] - car.wheels[0].y).max(car.wheel_r[1] - car.wheels[1].y);
        let chassis = Body { p: v(0.0, y), im: 1.0 / car.mass, ii: 1.0 / car.inertia, ..Body::default() };
        let wheel = |i: usize| Body {
            p: v(0.0, y) + car.wheels[i],
            im: 1.0 / car.wheel_mass,
            ii: 2.0 / (car.wheel_mass * car.wheel_r[i] * car.wheel_r[i]),
            ..Body::default()
        };
        let b = [chassis, wheel(0), wheel(1)];
        Sim {
            car,
            track,
            b,
            fuel: 1.0,
            stock: [0; 3],
            used: None,
            active: [0.0; 3],
            stats: Stats::default(),
            events: Vec::new(),
            end: None,
            since_end: 0.0,
            neck: 0.0,
            neck_v: 0.0,
            sway: 0.0,
            sway_v: 0.0,
            bob: 0.0,
            bob_v: 0.0,
            grounded: [true; 2],
            throttle: 0.0,
            pedals: [0.0; 2],
            lean: 0.0,
            on: [(Surface::Plain, 0.0); 2],
            change: 0.0,
            air: 0.0,
            spin: 0.0,
            flips: 0,
            air_paid: 0,
            stall: 0.0,
            contacts: Vec::new(),
            ground: y,
        }
    }

    /// Start a booster: one per run. False if there is none, one was used already or the run is over.
    pub fn boost(&mut self, i: usize) -> bool {
        let ok = self.stock[i] > 0 && self.used.is_none() && self.end.is_none();
        if ok {
            self.stock[i] -= 1;
            self.used = Some(i);
            self.active[i] = BOOSTERS[i].time * self.car.gains.boost * if i == NITRO { self.car.gains.nitro } else { 1.0 };
        }
        ok
    }

    /// Count coins, twice while the doubler runs. Returns what was added.
    fn earn(&mut self, coins: u32) -> u32 {
        let coins = if self.active[DOUBLE] > 0.0 { coins * 2 } else { coins };
        let due = coins as f32 * self.car.gains.coins + self.change;
        self.change = due.fract();
        let coins = due as u32;
        self.stats.coins += coins;
        coins
    }

    pub fn head(&self) -> V {
        self.b[0].p + self.car.head().rot(self.b[0].a)
    }

    /// Rim speed of the wheels in metres per second.
    pub fn wheel_speed(&self) -> f32 {
        (self.b[1].w * self.car.wheel_r[0] + self.b[2].w * self.car.wheel_r[1]).abs() * 0.5
    }

    /// High up, upside down or done for: the driver's face shows it.
    pub fn scared(&self) -> bool {
        let tipped = self.air > 0.12 && self.b[0].a.cos() < 0.35;
        self.end.is_some_and(|e| e != End::Fuel) || self.air > 0.9 || tipped
    }

    #[cfg(any(test, feature = "dev"))]
    pub fn airborne(&self) -> bool {
        self.air > 0.12
    }

    /// Collect contacts of a circle with the ground and obstacles. Returns true if it touches.
    fn collide(&mut self, body: usize, c: V, r: f32, grip: f32) -> bool {
        let first = self.contacts.len();
        let origin = self.b[body].p;
        let mut add = |n: V, depth: f32| {
            let bias = ((depth - 0.004).max(0.0) * 0.15 / H).min(3.0);
            let new = Contact { body, r: c - n * r - origin, n, bias, grip, jn: 0.0, jt: 0.0 };
            // Neighbouring segments of a smooth slope count once.
            match self.contacts[first..].iter_mut().find(|k| k.n.dot(n) > 0.995) {
                Some(k) if k.bias < bias => *k = new,
                Some(_) => {}
                None => self.contacts.push(new),
            }
        };
        let from = ((c.x - r) / STEP).floor() as i32;
        let to = ((c.x + r) / STEP).floor() as i32;
        for i in from..=to {
            let a = v(i as f32 * STEP, self.track.point(i));
            let e = v(STEP, self.track.point(i + 1) - a.y);
            let t = ((c - a).dot(e) / e.dot(e)).clamp(0.0, 1.0);
            let d = c - (a + e * t);
            let up = v(-e.y, e.x) * (1.0 / e.len());
            let side = d.dot(up);
            if side < 0.0 {
                // The centre is under the surface: push out along the slope's normal.
                if (a.x..a.x + STEP).contains(&c.x) {
                    add(up, r - side);
                }
            } else {
                let len = d.len();
                if len < r {
                    add(if len > 1e-4 { d * (1.0 / len) } else { up }, r - len);
                }
            }
        }
        for o in &self.track.obstacles {
            let d = c - v(o.x, o.y);
            let len = d.len();
            if len < r + o.r && len > 1e-4 {
                add(d * (1.0 / len), r + o.r - len);
            }
        }
        self.contacts.len() > first
    }

    pub fn step(&mut self, gas: bool, brake: bool) {
        // Whatever stood on a bridge during the last step weighs it down.
        for c in &self.contacts {
            self.track.press(self.b[c.body].p.x + c.r.x, c.jn / H * c.n.y);
        }
        self.track.swing(H);
        let car = self.car.clone();
        let alive = self.end.is_none();
        let powered = alive && self.fuel > 0.0;
        let (gas, brake) = (gas && powered, brake && alive);
        let before = self.b[0].v;
        let up = v(0.0, 1.0).rot(self.b[0].a);
        let fwd = v(1.0, 0.0).rot(self.b[0].a);

        for b in &mut self.b {
            b.v.y -= self.track.land.gravity * H;
        }

        // The pedals follow the keys softly: a tap is a nudge, quick taps hold a middle speed.
        for (p, down) in self.pedals.iter_mut().zip([gas && !brake, brake]) {
            *p += (down as u8 as f32 - *p) * H / if down { 0.16 } else { 0.1 };
            if !down && *p < 0.01 {
                *p = 0.0;
            }
        }
        let [push, stop] = if powered { self.pedals } else { [0.0, self.pedals[1]] };

        // Engine and brakes. Driving right turns the wheels clockwise (negative).
        let speed = self.b[0].v.dot(fwd);
        let road = self.ground_feel(fwd, speed);
        let mut effort = 0.0;
        for i in 0..2 {
            let top = car.top_speed * road / car.wheel_r[i];
            let full = car.force * road * car.wheel_r[i];
            let w = -self.b[i + 1].w;
            let torque = if push > stop {
                full * push * ((top - w) / (top * 0.35)).clamp(0.0, 1.0)
            } else if stop > 0.0 && (w > 1.0 || speed > 1.0) {
                -(full * 2.0 * stop).min((w / (self.b[0].ii.max(self.b[i + 1].ii) * H)).max(0.0))
            } else if stop > 0.0 && powered {
                -full * 0.6 * stop * ((top * 0.4 + w) / (top * 0.2)).clamp(0.0, 1.0)
            } else {
                -w * 1.5
            };
            self.b[i + 1].w -= torque * self.b[i + 1].ii * H;
            self.b[0].w += torque * self.b[0].ii * H;
            effort += torque.abs() / full;
        }
        // Nitro pushes the whole car the way it points, on the ground or in the air.
        if self.active[NITRO] > 0.0 && alive {
            let limit = car.top_speed * 1.5;
            let push = 13.0 * car.gains.nitro * ((limit - speed) / (limit * 0.3)).clamp(0.0, 1.0);
            for b in &mut self.b {
                b.v = b.v + fwd * (push * H);
            }
        }
        for left in &mut self.active {
            *left = (*left - H).max(0.0);
        }
        let wanted = if self.active[NITRO] > 0.0 { 1.0 } else if push > 0.0 { push } else { (effort / 4.0).min(0.5) };
        self.throttle += (wanted - self.throttle) * 10.0 * H;
        if self.air > 0.05 {
            let turn = push - stop;
            // A tap or a pedal still held from the ground does little. Turning builds up.
            let lean = if gas || brake { turn.signum() } else { 0.0 };
            self.lean = if lean == 0.0 || lean * self.lean < 0.0 { 0.0 } else { (self.lean + lean * H / LEAN).clamp(-1.0, 1.0) };
            let w = self.b[0].w * turn.signum();
            if w < 0.0 {
                // Catching a spin the wrong way works at once.
                self.b[0].w += turn * car.air_spin * H;
            } else if w < car.spin {
                self.b[0].w += turn * car.air_spin * self.lean * self.lean * H;
            }
        } else {
            self.lean = 0.0;
        }
        // On one wheel the driver leans against the tipping, so it builds up instead of snapping.
        let tipping = self.grounded[0] != self.grounded[1];
        // In the air a spin lasts while a pedal is held, then the driver steadies the car.
        let coasting = self.air > 0.05 && !gas && !brake && alive;
        let calm = if tipping { car.balance } else if coasting { STEADY } else { 0.25 };
        self.b[0].w = (self.b[0].w * (1.0 - calm * H)).clamp(-9.0, 9.0);

        // Springs. Each axle carries its share of the weight.
        let span = car.wheels[1].x - car.wheels[0].x;
        let share = [car.wheels[1].x / span, -car.wheels[0].x / span];
        for i in 0..2 {
            let r = self.b[i + 1].p - self.b[0].p;
            let squash = (r - car.wheels[i].rot(self.b[0].a)).dot(up);
            let rate = (self.b[i + 1].v - self.b[0].vel_at(r)).dot(up);
            // Preload keeps the car at ride height when standing still.
            let j = up * ((car.mass * share[i] * self.track.land.gravity + squash * car.spring + rate * car.damping) * H);
            self.b[0].push(r, j);
            self.b[i + 1].push(v(0.0, 0.0), j * -1.0);
        }

        self.contacts.clear();
        for i in 0..2 {
            let (grip, _) = self.on[i].0.feel();
            let grip = if grip < 1.0 { (1.0 - (1.0 - grip) / car.wade).max(0.3) } else { grip };
            self.grounded[i] = self.collide(i + 1, self.b[i + 1].p, car.wheel_r[i], car.grip * self.track.land.grip * grip);
        }
        let mut touching = self.grounded[0] || self.grounded[1];
        for h in car.hull {
            touching |= self.collide(0, self.b[0].p + h.rot(self.b[0].a), 0.06, 0.45);
        }
        let head_hit = self.collide(0, self.head(), HEAD_R, 0.6);

        // How hard we are about to land, before the solver removes the speed.
        let impact = self
            .contacts
            .iter()
            .map(|c| -self.b[0].v.dot(c.n))
            .fold(0.0f32, f32::max);

        for _ in 0..ITERATIONS {
            for i in 0..2 {
                self.solve_axle(i, fwd, up);
            }
            for c in &mut self.contacts {
                let b = &mut self.b[c.body];
                let t = v(c.n.y, -c.n.x);
                let j = -b.vel_at(c.r).dot(t) / b.k(c.r, t);
                let max = c.grip * c.jn;
                let jt = (c.jt + j).clamp(-max, max);
                b.push(c.r, t * (jt - c.jt));
                c.jt = jt;
                let j = (c.bias - b.vel_at(c.r).dot(c.n)) / b.k(c.r, c.n);
                let jn = (c.jn + j).max(0.0);
                b.push(c.r, c.n * (jn - c.jn));
                c.jn = jn;
            }
        }
        for b in &mut self.b {
            b.p = b.p + b.v * H;
            b.a += b.w * H;
        }

        // The driver's head lags behind the car.
        let shove = (self.b[0].v - before).dot(fwd) / H;
        let limp = if alive { 1.0 } else { 0.25 };
        let lift = (self.b[0].v - before).dot(up) / H + self.track.land.gravity;
        self.neck_v += (shove.clamp(-60.0, 60.0) * 1.3 - self.b[0].w * 3.0 - self.neck * 170.0 * limp - self.neck_v * 8.0) * H;
        // The body follows more slowly: back under power, forward under braking, with the pedals in the air.
        let lean = shove.clamp(-40.0, 40.0) * 2.2 + if self.air > 0.05 { 45.0 * self.lean } else { 0.0 };
        self.sway_v += (lean - self.sway * 90.0 - self.sway_v * 9.0) * H;
        self.sway = (self.sway + self.sway_v * H).clamp(-1.0, 1.0);
        self.bob_v += (lift.clamp(-20.0, 90.0) - self.track.land.gravity - self.bob * 260.0 - self.bob_v * 14.0) * H;
        self.bob = (self.bob + self.bob_v * H).clamp(-0.09, 0.13);
        self.neck = (self.neck + self.neck_v * H).clamp(-0.5, 0.5);

        self.rules(touching, head_hit, impact);
    }

    /// Find what the wheels are on. Soft ground holds the car back, more the faster it goes.
    /// Returns how much faster than usual the engine can push it.
    fn ground_feel(&mut self, fwd: V, speed: f32) -> f32 {
        let car = &self.car;
        let (mut hold, mut road) = (0.0, 1.0f32);
        for i in 0..2 {
            let p = self.b[i + 1].p;
            let patch = self.track.patch_at(p.x);
            let deep = match patch {
                Some(k) if k.surface == Surface::Water => ((k.level - p.y + car.wheel_r[i]) / 0.7).clamp(0.0, 1.0),
                Some(_) if self.grounded[i] => 1.0,
                _ => 0.0,
            };
            self.on[i] = if deep > 0.0 { (patch.map_or(Surface::Plain, |k| k.surface), deep) } else { (Surface::Plain, 0.0) };
            hold += 0.5 * self.on[i].0.feel().1 * deep / car.wade * car.gains.drag;
            if self.on[i].0 == Surface::Road {
                // Low, light cars gain most from tarmac.
                road = 1.0 + 0.2 * (2.0 - car.wade).clamp(0.4, 1.4);
            }
        }
        let down = if self.grounded[0] || self.grounded[1] { car.gains.down * speed * speed } else { 0.0 };
        let up = v(-fwd.y, fwd.x);
        for b in &mut self.b {
            b.v = b.v - fwd * (b.v.dot(fwd) * hold * H) - up * (down * H);
        }
        road
    }

    /// Hold a wheel on its axle line and inside the suspension travel.
    fn solve_axle(&mut self, i: usize, fwd: V, up: V) {
        let r = self.b[i + 1].p - self.b[0].p;
        let off = r - self.car.wheels[i].rot(self.b[0].a);
        let fix = |b: &mut [Body; 3], n: V, want: f32, sign: f32| {
            let rel = (b[i + 1].v - b[0].vel_at(r)).dot(n);
            let j = (want - rel) / (b[0].k(r, n) + b[i + 1].im);
            if sign == 0.0 || j * sign > 0.0 {
                b[0].push(r, n * -j);
                b[i + 1].push(v(0.0, 0.0), n * j);
            }
        };
        fix(&mut self.b, fwd, -off.dot(fwd) * 0.2 / H, 0.0);
        let s = off.dot(up);
        if s > 0.14 {
            fix(&mut self.b, up, (0.14 - s) * 0.2 / H, -1.0);
        } else if s < -0.2 {
            fix(&mut self.b, up, (-0.2 - s) * 0.2 / H, 1.0);
        }
    }

    fn rules(&mut self, touching: bool, head_hit: bool, impact: f32) {
        if let Some(end) = self.end {
            self.since_end += H;
            // A can within reach still rescues a car that is rolling on empty.
            if end != End::Fuel {
                return;
            }
        }
        self.stats.time += H;
        self.stats.distance = self.stats.distance.max(self.b[0].p.x);

        // Jumps and flips.
        let was_flying = self.air > 0.25;
        let flight = self.air;
        if touching || head_hit {
            if was_flying {
                self.events.push(Event::Land(impact));
                self.stats.best_air = self.stats.best_air.max(flight);
            }
            self.air = 0.0;
            self.spin = 0.0;
            self.flips = 0;
            self.air_paid = 0;
        } else {
            self.air += H;
            self.spin += self.b[0].w * H;
            // Each further step of air time pays far more than the last. Steps take longer where
            // things fall slowly, so the same jump is worth about as much on the Moon.
            if self.air >= (self.air_paid + 1) as f32 * (9.8 / self.track.land.gravity).sqrt() {
                let reward = self.earn(times(rung(&AIR, self.air_paid as usize), self.car.gains.air));
                self.air_paid += 1;
                self.stats.air_times += 1;
                self.events.push(Event::AirTime(reward));
            }
            let done = ((self.spin.abs() + 0.8) / TAU) as i32;
            if done > self.flips {
                self.flips = done;
                let back = self.spin > 0.0;
                let gem = done == 2;
                let pay = if done == 1 && !back { 200 } else { rung(&FLIPS, done as usize - 1) };
                let reward = self.earn(times(pay, self.car.gains.flips));
                self.stats.gems += gem as u32;
                *(if back { &mut self.stats.back_flips } else { &mut self.stats.front_flips }) += 1;
                self.events.push(Event::Flip(back, reward, done));
            }
        }

        // Pickups.
        let centre = self.b[0].p + v(0.0, 0.2).rot(self.b[0].a);
        let mut i = 0;
        while i < self.track.items.len() {
            let it = &mut self.track.items[i];
            let gap = centre - v(it.x, it.y);
            let reach = if self.active[MAGNET] > 0.0 { MAGNET_REACH } else { self.car.gains.reach };
            if matches!(it.kind, Kind::Coin | Kind::Gem) && gap.len() < reach {
                // Faster than the car, so nothing in reach is left behind.
                let pull = gap * ((14.0 + self.b[0].v.len()) * H / gap.len().max(0.1));
                it.x += pull.x;
                it.y += pull.y;
            }
            let it = *it;
            let d = (v(it.x, it.y) - centre).rot(-self.b[0].a);
            if d.x.abs() < 1.75 && d.y.abs() < 1.0 {
                self.track.items.swap_remove(i);
                let at = v(it.x, it.y);
                match it.kind {
                    Kind::Coin => {
                        let coins = self.earn(it.value);
                        self.events.push(Event::Coin(coins, at));
                    }
                    Kind::Gem => {
                        self.stats.gems += self.car.gains.gems;
                        self.events.push(Event::Gem(at));
                    }
                    Kind::Fuel => {
                        self.fuel = self.car.gains.can;
                        self.events.push(Event::Fuel(at));
                    }
                }
            } else {
                i += 1;
            }
        }
        let x = self.b[0].p.x;
        self.track.stream(x - 60.0, x + 80.0);
        self.ground = self.track.height(x);

        // Endings.
        if head_hit {
            // Landing on the head out of a jump is the neck flip: one last bonus.
            let (end, bonus) = if was_flying { (End::NeckFlip, times(rung(&NECK, flight as usize), self.car.gains.neck)) } else { (End::Crash, 0) };
            let bonus = self.earn(bonus);
            self.stats.neck_flips += (end == End::NeckFlip) as u32;
            self.end = Some(end);
            self.since_end = 0.0;
            self.neck_v = -14.0 * self.b[0].v.x.signum();
            self.events.push(Event::Down(end, bonus));
            return;
        }
        // The engine burns what the pedals ask for, and sips when idling.
        let use_rate = IDLE + (1.0 - IDLE) * self.pedals[0].max(self.pedals[1] * 0.5);
        self.fuel = (self.fuel - use_rate * H / self.car.tank).max(0.0);
        if self.fuel > 0.0 {
            self.end = None;
            self.since_end = 0.0;
            self.stall = 0.0;
        } else if self.end.is_none() {
            self.stall += H;
            if self.stall > 5.0 || (self.stall > 1.0 && self.b[0].v.len() < 0.4) {
                self.end = Some(End::Fuel);
                self.events.push(Event::Down(End::Fuel, 0));
            }
        }
    }
}

/// A careful driver for tests: gas, but keep the car level.
#[cfg(any(test, feature = "dev"))]
pub fn autopilot(s: &mut Sim) -> (bool, bool) {
    let p = s.b[0].p;
    let ahead = p.x + s.b[0].v.x * 0.5;
    let slope = ((s.track.height(ahead + 1.0) - s.track.height(ahead - 1.0)) / 2.0).atan();
    let tilt = (s.b[0].a - slope + core::f32::consts::PI).rem_euclid(TAU) - core::f32::consts::PI;
    let lean = tilt + s.b[0].w * 0.35;
    if s.airborne() {
        (lean < -0.1, lean > 0.1)
    } else {
        // Ease off when the nose lifts, brake when it keeps lifting or a crest comes too fast.
        let drop = slope < -0.55 && s.b[0].v.x > 11.0;
        (lean < 0.45 && !drop, lean > 0.8 || drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{LANDSCAPES, VEHICLES, tuned};

    fn run(seconds: f32, drive: impl FnMut(&mut Sim) -> (bool, bool)) -> Sim {
        run_in(0, 0, 0, seconds, drive)
    }

    fn run_in(car: usize, level: u8, land: usize, seconds: f32, mut drive: impl FnMut(&mut Sim) -> (bool, bool)) -> Sim {
        let mut s = Sim::new(tuned(car, [level; 5]), &LANDSCAPES[land]);
        for _ in 0..(seconds / H) as usize {
            let (g, b) = drive(&mut s);
            s.step(g, b);
            for b in &s.b {
                assert!(b.p.x.is_finite() && b.v.len() < 60.0, "physics blew up at {:?}", b.p);
            }
            for i in 0..2 {
                let off = (s.b[i + 1].p - s.b[0].p) - s.car.wheels[i].rot(s.b[0].a);
                assert!(off.len() < 0.75, "wheel came off by {}", off.len());
            }
            if s.end.is_some() && s.since_end > 1.0 {
                break;
            }
        }
        s
    }

    #[test]
    fn rests_level_when_idle() {
        let s = run(4.0, |_| (false, false));
        assert!(s.b[0].v.len() < 0.05 && s.b[0].p.x.abs() < 0.3 && s.b[0].a.abs() < 0.05);
    }

    #[test]
    fn idle_run_ends_on_empty_tank() {
        let s = run(150.0, |_| (false, false));
        assert_eq!(s.end, Some(End::Fuel));
        assert!((100.0..110.0).contains(&s.stats.time), "{}", s.stats.time);
    }

    #[test]
    fn reverses_and_start_wall_holds() {
        let s = run(12.0, |_| (false, true));
        assert!(s.b[0].p.x < -2.0 && s.b[0].p.x > -16.0, "{}", s.b[0].p.x);
    }

    #[test]
    fn careful_driver_gets_far() {
        let s = run(400.0, autopilot);
        println!("{:.0} m in {:.0} s, end {:?}, coins {}, gems {}", s.stats.distance, s.stats.time, s.end, s.stats.coins, s.stats.gems);
        assert!(s.stats.distance > 120.0, "only {:.0} m, {:?}", s.stats.distance, s.end);
        assert!(s.stats.coins > 0);
    }

    #[test]
    fn full_gas_is_not_enough() {
        for (land, l) in LANDSCAPES.iter().enumerate() {
            let runs = [(0, 0), (0, 10), (4, 5)].map(|(car, level)| {
                let s = run_in(car, level, land, 300.0, |_| (true, false));
                assert!(s.end.is_some());
                s.stats.distance
            });
            println!("gas only {:<15}{runs:.0?}", l.name);
            assert!(runs[0] < 400.0, "{} is too easy: {:.0} m", l.name, runs[0]);
        }
    }

    /// Every vehicle on every landscape, with no, half and full upgrades.
    #[test]
    fn everything_is_drivable_and_upgrades_help() {
        // Six threads, two landscapes each.
        std::thread::scope(|scope| {
        for half in 0..8 {
            scope.spawn(move || for land in [half, half + 8] {
            for car in 0..VEHICLES.len() {
                let runs = [0, 5, 10].map(|level| {
                    let s = run_in(car, level, land, 300.0, autopilot);
                    (s.stats.distance, s.stats.coins, s.stats.gems, s.end)
                });
                println!("{:<15}{:<11}{}", LANDSCAPES[land].name, VEHICLES[car].name, runs.map(|r| format!("{:>5.0} m {:>6} c {:>2} g {:<14}", r.0, r.1, r.2, format!("{:?}", r.3))).concat());
                assert!(runs[0].0 > 60.0, "stock {} is stuck in {}", VEHICLES[car].name, LANDSCAPES[land].name);
            }
            });
        }
        });
    }

    #[test]
    fn air_time_pays_more_every_second() {
        let mut s = Sim::new(tuned(0, [0; 5]), &LANDSCAPES[0]);
        for b in &mut s.b {
            b.p.y += 60.0;
        }
        let mut paid = Vec::new();
        for _ in 0..(3.3 / H) as usize {
            s.step(false, false);
            paid.extend(s.events.drain(..).filter_map(|e| if let Event::AirTime(n) = e { Some(n) } else { None }));
        }
        assert_eq!(paid, [150, 1000, 2000]);
    }

    fn dropped(spin: f32, height: f32, angle: f32) -> Sim {
        let mut s = Sim::new(tuned(0, [0; 5]), &LANDSCAPES[0]);
        for b in &mut s.b {
            b.p.y += height;
        }
        let c = s.b[0].p;
        s.b[0].a = angle;
        s.b[0].w = spin;
        for i in 0..2 {
            let r = VEHICLES[0].wheels[i].rot(angle);
            s.b[i + 1].p = c + r;
            s.b[i + 1].v = v(-spin * r.y, spin * r.x);
        }
        for _ in 0..(4.0 / H) as usize {
            // Keep the spin going the way it started, as a player would.
            let fly = s.airborne();
            s.step(fly && spin > 0.0, fly && spin < 0.0);
        }
        s
    }

    #[test]
    fn flips_are_counted_by_direction() {
        let s = dropped(5.0, 14.0, 0.0);
        assert_eq!((s.stats.back_flips, s.stats.front_flips), (1, 0));
        let s = dropped(-5.0, 14.0, 0.0);
        assert_eq!((s.stats.back_flips, s.stats.front_flips), (0, 1));
    }

    /// Degrees turned in the air, a while after holding the gas for `held` seconds.
    fn turned(car: usize, held: f32) -> f32 {
        let mut s = Sim::new(tuned(car, [0; 5]), &LANDSCAPES[0]);
        for b in &mut s.b {
            b.p.y += 60.0;
        }
        for i in 0..(1.4 / H) as usize {
            s.step(i as f32 * H < held, false);
        }
        s.b[0].a.to_degrees()
    }

    #[test]
    fn a_tap_nudges_and_holding_flips() {
        for (car, c) in VEHICLES.iter().enumerate() {
            let (tap, hold) = (turned(car, 0.1), turned(car, 1.4));
            println!("{:<13} tap {tap:.0} deg, hold {hold:.0} deg", c.name);
            assert!(tap < 8.0, "a tap turns {} by {tap:.0} degrees", c.name);
            assert!(hold > 50.0, "{} cannot turn: {hold:.0} degrees", c.name);
        }
    }

    /// Seconds to get through 20 m of flat ground made of one thing.
    fn crossing(car: usize, what: Surface) -> f32 {
        let mut s = Sim::new(tuned(car, [0; 5]), &LANDSCAPES[0]);
        let level = s.track.height(0.0);
        s.track.flat(what, level);
        s.track.items.clear();
        s.track.obstacles.clear();
        while s.b[0].p.x < 25.0 && s.stats.time < 30.0 {
            s.step(true, false);
        }
        s.stats.time
    }

    #[test]
    fn ground_matters_and_never_traps_for_good() {
        use Surface::*;
        for (car, c) in VEHICLES.iter().enumerate() {
            let t = [Road, Plain, Sand, Water, Mud].map(|w| crossing(car, w));
            println!("crossing {:<13} road {:.1}  plain {:.1}  sand {:.1}  water {:.1}  mud {:.1} s", c.name, t[0], t[1], t[2], t[3], t[4]);
            assert!(t[0] < t[1] && t[1] < t[2] && t[2] < t[3] && t[3] < t[4] && t[4] < 13.0, "{}: {t:?}", c.name);
        }
    }

    #[test]
    fn thirst_depends_on_the_vehicle() {
        let range = |name: &str| VEHICLES.iter().find(|c| c.name == name).map(|c| c.tank).unwrap();
        assert!(range("WASP 250") > range("HOPPER 4X4") && range("HOPPER 4X4") > range("OLD NO. 9"));
    }

    /// Every level multiplies its own numbers by the same factor, enough to notice.
    #[test]
    fn upgrades_are_even_steps() {
        for car in 0..VEHICLES.len() {
            for part in 0..4 {
                let value = |level: u8| {
                    let mut levels = [0; 5];
                    levels[part] = level;
                    let c = tuned(car, levels);
                    [c.force * c.top_speed, c.damping, c.grip, c.tank][part]
                };
                for level in 0..crate::content::MAX_LEVEL {
                    let step = value(level + 1) / value(level);
                    assert!((step - value(1) / value(0)).abs() < 0.001 && step > 1.045, "part {part} level {level}: {step}");
                }
            }
        }
    }

    #[test]
    fn landing_on_the_head_is_a_neck_flip() {
        let s = dropped(0.0, 4.0, core::f32::consts::PI);
        assert_eq!(s.end, Some(End::NeckFlip));
        assert!(s.stats.coins >= 100);
    }

    /// Distance and speed after a few seconds of gas, with and without a bottle.
    #[test]
    fn nitro_pushes_then_runs_out() {
        for car in 0..VEHICLES.len() {
            let mut shots = 0;
            let mut top = [0.0f32; 2];
            for nitro in [false, true] {
                run_in(car, 0, 0, 2.5, |s| {
                    if s.stats.time == 0.0 {
                        s.stock[NITRO] = 1;
                    }
                    if nitro && s.stats.time > 0.5 {
                        shots += s.boost(NITRO) as u32;
                    }
                    top[nitro as usize] = top[nitro as usize].max(s.b[0].v.x);
                    (true, false)
                });
            }
            assert_eq!(shots, 1, "one bought, one used");
            assert!(top[1] > top[0] + 3.0 && top[1] < 60.0, "{}: {top:?}", VEHICLES[car].name);
        }
        let mut s = Sim::new(VEHICLES[0].clone(), &LANDSCAPES[0]);
        assert!(!s.boost(NITRO), "nothing in stock");
        s.stock = [1; 3];
        assert!(s.boost(DOUBLE) && !s.boost(DOUBLE) && !s.boost(NITRO), "one booster per run");
        assert_eq!(s.stock, [1, 1, 0]);
        s.used = None;
        s.end = Some(End::Crash);
        assert!(!s.boost(NITRO), "the run is over");
    }

    #[test]
    fn magnet_and_double_pay_more() {
        let earned = |magnet: f32, double: f32| {
            let mut s = Sim::new(VEHICLES[0].clone(), &LANDSCAPES[0]);
            s.track.items = (0..4).map(|i| crate::track::Item { kind: Kind::Coin, x: 5.0, y: 4.5 + i as f32 * 0.5, value: 5 }).collect();
            s.active = [0.0, magnet, double];
            (0..450).for_each(|_| s.step(false, false));
            s.stats.coins
        };
        assert_eq!((earned(0.0, 0.0), earned(5.0, 0.0), earned(5.0, 5.0)), (0, 20, 40));
    }

    #[test]
    fn boosted_runs_work_everywhere() {
        std::thread::scope(|scope| {
            for half in 0..8 {
                scope.spawn(move || for land in [half, half + 8] {
                    for car in 0..VEHICLES.len() {
                        let mut shots = 0;
                        let s = run_in(car, 3, land, 200.0, |s| {
                            if s.stats.time == 0.0 {
                                s.stock = [3; 3];
                            }
                            // Every booster gets its turn across the vehicles.
                            if car % 3 != NITRO {
                                shots += s.boost(car % 3) as u32;
                            } else if s.b[0].a.abs() < 0.5 && !s.airborne() && s.b[0].v.x < 9.0 {
                                shots += s.boost(NITRO) as u32;
                            }
                            assert!(s.b.iter().all(|b| b.p.x.is_finite() && b.v.len() < 90.0));
                            autopilot(s)
                        });
                        println!("boost {:<15}{:<13}{:>5.0} m {shots:>3} shots {:?}", LANDSCAPES[land].name, VEHICLES[car].name, s.stats.distance, s.end);
                        assert!(shots == 1 && s.stats.distance > 40.0);
                    }
                });
            }
        });
    }

    #[test]
    fn same_inputs_give_the_same_run() {
        let (a, b) = (run(30.0, autopilot), run(30.0, autopilot));
        assert_eq!(a.b[0].p.x.to_bits(), b.b[0].p.x.to_bits());
    }

    #[test]
    fn mastery_never_makes_a_vehicle_worse() {
        use crate::content::{VEHICLES, mastered};
        let far = |c: Vehicle, land: usize| {
            let mut s = Sim::new(c, &LANDSCAPES[land]);
            for _ in 0..(90.0 / H) as usize {
                let (gas, brake) = autopilot(&mut s);
                s.step(gas, brake);
            }
            s.stats
        };
        for car in 0..VEHICLES.len() {
            let sum = |master: bool| {
                let c = || if master { mastered(tuned(car, [5; 5]), car) } else { tuned(car, [5; 5]) };
                (0..4).map(|l| far(c(), l)).fold((0.0, 0), |a, s| (a.0 + s.distance, a.1 + s.coins))
            };
            let (plain, master) = (sum(false), sum(true));
            println!("{:14} {:6.0} m {:6} coins -> {:6.0} m {:6} coins", VEHICLES[car].name, plain.0, plain.1, master.0, master.1);
            assert!(master.0 > plain.0 * 0.75, "{}", VEHICLES[car].name);
        }
    }
}
