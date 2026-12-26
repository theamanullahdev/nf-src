//! Interface drawn over the world. The rules are in UI-DESIGN.md: screens are built only from
//! the tokens and parts in this file.

use crate::atlas::{self, Sprite};
use crate::content::{COLOURS, OUTFIT, PAINT, PARTS, SHOP, WHEELS, choices, parts, BOOSTERS, LANDSCAPES, Levels, MAX_BOOSTERS, MAX_LEVEL, Price, UPGRADES, VEHICLES, BONUS_LEVEL, BONUSES, GOLD_LEVEL, MASTERY, mastered, mastery_level, mastery_prize, tuned, goal_prize, upgrade_price};
use crate::daily::{self, Daily, PRIZES, Run};
use crate::gfx::{CARD, Gfx, Rgba, alpha, mix, rgb};
use crate::save::Save;
use crate::scene::{self, WHITE};
use crate::sim::{End, Stats};
use crate::{Action, Game, LOADING, Popup, Screen, TABS};

/// Seconds into the ending when the stamp lands.
pub const STAMP_AT: f32 = 0.7;

// Tokens, in units of 1/900 of the window height.
const XL: f32 = 64.0;
const L: f32 = 40.0;
const M: f32 = 28.0;
const S: f32 = 20.0;
const EDGE: f32 = 28.0;
const GAP: f32 = 12.0;
const R: f32 = 6.0;
const LINE: f32 = 2.0;
/// How far the main action stands out.
const LIP: f32 = 5.0;
/// Height of a button.
const BAR: f32 = 60.0;
/// Side of an icon button.
const ICON: f32 = 52.0;

const INK: Rgba = rgb(0x17151a);
const PAPER: Rgba = rgb(0xf6f1e7);
const DIM: Rgba = rgb(0xa8a29d);
const RED: Rgba = rgb(0xdc3529);
const GREEN: Rgba = rgb(0x3f9f35);
const GOLD: Rgba = rgb(0xffc52e);
/// Behind the vehicles on the belt.
const CARD_BLUE: Rgba = rgb(0x4f9cc8);

/// How a button looks at rest.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Plain,
    Go,
    Pay,
}

#[derive(Clone, Copy, PartialEq)]
enum Key {
    Hover(Action),
    Press(Action),
    Value(usize),
}

/// Values that glide to their targets. Everything that moves in the interface goes through here.
#[derive(Default)]
pub struct Motion {
    values: Vec<(Key, f32)>,
    pub dt: f32,
    /// Position and speed of the belt, in cards.
    pub belt: (f32, f32),
    /// Something is still moving, so another frame is needed.
    pub busy: bool,
}

impl Motion {
    /// A button was used, by mouse or key.
    pub fn tap(&mut self, a: Action) {
        self.values.retain(|v| v.0 != Key::Press(a));
        self.values.push((Key::Press(a), 1.0));
    }

    /// One critically damped spring moves the whole belt. A hand on it takes over.
    fn roll(&mut self, target: f32, hand: Option<f32>) -> f32 {
        let (x, speed) = self.belt;
        let dt = self.dt.max(1e-4);
        self.belt = if let Some(p) = hand {
            (p, speed + ((p - x) / dt - speed) * (1.0 - (-dt * 25.0).exp()))
        } else {
            const W: f32 = 13.0;
            let (off, e) = (x - target, (-W * dt).exp());
            let a = speed + W * off;
            (target + (off + a * dt) * e, (speed - W * a * dt) * e)
        };
        if hand.is_none() && (self.belt.0 - target).abs() < 0.001 && self.belt.1.abs() < 0.01 {
            self.belt = (target, 0.0);
        } else {
            self.busy = true;
        }
        self.belt.0
    }

    fn to(&mut self, key: Key, target: f32, rate: f32) -> f32 {
        let i = self.values.iter().position(|v| v.0 == key).unwrap_or_else(|| {
            self.values.push((key, target));
            self.values.len() - 1
        });
        let v = &mut self.values[i].1;
        *v += (target - *v) * (1.0 - (-self.dt * rate).exp());
        if (target - *v).abs() < 0.002f32.max(target.abs() * 1e-4) {
            *v = target;
        } else {
            self.busy = true;
        }
        *v
    }
}

// Slots for `Key::Value`.
const MONEY: usize = 0;
const LEVELS: usize = 2;
const STOCK: usize = 7;
const STATS: usize = 10;
const OWNED: usize = 20;
const MASTER: usize = 60;
const TASKS: usize = 61;
const OPEN: usize = 70;
/// The row of the paint shop that shows wheels instead of colours.
const WHEELS_ROW: usize = crate::content::RIMS;

/// 12345 -> "12,345"
pub fn num(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// One continuous bar that fills to the right.
/// `ghost` marks what it could reach.
fn meter(g: &mut Gfx, [x, y, w, h]: [f32; 4], t: f32, ghost: f32, c: Rgba) {
    g.rect(x - LINE, y - LINE, w + 2.0 * LINE, h + 2.0 * LINE, PAPER);
    g.rect(x, y, w, h, INK);
    for (t, c) in [(ghost, mix(INK, c, 0.4)), (t, c)] {
        g.rect(x, y, w * t.clamp(0.0, 1.0), h, c);
    }
}

/// Red when nearly empty, through yellow to green.
fn fuel_colour(t: f32) -> Rgba {
    let stops = [rgb(0xe02a1e), rgb(0xff8a1c), rgb(0xffd62a), rgb(0xa4d62c), rgb(0x4fc23a)];
    let at = t.clamp(0.0, 0.999) * 4.0;
    mix(stops[at as usize], stops[at as usize + 1], at.fract())
}

/// Marks the button the arrow keys are on. `k` undoes any scaling.
fn ring(g: &mut Gfx, w: f32, h: f32, k: f32) {
    let (x, y, t) = (w / 2.0 + 5.0 * k, h / 2.0 + 5.0 * k, 1.5 * LINE * k);
    for (x, y, w, h) in [(-x, -y, 2.0 * x, t), (-x, y - t, 2.0 * x, t), (-x, -y, t, 2.0 * y), (x - t, -y, t, 2.0 * y)] {
        g.rect(x, y, w, h, PAPER);
    }
}

/// A sprite scaled to fit a square.
fn icon(g: &mut Gfx, s: Sprite, x: f32, y: f32, side: f32, c: Rgba) {
    g.sprite(s, x, y, side / s[2].max(s[3]) as f32, c);
}

/// Paint these shop cards: the landscapes come first, then the vehicles.
pub fn cards(g: &mut Gfx, save: &Save, which: &[usize]) {
    g.make_cards(which, |g, i| match i.checked_sub(LANDSCAPES.len()) {
        None => scene::postcard(g, &LANDSCAPES[i]),
        Some(car) => g.at(CARD.0 / 2.0, CARD.1 / 2.0, 0.0, 1.0, |g| scene::showcase(g, &save.car(car), CARD_BLUE, CARD.0, CARD.1, 0.0)),
    });
}

/// Pixels in one interface unit.
fn unit(g: &Gfx) -> f32 {
    (g.h / 900.0).min(g.w / 1150.0)
}

/// Size of the belt's cards next to the size they are drawn at.
const BELT: f32 = 0.48;

/// Pixels the mouse travels to move the belt by one card.
pub fn belt_step(g: &Gfx) -> f32 {
    300.0 * BELT * unit(g)
}

/// Where a card `d` places from the front sits: how far aside, and its size.
/// Neighbours just touch when they are level, so neither jumps in front of the other.
fn bulge(d: f32) -> (f32, f32) {
    let far = d.abs();
    let x = 165.0 * far + 140.0 * (1.88 * far).tanh();
    let k = (1.0 + 0.35 * far * far).powf(-0.8);
    // Past the outer cards it slips back behind them.
    let t = (far - 2.0).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    ((x + (395.0 - x) * t) * d.signum(), k + (0.34 - k) * t)
}

pub fn draw(game: &mut Game) {
    let u = unit(&game.gfx);
    let mut buttons = std::mem::take(&mut game.buttons);
    let mut motion = std::mem::take(&mut game.motion);
    buttons.clear();
    motion.busy = false;
    let sim = &game.sim;
    let live = if game.banked { Stats::default() } else { sim.stats };
    let s = Shared {
        w: game.gfx.w / u,
        h: game.gfx.h / u,
        mouse: [game.mouse[0] / u, game.mouse[1] / u],
        down: game.mouse_down,
        screen: game.screen,
        age: game.age,
        time: game.time,
        coins: game.save.coins + live.coins,
        gems: game.save.gems + live.gems,
        fuel: sim.fuel,
        can: sim.track.next_can(sim.b[0].p.x) - sim.b[0].p.x,
        rpm: (sim.wheel_speed() / sim.car.top_speed * 0.75 + sim.throttle * 0.25).min(1.0),
        speed: (sim.b[0].v.len() / 25.0).min(1.0),
        stock: sim.stock,
        used: sim.used,
        active: sim.active,
        gas: game.gas(),
        brake: game.brake(),
        card: game.card,
        cards: game.cards.len(),
        trial: game.trial,
        look: sim.car.gains.look,
        gold: sim.car.gains.gold,
        focus: (game.keys && game.screen != Screen::Drive).then(|| game.focused()),
        belt: game.belt,
        hand: game.drag.as_ref().filter(|d| d.moved).map(|d| d.now),
        veil: game.veil,
        nope: game.nope,
        refused: game.refused,
        save: &game.save,
        goal: game.goal,
        prizes: sim.car.gains.prizes,
        before: &game.before,
        run: Run { stats: &sim.stats, car: game.save.vehicle, land: game.save.land, boosted: sim.used.is_some() },
        restart: game.restart / crate::RESTART,
        popups: &game.popups,
    };
    let (stats, end, new_best) = (sim.stats, sim.end, game.new_best);
    game.gfx.at(0.0, 0.0, 0.0, u, |g| {
        let mut b = Ui { g, s: &s, buttons: &mut buttons, motion: &mut motion };
        match s.screen {
            Screen::Loading => b.loading(),
            Screen::Drive => b.drive(&stats),
            Screen::Paused => b.paused(),
            Screen::Over => b.ending(&stats, end, new_best),
            _ => b.garage(),
        }
    });
    for (r, _) in &mut buttons {
        *r = r.map(|v| v * u);
    }
    game.buttons = buttons;
    game.motion = motion;
}

struct Shared<'a> {
    w: f32,
    h: f32,
    mouse: [f32; 2],
    down: bool,
    screen: Screen,
    age: f32,
    time: f32,
    coins: u32,
    gems: u32,
    fuel: f32,
    /// Metres to the next fuel can.
    can: f32,
    rpm: f32,
    speed: f32,
    stock: [u8; 3],
    used: Option<usize>,
    active: [f32; 3],
    gas: bool,
    brake: bool,
    card: usize,
    /// Shop cards still to be painted.
    cards: usize,
    trial: Option<(usize, usize)>,
    look: crate::content::Look,
    gold: bool,
    focus: Option<Action>,
    belt: i32,
    hand: Option<f32>,
    veil: f32,
    nope: f32,
    refused: Option<Action>,
    save: &'a Save,
    goal: u32,
    prizes: f32,
    /// Challenges and mastery points when the run started, and the run.
    before: &'a (Daily, u32),
    run: Run<'a>,
    /// 0..1 while R is held.
    restart: f32,
    popups: &'a [Popup],
}

struct Ui<'a> {
    g: &'a mut Gfx,
    s: &'a Shared<'a>,
    buttons: &'a mut Vec<([f32; 4], Action)>,
    motion: &'a mut Motion,
}

/// Parts.
impl Ui<'_> {
    /// Register a clickable area. Returns how far it is hovered, and where it moved to
    /// when pressed or refused.
    fn touch(&mut self, r: [f32; 4], a: Action) -> (f32, [f32; 2]) {
        let [x, y] = self.s.mouse;
        let over = (r[0]..r[0] + r[2]).contains(&x) && (r[1]..r[1] + r[3]).contains(&y);
        let hover = self.motion.to(Key::Hover(a), over as u8 as f32, 30.0);
        let press = self.motion.to(Key::Press(a), (over && self.s.down) as u8 as f32, 18.0);
        let shake = if self.s.refused == Some(a) { (self.s.nope * 50.0).sin() * 14.0 * self.s.nope } else { 0.0 };
        self.buttons.push((r, a));
        (hover, [shake, press * 3.0])
    }

    /// The body of every button. `inside` draws around the middle of it.
    fn button(&mut self, r: [f32; 4], look: Look, a: Action, inside: impl FnOnce(&mut Gfx, Rgba)) {
        let (hover, [dx, dy]) = self.touch(r, a);
        let focus = self.s.focus == Some(a);
        let (fill, ink) = match look {
            Look::Plain => (alpha(INK, 0.8), PAPER),
            Look::Go => (GREEN, PAPER),
            Look::Pay => (GOLD, INK),
        };
        let fill = mix(fill, alpha(WHITE, fill[3] as f32 / 255.0), 0.16 * hover);
        self.g.at(r[0] + r[2] / 2.0 + dx, r[1] + r[3] / 2.0 + dy, 0.0, 1.0, |g| {
            if matches!(look, Look::Go | Look::Pay) {
                // The main action stands on a lip and sinks into it.
                g.round_rect(-r[2] / 2.0, -r[3] / 2.0 + LIP - dy, r[2], r[3], R, mix(fill, INK, 0.45));
            }
            g.round_rect(-r[2] / 2.0, -r[3] / 2.0, r[2], r[3], R, fill);
            inside(g, ink);
            if focus {
                ring(g, r[2], r[3], 1.0);
            }
        });
    }

    fn text_button(&mut self, r: [f32; 4], look: Look, text: &str, size: f32, a: Action) {
        self.button(r, look, a, |g, ink| g.text(text, 0.0, 0.0, size, 0.5, ink));
    }

    /// Bottom right: the one thing to do next.
    fn main_button(&mut self, text: &str, price: Option<Price>) {
        let (w, h) = (self.s.w, self.s.h);
        let garage = TABS.contains(&self.s.screen);
        let r = if garage { self.tab(TABS.len()) } else { [w - EDGE - 220.0, h - EDGE - BAR, 220.0, BAR] };
        let wide = r[2];
        match price {
            Some(p) => self.button(r, Look::Pay, Action::Buy, |g, ink| {
                g.text(text, -wide / 2.0 + 18.0, 0.0, L, 0.0, ink);
                money(g, p, wide / 2.0 - 18.0, 0.0, M, 1.0, ink);
            }),
            None => self.text_button(r, Look::Go, text, L, Action::Start),
        }
    }

    /// Where a tab stands, from the bottom left. The one after the last is the main action, bottom right.
    fn tab(&self, i: usize) -> [f32; 4] {
        const MAIN: f32 = 230.0;
        let apart = ((self.s.w - 2.0 * EDGE - MAIN) / TABS.len() as f32).min(150.0);
        let y = self.s.h - EDGE - BAR;
        if i < TABS.len() { [EDGE + i as f32 * apart, y, apart - 6.0, BAR] } else { [self.s.w - EDGE - MAIN, y, MAIN, BAR] }
    }

    /// Square buttons in the top right corner.
    fn corner(&mut self, driving: bool) {
        let sound = if self.s.save.muted { atlas::I_MUTE } else { atlas::I_SOUND };
        let menu = [(atlas::I_FULL, Action::Fullscreen), (sound, Action::Sound)];
        let drive = [(atlas::I_PAUSE, Action::Pause)];
        for (i, &(sprite, a)) in if driving { &drive[..] } else { &menu[..] }.iter().enumerate() {
            let x = self.s.w - EDGE - ICON - i as f32 * (ICON + 6.0);
            self.button([x, EDGE, ICON, ICON], Look::Plain, a, |g, ink| icon(g, sprite, 0.0, 0.0, 28.0, ink));
        }
    }

    /// Coins and gems. The numbers roll and swell when they change.
    fn wallet(&mut self, top: f32) {
        let i = self.s.card;
        let price = if self.s.screen == Screen::Lands { LANDSCAPES[i].price } else { VEHICLES[i].price };
        let gems = match self.s.refused {
            Some(Action::Unlock) => self.s.coins >= SHOP.0,
            Some(Action::Buy) => self.s.screen != Screen::Custom && matches!(price, Price::Gems(_)),
            _ => false,
        };
        for (i, (sprite, n)) in [(atlas::CASH, self.s.coins), (atlas::GEM, self.s.gems)].into_iter().enumerate() {
            let y = top + i as f32 * 38.0;
            let shown = self.motion.to(Key::Value(MONEY + i), n as f32, 9.0);
            let away = (shown - n as f32).abs();
            let text = num(if away < 0.5 { n } else { shown.round() as u32 });
            let swell = 1.0 + 0.14 * away.min(1.0);
            let short = self.s.nope > 0.0 && (i == 1) == gems;
            icon(self.g, sprite, EDGE + 14.0, y, 30.0 * swell, WHITE);
            self.g.label(&text, EDGE + 38.0, y, M * swell, 0.0, if short { RED } else { PAPER });
        }
    }

    /// A hydraulic jack that lifts its part a little higher with every level.
    /// `x` is its middle, `low` its foot.
    fn jack(&mut self, x: f32, low: f32, w: f32, t: Jack) {
        const RISE: f32 = 112.0;
        const HALF: f32 = 48.0;
        const PLATE: f32 = 7.0;
        const PART: f32 = 60.0;
        const FOOT: f32 = 12.0;
        let h = 52.0;
        let level = self.motion.to(Key::Value(t.slot), t.level, 5.0);
        let afford = t.price.is_some_and(|p| p <= self.s.coins);
        let base = low - h - GAP - FOOT;
        let mut eager = 0.0;
        if let Some(p) = t.price {
            // The whole jack buys, not just its button.
            let (hover, _) = self.touch([x - w / 2.0, base - RISE - PART, w, low - base + RISE + PART], t.buy);
            eager = hover.max((self.s.focus == Some(t.buy)) as u8 as f32);
            let ink = if afford { PAPER } else { DIM };
            self.button([x - w / 2.0, low - h, w, h], Look::Plain, t.buy, |g, _| {
                g.text(t.name, -w / 2.0 + 14.0, 0.0, S, 0.0, ink);
                money(g, Price::Coins(p), w / 2.0 - 14.0, 0.0, M, 1.0, ink);
            });
        } else {
            self.g.label(t.name, x - 10.0, low - h / 2.0, S, 1.0, PAPER);
            self.g.label(t.full, x + 10.0, low - h / 2.0, M, 0.0, GOLD);
        }
        let time = self.s.time;
        self.g.at(x, base, 0.0, 1.0, |g| {
            // Two rails with a mark for every level.
            let top = -RISE - PLATE;
            for side in [-1.0, 1.0] {
                g.rect(side * (HALF + 5.0) - 2.0, top, 4.0, -top, INK);
                g.rect(side * (HALF + 5.0) - 1.0, top, 2.0, -top, alpha(PAPER, 0.7));
                for i in 1..=t.steps {
                    let y = -RISE * i as f32 / t.steps as f32 - PLATE;
                    g.rect(side * (HALF + 5.0) - 1.0, y, side * 9.0, 2.0, alpha(PAPER, 0.7));
                }
            }
            // The ram: green, lit from the left.
            let up = RISE * level;
            g.rect(-17.0, -up - 2.0, 34.0, up + 2.0, INK);
            g.rect(-15.0, -up, 30.0, up, GREEN);
            g.rect(-11.0, -up, 6.0, up, mix(GREEN, WHITE, 0.4));
            // Where the next level would lift it.
            if afford && eager > 0.0 {
                let y = -RISE * (t.level + 1.0 / t.steps as f32) - PLATE;
                g.rect(-HALF, y, 2.0 * HALF, 3.0, alpha(mix(GREEN, WHITE, 0.5), eager * (0.65 + 0.35 * (time * 7.0).sin())));
            }
            // The foot it stands on, and the plate it pushes up.
            g.round_rect(-HALF - 12.0, -2.0, 2.0 * HALF + 24.0, FOOT + 4.0, 3.0, INK);
            g.round_rect(-HALF - 10.0, 0.0, 2.0 * HALF + 20.0, FOOT, 3.0, DIM);
            g.rect(-HALF - 2.0, -up - PLATE - 2.0, 2.0 * HALF + 4.0, PLATE + 4.0, INK);
            g.rect(-HALF, -up - PLATE, 2.0 * HALF, PLATE, PAPER);
            let [_, _, sw, sh] = t.sprite.map(|n| n as f32);
            let k = (PART / sh).min(PART * 1.3 / sw);
            g.sprite(t.sprite, 0.0, -up - PLATE - sh * k / 2.0, k, WHITE);
        });
    }
}

struct Jack {
    name: &'static str,
    sprite: Sprite,
    /// 0..1, in this many steps.
    level: f32,
    steps: u8,
    /// None when there is nothing left to buy, and then `full` says so.
    price: Option<u32>,
    full: &'static str,
    buy: Action,
    slot: usize,
}

/// What a mastery level brings, if there is one.
fn prize(g: &mut Gfx, car: usize, level: usize, x: f32, y: f32) {
    if level > MASTERY.len() {
        return;
    }
    if let Some(p) = mastery_prize(level) {
        money(g, p, x, y, S, 0.0, PAPER);
    } else {
        g.label(if level == GOLD_LEVEL { "GOLD BODY" } else { BONUSES[car] }, x, y, S, 0.0, PAPER);
    }
}

/// An icon and a number. `anchor` 0 starts at x, 1 ends at it.
fn money(g: &mut Gfx, p: Price, x: f32, y: f32, size: f32, anchor: f32, c: Rgba) {
    let (sprite, n) = match p {
        Price::Coins(n) => (atlas::CASH, n),
        Price::Gems(n) => (atlas::GEM, n),
    };
    let text = num(n);
    let x = x - (g.text_width(&text, size) + size * 1.3) * anchor;
    icon(g, sprite, x + size * 0.5, y, size * 1.05, WHITE);
    g.text(&text, x + size * 1.3, y, size, 0.0, c);
}

/// Screens.
impl Ui<'_> {
    /// The name over a moving picture while the shop cards are painted.
    fn loading(&mut self) {
        let (w, h) = (self.s.w, self.s.h);
        // The name has the left, the vehicle the right.
        let k = (w / 1600.0).clamp(0.6, 1.0);
        let x = (w * 0.29).max(EDGE + 370.0 * k);
        let drop = ease(self.s.age / 0.4);
        self.g.shade(0.0, 0.0, w, h * 0.5, alpha(INK, 0.28), alpha(INK, 0.0));
        self.g.sprite(atlas::LOGO, x, -160.0 + (h * 0.29 + 160.0) * drop, k, WHITE);
        let total = LANDSCAPES.len() + VEHICLES.len();
        let t = (1.0 - self.s.cards as f32 / total as f32).min(self.s.age / LOADING).max(0.0);
        let y = h - 118.0;
        self.g.shade(0.0, h - 300.0, w, 300.0, alpha(INK, 0.0), alpha(INK, 0.75));
        self.g.label("LOADING", w / 2.0, y + 58.0, M, 0.5, PAPER);
        let wide = (w - 2.0 * EDGE).min(720.0);
        meter(self.g, [(w - wide) / 2.0, y, wide, 26.0], t, 0.0, GOLD);
        // A wheel rolls along the top of the bar.
        let x = (w - wide) / 2.0 + wide * t;
        self.g.at(x, y - 21.0, (x / 21.0) % core::f32::consts::TAU, 1.0, |g| icon(g, atlas::WHEEL, 0.0, 0.0, 42.0, WHITE));
    }

    fn drive(&mut self, st: &Stats) {
        self.popups();
        self.fuel();
        self.wallet(EDGE + 56.0);
        self.road(st.distance);
        self.pedals();
        self.boosters();
        self.corner(true);
    }

    /// What is left in the tank, with the metres to the next can written on it.
    fn fuel(&mut self) {
        let f = self.s.fuel;
        let beat = if f < 0.25 { 0.5 + 0.5 * (self.s.time * 9.0).sin() } else { 0.0 };
        icon(self.g, atlas::FUEL, EDGE + 14.0, EDGE + 13.0, 34.0 + 5.0 * beat, WHITE);
        let r = [EDGE + 40.0, EDGE + 2.0, 240.0, 22.0];
        meter(self.g, r, f, 0.0, mix(fuel_colour(f), WHITE, 0.5 * beat));
        self.g.label(&format!("{} m", self.s.can.max(0.0) as u32), r[0] + r[2] / 2.0, r[1] + 11.0, S, 0.5, PAPER);
    }

    /// The next 300 m: the car at the left, the next can and the record coming towards it.
    fn road(&mut self, d: f32) {
        const AHEAD: f32 = 300.0;
        let (half, y) = (220.0, EDGE + 13.0);
        let left = self.s.w / 2.0 - half;
        let at = |metres: f32| left + 2.0 * half * (metres / AHEAD).clamp(0.0, 1.0);
        self.g.rect(left - 2.0, y - 4.0, 2.0 * half + 4.0, 8.0, alpha(INK, 0.8));
        self.g.rect(left, y - 2.0, 2.0 * half, 4.0, PAPER);
        // Marks every 50 m slide past with the road.
        for i in 0..7 {
            let m = i as f32 * 50.0 + 50.0 - d.max(0.0) % 50.0;
            if m < AHEAD {
                self.g.rect(at(m) - 2.0, y - 7.0, 4.0, 14.0, INK);
                self.g.rect(at(m) - 1.0, y - 6.0, 2.0, 12.0, PAPER);
            }
        }
        let best = self.s.save.best[self.s.save.land] as f32;
        if best > d && best - d < AHEAD {
            self.g.sprite(atlas::I_FLAG, at(best - d) + 8.0, y - 13.0, 0.62, GOLD);
        }
        // Faint while it is still beyond the end of the line.
        let can = self.s.can;
        let near = 1.0 - (can / 60.0).clamp(0.0, 1.0);
        icon(self.g, atlas::FUEL, at(can), y, 32.0 + 8.0 * near, if can > AHEAD { alpha(WHITE, 0.55) } else { WHITE });
        icon(self.g, atlas::HEAD, left, y, 38.0, WHITE);
        let c = if best > 0.0 && d > best { GOLD } else { PAPER };
        self.g.label(&format!("{} m", num(d as u32)), self.s.w / 2.0, y + 44.0, L, 0.5, c);
        // The next prize: how far, and what it pays.
        let (goal, x) = (self.s.goal, self.s.w / 2.0);
        self.g.label(&format!("{} m", num(goal)), x - 14.0, y + 82.0, M, 1.0, PAPER);
        icon(self.g, atlas::CASH, x + 10.0, y + 82.0, 26.0, WHITE);
        self.g.label(&num((goal_prize(goal) as f32 * self.s.prizes) as u32), x + 30.0, y + 82.0, M, 0.0, GOLD);
        if self.s.restart > 0.0 {
            self.g.label("RESTART", x, self.s.h * 0.4, L, 0.5, PAPER);
            meter(self.g, [x - 90.0, self.s.h * 0.4 + 30.0, 180.0, 10.0], self.s.restart.min(1.0), 0.0, RED);
        }
    }

    fn popups(&mut self) {
        for (i, p) in self.s.popups.iter().rev().take(2).enumerate() {
            // Overshoot, settle, then drift away.
            let t = (p.age / 0.18).min(1.0);
            let k = t * (1.0 + 0.7 * (1.0 - t));
            let fade = ((1.5 - p.age) * 4.0).min(1.0);
            let y = self.s.h * 0.27 + i as f32 * 120.0 - (p.age - 1.2).max(0.0) * 90.0;
            self.g.at(self.s.w * 0.62, y, 0.07 - i as f32 * 0.12, k.max(0.01), |g| {
                g.label(&p.title, 0.0, -28.0, L, 0.5, alpha(PAPER, fade));
                g.label(&p.amount, 0.0, 24.0, XL, 0.5, alpha(p.color, fade));
            });
        }
    }

    fn pedals(&mut self) {
        let (w, h) = (self.s.w, self.s.h);
        for (sprite, x, down, a) in [(atlas::BRAKE, EDGE + 64.0, self.s.brake, Action::Brake), (atlas::GAS, w - EDGE - 46.0, self.s.gas, Action::Gas)] {
            let (pw, ph) = (sprite[2] as f32, sprite[3] as f32);
            let push = self.motion.to(Key::Press(a), down as u8 as f32, 35.0);
            // The pedal tips away from the foot.
            self.g.stretch(sprite, x, h - ph / 2.0 + 10.0 * push, pw, ph - 8.0 * push, mix(WHITE, DIM, 0.4 * push));
            self.buttons.push(([x - pw / 2.0 - EDGE, h - ph - 40.0, pw + 2.0 * EDGE, ph + 40.0], a));
        }
        for (i, (name, t)) in [("RPM", self.s.rpm), ("SPEED", self.s.speed)].into_iter().enumerate() {
            let (x, y) = (w / 2.0 + (i as f32 - 0.5) * 132.0, h - 70.0);
            self.g.sprite(atlas::DIAL, x, y, 1.0, WHITE);
            self.g.text(name, x, y + 34.0, S, 0.5, PAPER);
            self.g.at(x, y, (t * 240.0 - 120.0).to_radians(), 1.0, |g| {
                g.quad([[-1.0, -46.0], [1.0, -46.0], [2.5, 8.0], [-2.5, 8.0]], [RED; 4]);
            });
            self.g.round_rect(x - 5.0, y - 5.0, 10.0, 10.0, 5.0, PAPER);
        }
    }

    /// The boosters you own, until you use one. Then only that one, counting down.
    fn boosters(&mut self) {
        let s = self.s;
        let right = s.w - EDGE - 92.0 - 2.0 * EDGE;
        let y = s.h - EDGE - 64.0;
        if let Some(i) = s.used {
            let left = s.active[i];
            if left > 0.0 {
                let r = [right - 190.0, y, 190.0, 64.0];
                self.g.round_rect(r[0], r[1], r[2], r[3], R, alpha(INK, 0.8));
                icon(self.g, BOOSTERS[i].icon, r[0] + 34.0, y + 32.0, 46.0, WHITE);
                let c = if left < 5.0 { mix(PAPER, RED, 0.5 + 0.5 * (left * core::f32::consts::TAU).cos()) } else { PAPER };
                let text = if left < 5.0 { format!("{left:.1}") } else { format!("{}", left.ceil()) };
                self.g.text(&text, r[0] + 70.0, y + 24.0, L, 0.0, c);
                meter(self.g, [r[0] + 70.0, y + 49.0, 104.0, 6.0], left / BOOSTERS[i].time, 0.0, GOLD);
            }
            return;
        }
        // In the order of their keys, the last one beside the pedal.
        let owned = (0..3).rev().filter(|&i| s.stock[i] > 0);
        for (n, i) in owned.enumerate() {
            let r = [right - 64.0 - n as f32 * 70.0, y, 64.0, 64.0];
            self.button(r, Look::Plain, Action::Boost(i), |g, ink| {
                icon(g, BOOSTERS[i].icon, -4.0, -2.0, 46.0, WHITE);
                g.label(&s.stock[i].to_string(), 27.0, 20.0, S, 1.0, ink);
                // The key that uses it.
                g.round_rect(-32.0, -32.0, 20.0, 22.0, 3.0, PAPER);
                g.text(&(i + 1).to_string(), -22.0, -21.0, S, 0.5, INK);
            });
        }
    }

    fn paused(&mut self) {
        let (w, h) = (self.s.w, self.s.h);
        self.g.rect(0.0, 0.0, w, h, alpha(INK, 0.6));
        self.corner(false);
        self.g.text("PAUSED", w / 2.0, h / 2.0 - 160.0, XL, 0.5, PAPER);
        let all = [("RESUME", Look::Go, Action::Resume), ("RESTART", Look::Plain, Action::Start), ("GARAGE", Look::Plain, Action::Garage(Screen::Vehicles))];
        for (i, (text, look, a)) in all.into_iter().enumerate() {
            let y = h / 2.0 - 90.0 + i as f32 * (BAR + GAP);
            self.text_button([w / 2.0 - 140.0, y, 280.0, BAR], look, text, M, a);
        }
        // What this run can still do for today.
        let s = self.s;
        let here = |t: &&daily::Task| !t.finished() && t.car.is_none_or(|c| c == s.run.car) && t.land.is_none_or(|l| l == s.run.land) && !(t.bare && s.run.boosted);
        let open: Vec<_> = s.save.daily.tasks.iter().filter(here).copied().collect();
        self.tasks(w / 2.0 - 140.0, h / 2.0 + 156.0, 280.0, &open);
    }

    /// The tabs over one world, where the chosen car is parked.
    fn garage(&mut self) {
        let s = self.s;
        let (w, h) = (s.w, s.h);
        self.g.rect(0.0, 0.0, w, h, alpha(INK, s.veil));
        self.g.shade(0.0, 0.0, w, 200.0, alpha(INK, 0.45), alpha(INK, 0.0));
        self.g.shade(0.0, h - 330.0, w, 330.0, alpha(INK, 0.0), alpha(INK, 0.7));
        // Darker behind the tabs, which have no boxes of their own.
        self.g.shade(0.0, h - 150.0, w, 50.0, alpha(INK, 0.0), alpha(INK, 0.72));
        self.g.rect(0.0, h - 100.0, w, 100.0, alpha(INK, 0.72));
        self.wallet(EDGE + 15.0);
        self.corner(false);
        let names = [("MAPS", atlas::I_MAP), ("VEHICLES", atlas::WHEEL), ("UPGRADES", UPGRADES[0].1), ("CUSTOM", atlas::I_PAINT), ("BOOSTERS", BOOSTERS[0].icon), ("DAILY", atlas::I_TASKS)];
        for (i, (name, sprite)) in names.into_iter().enumerate() {
            // No box: a picture with its name below. The open one is bigger, raised and underlined.
            let r = self.tab(i);
            let a = Action::Garage(TABS[i]);
            let (hover, [_, dy]) = self.touch([r[0], r[1] - 26.0, r[2], r[3] + 26.0], a);
            let on = self.motion.to(Key::Value(OPEN + i), (TABS[i] == s.screen) as u8 as f32, 16.0);
            let focus = s.focus == Some(a);
            self.g.at(r[0] + r[2] / 2.0, r[1] + r[3] + dy, 0.0, 1.0, |g| {
                let lift = 7.0 * on + 3.0 * hover * (1.0 - on);
                let side = 50.0 + 14.0 * on + 4.0 * hover * (1.0 - on);
                g.blob(0.0, -24.0, r[2] * 0.95, 26.0, alpha(INK, 0.4));
                icon(g, sprite, 0.0, -58.0 - lift, side, mix(mix(INK, WHITE, 0.72), WHITE, on.max(hover)));
                g.label(name, 0.0, -20.0, M, 0.5, mix(mix(INK, PAPER, 0.8), PAPER, on.max(hover)));
                let line = (r[2] - 24.0) * on;
                g.round_rect(-line / 2.0, -4.0, line, 5.0, 2.5, RED);
                if focus {
                    g.at(0.0, -43.0, 0.0, 1.0, |g| ring(g, r[2] - 8.0, 98.0, 1.0));
                }
            });
        }
        // How many challenges are left today.
        let open = s.save.daily.tasks.iter().filter(|t| !t.finished()).count();
        if open > 0 {
            let r = self.tab(TABS.len() - 1);
            let (x, y) = (r[0] + r[2] / 2.0 + 34.0, r[1] - 18.0);
            self.g.round_rect(x - 14.0, y - 14.0, 28.0, 28.0, 14.0, GOLD);
            self.g.text(&open.to_string(), x, y, S, 0.5, INK);
        }
        // What the tab offers slides up from the tabs.
        let low = h - EDGE - BAR - GAP - 40.0 + 30.0 * (1.0 - ease(s.age / 0.2));
        match s.screen {
            Screen::Upgrades => self.upgrades(low),
            Screen::Custom => self.custom(low),
            Screen::Boosters => self.booster_tiles(low),
            Screen::Daily => self.daily(low),
            _ => self.choose(low),
        }
    }

    /// Vehicles and maps: the choice stands in the world, with the belt below it.
    fn choose(&mut self, low: f32) {
        let s = self.s;
        let (cx, i) = (s.w / 2.0, s.card);
        let lands = s.screen == Screen::Lands;
        let (name, price, owned) = if lands {
            (LANDSCAPES[i].name, LANDSCAPES[i].price, s.save.owns_land(i))
        } else {
            (VEHICLES[i].name, VEHICLES[i].price, s.save.owns_vehicle(i))
        };
        self.g.label(name, cx, EDGE + 32.0, XL, 0.5, PAPER);
        if !lands {
            self.stats(i, EDGE + 92.0);
            if owned {
                self.mastery(i, EDGE + 142.0);
            }
        } else {
            self.terrain(i, EDGE + 92.0);
        }
        if lands && s.save.best[i] > 0 {
            let text = format!("{} m", num(s.save.best[i]));
            let half = self.g.text_width(&text, M) / 2.0;
            self.g.sprite(atlas::I_FLAG, cx - half - 8.0, EDGE + 136.0, 0.55, GOLD);
            self.g.label(&text, cx + 14.0, EDGE + 136.0, M, 0.5, GOLD);
        }
        let cy = low - 70.0;
        self.belt(lands, cy);
        // An arrow where the cards end.
        for (dir, a) in [(-1.0, Action::Step(-1)), (1.0, Action::Step(1))] {
            let x = cx + dir * (564.0 * BELT + GAP + ICON / 2.0);
            let turn = if dir < 0.0 { core::f32::consts::PI } else { 0.0 };
            self.button([x - ICON / 2.0, cy - ICON / 2.0, ICON, ICON], Look::Plain, a, |g, ink| {
                g.at(0.0, 0.0, turn, 1.0, |g| icon(g, atlas::I_ARROW, 2.0, 0.0, 28.0, ink));
            });
        }
        if owned { self.main_button("START", None) } else { self.main_button("BUY", Some(price)) }
    }

    /// Five pictures on a loop that bulges towards you. One position places them all.
    fn belt(&mut self, lands: bool, cy: f32) {
        /// Just enough to take the edge off.
        const CORNER: f32 = 14.0;
        let s = self.s;
        let count = if lands { LANDSCAPES.len() } else { VEHICLES.len() } as i32;
        let at = self.motion.roll(s.belt as f32, s.hand);
        let (size, cx) = (BELT, s.w / 2.0);
        let focus = matches!(s.focus, Some(Action::Card(_)));
        // The furthest first, so the front card is drawn last.
        let mut order: Vec<i32> = (at.floor() as i32 - 3..=at.ceil() as i32 + 3).filter(|&n| (n as f32 - at).abs() < 3.0).collect();
        order.sort_by(|&a, &b| (b as f32 - at).abs().total_cmp(&(a as f32 - at).abs()));
        let (w, h) = CARD;
        for n in order {
            let d = n as f32 - at;
            let i = n.rem_euclid(count) as usize;
            let (x, k) = bulge(d);
            let owned = if lands { s.save.owns_land(i) } else { s.save.owns_vehicle(i) };
            // Vehicles and maps keep separate slots, so switching tabs does not look like buying.
            let mine = self.motion.to(Key::Value(OWNED + i + if lands { VEHICLES.len() } else { 0 }), owned as u8 as f32, 7.0);
            let k = k * size * (1.0 + 0.07 * (mine * core::f32::consts::PI).sin());
            let (x, near) = (cx + x * size, 1.0 - d.abs().min(1.0));
            let r = [x - w * k / 2.0, cy - h * k / 2.0, w * k, h * k];
            let (hover, _) = self.touch(r, Action::Card(i));
            let hover = hover * (1.0 - near);
            self.g.at(x, cy, 0.0, k, |g| {
                g.blob(0.0, 14.0, w * 1.25, h * 1.3, alpha(INK, 0.55));
                // Borders keep their width however small the card is.
                let line = LINE / k;
                if focus && i == s.card {
                    for (out, c) in [(8.0, PAPER), (5.0, INK)] {
                        let out = out / k;
                        g.round_rect(-w / 2.0 - out, -h / 2.0 - out, w + 2.0 * out, h + 2.0 * out, CORNER + out, c);
                    }
                }
                g.round_rect(-w / 2.0 - line, -h / 2.0 - line, w + 2.0 * line, h + 2.0 * line, CORNER + line, mix(INK, PAPER, near.max(hover * 0.6)));
                g.show_card(i + if lands { 0 } else { LANDSCAPES.len() }, w, h, CORNER);
                // Further back is darker.
                let dim = 0.3 * d.abs().min(2.0) + 0.12 * (1.0 - mine) - 0.15 * hover;
                g.round_rect(-w / 2.0, -h / 2.0, w, h, CORNER, alpha(INK, dim.clamp(0.0, 0.7)));
                icon(g, atlas::LOCK, w / 2.0 - 36.0, h / 2.0 - 42.0, 58.0, alpha(WHITE, 1.0 - mine));
            });
        }
    }

    /// What a vehicle can do now, and faintly what upgrades could add.
    fn stats(&mut self, car: usize, y: f32) {
        let measure = |l: Levels| {
            let mut c = tuned(car, l);
            if mastery_level(self.s.save.mastery[car]) >= BONUS_LEVEL {
                c = mastered(c, car);
            }
            let power = c.top_speed * (c.force / (c.mass + 2.0 * c.wheel_mass)).sqrt();
            // Equal steps along a bar are equal ratios, so every upgrade moves it as far as the last.
            let scale = |x: f32, low: f32, high: f32| ((x / low).ln() / (high / low).ln()).clamp(0.03, 1.0);
            [scale(power, 12.0, 95.0), scale(c.balance, 1.2, 14.0), scale(c.grip, 0.4, 2.2), scale(c.tank, 12.0, 90.0), scale(c.wade, 0.45, 5.0)]
        };
        let (now, full) = (measure(self.s.save.levels[car]), measure([MAX_LEVEL; 5]));
        self.bars(["SPEED", "BALANCE", "GRIP", "FUEL", "OFF-ROAD"], now, full, y);
    }

    /// How well the vehicle is known, and what the next level brings.
    fn mastery(&mut self, car: usize, y: f32) {
        let points = self.s.save.mastery[car];
        let (level, cx) = (mastery_level(points), self.s.w / 2.0);
        let low = if level == 0 { 0 } else { MASTERY[level - 1] };
        let part = MASTERY.get(level).map_or(1.0, |&high| (points - low) as f32 / (high - low) as f32);
        // One motion runs through all the levels.
        let t = self.motion.to(Key::Value(MASTER), level as f32 + part, 8.0);
        let shown = if level == MASTERY.len() { 1.0 } else { (t - level as f32).clamp(0.0, 1.0) };
        self.g.label(&format!("MASTERY {level}"), cx - 132.0, y, S, 1.0, if level == MASTERY.len() { GOLD } else { PAPER });
        meter(self.g, [cx - 118.0, y - 5.0, 236.0, 10.0], shown, 0.0, GOLD);
        prize(self.g, car, level + 1, cx + 132.0, y);
        if level >= BONUS_LEVEL {
            self.g.label(BONUSES[car], cx, y + 34.0, S, 0.5, GOLD);
        }
    }

    /// Today's three challenges. Pressing one takes what it asks for and drives.
    fn daily(&mut self, low: f32) {
        let s = self.s;
        let d = &s.save.daily;
        let (cx, y) = (s.w / 2.0, EDGE + 92.0);
        self.g.label("DAILY CHALLENGES", cx, EDGE + 32.0, XL, 0.5, PAPER);
        let streak = format!("STREAK {}", d.streak);
        self.g.label(&streak, cx - 150.0, y, M, 1.0, if d.streak > 0 { GOLD } else { PAPER });
        if d.all_done() {
            self.g.label("ALL DONE", cx, y, M, 0.5, GOLD);
        } else {
            self.g.label("ALL 3", cx - 14.0, y, M, 1.0, PAPER);
            icon(self.g, atlas::CASH, cx + 12.0, y, 28.0, WHITE);
            self.g.label(&num(daily::bonus(d.streak + 1)), cx + 32.0, y, M, 0.0, GOLD);
        }
        let left = daily::today().1;
        let text = if left >= 3600 { format!("NEW IN {} h", left.div_ceil(3600)) } else { format!("NEW IN {} min", left.div_ceil(60)) };
        self.g.label(&text, cx + 150.0, y, M, 0.0, PAPER);

        let apart = ((s.w - 2.0 * EDGE + GAP) / 3.0).min(432.0);
        let (wide, tall) = (apart - GAP, 138.0);
        for (i, t) in d.tasks.iter().enumerate() {
            let r = [cx + (i as f32 - 1.0) * apart - wide / 2.0, low - tall - GAP, wide, tall];
            let shown = self.motion.to(Key::Value(TASKS + i), t.done as f32 / t.target as f32, 6.0);
            let inside = |g: &mut Gfx, _: Rgba| {
                let (x, done) = (wide / 2.0 - 18.0, t.finished());
                g.text(&t.text(), -x, -40.0, M, 0.0, if done { DIM } else { PAPER });
                if done {
                    g.text("DONE", x, -40.0, M, 1.0, GOLD);
                } else {
                    money(g, PRIZES[i], x, -40.0, M, 1.0, GOLD);
                }
                g.text(&t.rules(), -x, -6.0, S, 0.0, DIM);
                let text = format!("{} / {}", num(t.done), num(t.target));
                let bar = 2.0 * x - g.text_width(&text, S) - 16.0;
                meter(g, [-x + LINE, 31.0, bar, 12.0], shown, 0.0, if done { GOLD } else { mix(GREEN, WHITE, 0.25) });
                g.text(&text, x, 37.0, S, 1.0, if done { DIM } else { PAPER });
            };
            if t.finished() {
                self.g.at(r[0] + wide / 2.0, r[1] + tall / 2.0, 0.0, 1.0, |g| {
                    g.round_rect(-wide / 2.0, -tall / 2.0, wide, tall, R, alpha(INK, 0.8));
                    inside(g, PAPER);
                });
            } else {
                self.button(r, Look::Plain, Action::Task(i), inside);
            }
        }
        self.main_button("START", None);
    }

    /// Short lines with how far each challenge is, counting this run.
    fn tasks(&mut self, x: f32, mut y: f32, wide: f32, all: &[crate::daily::Task]) {
        for t in all {
            let done = t.after(&self.s.run);
            let c = if done >= t.target { GOLD } else { PAPER };
            self.g.text(&t.text(), x, y, S, 0.0, c);
            self.g.text(&format!("{} / {}", num(done), num(t.target)), x + wide, y, S, 1.0, c);
            meter(self.g, [x + LINE, y + 15.0, wide - 2.0 * LINE, 5.0], done as f32 / t.target as f32, 0.0, if done >= t.target { GOLD } else { mix(GREEN, WHITE, 0.25) });
            y += 46.0;
        }
    }

    /// What a landscape is like to drive on.
    fn terrain(&mut self, land: usize, y: f32) {
        let l = &LANDSCAPES[land];
        let soft = l.patches.iter().map(|p| p.feel().1).sum::<f32>() / 3.8;
        let now = [l.gravity / 11.0, (l.grip - 0.4) / 0.75, (l.hills[0].0 + l.hills[0].1 - 6.0) / 6.0, soft].map(|t| t.clamp(0.04, 1.0));
        self.bars(["GRAVITY", "GRIP", "HILLS", "SOFT GROUND"], now, now, y);
    }

    /// A centred row of labelled meters.
    fn bars<const N: usize>(&mut self, names: [&str; N], now: [f32; N], full: [f32; N], y: f32) {
        for (i, name) in names.into_iter().enumerate() {
            let x = self.s.w / 2.0 + (i as f32 - N as f32 / 2.0) * 166.0 + GAP;
            let t = self.motion.to(Key::Value(STATS + i), now[i], 10.0);
            let full = self.motion.to(Key::Value(STATS + 5 + i), full[i], 10.0);
            self.g.label(name, x, y - 8.0, S, 0.0, PAPER);
            meter(self.g, [x, y + 8.0, 142.0, 8.0], t, full, PAPER);
        }
    }

    /// A centred row of jacks standing on `low`.
    fn jacks(&mut self, low: f32, all: Vec<Jack>) {
        let apart = ((self.s.w - 2.0 * EDGE) / all.len() as f32).min(268.0);
        let wide = apart - 2.0 * GAP;
        let left = self.s.w / 2.0 - (all.len() as f32 - 1.0) * apart / 2.0;
        for (i, t) in all.into_iter().enumerate() {
            self.jack(left + i as f32 * apart, low, wide, t);
        }
    }

    fn upgrades(&mut self, low: f32) {
        let car = self.s.save.vehicle;
        self.g.label(VEHICLES[car].name, self.s.w / 2.0, EDGE + 32.0, XL, 0.5, PAPER);
        self.stats(car, EDGE + 92.0);
        let levels = self.s.save.levels[car];
        let tile = |(i, &(name, sprite)): (usize, &(&'static str, Sprite))| Jack {
            name,
            sprite,
            level: levels[i] as f32 / MAX_LEVEL as f32,
            steps: MAX_LEVEL,
            full: "MAX",
            price: upgrade_price(car, levels[i]),
            buy: Action::Upgrade(i),
            slot: LEVELS + i,
        };
        let own = VEHICLES[car].perk.show();
        self.jacks(low, UPGRADES.iter().chain([&own]).enumerate().map(tile).collect());
        self.main_button("START", None);
    }

    /// Paint, driver and wheels: a row of choices each. The car wears whatever is picked.
    fn custom(&mut self, low: f32) {
        const SIDE: f32 = 46.0;
        const PITCH: f32 = 56.0;
        let s = self.s;
        let car = s.save.vehicle;
        self.g.label(VEHICLES[car].name, s.w / 2.0, EDGE + 32.0, XL, 0.5, PAPER);
        let open = s.save.shop;
        let rows = parts(car);
        let most = choices(PAINT) as f32;
        let left = s.w / 2.0 - most * PITCH / 2.0 + 50.0;
        for part in 0..rows {
            let y = low - (rows - part) as f32 * PITCH + (PITCH - SIDE) / 2.0;
            self.g.label(PARTS[part].0, left - 16.0, y + SIDE / 2.0, M, 1.0, if open { PAPER } else { DIM });
            for n in 0..choices(part) {
                let r = [left + n as f32 * PITCH, y, SIDE, SIDE];
                let worn = s.look[part] as usize == n;
                let fill = match n.checked_sub(1) {
                    Some(n) if part < WHEELS_ROW => COLOURS[n],
                    None if part == PAINT => if s.gold { GOLD } else { VEHICLES[car].coat },
                    None if part == OUTFIT => rgb(0xd0353a),
                    _ => mix(INK, PAPER, 0.2),
                };
                let wheel = (part == WHEELS_ROW).then(|| n.checked_sub(1).map_or(VEHICLES[car].wheel[0], |n| WHEELS[n]));
                let dim = if open { 0.0 } else { 0.55 };
                let inside = |g: &mut Gfx| {
                    // What is on the car has a light frame.
                    let edge = if worn { 5.0 } else { LINE };
                    g.round_rect(-SIDE / 2.0, -SIDE / 2.0, SIDE, SIDE, R, if worn { PAPER } else { INK });
                    g.round_rect(-SIDE / 2.0 + edge, -SIDE / 2.0 + edge, SIDE - 2.0 * edge, SIDE - 2.0 * edge, R - 2.0, fill);
                    if let Some(sprite) = wheel {
                        icon(g, sprite, 0.0, 0.0, 36.0, WHITE);
                    }
                    if !open {
                        g.round_rect(-SIDE / 2.0, -SIDE / 2.0, SIDE, SIDE, R, alpha(INK, dim));
                    }
                };
                if open {
                    self.button(r, Look::Plain, Action::Style(part, n), |g, _| inside(g));
                } else {
                    self.g.at(r[0] + SIDE / 2.0, y + SIDE / 2.0, 0.0, 1.0, inside);
                }
            }
        }
        if !open {
            let wide = 440.0;
            let r = [(s.w - wide) / 2.0, low - rows as f32 * PITCH / 2.0 - BAR / 2.0, wide, BAR];
            self.button(r, Look::Pay, Action::Unlock, |g, ink| {
                icon(g, atlas::LOCK, -wide / 2.0 + 32.0, -2.0, 38.0, WHITE);
                g.text("UNLOCK", -wide / 2.0 + 60.0, 0.0, L, 0.0, ink);
                money(g, Price::Coins(SHOP.0), 122.0, 0.0, M, 1.0, ink);
                money(g, Price::Gems(SHOP.1), wide / 2.0 - 18.0, 0.0, M, 1.0, ink);
            });
        }
        match s.trial {
            Some((part, _)) => self.main_button("BUY", Some(Price::Coins(PARTS[part].1))),
            None => self.main_button("START", None),
        }
    }

    fn booster_tiles(&mut self, low: f32) {
        self.g.label("BOOSTERS", self.s.w / 2.0, EDGE + 32.0, XL, 0.5, PAPER);
        let stock = self.s.save.boosters;
        let tile = |(i, b): (usize, &crate::content::Booster)| Jack {
            name: b.name,
            sprite: b.icon,
            level: stock[i] as f32 / MAX_BOOSTERS as f32,
            steps: MAX_BOOSTERS,
            full: "FULL",
            price: (stock[i] < MAX_BOOSTERS).then_some(b.price),
            buy: Action::BuyBooster(i),
            slot: STOCK + i,
        };
        self.jacks(low, BOOSTERS.iter().enumerate().map(tile).collect());
        self.main_button("START", None);
    }

    /// What the coins are heading for: the cheapest thing left to unlock.
    fn next(&mut self, low: f32) {
        let Some((lands, i, price)) = self.s.save.next_unlock() else { return };
        let (left, right) = (EDGE + 378.0, self.s.w - EDGE - 220.0 - GAP);
        let wide = (right - left).min(460.0);
        let coins = self.s.save.coins;
        let t = (coins as f32 / price as f32).min(1.0) * ease((self.s.age - 0.6) / 0.6);
        let name = if lands { LANDSCAPES[i].name } else { VEHICLES[i].name };
        self.button([right - wide, low, wide, BAR], Look::Plain, Action::Show(lands, i), |g, ink| {
            let x = wide / 2.0 - 18.0;
            g.text(name, -x, -9.0, S, 0.0, ink);
            g.text(&format!("{} / {}", num(coins), num(price)), x, -9.0, S, 1.0, if coins >= price { GOLD } else { ink });
            meter(g, [-x, 9.0, 2.0 * x, 10.0], t, 0.0, GOLD);
        });
    }

    /// The stamped photo beside what the run earned.
    fn ending(&mut self, st: &Stats, end: Option<End>, new_best: bool) {
        let s = self.s;
        let (w, h, age) = (s.w, s.h, s.age);
        self.g.rect(0.0, 0.0, w, h, alpha(INK, 0.78 * (age * 4.0).min(1.0)));
        self.corner(false);
        // The photo jolts when the stamp hits it.
        let hit = age - STAMP_AT;
        let jolt = if hit > 0.0 { (hit * 60.0).sin() * 5.0 * (-hit * 14.0).exp() } else { 0.0 };
        let cy = h * 0.42;
        let x = w / 2.0 - 260.0 - (1.0 - ease(age / 0.35)) * w * 0.6;
        self.g.at(x, cy + jolt, -0.05, 1.0, |g| {
            g.rect(-250.0, -190.0, 500.0, 380.0, PAPER);
            g.show_photo(-240.0, -180.0, 480.0, 360.0);
            g.rect(-240.0, -180.0, 480.0, 360.0, alpha(WHITE, 1.0 - (age - 0.15) * 3.0));
            if hit > -0.12 {
                let t = ((hit + 0.12) / 0.12).min(1.0);
                let stamp = match end {
                    Some(End::NeckFlip) => atlas::STAMP_NECK,
                    Some(End::Crash) => atlas::STAMP_CRASH,
                    _ => atlas::STAMP_FUEL,
                };
                g.at(30.0, 96.0, -0.12, 1.7 - 0.95 * t * t, |g| g.sprite(stamp, 0.0, 0.0, 1.0, alpha(WHITE, t)));
            }
        });

        // Each line appears in turn, and the numbers count up.
        let x = w / 2.0 + 70.0;
        let count = |from: f32, n: f32| (n * ease((age - from) / 0.6)) as u32;
        let mut y = cy - 150.0;
        self.g.text(&format!("{} m", num(count(0.2, st.distance))), x, y, XL, 0.0, PAPER);
        y += 54.0;
        let best = s.save.best[s.save.land];
        if new_best {
            let k = 1.0 + 0.4 * (1.0 - ease((age - 0.8) / 0.3));
            if age > 0.8 {
                self.g.text("NEW RECORD", x, y, M * k, 0.0, GOLD);
            }
        } else {
            self.g.sprite(atlas::I_FLAG, x + 13.0, y, 0.55, DIM);
            self.g.text(&format!("{} m", num(best)), x + 36.0, y, M, 0.0, DIM);
        }
        y += 62.0;
        for (sprite, n) in [(atlas::CASH, st.coins), (atlas::GEM, st.gems)] {
            if n > 0 {
                icon(self.g, sprite, x + 13.0, y, 30.0, WHITE);
                self.g.text(&format!("+{}", num(count(0.4, n as f32).min(n))), x + 36.0, y, M, 0.0, PAPER);
                y += 40.0;
            }
        }
        y += 22.0;
        let tricks = [("AIR TIME", st.air_times), ("BACK FLIP", st.back_flips), ("FRONT FLIP", st.front_flips), ("NECK FLIP", st.neck_flips)];
        for (i, (name, n)) in tricks.into_iter().filter(|t| t.1 > 0).enumerate() {
            let t = ease((age - 0.7 - i as f32 * 0.1) / 0.2);
            self.g.text(&format!("{n}x"), x - 20.0 * (1.0 - t), y, M, 0.0, alpha(GOLD, t));
            self.g.text(name, x + 58.0 - 20.0 * (1.0 - t), y, M, 0.0, alpha(PAPER, t));
            y += 38.0;
        }
        // Mastery fills up under the photo, from where it was before the run.
        let (from, to) = (s.before.1, s.save.mastery[s.run.car]);
        let (mx, my) = (w / 2.0 - 490.0, cy + 250.0);
        if to > from {
            let now = from + ((to - from) as f32 * ease((age - 0.9) / 1.0)) as u32;
            let level = mastery_level(now);
            let below = if level == 0 { 0 } else { MASTERY[level - 1] };
            let t = MASTERY.get(level).map_or(1.0, |&top| (now - below) as f32 / (top - below) as f32);
            self.g.text(&format!("{} MASTERY {level}", VEHICLES[s.run.car].name), mx, my, S, 0.0, PAPER);
            meter(self.g, [mx + LINE, my + 18.0, 476.0, 10.0], t, 0.0, GOLD);
            if level > mastery_level(from) {
                let gain = match mastery_prize(level) {
                    Some(Price::Coins(n)) => format!("+{} COINS", num(n)),
                    Some(Price::Gems(n)) => format!("+{n} GEMS"),
                    None if level == GOLD_LEVEL => "GOLD BODY".into(),
                    None => BONUSES[s.run.car].into(),
                };
                self.g.text(&gain, mx + 480.0, my, S, 1.0, GOLD);
            }
        }
        // Challenges this run moved.
        let moved: Vec<_> = s.before.0.tasks.iter().filter(|t| t.after(&s.run) > t.done).copied().collect();
        self.tasks(x, my, 330.0, &moved);
        let low = h - EDGE - BAR;
        self.text_button([EDGE, low, 180.0, BAR], Look::Plain, "GARAGE", M, Action::Garage(Screen::Vehicles));
        self.text_button([EDGE + 186.0, low, 180.0, BAR], Look::Plain, "UPGRADES", M, Action::Garage(Screen::Upgrades));
        self.next(low);
        self.main_button("AGAIN", None);
    }
}
