//! Neck Flipper: a side-view hill driving game against the fuel gauge.

mod atlas;
mod backdrop;
mod audio;
mod content;
mod daily;
mod gfx;
mod save;
mod scene;
mod sim;
mod track;
mod ui;
mod water;

use audio::{Audio, Sfx};
use content::{DOUBLE, MAGNET, NITRO, LANDSCAPES, Surface, VEHICLES};
use gfx::{Gfx, Rgba, rgb};
use miniquad::*;
use daily::{Daily, PRIZES, Run};
use save::Save;
use ui::STAMP_AT;
use scene::{Camera, Float, Particle, View};
use sim::{End, Event, H, Sim, V, v};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Loading,
    Lands,
    Vehicles,
    Upgrades,
    Custom,
    Boosters,
    Daily,
    Drive,
    Paused,
    Over,
}

/// The tabs of the garage, from left to right.
pub const TABS: [Screen; 6] = [Screen::Lands, Screen::Vehicles, Screen::Upgrades, Screen::Custom, Screen::Boosters, Screen::Daily];

/// Everything a click or key can trigger.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Start,
    Pause,
    Resume,
    Garage(Screen),
    /// Show this card in the shop.
    Pick(usize),
    /// Move the belt one card back or on.
    Step(i32),
    /// A card on the belt: click to choose it, or drag the belt.
    Card(usize),
    Buy,
    Upgrade(usize),
    Sound,
    Fullscreen,
    Gas,
    Brake,
    /// Use one of the boosters bought in the garage.
    Boost(usize),
    BuyBooster(usize),
    /// Open the paint shop.
    Unlock,
    /// Try on, or wear, this choice for this part of the vehicle.
    Style(usize, usize),
    /// Drive one of today's challenges.
    Task(usize),
    /// Open the garage at this card, on the maps tab if true.
    Show(bool, usize),
}

/// Big tilted bonus text, like AIR TIME +75.
pub struct Popup {
    title: String,
    amount: String,
    age: f32,
    color: Rgba,
}

/// The driving keys that are down. With both pedals held, the one pressed last counts,
/// so a finger that lifts late never blocks the next move.
#[derive(Default)]
struct Feet {
    held: u8,
    braking: bool,
}

impl Feet {
    fn key(&mut self, key: KeyCode, down: bool) {
        use KeyCode::*;
        let Some(bit) = [Right, D, Up, W, Left, A, Down, S].iter().position(|&k| k == key) else { return };
        let was = self.held;
        self.held = if down { was | 1 << bit } else { was & !(1 << bit) };
        if self.held > was {
            self.braking = bit >= 4;
        }
    }

    fn gas(&self) -> bool {
        self.held & 0x0f != 0 && (!self.braking || self.held & 0xf0 == 0)
    }

    fn brake(&self) -> bool {
        self.held & 0xf0 != 0 && (self.braking || self.held & 0x0f == 0)
    }
}

/// The belt held by the mouse.
struct Drag {
    from: f32,
    /// Belt position when it was grabbed, and now.
    start: f32,
    now: f32,
    moved: bool,
}

/// The loading screen stays at least this many seconds, so it does not just flash by.
pub const LOADING: f32 = 2.2;

/// Seconds to hold R during a run.
const RESTART: f32 = 0.45;

pub struct Game {
    gfx: Gfx,
    audio: Audio,
    save: Save,
    sim: Sim,
    screen: Screen,
    /// Seconds on the current screen.
    age: f32,
    time: f32,
    last: f64,
    lag: f32,
    camera: Camera,
    fx: Vec<Particle>,
    floats: Vec<Float>,
    seed: i32,
    /// Clickable areas from the last frame: x, y, width, height.
    buttons: Vec<([f32; 4], Action)>,
    mouse: [f32; 2],
    mouse_down: bool,
    pointer: bool,
    held: Option<Action>,
    feet: Feet,
    /// R is down, and for how long.
    key_r: bool,
    restart: f32,
    /// Coming back from a pause, time picks up gently.
    resumed: bool,
    /// Leave the crash early.
    skip: bool,
    /// Seconds until progress is saved again, and until the next fuel warning.
    save_in: f32,
    warn_in: f32,
    /// Coins in a row, and when the last one was.
    streak: (u8, f32),
    /// The next distance with a prize.
    goal: u32,
    /// Best distance before this run. Zero once it is beaten.
    record: u32,
    /// How hard the camera shakes, 0..1.
    shake: f32,
    /// Challenges and mastery points when the run started.
    before: (Daily, u32),
    new_best: bool,
    banked: bool,
    stamped: bool,
    /// Vehicle or landscape shown in the garage.
    card: usize,
    /// Counts down while a refused purchase shakes.
    nope: f32,
    refused: Option<Action>,
    /// Where the belt is heading. It loops, so this counts on past the last card.
    belt: i32,
    drag: Option<Drag>,
    /// When the wheel last moved, and the part of a card it has turned.
    wheel: (f64, f32),
    /// The button the arrow keys are on, shown while the keyboard is in use.
    focus: Action,
    keys: bool,
    /// 0..1, how dark the world is while a new landscape replaces it.
    veil: f32,
    /// Vehicle and landscape standing in the garage.
    staged: (usize, usize),
    motion: ui::Motion,
    popups: Vec<Popup>,
    photo_taken: bool,
    /// Waves on the water, which wheels are in something wet, and how long they have been out.
    water: water::Water,
    wet: [bool; 2],
    dry: [f32; 2],
    /// Shop cards still to be painted.
    cards: Vec<usize>,
    /// A choice of paint, driver or wheels tried on but not paid for.
    trial: Option<(usize, usize)>,
    #[cfg(feature = "dev")]
    dev: dev::Dev,
}

impl Game {
    fn new(pixels: &[u8]) -> Game {
        let mut save = Save::load();
        save.refresh(daily::today().0);
        let sim = Game::fresh(&save);
        Game {
            gfx: Gfx::new(pixels),
            audio: Audio::new(save.muted),
            camera: Camera::snap(&sim),
            save,
            sim,
            screen: Screen::Loading,
            age: 0.0,
            time: 0.0,
            last: date::now(),
            lag: 0.0,
            fx: Vec::new(),
            floats: Vec::new(),
            seed: 0,
            buttons: Vec::new(),
            mouse: [-1.0; 2],
            mouse_down: false,
            pointer: true,
            held: None,
            feet: Feet::default(),
            key_r: false,
            restart: 0.0,
            resumed: false,
            skip: false,
            save_in: 0.0,
            warn_in: 0.0,
            streak: (0, 0.0),
            goal: 0,
            record: 0,
            shake: 0.0,
            before: Default::default(),
            new_best: false,
            banked: true,
            stamped: false,
            card: 0,
            nope: 0.0,
            refused: None,
            belt: 0,
            drag: None,
            wheel: (0.0, 0.0),
            focus: Action::Start,
            keys: true,
            veil: 0.0,
            staged: (usize::MAX, 0),
            motion: ui::Motion::default(),
            popups: Vec::new(),
            photo_taken: false,
            water: Default::default(),
            wet: [false; 2],
            dry: [0.0; 2],
            cards: (0..LANDSCAPES.len() + VEHICLES.len()).collect(),
            trial: None,
            #[cfg(feature = "dev")]
            dev: dev::Dev::new(),
        }
    }

    /// A new run with the vehicle, upgrades and landscape in use.
    fn fresh(save: &Save) -> Sim {
        let mut sim = Sim::new(save.car(save.vehicle), &LANDSCAPES[save.land]);
        sim.stock = save.boosters;
        sim.stock[NITRO] += sim.car.gains.free as u8;
        sim
    }

    /// Show the pointer while the mouse is in use, and hide it while the keyboard is.
    fn point(&mut self, on: bool) {
        if self.pointer != on {
            self.pointer = on;
            window::show_mouse(on);
        }
    }

    fn gas(&self) -> bool {
        self.feet.gas() || self.held == Some(Action::Gas)
    }

    fn brake(&self) -> bool {
        self.feet.brake() || self.held == Some(Action::Brake)
    }

    /// How many cards the open belt has.
    fn cards(&self) -> i32 {
        (if self.screen == Screen::Lands { LANDSCAPES.len() } else { VEHICLES.len() }) as i32
    }

    fn choosing(&self) -> bool {
        matches!(self.screen, Screen::Vehicles | Screen::Lands)
    }

    /// Paint this vehicle's shop card again.
    fn repaint(&mut self, car: usize) {
        self.cards.push(LANDSCAPES.len() + car);
    }

    /// Show the vehicle as it is worn, or as it is being tried on.
    fn dress(&mut self) {
        let mut look = self.save.looks[self.save.vehicle];
        if let Some((part, n)) = self.trial {
            look[part] = n as u8;
        }
        self.sim.car.gains.look = look;
    }

    /// Drop the chosen vehicle into the chosen landscape, where it bounces to rest.
    fn stage(&mut self) {
        let car = if self.screen == Screen::Vehicles { self.card } else { self.save.vehicle };
        let land = if self.screen == Screen::Lands { self.card } else { self.save.land };
        if self.staged == (car, land) {
            return;
        }
        self.staged = (car, land);
        self.sim = Sim::new(self.save.car(car), &LANDSCAPES[land]);
        for b in &mut self.sim.b {
            b.p.y += 0.7;
        }
        self.fx.clear();
        self.lag = 0.0;
    }

    /// The parked car in the middle, clear of whatever the open tab shows below it.
    fn garage_view(&mut self) -> Camera {
        let (zoom, floor) = if self.choosing() { (1.5, 0.64) } else { (1.3, 0.54) };
        let y = self.sim.track.height(0.0) + (floor - 0.55) * 10.5 / zoom;
        let x = -0.12 * 10.5 / zoom * self.gfx.w / self.gfx.h;
        Camera { p: v(x, y), zoom }
    }

    /// Move between buttons with the arrow keys: the nearest one that way.
    fn steer(&mut self, dx: f32, dy: f32) {
        use Action::*;
        let content = |a: &Action| matches!(a, Card(_) | Upgrade(_) | BuyBooster(_) | Task(_) | Unlock | Style(..));
        let from = self.focused();
        if matches!(from, Card(_)) && dx != 0.0 {
            return self.act(Step(dx as i32));
        }
        let garage = self.in_garage();
        // Paint, driver and wheels are rows of their own.
        let last = !matches!(from, Style(part, _) if part + 1 < content::parts(self.save.vehicle));
        if garage && content(&from) && dy > 0.0 && last {
            self.focus = Garage(self.screen);
        } else {
            let middle = |r: &[f32; 4]| [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
            let at = self.buttons.iter().find(|b| b.1 == from).map_or([self.gfx.w / 2.0, self.gfx.h * 0.75], |b| middle(&b.0));
            // Up from the bottom row and down from the corner both lead to what the tab offers.
            let inner = garage && dy != 0.0 && !content(&from);
            let row = self.gfx.h * 0.05;
            let near = |r: &[f32; 4]| {
                let [x, y] = middle(r);
                let (x, y) = (x - at[0], y - at[1]);
                let (along, aside) = (x * dx + y * dy, (x * dy).abs() + (y * dx).abs());
                // Sideways stays in the row.
                (along > 4.0 && (dy != 0.0 || aside < row)).then_some(along + aside * 2.0)
            };
            let best = self
                .buttons
                .iter()
                .filter(|b| b.1 != from && !matches!(b.1, Step(_)) && (!matches!(b.1, Card(_)) || b.1 == Card(self.card)))
                .filter(|b| !inner || content(&b.1))
                .filter_map(|b| near(&b.0).map(|d| (d, b.1)))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            self.focus = match best {
                Some((_, a)) => a,
                // Right from the last tile runs on to the main button.
                None if garage && content(&from) && dx > 0.0 => Start,
                None => return,
            };
        }
        // Moving over the choices tries them on.
        if let Style(..) = self.focus {
            return self.act(self.focus);
        }
        self.audio.play(Sfx::Click);
    }

    /// The belt counts as one button: its front card.
    fn focused(&self) -> Action {
        if matches!(self.focus, Action::Card(_)) { Action::Card(self.card) } else { self.focus }
    }

    /// Where the keyboard starts on each screen. Changing tabs from the tab row stays there.
    fn refocus(&mut self, before: Screen) {
        let tabs = !matches!(before, Screen::Loading | Screen::Paused | Screen::Over | Screen::Drive);
        if tabs && self.in_garage() && matches!(self.focus, Action::Garage(_)) {
            self.focus = Action::Garage(self.screen);
            return;
        }
        self.focus = match self.screen {
            Screen::Custom if self.save.shop => Action::Style(0, self.save.looks[self.save.vehicle][0] as usize),
            Screen::Custom => Action::Unlock,
            Screen::Paused => Action::Resume,
            Screen::Upgrades => Action::Upgrade(0),
            Screen::Boosters => Action::BuyBooster(0),
            Screen::Daily => self.save.daily.tasks.iter().position(|t| !t.finished()).map_or(Action::Start, Action::Task),
            Screen::Vehicles | Screen::Lands => Action::Card(self.card),
            Screen::Loading | Screen::Over | Screen::Drive => Action::Start,
        };
    }

    fn go(&mut self, screen: Screen) {
        let before = self.screen;
        self.screen = screen;
        self.age = 0.0;
        self.refocus(before);
    }

    /// Add this run's earnings to the save, once.
    fn bank(&mut self) {
        if self.banked {
            return;
        }
        self.banked = true;
        let stats = self.sim.stats;
        let gold = self.save.car(self.save.vehicle).gains.gold;
        let run = Run { stats: &stats, car: self.save.vehicle, land: self.save.land, boosted: self.sim.used.is_some() };
        self.new_best = self.save.add(&run);
        // A vehicle that has just turned gold needs a new picture.
        if gold != self.save.car(self.save.vehicle).gains.gold {
            self.repaint(self.save.vehicle);
        }
        self.save.store();
    }

    /// Save what the run has earned so far, so nothing is lost if the game is closed or killed.
    fn checkpoint(&mut self) {
        self.save_in = 5.0;
        if !self.banked {
            let mut save = self.save.clone();
            save.add(&Run { stats: &self.sim.stats, car: save.vehicle, land: save.land, boosted: self.sim.used.is_some() });
            save.store();
        }
    }

    fn new_day(&mut self) {
        if self.save.refresh(daily::today().0) {
            self.save.store();
        }
    }

    fn act(&mut self, a: Action) {
        self.motion.tap(a);
        match a {
            Action::Start => {
                self.trial = None;
                self.bank();
                self.new_day();
                self.before = (self.save.daily.clone(), self.save.mastery[self.save.vehicle]);
                // Leaving the garage, the camera pulls back from the parked car.
                let from = self.in_garage().then(|| Camera { p: self.camera.p, zoom: self.camera.zoom });
                self.reset();
                self.camera = from.unwrap_or(Camera::snap(&self.sim));
                self.banked = false;
                self.record = self.save.best[self.save.land];
                self.goal = content::next_goal(self.record);
                self.go(Screen::Drive);
            }
            Action::Garage(tab) => {
                self.bank();
                self.new_day();
                let arriving = !self.in_garage();
                let first = self.screen == Screen::Loading;
                self.trial = None;
                if arriving {
                    // The menu picture fades into the garage.
                    self.veil = if first { 1.0 } else { 0.0 };
                    self.reset();
                    self.staged = (usize::MAX, 0);
                }
                self.card = if tab == Screen::Lands { self.save.land } else { self.save.vehicle };
                self.belt = self.card as i32;
                self.drag = None;
                self.motion.belt = (self.card as f32, 0.0);
                self.go(tab);
                self.stage();
                self.dress();
                if arriving {
                    self.camera = self.garage_view();
                }
                if first {
                    return;
                }
            }
            Action::Task(i) => {
                // Take what it asks for and go.
                let t = self.save.daily.tasks[i];
                self.save.vehicle = t.car.unwrap_or(self.save.vehicle);
                self.save.land = t.land.unwrap_or(self.save.land);
                self.save.store();
                self.staged = (usize::MAX, 0);
                self.stage();
                return self.act(Action::Start);
            }
            Action::Step(d) => {
                let n = self.cards();
                self.act(Action::Pick((self.belt + d).rem_euclid(n) as usize));
                return;
            }
            Action::Card(i) => {
                self.act(Action::Pick(i));
                return;
            }
            Action::Pick(i) => {
                // Take the short way round the loop.
                let n = self.cards();
                let d = (i as i32 - self.belt).rem_euclid(n);
                self.belt += if d > n / 2 { d - n } else { d };
                self.card = i;
                if self.screen == Screen::Vehicles && self.save.owns_vehicle(i) {
                    self.save.vehicle = i;
                } else if self.screen == Screen::Lands && self.save.owns_land(i) {
                    self.save.land = i;
                }
                self.save.store();
                // A new vehicle drops straight in. A new map waits for the world to go dark.
                if self.screen == Screen::Vehicles {
                    self.stage();
                }
            }
            Action::Style(part, n) => {
                self.focus = a;
                self.trial = None;
                if self.save.has(self.save.vehicle, part, n) {
                    self.save.wear(part, n);
                    self.save.store();
                    self.repaint(self.save.vehicle);
                } else {
                    self.trial = Some((part, n));
                }
                self.dress();
            }
            Action::Buy | Action::Upgrade(_) | Action::BuyBooster(_) | Action::Unlock => {
                let done = match a {
                    Action::Unlock => self.save.open_shop(),
                    Action::Buy if self.screen == Screen::Custom => self.trial.is_some_and(|(part, n)| self.save.wear(part, n)),
                    Action::BuyBooster(i) => self.save.buy_booster(i),
                    Action::Upgrade(part) => self.save.upgrade(part),
                    _ if self.screen == Screen::Lands => self.save.buy_land(self.card),
                    _ => self.save.buy_vehicle(self.card),
                };
                if done {
                    self.nope = 0.0;
                    self.refused = None;
                    self.save.store();
                    if self.screen == Screen::Custom {
                        self.trial = None;
                        self.repaint(self.save.vehicle);
                        self.dress();
                        self.sim.b[0].v.y += 1.6;
                        if a == Action::Unlock {
                            self.focus = Action::Style(0, self.save.looks[self.save.vehicle][0] as usize);
                        }
                    } else if !matches!(a, Action::BuyBooster(_)) {
                        self.staged = (usize::MAX, 0);
                        self.stage();
                    }
                } else {
                    self.nope = 0.5;
                    self.refused = Some(a);
                }
                self.audio.play(if done { Sfx::Buy } else { Sfx::Nope });
                return;
            }
            Action::Pause if self.screen == Screen::Drive => {
                self.held = None;
                self.checkpoint();
                self.go(Screen::Paused);
            }
            Action::Resume if self.screen == Screen::Paused => {
                self.go(Screen::Drive);
                self.resumed = true;
            }
            Action::Show(lands, i) => {
                self.act(Action::Garage(if lands { Screen::Lands } else { Screen::Vehicles }));
                self.act(Action::Pick(i));
                return;
            }
            Action::Sound => {
                self.save.muted = !self.save.muted;
                self.audio.mute(self.save.muted);
                self.save.store();
            }
            Action::Fullscreen => {
                self.save.fullscreen = !self.save.fullscreen;
                window::set_fullscreen(self.save.fullscreen);
                self.save.store();
            }
            Action::Boost(i) => {
                if self.screen != Screen::Drive {
                    return;
                }
                if self.sim.boost(i) {
                    // Used up for good, even if the run is abandoned.
                    if !(i == NITRO && self.sim.car.gains.free) {
                        self.save.boosters[i] -= 1;
                    }
                    self.save.store();
                    self.audio.play(if i == NITRO { Sfx::Boost } else { Sfx::Power });
                } else if self.sim.end.is_none() && self.sim.active.iter().all(|&t| t <= 0.0) {
                    self.audio.play(Sfx::Nope);
                }
                return;
            }
            Action::Gas | Action::Brake => {
                self.held = Some(a);
                return;
            }
            _ => return,
        }
        self.audio.play(Sfx::Click);
    }

    fn reset(&mut self) {
        self.sim = Game::fresh(&self.save);
        self.camera = Camera::snap(&self.sim);
        self.fx.clear();
        self.floats.clear();
        self.popups.clear();
        self.lag = 0.0;
        self.stamped = false;
        self.photo_taken = false;
        self.banked = true;
        self.restart = 0.0;
        self.resumed = false;
        self.skip = false;
        self.streak = (0, 0.0);
        self.shake = 0.0;
    }

    fn popup(&mut self, title: &str, amount: String, color: Rgba) {
        // A repeat of the same bonus replaces the old text.
        self.popups.retain(|p| p.title != title);
        self.popups.push(Popup { title: title.into(), amount, age: 0.0, color });
    }

    fn button_at(&self, [x, y]: [f32; 2]) -> Option<Action> {
        // Later buttons are drawn on top.
        let hit = |r: &[f32; 4]| (r[0]..r[0] + r[2]).contains(&x) && (r[1]..r[1] + r[3]).contains(&y);
        self.buttons.iter().rev().find(|(r, _)| hit(r)).map(|b| b.1)
    }

    fn in_garage(&self) -> bool {
        matches!(self.screen, Screen::Vehicles | Screen::Lands | Screen::Upgrades | Screen::Custom | Screen::Boosters | Screen::Daily)
    }

    fn rnd(&mut self) -> f32 {
        self.seed = self.seed.wrapping_add(1);
        track::rand(99, self.seed, 0)
    }

    fn burst(&mut self, at: V, n: usize, speed: f32, size: f32, life: f32, color: Rgba) {
        for _ in 0..n.min(400usize.saturating_sub(self.fx.len())) {
            let dir = v(speed * (0.3 + 0.7 * self.rnd()), 0.0).rot(self.rnd() * core::f32::consts::TAU);
            let life = life * (0.6 + 0.4 * self.rnd());
            self.fx.push(Particle { p: at, v: dir, life, max: life, size, color, drop: false });
        }
    }

    fn float(&mut self, p: V, text: String, size: f32, color: Rgba) {
        self.floats.push(Float { p, text, age: 0.0, color, size });
    }

    fn react(&mut self) {
        let top = self.sim.b[0].p + v(0.0, 1.9);
        for e in std::mem::take(&mut self.sim.events) {
            match e {
                Event::Coin(n, at) => {
                    // A row of coins climbs the scale.
                    let (n_row, last) = self.streak;
                    let row = if self.time - last < 0.6 { (n_row + 1).min(5) } else { 0 };
                    self.streak = (row, self.time);
                    self.audio.play(Sfx::Coin(row));
                    self.burst(at, 4, 2.0, 0.22, 0.4, rgb(0xffe27a));
                    self.float(at, format!("+{n}"), 24.0, rgb(0xffe27a));
                }
                Event::Gem(at) => {
                    self.audio.play(Sfx::Gem);
                    self.burst(at, 14, 3.5, 0.3, 0.7, rgb(0xff8fb8));
                    self.float(at, format!("+{} GEM", self.sim.car.gains.gems), 34.0, rgb(0xffa3c4));
                }
                Event::Fuel(at) => {
                    self.audio.play(Sfx::Fuel);
                    self.burst(at, 8, 2.5, 0.3, 0.5, rgb(0xffb08a));
                    self.float(at, "FULL TANK".into(), 34.0, rgb(0xffc9a8));
                }
                Event::Flip(back, n, count) => {
                    self.audio.play(Sfx::Flip);
                    let name = if back { "BACK FLIP" } else { "FRONT FLIP" };
                    let title = if count > 1 { format!("{name} x{count}") } else { name.into() };
                    self.popup(&title, format!("+{n}"), rgb(0xffd45a));
                    if count == 2 {
                        self.audio.play(Sfx::Gem);
                        self.float(top, "+1 GEM".into(), 38.0, rgb(0xffa3c4));
                    }
                }
                Event::AirTime(n) => {
                    self.audio.play(Sfx::Coin(4));
                    self.popup("AIR TIME", format!("+{n}"), rgb(0xffffff));
                }
                Event::Land(hit) => {
                    if hit > 2.5 {
                        self.audio.play(Sfx::Land);
                        self.shake = self.shake.max(((hit - 4.0) / 10.0).clamp(0.0, 0.7));
                        for i in 1..3 {
                            let at = self.sim.b[i].p - v(0.0, self.sim.car.wheel_r[i - 1]);
                            self.burst(at, 5, 1.8, 0.55, 0.6, self.sim.track.land.dust);
                        }
                    }
                }
                Event::Down(end, n) => {
                    if end != End::Fuel {
                        self.audio.play(Sfx::Crash);
                        self.shake = 1.0;
                        let at = self.sim.head();
                        self.burst(at, 14, 4.0, 0.4, 0.8, rgb(0xfff1d0));
                    }
                    if n > 0 {
                        self.popup("NECK FLIP", format!("+{n}"), rgb(0xff7a60));
                    }
                }
            }
        }
    }

    fn advance(&mut self, dt: f32) {
        self.motion.dt = dt;
        self.age += dt;
        if self.screen == Screen::Paused {
            return;
        }
        self.time += dt;
        self.nope = (self.nope - dt).max(0.0);
        for p in &mut self.popups {
            p.age += dt;
        }
        self.popups.retain(|p| p.age < 1.5);

        let playing = self.screen == Screen::Drive;
        // Time picks up gently after a pause, and slows for an instant when the driver goes down.
        let mut pace = if playing && self.resumed { (0.1 + self.age / 0.8).min(1.0) } else { 1.0 };
        if playing && self.sim.end.is_some_and(|e| e != End::Fuel) && self.sim.since_end < 0.25 {
            pace *= 0.35;
        }
        let real = dt;
        let dt = dt * pace;
        self.shake = (self.shake - real * 3.0).max(0.0);
        if playing {
            self.run_rules(real);
        }
        let (gas, brake) = (playing && self.gas(), playing && self.brake());
        #[cfg(feature = "dev")]
        let (gas, brake) = if playing { self.dev.drive(&mut self.sim, gas, brake) } else { (gas, brake) };
        self.lag += dt;
        while self.lag >= H {
            self.lag -= H;
            if !playing && self.screen != Screen::Over {
                self.sim.fuel = 1.0; // the parked car never runs dry
            }
            self.sim.step(gas, brake);
        }
        self.react();
        // The world goes dark before it changes, and comes back as the new one.
        if self.screen == Screen::Lands && self.staged.1 != self.card {
            self.veil += dt * 9.0;
            if self.veil >= 1.0 {
                self.veil = 1.0;
                self.stage();
            }
        } else {
            self.veil = (self.veil - dt * 4.0).max(0.0);
        }
        if self.in_garage() {
            let (want, k) = (self.garage_view(), 1.0 - (-dt * 9.0).exp());
            self.camera.p = self.camera.p + (want.p - self.camera.p) * k;
            self.camera.zoom += (want.zoom - self.camera.zoom) * k;
        } else {
            self.camera.follow(&self.sim, dt);
        }

        self.wade(dt);
        // Dust from driven wheels.
        if gas && self.sim.fuel > 0.0 && self.fx.len() < 120 {
            for i in 0..2 {
                let w = self.sim.b[i + 1];
                let slip = (w.v.x + w.w * self.sim.car.wheel_r[i]).abs();
                let dusty = matches!(self.sim.on[i].0, Surface::Plain | Surface::Sand);
                if dusty && self.sim.grounded[i] && self.rnd() < dt * (6.0 + slip * 14.0) {
                    let (a, b) = (self.rnd(), self.rnd());
                    let life = 0.5 + 0.4 * a;
                    self.fx.push(Particle {
                        p: w.p - v(0.15, self.sim.car.wheel_r[i]),
                        v: v(w.v.x * 0.3 - 1.5 * a, 0.6 + 1.2 * b),
                        life,
                        max: life,
                        size: 0.45 + 0.3 * b,
                        color: gfx::alpha(self.sim.track.land.dust, 0.7),
                        drop: false,
                    });
                }
            }
        }
        if self.sim.active[NITRO] > 0.0 {
            for _ in 0..2 {
                let (a, b) = (self.rnd(), self.rnd());
                let body = self.sim.b[0];
                let back = self.sim.car.exhaust();
                let p = body.p + (back - v(1.2 * a, 0.0)).rot(body.a);
                let v = body.v * 0.25 + v(-5.0 - 4.0 * a, 2.4 * b - 1.2).rot(body.a);
                let life = 0.35 + 0.35 * b;
                let color = if a < 0.5 { rgb(0xffb03a) } else { gfx::alpha(rgb(0xd8ccc8), 0.7) };
                self.fx.push(Particle { p, v, life, max: life, size: 0.3 + 0.4 * b, color, drop: false });
            }
        }
        for p in &mut self.fx {
            p.p = p.p + p.v * dt;
            p.life -= dt;
            if p.drop {
                p.v = p.v * (1.0 - 0.5 * dt) - v(0.0, self.sim.track.land.gravity.max(5.0) * dt);
                // Falling back into the water it makes a ring; on land it is gone.
                if p.v.y < 0.0 {
                    let pool = self.sim.track.patch_at(p.p.x).filter(|k| k.surface == Surface::Water).map(|k| k.level);
                    if pool.is_some_and(|y| p.p.y < y) {
                        self.water.push(p.p.x, 0.2, p.v.y * p.size * 0.5);
                        p.life = 0.0;
                    } else if p.p.y < self.sim.track.height(p.p.x) {
                        p.life = 0.0;
                    }
                }
            } else {
                p.v = p.v * (1.0 - 2.0 * dt);
            }
        }
        self.fx.retain(|p| p.life > 0.0);
        for f in &mut self.floats {
            f.age += dt;
        }
        self.floats.retain(|f| f.age < 1.4);

        if playing && self.sim.end.is_some() && self.sim.since_end > if self.skip { 0.2 } else { 1.2 } {
            self.bank();
            self.held = None;
            self.go(Screen::Over);
        }
        if self.screen == Screen::Over && self.age > STAMP_AT && !self.stamped {
            self.stamped = true;
            self.audio.play(Sfx::Stamp);
        }
    }

    /// Water, mud and sand thrown up by the wheels.
    fn wade(&mut self, dt: f32) {
        let at = self.sim.b[0].p.x;
        self.water.update(&self.sim.track, at, dt);
        for i in 0..2 {
            let (what, deep) = self.sim.on[i];
            let (w, r) = (self.sim.b[i + 1], self.sim.car.wheel_r[i]);
            let wet = matches!(what, Surface::Water | Surface::Mud) && deep > 0.0;
            let entered = wet && !self.wet[i];
            // Bouncing on the surface is not leaving it.
            self.dry[i] = if wet { 0.0 } else { self.dry[i] + dt };
            self.wet[i] = wet || (self.wet[i] && self.dry[i] < 0.35);
            let land = self.sim.track.land;
            let top = self.sim.track.patch_at(w.p.x).map_or(w.p.y - r, |p| if p.surface == Surface::Water { p.level } else { w.p.y - r * 0.8 });
            let (speed, ahead) = (w.v.len(), if w.v.x < 0.0 { -1.0 } else { 1.0 });
            // How fast the tread itself throws things backwards.
            let tread = (-w.w * r).abs();
            let clear = gfx::mix(rgb(0xd4f0fc), land.sky[1], 0.25);
            let brown = rgb(0x5c3a24);
            if what == Surface::Sand && speed > 1.0 && self.rnd() < dt * deep * speed * 6.0 {
                let (a, b) = (self.rnd(), self.rnd());
                let life = 0.4 + 0.3 * b;
                let v = v(w.v.x * 0.4 - ahead * (0.6 + 1.6 * b), 1.0 + speed * 0.3 * a);
                self.fx.push(Particle { p: w.p - V { x: 0.1, y: r * 0.4 }, v, life, max: life, size: 0.5, color: land.top[1], drop: false });
            }
            if !wet {
                continue;
            }
            let color = if what == Surface::Water { clear } else { brown };
            if entered {
                // A crown of water, bigger the harder it lands.
                let hit = (speed * 0.55 + (-w.v.y).max(0.0)).min(12.0);
                if what == Surface::Water {
                    self.water.push(w.p.x, r * 1.5, -hit * 0.42);
                    self.water.push(w.p.x + ahead * r * 2.2, r, hit * 0.4);
                    if hit > 1.5 {
                        self.audio.play(Sfx::Splash);
                    }
                }
                for n in 0..(8.0 + hit * 5.0) as i32 {
                    let side = if n % 3 == 0 { -ahead } else { ahead };
                    let (a, b) = (self.rnd(), self.rnd());
                    let p = v(w.p.x + side * r * (0.6 + 0.6 * a), top);
                    let v = v(w.v.x * 0.45 + side * hit * (0.12 + 0.4 * a), hit * (0.3 + 0.55 * b));
                    self.drop(p, v, 0.07 + 0.2 * a * b, color);
                }
                self.mist(v(w.p.x, top + 0.2), v(w.v.x * 0.4, hit * 0.25), 0.5 + 0.06 * hit, color);
            }
            let push = speed.max(tread * 0.6);
            if push < 0.8 {
                continue;
            }
            if what == Surface::Water {
                // A bow wave in front and a trough behind.
                self.water.push(w.p.x + ahead * r * 1.1, r * 0.8, push * dt * 1.7);
                self.water.push(w.p.x - ahead * r * 0.7, r, -push * dt * 1.5);
            }
            // The rooster tail, thrown up behind by the tread, and spray pushed out in front.
            let mut due = push * dt * 15.0 * if what == Surface::Mud { 0.35 } else { 1.0 };
            while due > 0.0 {
                if self.rnd() < due {
                    let (a, b, c) = (self.rnd(), self.rnd(), self.rnd());
                    let back = c < 0.65;
                    let (p, v) = if back {
                        (v(w.p.x - ahead * r * 0.9, top + 0.05), v(w.v.x * 0.35 - ahead * push * (0.1 + 0.25 * a), 1.2 + push * (0.18 + 0.42 * b)))
                    } else {
                        (v(w.p.x + ahead * r, top + 0.05), v(w.v.x + ahead * (0.5 + 1.5 * a), 0.8 + push * 0.28 * b))
                    };
                    self.drop(p, v, 0.06 + 0.17 * a * b + 0.04 * c, color);
                }
                due -= 1.0;
            }
            if self.rnd() < push * dt * 1.6 {
                self.mist(v(w.p.x - ahead * r, top + 0.15), v(w.v.x * 0.3, 0.6 + push * 0.12), 0.4 + 0.03 * push, color);
            }
        }
    }

    fn drop(&mut self, p: V, v: V, size: f32, color: Rgba) {
        if self.fx.len() < 600 {
            self.fx.push(Particle { p, v, life: 1.6, max: 1.6, size, color, drop: true });
        }
    }

    fn mist(&mut self, p: V, v: V, size: f32, color: Rgba) {
        if self.fx.len() < 600 {
            self.fx.push(Particle { p, v, life: 0.55, max: 0.55, size, color: gfx::alpha(color, 0.4), drop: false });
        }
    }

    /// What happens around the driving: goals, the record, warnings, saving and restarting.
    fn run_rules(&mut self, dt: f32) {
        self.save_in -= dt;
        if self.save_in <= 0.0 {
            self.checkpoint();
        }
        let metres = self.sim.stats.distance as u32;
        while metres >= self.goal {
            let prize = (content::goal_prize(self.goal) as f32 * self.sim.car.gains.prizes) as u32;
            self.sim.stats.coins += prize;
            self.popup(&format!("{} m", self.goal), format!("+{prize}"), rgb(0xffd45a));
            self.audio.play(Sfx::Flip);
            self.goal = content::next_goal(self.goal);
        }
        if self.record > 0 && metres > self.record {
            self.popup("NEW RECORD", format!("{metres} m"), rgb(0xffd45a));
            self.audio.play(Sfx::Power);
            self.record = 0;
        }
        // Challenges are paid the moment they are done.
        let stats = self.sim.stats;
        let (now, extra) = self.save.claim(&Run { stats: &stats, car: self.save.vehicle, land: self.save.land, boosted: self.sim.used.is_some() });
        for i in (0..3).filter(|&i| now[i]) {
            let prize = match PRIZES[i] {
                content::Price::Coins(n) => format!("+{n}"),
                content::Price::Gems(n) => format!("+{n} GEMS"),
            };
            self.popup(&self.save.daily.tasks[i].text(), prize, rgb(0x8fe07a));
        }
        if extra > 0 {
            self.popup(&format!("STREAK {}", self.save.daily.streak), format!("+{extra}"), rgb(0x8fe07a));
        }
        if now.contains(&true) {
            self.audio.play(if extra > 0 { Sfx::Buy } else { Sfx::Power });
            self.checkpoint();
        }
        self.warn_in -= dt;
        if self.sim.fuel < 0.2 && self.sim.fuel > 0.0 && self.sim.end.is_none() && self.warn_in <= 0.0 {
            self.warn_in = 0.9;
            self.audio.play(Sfx::Low);
        }
        // R sits beside the driving keys, so a run only restarts when it is held.
        self.restart = if self.key_r { self.restart + dt } else { 0.0 };
        if self.restart > RESTART {
            self.key_r = false;
            self.act(Action::Start);
        }
    }

    /// Whether the picture changes by itself. If not, the game sleeps until input arrives.
    fn animated(&self) -> bool {
        match self.screen {
            Screen::Paused => self.motion.busy,
            Screen::Over => self.age < 4.0 || self.motion.busy,
            _ => true,
        }
    }
}

impl EventHandler for Game {
    fn update(&mut self) {
        let now = date::now();
        let dt = ((now - self.last) as f32).clamp(0.0, 0.05);
        self.last = now;
        self.advance(dt);
        let s = &self.sim;
        let on = self.screen == Screen::Drive && s.fuel > 0.0 && s.end.is_none();
        let spin = s.wheel_speed() / s.car.top_speed;
        self.audio.music(match self.screen {
            Screen::Paused => 0.0,
            Screen::Drive => 0.6,
            _ => 1.0,
        });
        self.audio.engine(on, spin.min(1.2), s.throttle);
    }

    fn draw(&mut self) {
        if self.screen == Screen::Drive && self.sim.end.is_some() && !self.photo_taken && self.sim.since_end > 0.16 {
            self.photo_taken = true;
            let shot = Camera { p: self.sim.b[0].p + v(0.6, -0.3), zoom: 1.75 };
            let (sim, time, fx, water) = (&mut self.sim, self.time, &self.fx, &self.water);
            self.gfx.take_photo(|g| {
                let view = View::new(g, &shot);
                scene::draw(g, sim, &view, 0.0, time, fx, &[], water);
            });
        }
        // One card for each frame while loading, so the bar moves. Later changes are few.
        if self.screen == Screen::Loading {
            if let Some(i) = self.cards.pop() {
                ui::cards(&mut self.gfx, &self.save, &[i]);
            } else if self.age > LOADING {
                self.act(Action::Garage(Screen::Vehicles));
            }
        } else if self.in_garage() && !self.cards.is_empty() {
            ui::cards(&mut self.gfx, &self.save, &std::mem::take(&mut self.cards));
        }
        self.gfx.begin();
        let jolt = self.shake * self.shake * 0.16;
        let eye = Camera { p: self.camera.p + v((self.time * 71.0).sin(), (self.time * 97.0).cos()) * jolt, zoom: self.camera.zoom };
        let view = View::new(&self.gfx, &eye);
        if self.screen == Screen::Loading {
            scene::poster(&mut self.gfx, &self.save.car(self.save.vehicle), &LANDSCAPES[self.save.land], self.time);
        } else {
            scene::draw(&mut self.gfx, &mut self.sim, &view, self.lag, self.time, &self.fx, &self.floats, &self.water);
        }
        ui::draw(self);
        #[cfg(feature = "dev")]
        let shot = self.dev.tick(self.screen);
        self.gfx.end();
        #[cfg(feature = "dev")]
        if let Some(a) = shot {
            self.dev.after_draw(self.gfx.w as i32, self.gfx.h as i32, a);
            if let Some(k) = self.dev.key.take() {
                let [release, press] = self.dev.how;
                if !release {
                    self.key_down_event(k, KeyMods::default(), false);
                }
                if !press {
                    self.key_up_event(k, KeyMods::default());
                }
                println!("{k:?} -> {:?} {:?}", self.screen, self.focused());
            }
            if let Some(d) = self.dev.wheel.take() {
                self.mouse_wheel_event(d, 0.0);
                println!("wheel {d} -> card {}", self.card);
            }
            if let Some((what, x, y)) = self.dev.pointer.take() {
                println!("{} {x} -> card {}", what as char, self.card);
                match what {
                    b'd' => self.mouse_button_down_event(MouseButton::Left, x, y),
                    b'm' => self.mouse_motion_event(x, y),
                    _ => self.mouse_button_up_event(MouseButton::Left, x, y),
                }
            }
            if let Some(a) = self.dev.next_action() {
                self.act(a);
            }
        }
        if self.animated() {
            window::schedule_update();
        }
    }

    fn resize_event(&mut self, _w: f32, _h: f32) {
        window::schedule_update();
    }

    fn mouse_motion_event(&mut self, x: f32, y: f32) {
        self.keys = false;
        self.point(true);
        let before = self.button_at(self.mouse);
        self.mouse = [x, y];
        let now = self.button_at(self.mouse);
        // Sliding between pedals with the button held switches pedal.
        if let Some(d) = &mut self.drag {
            // Swiping right brings on the cards from the right.
            let by = (x - d.from) / ui::belt_step(&self.gfx);
            d.moved |= by.abs() > 0.03;
            if d.moved {
                d.now = d.start + by;
                let n = if self.screen == Screen::Lands { LANDSCAPES.len() } else { VEHICLES.len() } as i32;
                self.belt = d.now.round() as i32;
                self.card = self.belt.rem_euclid(n) as usize;
                if self.screen == Screen::Vehicles {
                    self.stage();
                }
            }
            window::schedule_update();
        }
        if self.mouse_down && self.held.is_some() {
            self.held = now.filter(|a| matches!(a, Action::Gas | Action::Brake)).or(self.held);
        }
        if before != now {
            window::schedule_update();
        }
    }

    fn mouse_button_down_event(&mut self, b: MouseButton, x: f32, y: f32) {
        if b != MouseButton::Left {
            return;
        }
        self.mouse = [x, y];
        self.mouse_down = true;
        if let Some(Action::Card(_)) = self.button_at(self.mouse) {
            let at = self.motion.belt.0;
            self.drag = Some(Drag { from: x, start: at, now: at, moved: false });
        } else if let Some(a) = self.button_at(self.mouse) {
            self.act(a);
        } else if self.screen == Screen::Over && self.age > STAMP_AT {
            self.act(Action::Garage(Screen::Vehicles));
        }
        window::schedule_update();
    }

    fn mouse_button_up_event(&mut self, b: MouseButton, _x: f32, _y: f32) {
        if b == MouseButton::Left {
            self.mouse_down = false;
            self.held = None;
            if let Some(d) = self.drag.take() {
                // Let go and it runs on a little, then settles on a card.
                let a = if d.moved {
                    let to = (d.now + (self.motion.belt.1 * 0.1).clamp(-2.0, 2.0)).round() as i32;
                    self.belt = to;
                    Some(Action::Pick(to.rem_euclid(self.cards()) as usize))
                } else {
                    self.button_at(self.mouse)
                };
                if let Some(a) = a {
                    self.act(a);
                }
            }
            window::schedule_update();
        }
    }

    fn mouse_wheel_event(&mut self, x: f32, y: f32) {
        let d = if y != 0.0 { -y } else { x };
        if self.choosing() && self.drag.is_none() && d != 0.0 {
            // A mouse wheel turns one card per notch. A touchpad sends a stream of small
            // notches, so there a few of them make one card.
            let now = date::now();
            let (last, sum) = self.wheel;
            let sum = if now - last > 0.12 || sum * d < 0.0 { d.signum() } else { sum + d.signum() * 0.25 };
            self.wheel = (now, sum - sum.trunc());
            if sum.trunc() != 0.0 {
                self.act(Action::Step(sum.trunc() as i32));
            }
            window::schedule_update();
        }
    }

    fn key_down_event(&mut self, key: KeyCode, mods: KeyMods, repeat: bool) {
        if !repeat {
            self.feet.key(key, true);
            self.point(false);
        }
        use KeyCode::*;
        let key = if key == Backspace && self.screen != Screen::Drive { Escape } else { key };
        if key == Q && mods.ctrl {
            return window::order_quit();
        }
        let shop = self.choosing();
        // Holding an arrow keeps the belt running.
        let belt = shop && matches!(self.focus, Action::Card(_));
        if repeat && !(belt && matches!(key, Left | Right | A | D)) {
            return;
        }
        if self.screen != Screen::Drive {
            self.keys = true;
            window::schedule_update();
            match key {
                Left | A => return self.steer(-1.0, 0.0),
                Right | D => return self.steer(1.0, 0.0),
                Up | W => return self.steer(0.0, -1.0),
                Down | S => return self.steer(0.0, 1.0),
                Enter | Space if !mods.alt && !belt => {
                    // A run that just ended ignores a key still being hammered.
                    let ready = self.screen != Screen::Over || self.age > 0.4;
                    let mut a = self.focused();
                    if matches!(a, Action::Style(p, n) if self.trial == Some((p, n))) {
                        a = Action::Buy;
                    }
                    if ready && self.buttons.iter().any(|b| b.1 == a) {
                        self.act(a);
                    }
                    return;
                }
                _ => {}
            }
        }
        let owned = match self.screen {
            Screen::Vehicles => self.save.owns_vehicle(self.card),
            Screen::Lands => self.save.owns_land(self.card),
            _ => true,
        };
        let garage = Action::Garage(Screen::Vehicles);
        let a = match (key, self.screen) {
            (M, _) => Action::Sound,
            (F11 | F, _) => Action::Fullscreen,
            (Enter, _) if mods.alt => Action::Fullscreen,
            (R, Screen::Drive) if self.sim.end.is_none() => return self.key_r = true,
            // Nobody has to watch the whole crash.
            (Enter | Space, Screen::Drive) if self.sim.end.is_some() => return self.skip = true,
            (Escape | P, Screen::Drive) => Action::Pause,
            (Escape | P, Screen::Paused) => Action::Resume,
            (Space | Key1, Screen::Drive) => Action::Boost(NITRO),
            (Key2, Screen::Drive) => Action::Boost(MAGNET),
            (Key3, Screen::Drive) => Action::Boost(DOUBLE),
            (R, Screen::Paused | Screen::Over | Screen::Drive) => Action::Start,
            (Escape, Screen::Over) => garage,
            // Esc alone never closes the game. It gives the window its close button back.
            (Escape, Screen::Loading | Screen::Vehicles) if self.save.fullscreen => Action::Fullscreen,
            (Tab, _) if self.in_garage() => {
                let at = TABS.iter().position(|&t| t == self.screen).unwrap_or(0);
                Action::Garage(TABS[(at + if mods.shift { TABS.len() - 1 } else { 1 }) % TABS.len()])
            }
            (Escape, Screen::Lands | Screen::Upgrades | Screen::Custom | Screen::Boosters | Screen::Daily) => garage,
            (Key1 | Key2 | Key3 | Key4 | Key5 | Key6, _) if self.in_garage() => Action::Garage(TABS[key as usize - Key1 as usize]),
            (Enter | Space, _) if belt => if owned { Action::Start } else { Action::Buy },
            _ => return,
        };
        self.act(a);
        window::schedule_update();
    }

    fn key_up_event(&mut self, key: KeyCode, _mods: KeyMods) {
        match key {
            KeyCode::R => self.key_r = false,
            _ => self.feet.key(key, false),
        }
    }

    /// On X11 this also fires when the window loses focus.
    fn window_minimized_event(&mut self) {
        self.feet = Feet::default();
        self.key_r = false;
        self.held = None;
        #[cfg(feature = "dev")]
        return;
        #[cfg(not(feature = "dev"))]
        {
            self.act(Action::Pause);
            window::schedule_update();
        }
    }

    fn window_restored_event(&mut self) {
        window::schedule_update();
    }

    fn quit_requested_event(&mut self) {
        self.bank();
    }
}

fn main() {
    if !save::only_copy() {
        println!("Neck Flipper is already open.");
        return;
    }
    let pixels = gfx::load_atlas();
    let conf = conf::Conf {
        window_title: "Neck Flipper".into(),
        // Store screenshots are taken in a larger window, with NF_HD=1.
        window_width: if cfg!(feature = "dev") && std::env::var_os("NF_HD").is_some() { 1680 } else { 1280 },
        window_height: if cfg!(feature = "dev") && std::env::var_os("NF_HD").is_some() { 945 } else { 720 },
        fullscreen: Save::load().fullscreen,
        sample_count: 4,
        icon: gfx::icon(),
        platform: conf::Platform {
            linux_backend: conf::LinuxBackend::X11WithWaylandFallback,
            blocking_event_loop: true,
            linux_wm_class: "neck-flipper",
            ..Default::default()
        },
        ..Default::default()
    };
    miniquad::start(conf, move || Box::new(Game::new(&pixels)));
}

/// Scripted play and screenshots: NF_SCRIPT="bot;shot 5 a.ppm;act Pause;shot 0.2 b.ppm;quit".
#[cfg(feature = "dev")]
mod dev {
    use super::*;

    pub struct Dev {
        script: std::collections::VecDeque<String>,
        mode: String,
        frames: u32,
        wait: Option<f64>,
        pending: Option<Action>,
        pub pointer: Option<(u8, f32, f32)>,
        pub key: Option<KeyCode>,
        pub wheel: Option<f32>,
        /// Only let go of the key, or only press it.
        pub how: [bool; 2],
        start: f64,
    }

    impl Dev {
        pub fn new() -> Dev {
            let script = std::env::var("NF_SCRIPT").unwrap_or_default();
            Dev {
                script: script.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
                mode: String::new(),
                frames: 0,
                wait: None,
                pending: None,
                pointer: None,
                key: None,
                wheel: None,
                how: [false; 2],
                start: date::now(),
            }
        }

        pub fn drive(&self, sim: &mut Sim, gas: bool, brake: bool) -> (bool, bool) {
            match self.mode.as_str() {
                "bot" => sim::autopilot(sim),
                "gas" => (true, false),
                "flip" | "loop" => {
                    let (g, b) = sim::autopilot(sim);
                    if sim.airborne() { (true, false) } else { (g, b) }
                }
                _ => (gas, brake),
            }
        }

        pub fn tick(&mut self, screen: Screen) -> Option<String> {
            self.frames += 1;
            let now = date::now();
            window::schedule_update();
            let line = self.script.front()?.clone();
            let mut words = line.split_whitespace();
            // The script starts in the garage, unless it looks at the loading screen.
            if screen == Screen::Loading && !line.starts_with("shot 0") {
                return None;
            }
            match words.next()? {
                "shot" => {
                    let delay: f64 = words.next()?.parse().ok()?;
                    let at = *self.wait.get_or_insert(now + delay);
                    if now >= at {
                        self.wait = None;
                        self.script.pop_front();
                        return Some(words.next()?.to_string());
                    }
                }
                "over" => {
                    if screen == Screen::Over {
                        self.script.pop_front();
                    }
                }
                "act" => {
                    self.script.pop_front();
                    self.pending = match words.next()? {
                        "Start" => Some(Action::Start),
                        "Pause" => Some(Action::Pause),
                        "Resume" => Some(Action::Resume),
                        "Buy" => Some(Action::Buy),
                        "Up" => Some(Action::Upgrade(0)),
                        "Fullscreen" => Some(Action::Fullscreen),
                        "Custom" => Some(Action::Garage(Screen::Custom)),
                        "Unlock" => Some(Action::Unlock),
                        "Style" => Some(Action::Style(words.next()?.parse().ok()?, words.next()?.parse().ok()?)),
                        "Daily" => Some(Action::Garage(Screen::Daily)),
                        "Task" => words.next()?.parse().ok().map(Action::Task),
                        "Boosters" => Some(Action::Garage(Screen::Boosters)),
                        "Boost" => words.next()?.parse().ok().map(Action::Boost),
                        "BuyBooster" => words.next()?.parse().ok().map(Action::BuyBooster),
                        "Sound" => Some(Action::Sound),
                        "Vehicles" => Some(Action::Garage(Screen::Vehicles)),
                        "Lands" => Some(Action::Garage(Screen::Lands)),
                        "Upgrades" => Some(Action::Garage(Screen::Upgrades)),
                        "Step" => words.next()?.parse().ok().map(Action::Step),
                        "Pick" => words.next()?.parse().ok().map(Action::Pick),
                        _ => None,
                    };
                    return Some(String::new());
                }
                "wheel" => {
                    self.script.pop_front();
                    self.wheel = words.next()?.parse().ok();
                    return Some(String::new());
                }
                "down" | "move" | "up" => {
                    self.script.pop_front();
                    let x = words.next()?.parse().ok()?;
                    self.pointer = Some((line.as_bytes()[0], x, words.next()?.parse().ok()?));
                    return Some(String::new());
                }
                "key" | "press" | "release" => {
                    self.how = [line.starts_with("release"), line.starts_with("press")];
                    self.script.pop_front();
                    self.key = Some(match words.next()? {
                        "r" => KeyCode::R,
                        "d" => KeyCode::D,
                        "space" => KeyCode::Space,
                        "tab" => KeyCode::Tab,
                        "up" => KeyCode::Up,
                        "down" => KeyCode::Down,
                        "left" => KeyCode::Left,
                        "right" => KeyCode::Right,
                        "esc" => KeyCode::Escape,
                        _ => KeyCode::Enter,
                    });
                    return Some(String::new());
                }
                "quit" => {
                    println!("{:.1} fps average", self.frames as f64 / (now - self.start));
                    window::order_quit();
                }
                mode => {
                    self.mode = mode.to_string();
                    self.script.pop_front();
                }
            }
            None
        }

        pub fn next_action(&mut self) -> Option<Action> {
            self.pending.take()
        }

        /// Called before the buffers swap, so the finished frame is still readable.
        pub fn after_draw(&mut self, w: i32, h: i32, path: String) {
            if path.is_empty() {
                return;
            }
            let mut px = vec![0u8; (w * h * 4) as usize];
            // SAFETY: the buffer matches the size and format requested.
            unsafe {
                gl::glReadPixels(0, 0, w, h, gl::GL_RGBA, gl::GL_UNSIGNED_BYTE, px.as_mut_ptr().cast());
            }
            let mut out = format!("P6 {w} {h} 255\n").into_bytes();
            for row in px.chunks((w * 4) as usize).rev() {
                out.extend(row.chunks(4).flat_map(|p| [p[0], p[1], p[2]]));
            }
            std::fs::write(path, out).unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_pedal_pressed_wins() {
        use KeyCode::*;
        let mut f = Feet::default();
        let state = |f: &Feet| (f.gas(), f.brake());
        f.key(Left, true);
        assert_eq!(state(&f), (false, true));
        // Gas goes down before the brake finger has lifted.
        f.key(Right, true);
        assert_eq!(state(&f), (true, false));
        f.key(Left, false);
        assert_eq!(state(&f), (true, false));
        // Two keys for one pedal: letting go of one keeps it down.
        f.key(W, true);
        f.key(Right, false);
        assert_eq!(state(&f), (true, false));
        f.key(Down, true);
        assert_eq!(state(&f), (false, true));
        f.key(Down, false);
        assert_eq!(state(&f), (true, false));
        f.key(W, false);
        assert_eq!(state(&f), (false, false));
    }
}
