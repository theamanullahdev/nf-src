//! Progress in one small text file: ~/.local/share/neck-flipper/save.txt

use crate::daily::{self, Daily, PRIZES, Run};
use crate::content::{COLOURS, Look, PARTS, SHOP, choices, parts, BONUS_LEVEL, FLIP_POINTS, GOLD_LEVEL, Vehicle, mastered, mastery_level, mastery_prize, tuned, BOOSTERS, MAX_BOOSTERS, LANDSCAPES, Levels, MAX_LEVEL, Price, VEHICLES, upgrade_price};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct Save {
    pub coins: u32,
    pub gems: u32,
    pub muted: bool,
    pub fullscreen: bool,
    /// Owned items as bits, and the ones in use.
    pub vehicles: u32,
    pub lands: u32,
    pub vehicle: usize,
    pub land: usize,
    pub levels: [Levels; VEHICLES.len()],
    /// Boosters in stock.
    pub boosters: [u8; 3],
    /// Longest distance per landscape, in metres.
    pub best: [u32; LANDSCAPES.len()],
    /// Mastery points per vehicle.
    pub mastery: [u32; VEHICLES.len()],
    pub daily: Daily,
    /// The paint shop is open.
    pub shop: bool,
    /// What each vehicle wears, and as bits what has been bought for it.
    pub looks: [Look; VEHICLES.len()],
    pub wardrobe: [[u16; 3]; VEHICLES.len()],
}

impl Default for Save {
    fn default() -> Save {
        Save {
            coins: 0,
            gems: 0,
            muted: false,
            fullscreen: false,
            vehicles: 1,
            lands: 1,
            vehicle: 0,
            land: 0,
            levels: Default::default(),
            boosters: [0; 3],
            best: Default::default(),
            mastery: Default::default(),
            daily: Default::default(),
            shop: false,
            looks: Default::default(),
            wardrobe: Default::default(),
        }
    }
}

/// A file in the folder that holds the progress.
pub fn file(name: &str) -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))?;
    Some(base.join("neck-flipper").join(name))
}

/// Write to a temporary file first, so a crash never leaves half a file.
pub fn write(name: &str, data: &[u8]) {
    let Some(p) = file(name) else { return };
    let tmp = p.with_extension("tmp");
    let done = p
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&tmp, data))
        .and_then(|()| std::fs::rename(&tmp, &p));
    if let Err(e) = done {
        eprintln!("could not save progress to {}: {e}", p.display());
    }
}

/// False if another copy of the game is open: two would overwrite each other's progress.
pub fn only_copy() -> bool {
    let Some(p) = file("lock") else { return true };
    let _ = p.parent().map(std::fs::create_dir_all);
    let Ok(f) = std::fs::File::create(p) else { return true };
    let busy = matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock));
    // Held until the game closes, however that happens.
    std::mem::forget(f);
    !busy
}

impl Save {
    fn parse(text: &str) -> Save {
        let mut s = Save::default();
        let mut version = 1;
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let key = words.next().unwrap_or("");
            let n: Vec<u32> = words.map(|w| w.parse().unwrap_or(0)).collect();
            let first = n.first().copied().unwrap_or(0);
            match key {
                "version" => version = first,
                "coins" => s.coins = first,
                "gems" => s.gems = first,
                "muted" => s.muted = first == 1,
                "fullscreen" => s.fullscreen = first == 1,
                "vehicles" => s.vehicles = first | 1,
                "landscapes" => s.lands = first | 1,
                "vehicle" => s.vehicle = first as usize,
                "landscape" => s.land = first as usize,
                "boosters" => s.boosters.iter_mut().zip(&n).for_each(|(b, n)| *b = (*n).min(MAX_BOOSTERS as u32) as u8),
                "best" => s.best.iter_mut().zip(&n).for_each(|(b, n)| *b = *n),
                "mastery" => s.mastery.iter_mut().zip(&n).for_each(|(m, n)| *m = *n),
                "shop" => s.shop = first == 1,
                "wardrobe" => s.wardrobe.iter_mut().flatten().zip(&n).for_each(|(w, n)| *w = *n as u16),
                "looks" => s.looks.iter_mut().flatten().zip(&n).for_each(|(l, n)| *l = (*n).min(COLOURS.len() as u32) as u8),
                "daily" => s.daily = Daily::parse(&n).unwrap_or_default(),
                "levels" => {
                    // There were four upgrades before each vehicle got one of its own.
                    let each = if version < 3 { 4 } else { 5 };
                    for (levels, n) in s.levels.iter_mut().zip(n.chunks(each)) {
                        levels.iter_mut().zip(n).for_each(|(l, n)| *l = (*n).min(MAX_LEVEL as u32) as u8);
                    }
                }
                _ => {}
            }
        }
        if version < 2 {
            s.adopt_first_line_up();
        }
        // Nothing is worn that was not bought.
        for car in 0..VEHICLES.len() {
            for part in 0..PARTS.len() {
                if s.looks[car][part] as usize >= choices(part) || !s.has(car, part, s.looks[car][part] as usize) {
                    s.looks[car][part] = 0;
                }
            }
        }
        // Never start in something that is missing or not owned.
        if s.vehicle >= VEHICLES.len() || s.vehicles >> s.vehicle & 1 == 0 {
            s.vehicle = 0;
        }
        if s.land >= LANDSCAPES.len() || s.lands >> s.land & 1 == 0 {
            s.land = 0;
        }
        s
    }

    /// The first build had four vehicles and four landscapes. Find them in today's lists.
    /// Its distance records were set on much easier tracks, so they start again.
    fn adopt_first_line_up(&mut self) {
        let vehicle = ["HOPPER 4X4", "WASP 250", "DUNE BUG", "BIG MOE"].map(|n| VEHICLES.iter().position(|v| v.name == n).unwrap_or(0));
        let land = ["COUNTRYSIDE", "RED DESERT", "FROSTBITE PASS", "THE MOON"].map(|n| LANDSCAPES.iter().position(|l| l.name == n).unwrap_or(0));
        let old = self.clone();
        let bits = |owned: u32, to: [usize; 4]| (0..4).filter(|i| owned >> i & 1 == 1).map(|i| 1 << to[i]).sum();
        self.vehicles = bits(old.vehicles, vehicle);
        self.lands = bits(old.lands, land);
        self.vehicle = vehicle.get(old.vehicle).copied().unwrap_or(0);
        self.land = land.get(old.land).copied().unwrap_or(0);
        self.levels = Default::default();
        for (i, to) in vehicle.into_iter().enumerate() {
            self.levels[to] = old.levels[i];
        }
        self.best = Default::default();
    }

    fn text(&self) -> String {
        let list = |v: &mut dyn Iterator<Item = u32>| v.map(|n| format!(" {n}")).collect::<String>();
        format!(
            "version 3\ncoins {}\ngems {}\nmuted {}\nfullscreen {}\nvehicles {}\nlandscapes {}\nvehicle {}\nlandscape {}\nboosters{}\nbest{}\nlevels{}\nmastery{}\ndaily{}\nshop {}\nlooks{}\nwardrobe{}\n",
            self.coins,
            self.gems,
            self.muted as u8,
            self.fullscreen as u8,
            self.vehicles,
            self.lands,
            self.vehicle,
            self.land,
            list(&mut self.boosters.iter().map(|&n| n as u32)),
            list(&mut self.best.iter().copied()),
            list(&mut self.levels.iter().flatten().map(|&l| l as u32)),
            list(&mut self.mastery.iter().copied()),
            list(&mut self.daily.numbers()),
            self.shop as u8,
            list(&mut self.looks.iter().flatten().map(|&n| n as u32)),
            list(&mut self.wardrobe.iter().flatten().map(|&n| n as u32)),
        )
    }

    pub fn load() -> Save {
        file("save.txt").and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Save::parse(&t)).unwrap_or_default()
    }

    pub fn store(&self) {
        write("save.txt", self.text().as_bytes());
    }

    pub fn owns_vehicle(&self, i: usize) -> bool {
        self.vehicles >> i & 1 == 1
    }

    pub fn owns_land(&self, i: usize) -> bool {
        self.lands >> i & 1 == 1
    }

    /// A vehicle as this player has it: upgraded, and with its bonus once mastered.
    pub fn car(&self, i: usize) -> Vehicle {
        let mut c = tuned(i, self.levels[i]);
        let level = mastery_level(self.mastery[i]);
        if level >= BONUS_LEVEL {
            c = mastered(c, i);
        }
        c.gains.gold = level >= GOLD_LEVEL;
        c.gains.look = self.looks[i];
        c
    }

    fn give(&mut self, p: Price) {
        match p {
            Price::Coins(n) => self.coins = self.coins.saturating_add(n),
            Price::Gems(n) => self.gems = self.gems.saturating_add(n),
        }
    }

    /// New challenges on a new day. Each day missed costs the streak one, never all of it.
    pub fn refresh(&mut self, day: u32) -> bool {
        let d = &self.daily;
        // A clock set back does not count as a new day, unless it was far ahead before.
        if day == d.day || (day < d.day && d.day - day < 2) {
            return false;
        }
        let missed = day.saturating_sub(d.day).saturating_sub(d.all_done() as u32);
        let streak = d.streak.saturating_sub(missed);
        self.daily = Daily { day, streak, tasks: daily::pick(day, self) };
        true
    }

    /// Pay for the challenges this run has completed. Returns which ones, and the bonus for all three.
    pub fn claim(&mut self, run: &Run) -> ([bool; 3], u32) {
        let mut now = [false; 3];
        for i in 0..3 {
            let t = &mut self.daily.tasks[i];
            if self.daily.day > 0 && !t.finished() && t.after(run) >= t.target {
                t.done = t.target;
                now[i] = true;
                self.give(PRIZES[i]);
            }
        }
        let mut extra = 0;
        if now.contains(&true) && self.daily.all_done() {
            self.daily.streak += 1;
            extra = daily::bonus(self.daily.streak);
            self.give(Price::Coins(extra));
        }
        (now, extra)
    }

    /// Add what a run earned. True if it went further than ever on this landscape.
    pub fn add(&mut self, run: &Run) -> bool {
        let s = run.stats;
        let (coins, gems, metres) = (s.coins, s.gems, s.distance as u32);
        self.claim(run);
        for t in &mut self.daily.tasks {
            t.done = t.after(run);
        }
        let points = &mut self.mastery[run.car];
        let before = mastery_level(*points);
        *points = points.saturating_add(metres + FLIP_POINTS * (s.back_flips + s.front_flips));
        for level in before + 1..=mastery_level(*points) {
            if let Some(p) = mastery_prize(level) {
                self.give(p);
            }
        }
        self.coins = self.coins.saturating_add(coins);
        self.gems = self.gems.saturating_add(gems);
        let best = &mut self.best[self.land];
        let further = metres > *best;
        *best = metres.max(*best);
        further
    }

    /// The cheapest thing still to unlock with coins: a map or not, which one, its price.
    pub fn next_unlock(&self) -> Option<(bool, usize, u32)> {
        let coins = |p: &Price| if let Price::Coins(n) = p { Some(*n) } else { None };
        let cars = VEHICLES.iter().enumerate().filter(|(i, _)| !self.owns_vehicle(*i)).filter_map(|(i, c)| Some((false, i, coins(&c.price)?)));
        let lands = LANDSCAPES.iter().enumerate().filter(|(i, _)| !self.owns_land(*i)).filter_map(|(i, l)| Some((true, i, coins(&l.price)?)));
        cars.chain(lands).min_by_key(|u| u.2)
    }

    fn pay(&mut self, p: Price) -> bool {
        let (purse, cost) = match p {
            Price::Coins(n) => (&mut self.coins, n),
            Price::Gems(n) => (&mut self.gems, n),
        };
        let ok = *purse >= cost;
        if ok {
            *purse -= cost;
        }
        ok
    }

    /// Buy and select a vehicle. False if it is already owned or too dear.
    pub fn buy_vehicle(&mut self, i: usize) -> bool {
        let ok = !self.owns_vehicle(i) && self.pay(VEHICLES[i].price);
        if ok {
            self.vehicles |= 1 << i;
            self.vehicle = i;
        }
        ok
    }

    pub fn buy_land(&mut self, i: usize) -> bool {
        let ok = !self.owns_land(i) && self.pay(LANDSCAPES[i].price);
        if ok {
            self.lands |= 1 << i;
            self.land = i;
        }
        ok
    }

    /// Open the paint shop, which takes both coins and gems.
    pub fn open_shop(&mut self) -> bool {
        let ok = !self.shop && self.coins >= SHOP.0 && self.gems >= SHOP.1;
        if ok {
            self.coins -= SHOP.0;
            self.gems -= SHOP.1;
            self.shop = true;
        }
        ok
    }

    /// Whether a choice of paint, driver or wheels is paid for. How a vehicle came is free.
    pub fn has(&self, car: usize, part: usize, n: usize) -> bool {
        n == 0 || self.wardrobe[car][part] >> n & 1 == 1
    }

    /// Wear something, paying for it the first time.
    pub fn wear(&mut self, part: usize, n: usize) -> bool {
        let car = self.vehicle;
        let ok = self.shop && part < parts(car) && n < choices(part) && (self.has(car, part, n) || self.pay(Price::Coins(PARTS[part].1)));
        if ok {
            self.wardrobe[car][part] |= 1 << n;
            self.looks[car][part] = n as u8;
        }
        ok
    }

    /// Buy one booster, up to the most you can own.
    pub fn buy_booster(&mut self, i: usize) -> bool {
        let ok = self.boosters[i] < MAX_BOOSTERS && self.pay(Price::Coins(BOOSTERS[i].price));
        self.boosters[i] += ok as u8;
        ok
    }

    /// Raise one upgrade of the current vehicle by a level.
    pub fn upgrade(&mut self, part: usize) -> bool {
        let level = self.levels[self.vehicle][part];
        let ok = upgrade_price(self.vehicle, level).is_some_and(|p| self.pay(Price::Coins(p)));
        if ok {
            self.levels[self.vehicle][part] += 1;
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip_and_bad_input() {
        let mut s = Save { coins: 1234, gems: 5, muted: true, vehicles: 3, vehicle: 1, ..Save::default() };
        s.best[2] = 678;
        s.levels[1] = [1, 2, 3, 10, 4];
        s.boosters = [0, 3, 1];
        s.mastery[4] = 8123;
        s.refresh(20_500);
        s.daily.tasks[1].done = 1;
        assert_eq!(Save::parse(&s.text()), s);
        let bad = Save::parse("coins x\nnonsense\n\ngems 3\nvehicle 9\nlandscape 2\nlevels 99");
        assert_eq!((bad.coins, bad.gems, bad.vehicle, bad.land, bad.levels[0][0]), (0, 3, 0, 0, MAX_LEVEL));
    }

    #[test]
    fn the_paint_shop_opens_once_and_keeps_what_was_bought() {
        let mut s = Save { coins: SHOP.0 + 3_500, gems: SHOP.1 - 1, ..Save::default() };
        s.refresh(20_500);
        assert!(!s.wear(0, 3) && !s.open_shop() && s.coins == SHOP.0 + 3_500);
        s.gems += 1;
        assert!(s.open_shop() && !s.open_shop());
        assert_eq!((s.coins, s.gems), (3_500, 0));
        assert!(s.wear(0, 3) && s.coins == 500 && s.car(0).gains.look == [3, 0, 0]);
        assert!(!s.wear(0, 4) && !s.wear(2, 1) && !s.wear(0, choices(0)), "too dear, or no such thing");
        // Going back and forth between what is owned costs nothing.
        assert!(s.wear(0, 0) && s.wear(0, 3) && s.coins == 500);
        assert_eq!(Save::parse(&s.text()), s);
        assert_eq!(Save::parse("version 3\nshop 1\nlooks 5 99").looks[0], [0; 3], "never bought");
        // Tracks and skis stay as they are.
        s.vehicle = VEHICLES.iter().position(|v| v.name == "HALO").unwrap();
        s.coins = 50_000;
        assert!(!s.wear(2, 1) && s.wear(1, 2));
    }

    #[test]
    fn challenges_pay_once_and_streaks_shrink_slowly() {
        use crate::{daily::{Goal, Task}, sim::Stats};
        let mut s = Save::default();
        assert!(s.refresh(20_000) && !s.refresh(20_000) && !s.refresh(19_999));
        s.daily.tasks = [Task { goal: Goal::Metres, target: 100, ..Task::default() }; 3];
        let stats = Stats { distance: 150.0, coins: 10, back_flips: 2, ..Stats::default() };
        let run = Run { stats: &stats, car: 0, land: 0, boosted: false };
        // Reached while driving, then banked: paid only once.
        assert_eq!(s.claim(&run), ([true; 3], 1_000));
        assert_eq!(s.claim(&run), ([false; 3], 0));
        s.add(&run);
        assert_eq!((s.coins, s.gems, s.daily.streak, s.mastery[0]), (1_500 + 4_000 + 1_000 + 10, 5, 1, 200));
        s.refresh(20_001);
        assert_eq!(s.daily.streak, 1, "nothing was missed");
        s.daily.streak = 6;
        s.refresh(20_003);
        assert_eq!(s.daily.streak, 4, "two days missed");
    }

    #[test]
    fn mastery_pays_at_every_level() {
        use crate::sim::Stats;
        let mut s = Save::default();
        let run = |s: &mut Save, metres: f32| {
            s.add(&Run { stats: &Stats { distance: metres, ..Stats::default() }, car: 1, land: 0, boosted: false });
        };
        run(&mut s, 999.0);
        assert_eq!(s.coins, 0);
        run(&mut s, 1.0);
        assert_eq!((s.coins, s.gems, s.car(1).gains.flips), (500, 0, 1.0));
        run(&mut s, 7_000.0);
        assert_eq!((s.coins, s.gems, s.car(1).gains.flips, s.car(1).gains.gold), (500, 5, 1.5, false));
        run(&mut s, 42_000.0);
        assert_eq!((s.coins, s.car(1).gains.gold, s.car(0).gains.gold), (5_500, true, false));
    }

    #[test]
    fn carries_over_the_first_build() {
        let s = Save::parse("coins 77\ngems 4\nvehicles 13\nlandscapes 9\nvehicle 2\nlandscape 3\nbest 900 0 0 50\nlevels 1 1 1 1 0 0 0 0 5 6 7 8");
        assert_eq!((s.coins, s.gems, s.vehicle, s.land), (77, 4, 5, 10));
        assert_eq!((s.vehicles, s.lands), (1 | 1 << 5 | 1 << 10, 1 | 1 << 10));
        assert_eq!((s.levels[0], s.levels[5], s.best), ([1, 1, 1, 1, 0], [5, 6, 7, 8, 0], Default::default()));
    }

    #[test]
    fn four_upgrades_become_five() {
        let s = Save::parse("version 2\nlevels 1 2 3 4 5 6 7 8");
        assert_eq!((s.levels[0], s.levels[1]), ([1, 2, 3, 4, 0], [5, 6, 7, 8, 0]));
    }

    #[test]
    fn at_most_three_of_each_booster() {
        let mut s = Save { coins: 1300, ..Save::default() };
        assert!(s.buy_booster(0) && s.buy_booster(0) && s.buy_booster(0));
        assert!(!s.buy_booster(0));
        assert!(!s.buy_booster(2), "too dear");
        assert_eq!((s.coins, s.boosters), (400, [3, 0, 0]));
        assert_eq!(Save::parse("version 2\nboosters 9 1").boosters, [3, 1, 0]);
    }

    #[test]
    fn shopping_takes_the_right_amount_once() {
        let mut s = Save { coins: 3_000, ..Save::default() };
        assert!(!s.buy_vehicle(2) && s.coins == 3_000);
        assert!(s.buy_vehicle(1) && s.coins == 500 && s.vehicle == 1);
        assert!(!s.buy_vehicle(1) && s.coins == 500);
        assert!(!s.buy_land(3) && s.land == 0);
        s.vehicle = 0;
        s.coins = 300;
        assert!(s.upgrade(0) && s.coins == 0 && s.levels[0][0] == 1);
        assert!(!s.upgrade(0));
    }

    #[test]
    fn next_unlock_is_the_cheapest_left() {
        let mut s = Save::default();
        let (lands, i, price) = s.next_unlock().unwrap();
        if lands { s.lands |= 1 << i } else { s.vehicles |= 1 << i }
        assert!(s.next_unlock().unwrap().2 >= price);
        (s.vehicles, s.lands) = (u32::MAX, u32::MAX);
        assert_eq!(s.next_unlock(), None);
    }
}
