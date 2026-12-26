//! Everything that can be bought: vehicles, upgrades and landscapes.

use crate::atlas::{self, Sprite};
use crate::gfx::{Rgba, rgb};
use crate::sim::{V, v};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Price {
    Coins(u32),
    Gems(u32),
}

/// The upgrade that suits this vehicle and no other.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Perk {
    /// Drive to every wheel: gets through soft ground.
    Drive,
    /// Turns faster in the air.
    Spin,
    /// Burns less fuel.
    Diesel,
    /// Passengers pay: every coin is worth more.
    Fares,
    /// Pressed to the road at speed.
    Wing,
    /// A bigger nitro bottle.
    Bottle,
    /// Always pulls in coins nearby.
    Magnet,
    /// Holds the nose down.
    Bar,
}

impl Perk {
    pub fn show(self) -> (&'static str, Sprite) {
        match self {
            Perk::Drive => ("4WD", atlas::U_DRIVE),
            Perk::Spin => ("AIR SPIN", atlas::U_SPIN),
            Perk::Diesel => ("DIESEL", atlas::U_ECO),
            Perk::Fares => ("FARES", atlas::U_FARE),
            Perk::Wing => ("SPOILER", atlas::U_WING),
            Perk::Bottle => ("NITRO", atlas::NITRO),
            Perk::Magnet => ("MAGNET", atlas::MAGNET),
            Perk::Bar => ("WHEELIE BAR", atlas::U_BAR),
        }
    }
}

/// What a perk adds.
#[derive(Clone, Copy)]
pub struct Gains {
    /// Worth of a coin.
    pub coins: f32,
    /// Push towards the ground, per speed squared.
    pub down: f32,
    /// Strength and length of a nitro.
    pub nitro: f32,
    /// How far coins are pulled in from.
    pub reach: f32,
    /// Pay for air time, flips, neck flips and distance prizes.
    pub air: f32,
    pub flips: f32,
    pub neck: f32,
    pub prizes: f32,
    /// Gems for each one found.
    pub gems: u32,
    /// How long boosters last, and how full a can makes the tank.
    pub boost: f32,
    pub can: f32,
    /// How much soft ground holds it back.
    pub drag: f32,
    /// One nitro every run at no cost.
    pub free: bool,
    /// Painted gold, for full mastery.
    pub gold: bool,
    pub look: Look,
}

impl Gains {
    const NONE: Gains = Gains { coins: 1.0, down: 0.0, nitro: 1.0, reach: 0.0, air: 1.0, flips: 1.0, neck: 1.0, prizes: 1.0, gems: 1, boost: 1.0, can: 1.0, drag: 1.0, free: false, gold: false, look: [0; 3] };
}

/// What a player has chosen for a vehicle: paint, driver's colours and wheels. 0 is how it came.
pub type Look = [u8; 3];
pub const PAINT: usize = 0;
pub const OUTFIT: usize = 1;
pub const RIMS: usize = 2;

/// Opening the paint shop, once for every vehicle.
pub const SHOP: (u32, u32) = (20_000, 20);
/// Each part's name, and coins for one choice.
pub const PARTS: [(&str, u32); 3] = [("PAINT", 3_000), ("DRIVER", 2_000), ("WHEELS", 5_000)];

pub const COLOURS: [Rgba; 10] = [
    rgb(0xd93a30), rgb(0xf27a24), rgb(0xf5bd2a), rgb(0x47ab42), rgb(0x20aaa4),
    rgb(0x2f78d6), rgb(0x7c4cc8), rgb(0xec66a2), rgb(0xeeebe4), rgb(0x3a3742),
];
pub const WHEELS: [Sprite; 7] = [atlas::WHEEL, atlas::SPOKED, atlas::MAG, atlas::DISC, atlas::SLICK, atlas::MESH, atlas::MONSTER];

/// How many choices a part has, the original included.
pub const fn choices(part: usize) -> usize {
    1 + if part == RIMS { WHEELS.len() } else { COLOURS.len() }
}

/// Skis, tracks and hover pads do not turn, and cannot be swapped.
pub fn still(wheel: Sprite) -> bool {
    [atlas::TREAD, atlas::SKI, atlas::PAD].contains(&wheel)
}

/// How many parts of a vehicle can be changed.
pub fn parts(vehicle: usize) -> usize {
    if still(VEHICLES[vehicle].wheel[0]) { 2 } else { 3 }
}

/// Pixels per centimetre in vehicle art.
pub const ART: f32 = 1.6;

/// A strut from the body to a wheel hub.
pub struct Link {
    pub sprite: Sprite,
    pub from: [f32; 2],
    pub wheel: usize,
}

#[derive(Clone)]
pub struct Vehicle {
    pub name: &'static str,
    pub price: Price,
    pub mass: f32,
    pub inertia: f32,
    pub wheel_mass: f32,
    /// Rear and front wheel radius.
    pub wheel_r: [f32; 2],
    /// Wheel centres at rest, relative to the centre of mass.
    pub wheels: [V; 2],
    pub spring: f32,
    pub damping: f32,
    /// Push per wheel in newtons.
    pub force: f32,
    pub top_speed: f32,
    pub grip: f32,
    /// How quickly the pedals start to turn the car in the air.
    pub air_spin: f32,
    /// The fastest they can turn it, in radians per second.
    pub spin: f32,
    /// How strongly the driver leans against tipping over on one wheel.
    pub balance: f32,
    /// Seconds of full gas in a full tank. Bikes sip, cars drink, buses gulp.
    pub tank: f32,
    /// How well it gets through mud, water and sand. 1 is ordinary.
    pub wade: f32,
    /// The fifth upgrade, which depends on the vehicle.
    pub perk: Perk,
    pub gains: Gains,
    /// Base of the driver's neck relative to the centre of mass, in sprite pixels (y down).
    pub neck: [f32; 2],
    /// Points of the bodywork that touch the ground.
    pub hull: [V; 6],
    pub body: Sprite,
    /// The colour of its paint, which is the part of the picture that can be repainted.
    pub coat: Rgba,
    pub wheel: [Sprite; 2],
    /// Centre of the body sprite relative to the centre of mass.
    pub body_at: [f32; 2],
    /// Where the driver sits, holds on and, on a bike, stands. In centimetres, y down.
    pub hip: [f32; 2],
    pub hold: [f32; 2],
    pub peg: Option<[f32; 2]>,
    /// Suspension parts that follow the wheels.
    pub links: &'static [Link],
}

/// Size of the head sprite.
pub const HEAD: f32 = 0.84;
pub const HEAD_R: f32 = 0.35;

impl Vehicle {
    /// Where the nitro flame comes out, relative to the centre of mass.
    pub fn exhaust(&self) -> V {
        let [_, _, w, h] = self.body.map(|n| n as f32 / ART);
        v((self.body_at[0] - w / 2.0) / 100.0 + 0.3, -(self.body_at[1] + h * 0.18) / 100.0)
    }

    /// Centre of the driver's head relative to the centre of mass, in metres.
    pub fn head(&self) -> V {
        v(self.neck[0] / 100.0 + 0.06, 0.46 - self.neck[1] / 100.0)
    }
}

pub static VEHICLES: [Vehicle; 17] = [
    Vehicle {
        name: "HOPPER 4X4",
        price: Price::Coins(0),
        mass: 300.0,
        inertia: 260.0,
        wheel_mass: 22.0,
        wheel_r: [0.42, 0.42],
        wheels: [v(-0.98, -0.36), v(1.04, -0.36)],
        spring: 21000.0,
        damping: 1050.0,
        force: 960.0,
        top_speed: 13.0,
        grip: 0.56,
        air_spin: 7.5,
        spin: 2.6,
        balance: 1.8,
        tank: 26.0,
        wade: 1.3,
        perk: Perk::Drive,
        gains: Gains::NONE,
        neck: [-12.0, -46.0],
        hull: [v(-1.7, -0.22), v(1.72, -0.2), v(-1.64, 0.46), v(1.55, 0.36), v(-0.68, 0.98), v(0.62, 0.86)],
        body: atlas::CAR,
        coat: rgb(0xd4382f),
        wheel: [atlas::WHEEL, atlas::WHEEL],
        body_at: [-4.0, -33.0],
        hip: [-22.0, 12.0],
        hold: [26.0, -46.0],
        peg: None,
        links: &[],
    },
    Vehicle {
        name: "WASP 250",
        price: Price::Coins(2_500),
        mass: 170.0,
        inertia: 80.0,
        wheel_mass: 13.0,
        wheel_r: [0.44, 0.44],
        wheels: [v(-0.73, -0.44), v(0.73, -0.44)],
        spring: 13000.0,
        damping: 700.0,
        force: 590.0,
        top_speed: 16.0,
        grip: 0.62,
        air_spin: 11.0,
        spin: 3.8,
        balance: 3.2,
        tank: 36.0,
        wade: 0.95,
        perk: Perk::Spin,
        gains: Gains::NONE,
        neck: [-9.0, -104.0],
        hull: [v(-0.3, -0.42), v(0.25, -0.42), v(-1.2, 0.36), v(1.1, 0.0), v(0.36, 0.7), v(-0.9, 0.2)],
        body: atlas::BIKE,
        coat: rgb(0xf6b51c),
        wheel: [atlas::SPOKED, atlas::SPOKED],
        body_at: [7.0, -16.0],
        hip: [-30.0, -42.0],
        hold: [19.0, -72.0],
        peg: Some([-4.0, 32.0]),
        links: &[Link { sprite: atlas::SWING, from: [-20.0, 14.0], wheel: 0 }, Link { sprite: atlas::FORK, from: [37.0, -50.0], wheel: 1 }],
    },
    Vehicle {
        name: "MUDLARK",
        price: Price::Coins(5_000),
        mass: 420.0,
        inertia: 300.0,
        wheel_mass: 40.0,
        wheel_r: [0.64, 0.38],
        wheels: [v(-0.68, -0.22), v(1.0, -0.48)],
        spring: 30000.0,
        damping: 1610.0,
        force: 1720.0,
        top_speed: 9.5,
        grip: 0.82,
        air_spin: 6.5,
        spin: 2.0,
        balance: 2.4,
        tank: 30.0,
        wade: 2.0,
        perk: Perk::Diesel,
        gains: Gains::NONE,
        neck: [-42.0, -74.0],
        hull: [v(-1.3, 0.2), v(1.3, -0.2), v(-0.9, 0.6), v(1.2, 0.44), v(0.5, 0.9), v(0.9, -0.4)],
        body: atlas::TRACTOR,
        coat: rgb(0x3f9f42),
        wheel: [atlas::MONSTER, atlas::WHEEL],
        body_at: [-7.0, -30.0],
        hip: [-52.0, -16.0],
        hold: [-10.0, -60.0],
        peg: None,
        links: &[],
    },
    Vehicle {
        name: "BEACH VAN",
        price: Price::Coins(8_000),
        mass: 420.0,
        inertia: 430.0,
        wheel_mass: 24.0,
        wheel_r: [0.42, 0.42],
        wheels: [v(-0.95, -0.56), v(0.97, -0.56)],
        spring: 28000.0,
        damping: 1610.0,
        force: 1450.0,
        top_speed: 13.5,
        grip: 0.65,
        air_spin: 8.0,
        spin: 2.1,
        balance: 1.8,
        tank: 24.0,
        wade: 0.9,
        perk: Perk::Diesel,
        gains: Gains::NONE,
        neck: [8.0, -106.0],
        hull: [v(-1.65, -0.4), v(1.65, -0.4), v(-1.6, 0.98), v(1.0, 0.8), v(-0.6, 1.3), v(1.5, 0.3)],
        body: atlas::VAN,
        coat: rgb(0x2fa3a2),
        wheel: [atlas::DISC, atlas::DISC],
        body_at: [-3.0, -42.0],
        hip: [2.0, -48.0],
        hold: [44.0, -80.0],
        peg: None,
        links: &[],
    },
    Vehicle {
        name: "BRAMBLE ATV",
        price: Price::Coins(12_000),
        mass: 210.0,
        inertia: 110.0,
        wheel_mass: 18.0,
        wheel_r: [0.42, 0.42],
        wheels: [v(-0.7, -0.36), v(0.7, -0.36)],
        spring: 16000.0,
        damping: 910.0,
        force: 900.0,
        top_speed: 14.5,
        grip: 0.76,
        air_spin: 9.5,
        spin: 3.4,
        balance: 2.8,
        tank: 30.0,
        wade: 1.5,
        perk: Perk::Spin,
        gains: Gains::NONE,
        neck: [-6.0, -100.0],
        hull: [v(-1.05, 0.1), v(1.1, 0.1), v(-0.9, 0.36), v(0.95, 0.36), v(0.5, 0.7), v(0.0, -0.34)],
        body: atlas::ATV,
        coat: rgb(0xc23c74),
        wheel: [atlas::WHEEL, atlas::WHEEL],
        body_at: [2.0, -26.0],
        hip: [-26.0, -40.0],
        hold: [20.0, -70.0],
        peg: Some([6.0, 18.0]),
        links: &[Link { sprite: atlas::ROD, from: [-14.0, 18.0], wheel: 0 }, Link { sprite: atlas::ROD, from: [14.0, 18.0], wheel: 1 }, Link { sprite: atlas::COIL, from: [-40.0, -16.0], wheel: 0 }, Link { sprite: atlas::COIL, from: [40.0, -16.0], wheel: 1 }],
    },
    Vehicle {
        name: "DUNE BUG",
        price: Price::Coins(16_000),
        mass: 250.0,
        inertia: 230.0,
        wheel_mass: 24.0,
        wheel_r: [0.48, 0.42],
        wheels: [v(-0.99, -0.32), v(1.01, -0.34)],
        spring: 19000.0,
        damping: 1220.0,
        force: 1090.0,
        top_speed: 17.0,
        grip: 0.7,
        air_spin: 8.0,
        spin: 2.9,
        balance: 1.8,
        tank: 25.0,
        wade: 1.6,
        perk: Perk::Drive,
        gains: Gains::NONE,
        neck: [-5.0, -32.0],
        hull: [v(-1.66, -0.1), v(1.7, -0.12), v(-1.64, 0.4), v(1.0, 0.3), v(-0.66, 0.72), v(0.6, 0.7)],
        body: atlas::BUGGY,
        coat: rgb(0xf0762a),
        wheel: [atlas::MAG, atlas::MAG],
        body_at: [3.0, -49.0],
        hip: [-14.0, 18.0],
        hold: [34.0, -38.0],
        peg: None,
        links: &[Link { sprite: atlas::ROD, from: [-44.0, 14.0], wheel: 0 }, Link { sprite: atlas::ROD, from: [52.0, 12.0], wheel: 1 }, Link { sprite: atlas::COIL, from: [-58.0, -14.0], wheel: 0 }, Link { sprite: atlas::COIL, from: [62.0, -12.0], wheel: 1 }],
    },
    Vehicle {
        name: "OLD NO. 9",
        price: Price::Coins(22_000),
        mass: 600.0,
        inertia: 760.0,
        wheel_mass: 32.0,
        wheel_r: [0.44, 0.44],
        wheels: [v(-1.19, -0.6), v(1.25, -0.6)],
        spring: 40000.0,
        damping: 2520.0,
        force: 2250.0,
        top_speed: 12.5,
        grip: 0.62,
        air_spin: 7.0,
        spin: 1.7,
        balance: 1.6,
        tank: 20.0,
        wade: 0.75,
        perk: Perk::Fares,
        gains: Gains::NONE,
        neck: [32.0, -104.0],
        hull: [v(-1.95, -0.5), v(1.95, -0.5), v(-1.95, 1.05), v(1.35, 1.0), v(-0.6, 1.1), v(1.9, 0.2)],
        body: atlas::BUS,
        coat: rgb(0xf3ab1f),
        wheel: [atlas::DISC, atlas::DISC],
        body_at: [2.0, -34.0],
        hip: [28.0, -46.0],
        hold: [66.0, -84.0],
        peg: None,
        links: &[],
    },
    Vehicle {
        name: "FLAMEOUT",
        price: Price::Coins(30_000),
        mass: 300.0,
        inertia: 300.0,
        wheel_mass: 28.0,
        wheel_r: [0.56, 0.36],
        wheels: [v(-0.96, -0.16), v(1.32, -0.36)],
        spring: 25000.0,
        damping: 1400.0,
        force: 1450.0,
        top_speed: 20.0,
        grip: 0.76,
        air_spin: 8.5,
        spin: 2.6,
        balance: 2.0,
        tank: 19.0,
        wade: 0.75,
        perk: Perk::Bottle,
        gains: Gains::NONE,
        neck: [-14.0, -40.0],
        hull: [v(-1.6, -0.1), v(1.9, -0.15), v(-1.5, 0.4), v(1.9, 0.4), v(0.95, 0.75), v(0.5, 0.68)],
        body: atlas::HOTROD,
        coat: rgb(0x40327a),
        wheel: [atlas::MAG, atlas::MAG],
        body_at: [6.0, -26.0],
        hip: [-22.0, 14.0],
        hold: [22.0, -48.0],
        peg: None,
        links: &[Link { sprite: atlas::ROD, from: [84.0, 16.0], wheel: 1 }],
    },
    Vehicle {
        name: "COMET RS",
        price: Price::Coins(45_000),
        mass: 270.0,
        inertia: 260.0,
        wheel_mass: 20.0,
        wheel_r: [0.38, 0.38],
        wheels: [v(-1.06, -0.32), v(1.08, -0.32)],
        spring: 25000.0,
        damping: 1470.0,
        force: 1330.0,
        top_speed: 21.0,
        grip: 0.84,
        air_spin: 8.0,
        spin: 2.6,
        balance: 2.0,
        tank: 20.0,
        wade: 0.7,
        perk: Perk::Wing,
        gains: Gains::NONE,
        neck: [-10.0, -42.0],
        hull: [v(-1.7, -0.22), v(1.72, -0.22), v(-1.7, 0.44), v(1.5, 0.2), v(-0.5, 0.5), v(0.62, 0.6)],
        body: atlas::ROADSTER,
        coat: rgb(0x2a6fcc),
        wheel: [atlas::MAG, atlas::MAG],
        body_at: [0.0, -19.0],
        hip: [-20.0, 12.0],
        hold: [26.0, -40.0],
        peg: None,
        links: &[],
    },
    Vehicle {
        name: "LUNA CRAWLER",
        price: Price::Gems(10),
        mass: 280.0,
        inertia: 290.0,
        wheel_mass: 26.0,
        wheel_r: [0.5, 0.5],
        wheels: [v(-1.06, -0.28), v(1.06, -0.28)],
        spring: 22000.0,
        damping: 1470.0,
        force: 1250.0,
        top_speed: 15.5,
        grip: 0.96,
        air_spin: 8.5,
        spin: 3.0,
        balance: 2.0,
        tank: 36.0,
        wade: 1.7,
        perk: Perk::Magnet,
        gains: Gains::NONE,
        neck: [-10.0, -42.0],
        hull: [v(-1.48, 0.0), v(1.5, 0.0), v(-1.3, 0.8), v(1.4, 0.35), v(-1.1, 0.55), v(0.66, 0.66)],
        body: atlas::ROVER2,
        coat: rgb(0xcc3f38),
        wheel: [atlas::MESH, atlas::MESH],
        body_at: [0.0, -53.0],
        hip: [-20.0, 14.0],
        hold: [26.0, -48.0],
        peg: None,
        links: &[Link { sprite: atlas::ROD, from: [-60.0, 12.0], wheel: 0 }, Link { sprite: atlas::ROD, from: [60.0, 12.0], wheel: 1 }, Link { sprite: atlas::COIL, from: [-66.0, -4.0], wheel: 0 }, Link { sprite: atlas::COIL, from: [66.0, -4.0], wheel: 1 }],
    },
    Vehicle {
        name: "BIG MOE",
        price: Price::Gems(15),
        mass: 500.0,
        inertia: 520.0,
        wheel_mass: 55.0,
        wheel_r: [0.64, 0.64],
        wheels: [v(-1.07, -0.58), v(1.11, -0.58)],
        spring: 36000.0,
        damping: 2310.0,
        force: 2150.0,
        top_speed: 14.5,
        grip: 0.79,
        air_spin: 7.0,
        spin: 2.3,
        balance: 2.0,
        tank: 19.0,
        wade: 2.2,
        perk: Perk::Drive,
        gains: Gains::NONE,
        neck: [-9.0, -50.0],
        hull: [v(-1.72, -0.06), v(1.76, -0.06), v(-1.7, 0.52), v(1.6, 0.52), v(-0.7, 1.04), v(0.66, 0.94)],
        body: atlas::TRUCK,
        coat: rgb(0x92c42c),
        wheel: [atlas::MONSTER, atlas::MONSTER],
        body_at: [2.0, -45.0],
        hip: [-16.0, 4.0],
        hold: [34.0, -54.0],
        peg: None,
        links: &[Link { sprite: atlas::ROD, from: [-30.0, 20.0], wheel: 0 }, Link { sprite: atlas::ROD, from: [34.0, 20.0], wheel: 1 }, Link { sprite: atlas::COIL, from: [-66.0, -4.0], wheel: 0 }, Link { sprite: atlas::COIL, from: [70.0, -4.0], wheel: 1 }],
    },
    Vehicle {
        name: "LONG SHOT",
        price: Price::Gems(25),
        mass: 330.0,
        inertia: 520.0,
        wheel_mass: 30.0,
        wheel_r: [0.58, 0.32],
        wheels: [v(-1.26, 0.02), v(2.0, -0.24)],
        spring: 26000.0,
        damping: 1610.0,
        force: 2300.0,
        top_speed: 24.0,
        grip: 0.84,
        air_spin: 9.5,
        spin: 2.2,
        balance: 2.0,
        tank: 17.0,
        wade: 0.65,
        perk: Perk::Bar,
        gains: Gains::NONE,
        neck: [-34.0, -38.0],
        hull: [v(-1.4, -0.05), v(2.35, -0.12), v(-2.0, 0.6), v(1.2, 0.06), v(0.3, 0.55), v(0.4, -0.18)],
        body: atlas::DRAGSTER,
        coat: rgb(0xd9343a),
        wheel: [atlas::SLICK, atlas::SPOKED],
        body_at: [20.0, -20.0],
        hip: [-40.0, 14.0],
        hold: [-12.0, -36.0],
        peg: None,
        links: &[Link { sprite: atlas::ROD, from: [150.0, 12.0], wheel: 1 }],
    },
    Vehicle {
        name: "GRAVEL KING",
        price: Price::Coins(35_000),
        mass: 290.0,
        inertia: 270.0,
        wheel_mass: 22.0,
        wheel_r: [0.43, 0.43],
        wheels: [v(-1.0, -0.34), v(1.06, -0.34)],
        spring: 25000.0,
        damping: 1500.0,
        force: 1300.0,
        top_speed: 18.5,
        grip: 0.82,
        air_spin: 8.5,
        spin: 2.8,
        balance: 2.2,
        tank: 24.0,
        wade: 1.45,
        perk: Perk::Drive,
        gains: Gains::NONE,
        neck: [-12.0, -46.0],
        hull: [v(-1.68, -0.2), v(1.72, -0.18), v(-1.66, 0.4), v(1.5, 0.3), v(-0.7, 0.86), v(0.4, 0.84)],
        body: atlas::RALLY,
        coat: rgb(0x1fae8a),
        wheel: [atlas::MAG, atlas::MAG],
        body_at: [-3.0, -29.0],
        hip: [-22.0, 12.0],
        hold: [26.0, -46.0],
        peg: None,
        links: &[],
    },
    Vehicle {
        name: "LADDER 12",
        price: Price::Coins(50_000),
        mass: 640.0,
        inertia: 800.0,
        wheel_mass: 34.0,
        wheel_r: [0.46, 0.46],
        wheels: [v(-1.19, -0.6), v(1.25, -0.6)],
        spring: 43000.0,
        damping: 2750.0,
        force: 2600.0,
        top_speed: 14.5,
        grip: 0.74,
        air_spin: 7.0,
        spin: 1.8,
        balance: 1.9,
        tank: 26.0,
        wade: 1.0,
        perk: Perk::Diesel,
        gains: Gains::NONE,
        neck: [78.0, -90.0],
        hull: [v(-1.98, -0.5), v(2.0, -0.5), v(-2.0, 0.72), v(1.7, 0.52), v(-2.0, 1.0), v(0.7, 1.18)],
        body: atlas::LADDER,
        coat: rgb(0xcf3230),
        wheel: [atlas::DISC, atlas::DISC],
        body_at: [2.0, -32.0],
        hip: [70.0, -32.0],
        hold: [114.0, -76.0],
        peg: None,
        links: &[],
    },
    Vehicle {
        name: "FROST FOX",
        price: Price::Gems(12),
        mass: 200.0,
        inertia: 120.0,
        wheel_mass: 20.0,
        wheel_r: [0.36, 0.3],
        wheels: [v(-0.62, -0.46), v(0.84, -0.5)],
        spring: 16000.0,
        damping: 900.0,
        force: 1000.0,
        top_speed: 17.5,
        grip: 0.95,
        air_spin: 10.0,
        spin: 3.3,
        balance: 3.4,
        tank: 30.0,
        wade: 1.9,
        perk: Perk::Spin,
        gains: Gains::NONE,
        neck: [-9.0, -104.0],
        hull: [v(-0.98, -0.1), v(1.1, -0.05), v(-1.0, 0.3), v(1.0, 0.2), v(0.5, 0.72), v(0.0, -0.24)],
        body: atlas::SNOWCAT,
        coat: rgb(0xee7430),
        wheel: [atlas::TREAD, atlas::SKI],
        body_at: [4.0, -26.0],
        hip: [-30.0, -42.0],
        hold: [16.0, -72.0],
        peg: Some([-4.0, 22.0]),
        links: &[Link { sprite: atlas::ROD, from: [-14.0, 8.0], wheel: 0 }, Link { sprite: atlas::COIL, from: [-46.0, -6.0], wheel: 0 }, Link { sprite: atlas::ROD, from: [34.0, 6.0], wheel: 1 }, Link { sprite: atlas::COIL, from: [62.0, -10.0], wheel: 1 }],
    },
    Vehicle {
        name: "THUMPER",
        price: Price::Gems(20),
        mass: 760.0,
        inertia: 620.0,
        wheel_mass: 60.0,
        wheel_r: [0.44, 0.44],
        wheels: [v(-0.92, -0.42), v(0.92, -0.42)],
        spring: 52000.0,
        damping: 3400.0,
        force: 3300.0,
        top_speed: 13.0,
        grip: 1.05,
        air_spin: 6.5,
        spin: 1.9,
        balance: 2.6,
        tank: 24.0,
        wade: 2.6,
        perk: Perk::Diesel,
        gains: Gains::NONE,
        neck: [-14.0, -50.0],
        hull: [v(-1.6, -0.3), v(1.6, -0.3), v(-1.65, 0.3), v(1.6, 0.3), v(0.7, 0.95), v(2.1, 0.66)],
        body: atlas::TANK,
        coat: rgb(0x75873a),
        wheel: [atlas::MESH, atlas::MESH],
        body_at: [28.0, -15.0],
        hip: [-26.0, 8.0],
        hold: [24.0, -46.0],
        peg: None,
        links: &[],
    },
    Vehicle {
        name: "HALO",
        price: Price::Gems(35),
        mass: 190.0,
        inertia: 110.0,
        wheel_mass: 16.0,
        wheel_r: [0.38, 0.38],
        wheels: [v(-0.8, -0.46), v(0.82, -0.46)],
        spring: 15000.0,
        damping: 950.0,
        force: 1050.0,
        top_speed: 22.5,
        grip: 1.0,
        air_spin: 11.0,
        spin: 3.6,
        balance: 3.6,
        tank: 28.0,
        wade: 3.0,
        perk: Perk::Bottle,
        gains: Gains::NONE,
        neck: [-9.0, -104.0],
        hull: [v(-1.15, 0.0), v(1.3, 0.0), v(-1.25, 0.6), v(1.1, 0.24), v(0.6, 0.6), v(0.0, -0.28)],
        body: atlas::HOVER,
        coat: rgb(0x2ab0de),
        wheel: [atlas::PAD, atlas::PAD],
        body_at: [5.0, -21.0],
        hip: [-30.0, -42.0],
        hold: [16.0, -72.0],
        peg: Some([-4.0, 30.0]),
        links: &[Link { sprite: atlas::ROD, from: [-50.0, 4.0], wheel: 0 }, Link { sprite: atlas::ROD, from: [56.0, 2.0], wheel: 1 }],
    },
];

/// Bought in the garage, used up during a run.
pub struct Booster {
    pub name: &'static str,
    /// Coins for one.
    pub price: u32,
    /// How long it lasts, in seconds.
    pub time: f32,
    pub icon: Sprite,
}

pub const NITRO: usize = 0;
pub const MAGNET: usize = 1;
pub const DOUBLE: usize = 2;
/// How many of each booster you can own.
pub const MAX_BOOSTERS: u8 = 3;

pub static BOOSTERS: [Booster; 3] = [
    Booster { name: "NITRO", price: 300, time: 2.0, icon: atlas::NITRO },
    Booster { name: "MAGNET", price: 400, time: 20.0, icon: atlas::MAGNET },
    Booster { name: "DOUBLE COINS", price: 500, time: 30.0, icon: atlas::DOUBLE },
];

pub const MAX_LEVEL: u8 = 10;
pub static UPGRADES: [(&str, Sprite); 4] =
    [("ENGINE", atlas::U_ENGINE), ("SUSPENSION", atlas::U_SPRING), ("TYRES", atlas::WHEEL), ("FUEL TANK", atlas::FUEL)];

/// The first distance worth a prize beyond `metres`. Each is a fair stretch further than the last.
pub fn next_goal(metres: u32) -> u32 {
    let early = [100, 200, 350, 500, 750, 1000, 1500, 2000];
    early.into_iter().find(|&g| g > metres).unwrap_or((metres / 1000 + 1) * 1000)
}

/// Coins for reaching a goal for the first time.
pub fn goal_prize(goal: u32) -> u32 {
    goal / 2
}

/// Price of the next level, or None at the top.
pub fn upgrade_price(vehicle: usize, level: u8) -> Option<u32> {
    let base = [300.0, 350.0, 400.0, 450.0, 500.0, 550.0, 650.0, 750.0, 850.0, 800.0, 900.0, 1000.0, 800.0, 850.0, 850.0, 950.0, 1100.0][vehicle];
    (level < MAX_LEVEL).then(|| (base * 1.24f32.powi(level as i32) / 50.0).round() as u32 * 50)
}

/// Upgrade levels: engine, suspension, tyres, tank and the vehicle's own perk.
pub type Levels = [u8; 5];

/// A vehicle with its upgrades applied.
pub fn tuned(vehicle: usize, levels: Levels) -> Vehicle {
    let mut c = VEHICLES[vehicle].clone();
    // People notice ratios, not amounts, so every level multiplies by the same factor.
    // Added amounts would feel weaker each time.
    let up = |part: usize, step: f32| step.powi(levels[part] as i32);
    c.force *= up(0, 1.055);
    c.top_speed *= up(0, 1.035);
    c.spring *= up(1, 1.03);
    c.damping *= up(1, 1.09);
    c.balance *= up(1, 1.15);
    c.grip *= up(2, 1.07);
    c.tank *= up(3, 1.05);
    let level = levels[4];
    match c.perk {
        Perk::Drive => c.wade *= up(4, 1.08),
        Perk::Spin => {
            c.spin *= up(4, 1.075);
            c.air_spin *= up(4, 1.075);
        }
        Perk::Diesel => c.tank *= up(4, 1.045),
        Perk::Fares => c.gains.coins = up(4, 1.08),
        Perk::Wing => c.gains.down = if level > 0 { 0.006 * up(4, 1.1) } else { 0.0 },
        Perk::Bottle => c.gains.nitro = up(4, 1.06),
        Perk::Magnet => c.gains.reach = if level > 0 { 2.0 * up(4, 1.1) } else { 0.0 },
        Perk::Bar => c.balance *= up(4, 1.12),
    }
    c
}

/// Mastery points for each level of a vehicle: a metre is one, a flip is `FLIP_POINTS`.
pub const MASTERY: [u32; 5] = [1_000, 3_000, 8_000, 20_000, 50_000];
pub const FLIP_POINTS: u32 = 25;
/// The levels that bring the vehicle's own bonus and its gold body.
pub const BONUS_LEVEL: usize = 3;
pub const GOLD_LEVEL: usize = 5;

pub fn mastery_level(points: u32) -> usize {
    MASTERY.iter().filter(|&&m| points >= m).count()
}

/// What reaching a level pays, if it pays money.
pub fn mastery_prize(level: usize) -> Option<Price> {
    [None, Some(Price::Coins(500)), Some(Price::Gems(5)), None, Some(Price::Coins(5_000)), None][level]
}

/// Each vehicle's mastery bonus, in the order of `VEHICLES`.
pub const BONUSES: [&str; VEHICLES.len()] = [
    "AIR TIME +50%", "FLIPS +50%", "NO DRAG IN MUD", "DISTANCE PRIZES x2", "NECK FLIPS x2", "GEMS x2",
    "BOOSTERS LAST +50%", "FREE NITRO", "COINS +20%", "AIR SPIN +30%", "FUEL CANS +25%", "FUEL LASTS +15%",
    "FLIPS x2", "FUEL CANS +50%", "DISTANCE PRIZES x3", "BOOSTERS LAST x2", "AIR TIME x2",
];

/// Give a vehicle its mastery bonus.
pub fn mastered(mut c: Vehicle, vehicle: usize) -> Vehicle {
    let g = &mut c.gains;
    match vehicle {
        0 => g.air = 1.5,
        1 => g.flips = 1.5,
        2 => g.drag = 0.0,
        3 => g.prizes = 2.0,
        4 => g.neck = 2.0,
        5 => g.gems = 2,
        6 => g.boost = 1.5,
        7 => g.free = true,
        8 => g.coins *= 1.2,
        9 => {
            c.air_spin *= 1.3;
            c.spin *= 1.3;
        }
        10 => g.can = 1.25,
        11 => c.tank *= 1.15,
        12 => g.flips = 2.0,
        13 => g.can = 1.5,
        14 => g.prizes = 3.0,
        15 => g.boost = 2.0,
        _ => g.air = 2.0,
    }
    c
}

/// Hurdle types a landscape can use.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hurdle {
    None,
    Ramp,
    Bumps,
    Logs,
    Rocks,
    Crater,
    Cliff,
    /// A wooden bridge over a gorge. Every landscape has them.
    Bridge,
    /// A stretch of different ground.
    Patch(Surface),
}

/// What the wheels are on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Surface {
    /// The landscape's own ground.
    Plain,
    Road,
    Mud,
    Water,
    Sand,
    Ice,
}

impl Surface {
    /// Grip next to plain ground, and how hard it holds the wheels back.
    pub fn feel(self) -> (f32, f32) {
        match self {
            Surface::Plain => (1.0, 0.0),
            Surface::Road => (1.2, 0.0),
            Surface::Mud => (0.65, 1.3),
            Surface::Water => (0.85, 0.8),
            Surface::Sand => (0.8, 0.5),
            Surface::Ice => (0.45, 0.0),
        }
    }
}

pub struct Prop {
    pub sprite: Sprite,
    /// Share of slots that hold this prop, in percent.
    pub share: u32,
    pub size: f32,
    pub sink: f32,
}

const fn prop(sprite: Sprite, share: u32, size: f32, sink: f32) -> Prop {
    Prop { sprite, share, size, sink }
}

/// The view behind the track, drawn in `backdrop.rs`.
#[derive(Clone, Copy, PartialEq)]
pub enum Scene {
    Alps,
    Mesas,
    Sea,
    Glacier,
    Bayou,
    Falls,
    Sweets,
    Castle,
    City,
    Volcano,
    Craters,
    Mars,
    Park,
    Cave,
    Reef,
    Sky,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Weather {
    Clear,
    Leaves,
    Dust,
    Snow,
    Embers,
    Confetti,
    Bubbles,
    /// Slow motes of light.
    Glow,
}

pub struct Landscape {
    pub name: &'static str,
    pub price: Price,
    pub seed: u32,
    pub gravity: f32,
    pub grip: f32,
    /// Hill heights at the start and how much they grow, for long, medium and short waves.
    pub hills: [(f32, f32); 3],
    pub hurdles: [Hurdle; 4],
    /// Stretches of other ground found here. The first is met right after the start.
    pub patches: [Surface; 3],
    /// Sky from the top down.
    pub sky: [Rgba; 3],
    pub scene: Scene,
    /// Distant ridges: colour at the crest and further down.
    pub ridges: [(Rgba, Rgba); 3],
    /// Bright edge, surface, surface shade, line underneath.
    pub top: [Rgba; 4],
    /// Soil from the surface down.
    pub soil: [Rgba; 3],
    pub stone: Rgba,
    pub dust: Rgba,
    pub props: &'static [Prop],
    /// Things buried in the soil.
    pub buried: &'static [Sprite],
    pub grassy: bool,
    pub weather: Weather,
}

pub static LANDSCAPES: [Landscape; 16] = [
    Landscape {
        name: "COUNTRYSIDE",
        price: Price::Coins(0),
        seed: 7,
        gravity: 9.8,
        grip: 1.0,
        hills: [(2.6, 6.5), (1.2, 2.2), (0.12, 0.25)],
        hurdles: [Hurdle::Ramp, Hurdle::Bumps, Hurdle::Logs, Hurdle::Rocks],
        patches: [Surface::Mud, Surface::Water, Surface::Road],
        sky: [rgb(0x3f9fd0), rgb(0xa9dce6), rgb(0xffe6bd)],
        scene: Scene::Alps,
        ridges: [(rgb(0xa9a4c4), rgb(0xe6cfcf)), (rgb(0x86a4a8), rgb(0xc9d6b8)), (rgb(0x6f9f5c), rgb(0xa9c474))],
        top: [rgb(0xc4e85a), rgb(0x7cc13c), rgb(0x559a30), rgb(0x356b2a)],
        soil: [rgb(0xa8623c), rgb(0x74402f), rgb(0x3f2026)],
        stone: rgb(0xb07a68),
        dust: rgb(0xd9b08c),
        props: &[
            prop(atlas::PINE, 12, 1.25, 0.25),
            prop(atlas::TREE, 11, 1.25, 0.25),
            prop(atlas::BIRCH, 8, 1.15, 0.25),
            prop(atlas::BUSH, 11, 1.0, 0.15),
            prop(atlas::FLOWER, 9, 0.9, 0.08),
            prop(atlas::TULIP, 8, 0.8, 0.08),
            prop(atlas::TUFT, 10, 1.1, 0.08),
            prop(atlas::MUSHROOM, 5, 0.8, 0.06),
            prop(atlas::FENCE, 7, 1.1, 0.2),
            prop(atlas::HAY, 4, 1.2, 0.15),
            prop(atlas::BARN, 2, 1.8, 0.7),
            prop(atlas::WINDMILL, 2, 1.7, 0.5),
        ],
        buried: &[atlas::ROCK, atlas::BONE, atlas::ROCK, atlas::FOSSIL],
        grassy: true,
        weather: Weather::Leaves,
    },
    Landscape {
        name: "RED DESERT",
        price: Price::Coins(2_000),
        seed: 21,
        gravity: 9.0,
        grip: 0.9,
        hills: [(3.4, 8.0), (1.0, 2.2), (0.06, 0.14)],
        hurdles: [Hurdle::Ramp, Hurdle::Cliff, Hurdle::Rocks, Hurdle::Bumps],
        patches: [Surface::Sand, Surface::Road, Surface::Sand],
        sky: [rgb(0xd9603f), rgb(0xf7a65c), rgb(0xffe3a3)],
        scene: Scene::Mesas,
        ridges: [(rgb(0xd07a55), rgb(0xf5b77d)), (rgb(0xb85c43), rgb(0xe89a68)), (rgb(0xc9854a), rgb(0xeab56e))],
        top: [rgb(0xfff0b8), rgb(0xf4c76e), rgb(0xd99c4b), rgb(0xa8652f)],
        soil: [rgb(0xc97840), rgb(0x954a32), rgb(0x4f2325)],
        stone: rgb(0xd09068),
        dust: rgb(0xf0c78a),
        props: &[
            prop(atlas::CACTUS, 14, 1.0, 0.15),
            prop(atlas::MESA, 4, 1.7, 0.4),
            prop(atlas::AGAVE, 10, 0.9, 0.08),
            prop(atlas::SKULL, 4, 0.9, 0.08),
            prop(atlas::DEADTREE, 5, 1.1, 0.15),
            prop(atlas::TUFT, 6, 0.8, 0.08),
        ],
        buried: &[atlas::BONE, atlas::ROCK, atlas::SKULL, atlas::FOSSIL],
        grassy: false,
        weather: Weather::Dust,
    },
    Landscape {
        name: "SUNSET BEACH",
        price: Price::Coins(5_000),
        seed: 89,
        gravity: 9.8,
        grip: 0.92,
        hills: [(3.0, 5.6), (1.3, 1.7), (0.1, 0.2)],
        hurdles: [Hurdle::Bumps, Hurdle::Ramp, Hurdle::Logs, Hurdle::Cliff],
        patches: [Surface::Water, Surface::Sand, Surface::Water],
        sky: [rgb(0x5a3f8f), rgb(0xf0697a), rgb(0xffd08a)],
        scene: Scene::Sea,
        ridges: [(rgb(0xc06a9a), rgb(0xf7a08a)), (rgb(0x8f5a94), rgb(0xe8908a)), (rgb(0x3f8f9c), rgb(0x7fd0c4))],
        top: [rgb(0xfff3c8), rgb(0xf7d98c), rgb(0xe0b565), rgb(0xb98644)],
        soil: [rgb(0xd9a860), rgb(0xa87848), rgb(0x5c3a34)],
        stone: rgb(0xcfa27a),
        dust: rgb(0xf7dfa8),
        props: &[
            prop(atlas::PALM, 17, 1.25, 0.2),
            prop(atlas::PARASOL, 6, 1.0, 0.12),
            prop(atlas::FERN, 9, 0.8, 0.1),
            prop(atlas::AGAVE, 5, 0.8, 0.08),
            prop(atlas::BUSH, 5, 0.8, 0.12),
        ],
        buried: &[atlas::FOSSIL, atlas::ROCK, atlas::BONE],
        grassy: false,
        weather: Weather::Clear,
    },
    Landscape {
        name: "FROSTBITE PASS",
        price: Price::Coins(8_000),
        seed: 34,
        gravity: 9.8,
        grip: 0.66,
        hills: [(2.8, 6.5), (1.0, 2.0), (0.08, 0.16)],
        hurdles: [Hurdle::Rocks, Hurdle::Ramp, Hurdle::Cliff, Hurdle::Logs],
        patches: [Surface::Ice, Surface::Water, Surface::Ice],
        sky: [rgb(0x1f2f5c), rgb(0x4f77a8), rgb(0xf0b7b4)],
        scene: Scene::Glacier,
        ridges: [(rgb(0xb9c6e2), rgb(0xdcc3cf)), (rgb(0x8ea4cc), rgb(0xb8bfd9)), (rgb(0xd3e4f2), rgb(0xaec6e0))],
        top: [rgb(0xffffff), rgb(0xe4f1fa), rgb(0xb7d3e8), rgb(0x7ea3c4)],
        soil: [rgb(0x6b87ab), rgb(0x46587f), rgb(0x232c4c)],
        stone: rgb(0x9fb6d0),
        dust: rgb(0xf4faff),
        props: &[
            prop(atlas::SNOWPINE, 24, 1.3, 0.25),
            prop(atlas::ICE, 9, 1.0, 0.2),
            prop(atlas::ROCK, 4, 0.8, 0.35),
            prop(atlas::SNOWMAN, 4, 1.0, 0.08),
            prop(atlas::CABIN, 3, 1.6, 0.4),
            prop(atlas::DEADTREE, 3, 1.0, 0.15),
        ],
        buried: &[atlas::ROCK, atlas::CRYSTAL, atlas::BONE],
        grassy: false,
        weather: Weather::Snow,
    },
    Landscape {
        name: "MISTY SWAMP",
        price: Price::Coins(12_000),
        seed: 610,
        gravity: 9.8,
        grip: 0.78,
        hills: [(3.3, 5.6), (1.5, 1.9), (0.12, 0.24)],
        hurdles: [Hurdle::Logs, Hurdle::Bumps, Hurdle::Logs, Hurdle::Rocks],
        patches: [Surface::Mud, Surface::Water, Surface::Mud],
        sky: [rgb(0x4a6a5a), rgb(0x93ae86), rgb(0xe0e0b0)],
        scene: Scene::Bayou,
        ridges: [(rgb(0x8aa890), rgb(0xb8c8a0)), (rgb(0x6a8a72), rgb(0x9ab088)), (rgb(0x48664a), rgb(0x7a9466))],
        top: [rgb(0xa8b84a), rgb(0x6f8a38), rgb(0x4c6a30), rgb(0x2c4222)],
        soil: [rgb(0x5a4a34), rgb(0x3c3226), rgb(0x1e1a18)],
        stone: rgb(0x7a7a64),
        dust: rgb(0xa8a080),
        props: &[
            prop(atlas::WILLOW, 17, 1.3, 0.25),
            prop(atlas::REEDS, 20, 0.9, 0.1),
            prop(atlas::MUSHROOM, 9, 1.2, 0.08),
            prop(atlas::DEADTREE, 9, 1.2, 0.15),
            prop(atlas::FERN, 9, 0.9, 0.1),
            prop(atlas::TUFT, 8, 1.1, 0.08),
        ],
        buried: &[atlas::SKULL, atlas::BONE, atlas::FOSSIL, atlas::ROCK],
        grassy: true,
        weather: Weather::Leaves,
    },
    Landscape {
        name: "LOST JUNGLE",
        price: Price::Coins(16_000),
        seed: 151,
        gravity: 9.8,
        grip: 0.95,
        hills: [(3.4, 5.8), (1.4, 1.9), (0.14, 0.28)],
        hurdles: [Hurdle::Logs, Hurdle::Cliff, Hurdle::Rocks, Hurdle::Ramp],
        patches: [Surface::Water, Surface::Mud, Surface::Water],
        sky: [rgb(0x2f8f8a), rgb(0x9fd8a8), rgb(0xfff0b0)],
        scene: Scene::Falls,
        ridges: [(rgb(0x6fa89a), rgb(0xb8d8b0)), (rgb(0x4a8a78), rgb(0x8fbf90)), (rgb(0x2f6f4c), rgb(0x6fa858))],
        top: [rgb(0xa8e84a), rgb(0x4fa83a), rgb(0x2f7a34), rgb(0x1f4f2c)],
        soil: [rgb(0x7a5030), rgb(0x53341f), rgb(0x2a1a1c)],
        stone: rgb(0x9a8a70),
        dust: rgb(0xb8a070),
        props: &[
            prop(atlas::PALM, 15, 1.4, 0.2),
            prop(atlas::FERN, 20, 1.1, 0.1),
            prop(atlas::TREE, 9, 1.5, 0.3),
            prop(atlas::MUSHROOM, 8, 1.3, 0.08),
            prop(atlas::RUIN, 3, 1.7, 0.5),
            prop(atlas::BUSH, 9, 1.2, 0.15),
            prop(atlas::TULIP, 5, 1.0, 0.08),
        ],
        buried: &[atlas::FOSSIL, atlas::BONE, atlas::SKULL, atlas::ROCK],
        grassy: true,
        weather: Weather::Leaves,
    },
    Landscape {
        name: "CANDY HILLS",
        price: Price::Coins(22_000),
        seed: 987,
        gravity: 8.8,
        grip: 0.96,
        hills: [(3.4, 5.8), (1.4, 1.8), (0.1, 0.2)],
        hurdles: [Hurdle::Ramp, Hurdle::Bumps, Hurdle::Ramp, Hurdle::Cliff],
        patches: [Surface::Mud, Surface::Road, Surface::Mud],
        sky: [rgb(0x6fc4f0), rgb(0xffc4e4), rgb(0xfff0c8)],
        scene: Scene::Sweets,
        ridges: [(rgb(0xd8a8e8), rgb(0xf8d0ea)), (rgb(0xf090c0), rgb(0xffc8dc)), (rgb(0xa878d8), rgb(0xe0b0f0))],
        top: [rgb(0xfff4fa), rgb(0xff9ccc), rgb(0xf06aa8), rgb(0xa83a78)],
        soil: [rgb(0xa8623c), rgb(0x7a3f2c), rgb(0x4a2422)],
        stone: rgb(0xf0c8a0),
        dust: rgb(0xffd8ea),
        props: &[
            prop(atlas::LOLLY, 17, 1.1, 0.15),
            prop(atlas::CANE, 14, 1.0, 0.15),
            prop(atlas::CUPCAKE, 10, 1.1, 0.12),
            prop(atlas::TULIP, 8, 1.0, 0.08),
            prop(atlas::MUSHROOM, 8, 1.2, 0.08),
        ],
        buried: &[atlas::CRYSTAL, atlas::ROCK],
        grassy: true,
        weather: Weather::Clear,
    },
    Landscape {
        name: "HAUNTED HOLLOW",
        price: Price::Coins(30_000),
        seed: 144,
        gravity: 9.8,
        grip: 0.9,
        hills: [(3.6, 6.0), (1.5, 2.0), (0.14, 0.28)],
        hurdles: [Hurdle::Cliff, Hurdle::Logs, Hurdle::Rocks, Hurdle::Bumps],
        patches: [Surface::Mud, Surface::Water, Surface::Mud],
        sky: [rgb(0x140e2c), rgb(0x3a2458), rgb(0xa85a78)],
        scene: Scene::Castle,
        ridges: [(rgb(0x5a3f78), rgb(0x8a5a90)), (rgb(0x3f2c5c), rgb(0x6a4478)), (rgb(0x261c40), rgb(0x4a3460))],
        top: [rgb(0x9ab84a), rgb(0x5a7a3c), rgb(0x3f5a34), rgb(0x1f3020)],
        soil: [rgb(0x4a3a4c), rgb(0x33283a), rgb(0x18121f)],
        stone: rgb(0x8a8098),
        dust: rgb(0x8a7a98),
        props: &[
            prop(atlas::DEADTREE, 19, 1.3, 0.15),
            prop(atlas::PUMPKIN, 14, 0.8, 0.1),
            prop(atlas::TOMB, 14, 0.9, 0.1),
            prop(atlas::SKULL, 4, 0.9, 0.08),
            prop(atlas::TUFT, 8, 1.0, 0.08),
            prop(atlas::MUSHROOM, 5, 1.0, 0.08),
        ],
        buried: &[atlas::SKULL, atlas::BONE, atlas::SKULL, atlas::ROCK],
        grassy: true,
        weather: Weather::Leaves,
    },
    Landscape {
        name: "NEON CITY",
        price: Price::Coins(40_000),
        seed: 169,
        gravity: 9.8,
        grip: 1.1,
        hills: [(3.6, 6.2), (1.5, 1.9), (0.04, 0.08)],
        hurdles: [Hurdle::Ramp, Hurdle::Cliff, Hurdle::Ramp, Hurdle::Bumps],
        patches: [Surface::Road, Surface::Road, Surface::Water],
        sky: [rgb(0x0c1030), rgb(0x3a2470), rgb(0xe0508a)],
        scene: Scene::City,
        ridges: [(rgb(0x5a4a9a), rgb(0xa05aa8)), (rgb(0x40387c), rgb(0x7a4a94)), (rgb(0x2a2858), rgb(0x543c7c))],
        top: [rgb(0xffe46b), rgb(0x5a6078), rgb(0x444a60), rgb(0x2c3044)],
        soil: [rgb(0x4a4658), rgb(0x34303f), rgb(0x1c1a26)],
        stone: rgb(0x8a88a0),
        dust: rgb(0xa8a8c0),
        props: &[
            prop(atlas::TOWER, 17, 1.6, 0.2),
            prop(atlas::STREETLAMP, 16, 1.1, 0.1),
            prop(atlas::NEON, 9, 1.1, 0.1),
            prop(atlas::BUSH, 6, 0.8, 0.12),
            prop(atlas::FENCE, 6, 1.0, 0.2),
        ],
        buried: &[atlas::ROCK, atlas::BONE],
        grassy: false,
        weather: Weather::Clear,
    },
    Landscape {
        name: "MOUNT EMBER",
        price: Price::Coins(55_000),
        seed: 233,
        gravity: 10.5,
        grip: 1.0,
        hills: [(3.7, 6.2), (1.5, 2.0), (0.14, 0.3)],
        hurdles: [Hurdle::Cliff, Hurdle::Rocks, Hurdle::Ramp, Hurdle::Rocks],
        patches: [Surface::Sand, Surface::Sand, Surface::Road],
        sky: [rgb(0x1c0c18), rgb(0x6a1c22), rgb(0xf2662a)],
        scene: Scene::Volcano,
        ridges: [(rgb(0x5a2430), rgb(0x9a3a2c)), (rgb(0x3f1a28), rgb(0x7a2c28)), (rgb(0x2c1420), rgb(0x5a2024))],
        top: [rgb(0xff9a3c), rgb(0x5a4650), rgb(0x3c2c38), rgb(0xe8481c)],
        soil: [rgb(0x4a343e), rgb(0x33222c), rgb(0x1a0f16)],
        stone: rgb(0x8a7078),
        dust: rgb(0xa08890),
        props: &[
            prop(atlas::DEADTREE, 14, 1.2, 0.15),
            prop(atlas::ROCK, 14, 0.9, 0.35),
            prop(atlas::SKULL, 4, 0.9, 0.08),
        ],
        buried: &[atlas::CRYSTAL, atlas::ROCK, atlas::SKULL, atlas::ROCK],
        grassy: false,
        weather: Weather::Embers,
    },
    Landscape {
        name: "THE MOON",
        price: Price::Gems(8),
        seed: 55,
        gravity: 3.4,
        grip: 1.1,
        hills: [(3.6, 7.2), (1.3, 2.0), (0.1, 0.2)],
        hurdles: [Hurdle::Crater, Hurdle::Ramp, Hurdle::Crater, Hurdle::Rocks],
        patches: [Surface::Sand, Surface::Ice, Surface::Sand],
        sky: [rgb(0x070a1c), rgb(0x141838), rgb(0x3a2450)],
        scene: Scene::Craters,
        ridges: [(rgb(0x3b3a5c), rgb(0x2c2547)), (rgb(0x55547a), rgb(0x3b3458)), (rgb(0x77769a), rgb(0x55507a))],
        top: [rgb(0xf3f1f7), rgb(0xc3c0cf), rgb(0x9a96ab), rgb(0x6c6880)],
        soil: [rgb(0x7c788f), rgb(0x545069), rgb(0x282538)],
        stone: rgb(0xb8b4c8),
        dust: rgb(0xd8d5e2),
        props: &[
            prop(atlas::ROCK, 14, 0.9, 0.35),
            prop(atlas::PROBE, 3, 1.2, 0.05),
            prop(atlas::FLAG, 4, 1.1, 0.1),
            prop(atlas::DOME, 2, 1.8, 0.1),
            prop(atlas::ROVER, 3, 1.1, 0.05),
        ],
        buried: &[atlas::CRYSTAL, atlas::ROCK],
        grassy: false,
        weather: Weather::Clear,
    },
    Landscape {
        name: "RED PLANET",
        price: Price::Gems(20),
        seed: 377,
        gravity: 5.6,
        grip: 0.95,
        hills: [(3.6, 6.0), (1.3, 1.9), (0.12, 0.24)],
        hurdles: [Hurdle::Crater, Hurdle::Cliff, Hurdle::Ramp, Hurdle::Rocks],
        patches: [Surface::Sand, Surface::Ice, Surface::Sand],
        sky: [rgb(0x3a1a2c), rgb(0xa84a38), rgb(0xf0a070)],
        scene: Scene::Mars,
        ridges: [(rgb(0xa85a48), rgb(0xd88a68)), (rgb(0x8a4238), rgb(0xc0705a)), (rgb(0xa04a34), rgb(0xc8704a))],
        top: [rgb(0xffb58a), rgb(0xd9704a), rgb(0xb04c34), rgb(0x7a2f28)],
        soil: [rgb(0x9a4630), rgb(0x6a2c28), rgb(0x34161c)],
        stone: rgb(0xc07a60),
        dust: rgb(0xe8a080),
        props: &[
            prop(atlas::ROCK, 14, 1.0, 0.35),
            prop(atlas::ROVER, 4, 1.1, 0.05),
            prop(atlas::DOME, 3, 1.8, 0.1),
            prop(atlas::PROBE, 2, 1.2, 0.05),
            prop(atlas::MESA, 3, 1.7, 0.4),
            prop(atlas::FLAG, 2, 1.1, 0.1),
        ],
        buried: &[atlas::CRYSTAL, atlas::ROCK, atlas::FOSSIL],
        grassy: false,
        weather: Weather::Dust,
    },
    Landscape {
        name: "THRILL PARK",
        price: Price::Coins(35_000),
        seed: 617,
        gravity: 9.4,
        grip: 1.08,
        hills: [(4.2, 7.4), (1.6, 2.2), (0.03, 0.06)],
        hurdles: [Hurdle::Ramp, Hurdle::Ramp, Hurdle::Bumps, Hurdle::Cliff],
        patches: [Surface::Road, Surface::Water, Surface::Road],
        sky: [rgb(0x1d2a6a), rgb(0x8a4f9e), rgb(0xffa878)],
        scene: Scene::Park,
        ridges: [(rgb(0x6a4a8c), rgb(0xc07a90)), (rgb(0x5a4486), rgb(0x9a5f8c)), (rgb(0x46407c), rgb(0x6a5690))],
        top: [rgb(0x9af0b0), rgb(0x3fb88a), rgb(0x2a8a74), rgb(0x1a5a58)],
        soil: [rgb(0x7a4a78), rgb(0x53325e), rgb(0x2a1a3a)],
        stone: rgb(0x9a7aa8),
        dust: rgb(0xe0b8d0),
        props: &[
            prop(atlas::BOOTH, 9, 1.15, 0.08),
            prop(atlas::BALLOONS, 12, 1.1, 0.05),
            prop(atlas::STREETLAMP, 10, 1.2, 0.05),
            prop(atlas::FLAG, 9, 1.2, 0.08),
            prop(atlas::TREE, 8, 1.05, 0.25),
            prop(atlas::BUSH, 12, 0.9, 0.15),
            prop(atlas::FENCE, 9, 1.0, 0.2),
            prop(atlas::TULIP, 12, 0.8, 0.08),
            prop(atlas::LOLLY, 5, 0.9, 0.1),
        ],
        buried: &[atlas::ROCK, atlas::BONE, atlas::ROCK],
        grassy: true,
        weather: Weather::Confetti,
    },
    Landscape {
        name: "CRYSTAL CAVE",
        price: Price::Coins(48_000),
        seed: 733,
        gravity: 9.8,
        grip: 0.88,
        hills: [(3.5, 6.2), (1.6, 2.1), (0.14, 0.28)],
        hurdles: [Hurdle::Rocks, Hurdle::Cliff, Hurdle::Rocks, Hurdle::Crater],
        patches: [Surface::Water, Surface::Mud, Surface::Ice],
        sky: [rgb(0x0e0b24), rgb(0x231a4a), rgb(0x3f3a7c)],
        scene: Scene::Cave,
        ridges: [(rgb(0x3a3470), rgb(0x2c2860)), (rgb(0x2e2858), rgb(0x221d48)), (rgb(0x241e46), rgb(0x18142f))],
        top: [rgb(0xc4b0f4), rgb(0x7a68b0), rgb(0x584a8a), rgb(0x352c5c)],
        soil: [rgb(0x4a3f72), rgb(0x322a54), rgb(0x171230)],
        stone: rgb(0x8878b8),
        dust: rgb(0xb8a8e0),
        props: &[
            prop(atlas::STALAG, 16, 1.0, 0.12),
            prop(atlas::GEODE, 16, 0.95, 0.12),
            prop(atlas::MUSHROOM, 16, 1.2, 0.06),
            prop(atlas::ROCK, 12, 0.9, 0.35),
            prop(atlas::SKULL, 3, 0.8, 0.1),
        ],
        buried: &[atlas::CRYSTAL, atlas::CRYSTAL, atlas::FOSSIL, atlas::ROCK],
        grassy: false,
        weather: Weather::Glow,
    },
    Landscape {
        name: "CORAL DEEP",
        price: Price::Gems(12),
        seed: 829,
        gravity: 5.0,
        grip: 0.92,
        hills: [(3.3, 6.0), (1.3, 1.8), (0.08, 0.16)],
        hurdles: [Hurdle::Rocks, Hurdle::Ramp, Hurdle::Crater, Hurdle::Cliff],
        patches: [Surface::Sand, Surface::Mud, Surface::Sand],
        sky: [rgb(0x3fc0dc), rgb(0x1f86bc), rgb(0x15589a)],
        scene: Scene::Reef,
        ridges: [(rgb(0x2a78b4), rgb(0x1f64a4)), (rgb(0x226a9c), rgb(0x1a5488)), (rgb(0x1f5c80), rgb(0x174a70))],
        top: [rgb(0xfff0c4), rgb(0xecca8c), rgb(0xc89a64), rgb(0x8a6048)],
        soil: [rgb(0x8a7480), rgb(0x54546e), rgb(0x24304e)],
        stone: rgb(0x9a90a0),
        dust: rgb(0xf0dcb0),
        props: &[
            prop(atlas::CORAL, 18, 1.0, 0.1),
            prop(atlas::KELP, 20, 1.1, 0.1),
            prop(atlas::SHELL, 14, 0.8, 0.08),
            prop(atlas::ROCK, 10, 1.0, 0.35),
            prop(atlas::RUIN, 3, 1.4, 0.3),
        ],
        buried: &[atlas::BONE, atlas::FOSSIL, atlas::ROCK],
        grassy: false,
        weather: Weather::Bubbles,
    },
    Landscape {
        name: "SKY ISLANDS",
        price: Price::Gems(28),
        seed: 953,
        gravity: 7.0,
        grip: 0.98,
        hills: [(4.2, 7.2), (1.6, 2.1), (0.06, 0.12)],
        hurdles: [Hurdle::Cliff, Hurdle::Ramp, Hurdle::Cliff, Hurdle::Logs],
        patches: [Surface::Road, Surface::Water, Surface::Ice],
        sky: [rgb(0x3f74d8), rgb(0x9ab8f4), rgb(0xffd8e4)],
        scene: Scene::Sky,
        ridges: [(rgb(0x9a90d0), rgb(0xe0c4e4)), (rgb(0x7ab8a0), rgb(0xb8a0c8)), (rgb(0xf4e4f4), rgb(0xffffff))],
        top: [rgb(0xe8f88a), rgb(0x8fd45a), rgb(0x55a85a), rgb(0x2f7058)],
        soil: [rgb(0xb8889c), rgb(0x8a6490), rgb(0x503c6c)],
        stone: rgb(0xc8a8bc),
        dust: rgb(0xf4e0ec),
        props: &[
            prop(atlas::TREE, 13, 1.2, 0.25),
            prop(atlas::BIRCH, 10, 1.1, 0.25),
            prop(atlas::BUSH, 12, 1.0, 0.15),
            prop(atlas::FLOWER, 16, 0.9, 0.08),
            prop(atlas::TULIP, 10, 0.8, 0.08),
            prop(atlas::RUIN, 4, 1.4, 0.3),
            prop(atlas::WINDMILL, 3, 1.6, 0.5),
        ],
        buried: &[atlas::ROCK, atlas::CRYSTAL, atlas::ROCK],
        grassy: true,
        weather: Weather::Leaves,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_get_dearer_and_stop() {
        for car in 0..VEHICLES.len() {
            let mut last = 0;
            for level in 0..MAX_LEVEL {
                let p = upgrade_price(car, level).unwrap();
                assert!(p > last);
                last = p;
            }
            assert_eq!(upgrade_price(car, MAX_LEVEL), None);
        }
    }

    #[test]
    fn props_fit_in_a_hundred_percent() {
        for l in &LANDSCAPES {
            assert!(l.props.iter().map(|p| p.share).sum::<u32>() <= 100);
        }
    }
}
