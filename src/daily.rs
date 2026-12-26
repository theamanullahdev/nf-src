//! Three challenges a day, and the streak for finishing them all.

use crate::content::{LANDSCAPES, Price, VEHICLES};
use crate::save::Save;
use crate::sim::Stats;
use crate::track::rand;
use crate::ui::num;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Goal {
    #[default]
    Metres,
    Coins,
    Gems,
    Flips,
    BackFlips,
    FrontFlips,
    NeckFlips,
    AirTimes,
}

const GOALS: [Goal; 8] =
    [Goal::Metres, Goal::Coins, Goal::Gems, Goal::Flips, Goal::BackFlips, Goal::FrontFlips, Goal::NeckFlips, Goal::AirTimes];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Task {
    pub goal: Goal,
    pub target: u32,
    /// Only counts with this vehicle, or on this landscape.
    pub car: Option<usize>,
    pub land: Option<usize>,
    /// All in one run, or added up over the day.
    pub once: bool,
    /// Only runs without a booster count.
    pub bare: bool,
    pub done: u32,
}

/// A run so far.
pub struct Run<'a> {
    pub stats: &'a Stats,
    pub car: usize,
    pub land: usize,
    pub boosted: bool,
}

impl Task {
    /// How far this run would bring it.
    pub fn after(&self, r: &Run) -> u32 {
        let elsewhere = self.car.is_some_and(|c| c != r.car) || self.land.is_some_and(|l| l != r.land);
        if self.finished() || elsewhere || self.bare && r.boosted {
            return self.done;
        }
        let s = r.stats;
        let n = match self.goal {
            Goal::Metres => s.distance as u32,
            Goal::Coins => s.coins,
            Goal::Gems => s.gems,
            Goal::Flips => s.back_flips + s.front_flips,
            Goal::BackFlips => s.back_flips,
            Goal::FrontFlips => s.front_flips,
            Goal::NeckFlips => s.neck_flips,
            Goal::AirTimes => s.air_times,
        };
        if self.once { self.done.max(n) } else { self.done + n }.min(self.target)
    }

    pub fn finished(&self) -> bool {
        self.done >= self.target
    }

    pub fn text(&self) -> String {
        let n = self.target;
        let many = if n == 1 { "" } else { "S" };
        match self.goal {
            Goal::Metres => format!("DRIVE {} m", num(n)),
            Goal::Coins => format!("EARN {} COINS", num(n)),
            Goal::Gems => format!("GET {n} GEM{many}"),
            Goal::Flips => format!("{n} FLIP{many}"),
            Goal::BackFlips => format!("{n} BACK FLIP{many}"),
            Goal::FrontFlips => format!("{n} FRONT FLIP{many}"),
            Goal::NeckFlips => format!("{n} NECK FLIP{many}"),
            Goal::AirTimes => format!("{n} AIR TIME{many}"),
        }
    }

    /// The conditions, if any.
    pub fn rules(&self) -> String {
        let mut all = Vec::new();
        all.extend(self.car.map(|c| VEHICLES[c].name));
        all.extend(self.land.map(|l| LANDSCAPES[l].name));
        if self.bare {
            all.push("NO BOOSTER");
        } else if self.once {
            all.push("ONE RUN");
        }
        all.join(", ")
    }

    fn numbers(&self) -> [u32; 7] {
        let index = |i: Option<usize>| i.map_or(0, |i| i as u32 + 1);
        [self.goal as u32, self.target, index(self.car), index(self.land), self.once as u32, self.bare as u32, self.done]
    }

    fn parse(n: &[u32]) -> Option<Task> {
        let &[goal, target, car, land, once, bare, done] = n else { return None };
        let index = |i: u32, len: usize| if i == 0 { Some(None) } else { ((i as usize) <= len).then_some(Some(i as usize - 1)) };
        Some(Task {
            goal: *GOALS.get(goal as usize)?,
            target: target.max(1),
            car: index(car, VEHICLES.len())?,
            land: index(land, LANDSCAPES.len())?,
            once: once == 1,
            bare: bare == 1,
            done,
        })
    }
}

/// What the easy, medium and hard challenge pay.
pub const PRIZES: [Price; 3] = [Price::Coins(1_500), Price::Coins(4_000), Price::Gems(5)];

/// Coins for finishing all three on the given day of a streak.
pub fn bonus(streak: u32) -> u32 {
    1_000 * streak.clamp(1, 7)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Daily {
    /// Days since 1970 in local time. Zero before the first visit.
    pub day: u32,
    pub streak: u32,
    pub tasks: [Task; 3],
}

impl Daily {
    pub fn all_done(&self) -> bool {
        self.tasks.iter().all(Task::finished)
    }

    pub fn numbers(&self) -> impl Iterator<Item = u32> {
        [self.day, self.streak].into_iter().chain(self.tasks.into_iter().flat_map(|t| t.numbers()))
    }

    pub fn parse(n: &[u32]) -> Option<Daily> {
        let (&[day, streak], rest) = n.split_first_chunk::<2>()?;
        let mut tasks = [Task::default(); 3];
        for (i, t) in tasks.iter_mut().enumerate() {
            *t = Task::parse(rest.get(i * 7..i * 7 + 7)?)?;
        }
        Some(Daily { day, streak, tasks })
    }
}

/// A round number near `x`.
fn round(x: f32, step: u32) -> u32 {
    ((x / step as f32).round() as u32).max(1) * step
}

/// The challenges for a day. They only ask for what the player owns, and distances follow
/// what they have managed so far.
pub fn pick(day: u32, save: &Save) -> [Task; 3] {
    let r = |i: i32, salt: u32| rand(day, i, 700 + salt);
    let one = |i: i32, salt: u32, len: usize, owned: &dyn Fn(usize) -> bool| {
        let all: Vec<usize> = (0..len).filter(|&n| owned(n)).collect();
        Some(all[(r(i, salt) * all.len() as f32) as usize])
    };
    let car = |i: i32| one(i, 1, VEHICLES.len(), &|n| save.owns_vehicle(n));
    let land = |i: i32| one(i, 2, LANDSCAPES.len(), &|n| save.owns_land(n));
    // Share of the record on a landscape, within reason.
    let far = |l: Option<usize>, share: f32, low: f32, high: f32| round((save.best[l.unwrap_or(0)] as f32 * share).clamp(low, high), 50);
    let any = Task::default();

    let easy = match (r(0, 0) * 4.0) as u32 {
        0 => Task { goal: Goal::Coins, target: round(1_500.0 + 1_500.0 * r(0, 3), 500), ..any },
        1 => Task { goal: Goal::Metres, target: round(500.0 + 500.0 * r(0, 3), 100), car: car(0), ..any },
        2 => Task { goal: Goal::AirTimes, target: 8 + (r(0, 3) * 5.0) as u32, ..any },
        _ => Task { goal: Goal::Flips, target: 3 + (r(0, 3) * 3.0) as u32, ..any },
    };
    let medium = match (r(1, 0) * 4.0) as u32 {
        0 => {
            let land = land(1);
            Task { goal: Goal::Metres, target: far(land, 0.8, 200.0, 1_500.0), land, once: true, ..any }
        }
        1 => Task { goal: Goal::BackFlips, target: 4 + (r(1, 3) * 3.0) as u32, land: land(1), ..any },
        2 => Task { goal: Goal::Gems, target: 4 + (r(1, 3) * 3.0) as u32, ..any },
        _ => Task { goal: Goal::FrontFlips, target: 2 + (r(1, 3) * 3.0) as u32, ..any },
    };
    let hard = match (r(2, 0) * 4.0) as u32 {
        0 => {
            let land = land(2);
            Task { goal: Goal::Metres, target: far(land, 1.05, 300.0, 2_500.0), land, once: true, bare: true, ..any }
        }
        1 => Task { goal: Goal::NeckFlips, target: 3 + (r(2, 3) * 3.0) as u32, land: land(2), ..any },
        2 => Task { goal: Goal::Coins, target: round(4_000.0 + 3_000.0 * r(2, 3), 500), once: true, ..any },
        _ => Task { goal: Goal::Flips, target: 4 + (r(2, 3) * 3.0) as u32, car: car(2), once: true, ..any },
    };
    [easy, medium, hard]
}

/// Today as days since 1970, and the seconds left of it, by the clock on the wall.
pub fn today() -> (u32, u32) {
    #[repr(C)]
    struct Tm {
        parts: [i32; 9],
        gmtoff: core::ffi::c_long,
        zone: *const core::ffi::c_char,
    }
    unsafe extern "C" {
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut tm = Tm { parts: [0; 9], gmtoff: 0, zone: core::ptr::null() };
    // SAFETY: the layout is glibc's `struct tm`, and both pointers are valid for the call.
    unsafe { localtime_r(&now, &mut tm) };
    let local = (now + tm.gmtoff as i64).max(0);
    ((local / 86_400) as u32, 86_400 - (local % 86_400) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_year_of_challenges_is_fair() {
        let new = Save::default();
        let mut old = Save { vehicles: 0b1011, lands: 0b101, ..Save::default() };
        old.best[2] = 900;
        for save in [&new, &old] {
            let mut kinds = std::collections::HashSet::new();
            for day in 20_000..20_365 {
                let all = pick(day, save);
                assert_eq!(all, pick(day, save));
                for t in all {
                    assert!(t.target > 0 && t.done == 0 && !t.text().is_empty());
                    assert!(t.car.is_none_or(|c| save.owns_vehicle(c)) && t.land.is_none_or(|l| save.owns_land(l)));
                    assert_eq!(Task::parse(&t.numbers()), Some(t));
                    kinds.insert((t.goal as u32, t.once, t.car.is_some()));
                }
            }
            assert!(kinds.len() >= 8, "{kinds:?}");
        }
    }

    #[test]
    fn progress_follows_the_rules() {
        let stats = Stats { distance: 420.0, back_flips: 2, ..Stats::default() };
        let run = |land, boosted| Run { stats: &stats, car: 0, land, boosted };
        let total = Task { goal: Goal::BackFlips, target: 5, land: Some(1), done: 1, ..Task::default() };
        assert_eq!((total.after(&run(1, false)), total.after(&run(0, false))), (3, 1));
        let once = Task { target: 400, once: true, bare: true, done: 100, ..Task::default() };
        assert_eq!((once.after(&run(0, false)), once.after(&run(0, true))), (400, 100));
    }

    #[test]
    fn today_is_a_sensible_day() {
        let (day, left) = today();
        assert!(day > 20_000 && (1..=86_400).contains(&left));
    }
}
