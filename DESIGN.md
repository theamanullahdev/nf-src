# Neck Flipper: game design

A side-view 2D hill driving game for Linux, written in Rust.

"Decided" came from the owner. "Defaults" were picked by Claude and can be changed.

## Decided

### Goals
- Extreme optimization and the smallest practical file size.
- Now: build and run locally. Later: ship as a .deb or Flatpak.
- Small and practical approach: a minimal windowing and OpenGL layer with our own
  physics and drawing code. No game engine.

### Run
- You race against fuel, not opponents. Fuel drains constantly; reach the next can in time.
- The track is endless and distance is the score, with a record per landscape.
- A run ends when fuel runs out or the driver's head hits the ground.
- Fuel follows the pedals: an idling engine burns a quarter of what full gas does.
- Air time pays 150, 1,000, 2,000, 5,000, 10,000, then 20,000 for each further second in one jump.
  A step takes longer in low gravity, so the Moon does not pay more for the same jump.
- Back flips and front flips pay more for each extra flip in the same jump.
- Hills get steeper over the first 900 m. Climbs are capped by the ground's grip so all can be beaten;
  holding the gas alone flips the car early.
- Goals at 100, 200, 350, 500, 750, 1000, 1500, 2000 m and every 1000 m after that pay half their
  distance in coins, once per landscape.
- Progress is saved every 5 s of a run and on pausing. Only one copy of the game can be open.
- Coins are worth 5, 25, 50, 100, 500, 1,000 and 5,000. Each row climbs that scale, and how far it
  climbs grows with distance: each step takes about twice as far, with some luck. A lone coin worth
  500, 1,000 (past 800 m) or 5,000 (past 2 km) hangs high enough to need a jump.
- In the air a pedal has to be held: turning builds up over 0.5 s to a limit set by the vehicle.
- Coins sit in straight rows that follow the slope.
- Neck flip: landing on the driver's head out of a jump ends the run and pays 500, 1,000, 2,500 or
  5,000 by seconds in the air.

### Economy
- Coins buy most vehicles, landscapes and all upgrades.
- Gems are rare: found on the track or earned with a double flip. They unlock the most
  special vehicles and landscapes. No real money.
- Prices are low: the first new vehicle or landscape is one or two good runs away.
- Garage: buy vehicles, upgrade them and customize them. A fully mastered vehicle gets a gold body.
- Paint shop (the CUSTOM tab): unlocked once for 20,000 coins and 20 gems, for all vehicles. After that each
  choice is bought per vehicle: paint 3,000, driver's cap and scarf 2,000, wheels 5,000 coins. What was bought
  stays owned, and how the vehicle came is always free. Looks never change how it drives. Tracks, skis and
  hover pads cannot be swapped. The shader repaints everything in the hue of `Vehicle::coat`.
- Exactly three boosters, bought with coins in the Boosters tab, never picked up on the track.
  You can hold at most 3 of each. Using one spends it, even if the run is abandoned.
- Daily challenges (`daily.rs`): three a day by the local date, only with owned vehicles and maps,
  distances follow the player's records. Easy pays 1,500 coins, medium 4,000, hard 5 gems, at once.
  All three pay 1,000 times the streak, up to 7,000. A missed day costs the streak one, not everything.
- Vehicle mastery: a point per metre and 25 per flip. Levels at 1,000, 3,000, 8,000, 20,000 and 50,000
  bring 500 coins, 5 gems, the vehicle's own bonus, 5,000 coins and a gold body.
- One booster per run, whichever of the three. Its countdown replaces the booster buttons.

### Look and sound
- Similar in feel to classic hill driving games, never a copy: original art, names and music.
- The driver is a goofy cartoon character with a big head and red cap, not realistic.
- The driver is jointed (`Rig` in `scene.rs`): head and scarf wobble, the body leans, both hands stay on
  the bars or wheel, and riders' feet stay on the pegs. The face changes when flying high or upside down.
- Art lines vary: a firm outline, thinner joins, hairlines for panels and folds. No uniform thick stroke.
- Every landscape has one scene behind it (`backdrop.rs`) with one thing to look at and few, calm layers.
  Roadside scenery comes in stretches of about 42 m that keep to a few kinds.
- Water is simulated (`water.rs`): wheels make waves, a splash on entry, spray and drips. Mud flies too.
- An original hill-country song in G at 118 BPM (whistled tune, rolling banjo, upright bass, guitar chops,
  marimba, stomps and claps in a small room; 130 seconds) and all effects are synthesised by code.
- Every screen follows the rules in `UI-DESIGN.md`.

## Content

| Vehicle | Price | Character |
|---|---|---|
| HOPPER 4X4 | free | steady all-rounder |
| WASP 250 | 2,500 coins | light bike, sips fuel, spins fastest |
| MUDLARK | 5,000 coins | tractor, slow with strong grip |
| BEACH VAN | 8,000 coins | tall, thirsty |
| BRAMBLE ATV | 12,000 coins | quad, nimble |
| DUNE BUG | 16,000 coins | fast, grippy |
| OLD NO. 9 | 22,000 coins | heavy bus, very thirsty, passengers pay |
| FLAMEOUT | 30,000 coins | hot rod, fast |
| COMET RS | 45,000 coins | sports car, very fast, low |
| LUNA CRAWLER | 10 gems | rover, best grip, big tank |
| BIG MOE | 15 gems | huge wheels, shrugs off mud, thirsty |
| LONG SHOT | 25 gems | dragster, fastest, hard to handle |
| GRAVEL KING | 35,000 coins | rally car, fast on loose ground |
| LADDER 12 | 50,000 coins | fire engine, heavy, strong, big tank |
| FROST FOX | 12 gems | snowmobile, best on soft ground among the light ones |
| THUMPER | 20 gems | tank, best grip, never stuck, slow to turn over |
| HALO | 35 gems | hoverbike, fast, spins easily, barely slowed by water or mud |

Before upgrades. Tank is seconds of full gas; off-road is how well it copes with soft ground; spin is
the fastest turn in the air in rad/s.

| Vehicle | Speed m/s | Grip | Tank | Off-road | Spin | Own upgrade |
|---|---|---|---|---|---|---|
| HOPPER 4X4 | 13.0 | 0.56 | 26.0 s | 1.3 | 2.6 | 4WD |
| WASP 250 | 16.0 | 0.62 | 36.0 s | 0.95 | 3.8 | AIR SPIN |
| MUDLARK | 9.5 | 0.82 | 30.0 s | 2.0 | 2.0 | DIESEL |
| BEACH VAN | 13.5 | 0.65 | 24.0 s | 0.9 | 2.1 | DIESEL |
| BRAMBLE ATV | 14.5 | 0.76 | 30.0 s | 1.5 | 3.4 | AIR SPIN |
| DUNE BUG | 17.0 | 0.7 | 25.0 s | 1.6 | 2.9 | 4WD |
| OLD NO. 9 | 12.5 | 0.62 | 20.0 s | 0.75 | 1.7 | FARES |
| FLAMEOUT | 20.0 | 0.76 | 19.0 s | 0.75 | 2.6 | NITRO |
| COMET RS | 21.0 | 0.84 | 20.0 s | 0.7 | 2.6 | SPOILER |
| LUNA CRAWLER | 15.5 | 0.96 | 36.0 s | 1.7 | 3.0 | MAGNET |
| BIG MOE | 14.5 | 0.79 | 19.0 s | 2.2 | 2.3 | 4WD |
| LONG SHOT | 24.0 | 0.84 | 17.0 s | 0.65 | 2.2 | WHEELIE BAR |
| GRAVEL KING | 18.5 | 0.82 | 24.0 s | 1.45 | 2.8 | 4WD |
| LADDER 12 | 14.5 | 0.74 | 26.0 s | 1.0 | 1.8 | DIESEL |
| FROST FOX | 17.5 | 0.95 | 30.0 s | 1.9 | 3.3 | AIR SPIN |
| THUMPER | 13.0 | 1.05 | 24.0 s | 2.6 | 1.9 | DIESEL |
| HALO | 22.5 | 1.0 | 28.0 s | 3.0 | 3.6 | NITRO |

| Landscape | Price | Gravity | Grip | Hurdles |
|---|---|---|---|---|
| COUNTRYSIDE | free | 9.8 | 100% | ramp, bumps, logs, rocks |
| RED DESERT | 2,000 coins | 9.0 | 90% | ramp, cliff, rocks, bumps |
| SUNSET BEACH | 5,000 coins | 9.8 | 92% | bumps, ramp, logs, cliff |
| FROSTBITE PASS | 8,000 coins | 9.8 | 66% | rocks, ramp, cliff, logs |
| MISTY SWAMP | 12,000 coins | 9.8 | 78% | logs, bumps, rocks |
| LOST JUNGLE | 16,000 coins | 9.8 | 95% | logs, cliff, rocks, ramp |
| CANDY HILLS | 22,000 coins | 8.8 | 96% | ramp, bumps, cliff |
| HAUNTED HOLLOW | 30,000 coins | 9.8 | 90% | cliff, logs, rocks, bumps |
| NEON CITY | 40,000 coins | 9.8 | 110% | ramp, cliff, bumps |
| MOUNT EMBER | 55,000 coins | 10.5 | 100% | cliff, rocks, ramp |
| THE MOON | 8 gems | 3.4 | 110% | crater, ramp, rocks |
| RED PLANET | 20 gems | 5.6 | 95% | crater, cliff, ramp, rocks |
| THRILL PARK | 35,000 coins | 9.4 | 108% | ramp, bumps, cliff |
| CRYSTAL CAVE | 48,000 coins | 9.8 | 88% | rocks, cliff, crater |
| CORAL DEEP | 12 gems | 5.0 | 92% | rocks, ramp, crater, cliff |
| SKY ISLANDS | 28 gems | 7.0 | 98% | cliff, ramp, logs |

| Ground | Grip | Holds back | Found in |
|---|---|---|---|
| Road | 120% | no, and faster | Countryside, Red Desert, Candy Hills, Neon City, Mount Ember, Thrill Park, Sky Islands |
| Mud | 65% | strongly | Countryside, Misty Swamp, Lost Jungle, Candy Hills, Haunted Hollow, Crystal Cave, Coral Deep |
| Water | 85% | some | Countryside, Sunset Beach, Frostbite Pass, Misty Swamp, Lost Jungle, Haunted Hollow, Neon City, Thrill Park, Crystal Cave, Sky Islands |
| Sand | 80% | a little | Red Desert, Sunset Beach, Mount Ember, The Moon, Red Planet, Coral Deep |
| Ice | 45% | no | Frostbite Pass, The Moon, Red Planet, Crystal Cave, Sky Islands |

Every landscape shows its three kinds of ground at about 40, 200 and 390 m, then more at random.

| Booster | Price | Effect | Key |
|---|---|---|---|
| Nitro | 300 coins | 2 s of strong push, on the ground or in the air | Space or 1 |
| Magnet | 400 coins | pulls in coins and gems within 8 m for 20 s | 2 |
| Double Coins | 500 coins | doubles all coins earned, tricks included, for 30 s | 3 |

Each vehicle has engine, suspension, tyres, fuel tank and one upgrade of its own, 10 levels each.
People notice ratios, not amounts, so every level multiplies by the same factor and feels as big as
the last. Each next level costs 1.24 times the one before.

| Upgrade | Per level | What you feel |
|---|---|---|
| Engine | force +5.5%, top speed +3.5% | quicker starts, faster climbs |
| Suspension | damping +9%, balance +15%, spring +3% | less bounce, slower tipping |
| Tyres | grip +7% | less wheelspin, mostly on ice |
| Fuel tank | +5% | longer between cans |

The fifth upgrade belongs to the vehicle: 4WD (soft ground +8%), AIR SPIN (+7.5%), DIESEL (fuel +4.5%),
FARES (coins +8%), SPOILER (pressed down at speed), NITRO (stronger, longer +6%), MAGNET (always on,
from 2 m) and WHEELIE BAR (balance +12%).

## Controls

- Right, Up, D or W: gas. Left, Down, A or S: brake, then reverse. With both held, the last one pressed
  counts. In the air, gas leans back and brake leans forward.
- Pedals ease in and out: a tap is a nudge, a held key is full power. Letting go in the air steadies
  the spin. On one wheel the driver leans against the tipping (`balance`).
- Esc/P: pause. Hold R: restart during a run; a tap is enough after a crash. M: sound. F/F11: fullscreen.
- Space or 1, 2, 3: boosters. Garage: Tab or 1 to 6 changes tab. Enter or Space skips the crash.
- Esc never closes the game; in the garage it goes back to the vehicles, then leaves fullscreen.
- Everything also works with the mouse. Losing window focus pauses the run.

## Code

- `src/sim.rs` physics and run rules, `src/track.rs` endless track, `src/content.rs` vehicles,
  landscapes and prices, `src/scene.rs` world drawing, `src/ui.rs` screens, `src/gfx.rs` renderer,
  `src/audio.rs` sound and music, `src/save.rs` progress, `src/daily.rs` challenges.
- Art lives in `art/sprites.txt`. After changing it, rebuild the atlas from the project root:
  `cargo run --manifest-path tools/atlas/Cargo.toml` (add `ATLAS_DRAFT=1` for a quick, larger one).
- `publish/` holds the store icon, screenshots and studio logo. None of it is in the game.
- `publish/steam/` holds the Steam upload ZIP and `pictures/` for the store and library. Steam allows only artwork and the title on them, so never add dates or slogans.

`tools/make-deb.sh` builds the Linux installer into `publish/linux/`, taking the version from `Cargo.toml` and keeping paths from this computer out of the program. `tools/make-flatpak.sh` repacks that as a Flatpak. GitHub runs both for every new version; see `HANDOFF.md`.
- `cargo test` simulates every vehicle on every landscape.
- `--features dev` adds scripted play and screenshots through `NF_SCRIPT`; see `mod dev`.

## Measured (2026-12-26, this laptop)

- Player build: 2.0 MB in one file, art included.
- 60 fps at 1280x720; about 10% of one CPU core on the moving title screen of an earlier build; 86 MB of memory.

## Open

- Difficulty and prices need tuning by real players; so far only a scripted driver has played.
- License

## World

- Bridges: every landscape has wooden bridges, the first between 109 and 136 m. The planks are
  terrain points on a taut rope, so they sink and swing under the car.
- Diamonds: about one per 100 m of track.
- Music: an original tune made by code. The Hill Climb Racing soundtrack is copyrighted and is not used.

