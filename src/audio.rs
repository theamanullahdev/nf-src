//! Every sound is synthesised on its own thread and written straight to ALSA.
//! The library is loaded at run time, so the game still starts without it.

use core::f32::consts::TAU;
use core::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::Arc;

const RATE: f32 = 44100.0;
const CHUNK: usize = 512;

#[derive(Clone, Copy, PartialEq)]
pub enum Sfx {
    /// How many in a row: each rings higher.
    Coin(u8),
    /// Nearly out of fuel.
    Low,
    Gem,
    Fuel,
    Flip,
    Land,
    Crash,
    Stamp,
    Click,
    Buy,
    Nope,
    Boost,
    Power,
    Splash,
    /// Only wakes the sound thread.
    Wake,
}

#[derive(Default)]
struct Shared {
    /// Engine speed 0..1 and load 0..1, stored as f32 bits.
    rpm: AtomicU32,
    load: AtomicU32,
    engine: AtomicBool,
    muted: AtomicBool,
    /// Music volume 0..1 as f32 bits.
    music: AtomicU32,
}

pub struct Audio {
    shared: Arc<Shared>,
    queue: Sender<Sfx>,
}

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
}

type Open = unsafe extern "C" fn(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int;
type SetParams = unsafe extern "C" fn(*mut c_void, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int;
type Write = unsafe extern "C" fn(*mut c_void, *const c_void, c_ulong) -> c_long;
type Recover = unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int;
type Simple = unsafe extern "C" fn(*mut c_void) -> c_int;

struct Pcm {
    handle: *mut c_void,
    write: Write,
    recover: Recover,
    drain: Simple,
    prepare: Simple,
}

impl Pcm {
    fn open() -> Option<Pcm> {
        // SAFETY: the signatures above match alsa/pcm.h, and every pointer is checked before use.
        unsafe {
            let lib = dlopen(c"libasound.so.2".as_ptr(), 2);
            if lib.is_null() {
                return None;
            }
            let find = |name: &core::ffi::CStr| {
                let p = dlsym(lib, name.as_ptr());
                (!p.is_null()).then_some(p)
            };
            let open: Open = core::mem::transmute(find(c"snd_pcm_open")?);
            let set: SetParams = core::mem::transmute(find(c"snd_pcm_set_params")?);
            let pcm = Pcm {
                handle: core::ptr::null_mut(),
                write: core::mem::transmute::<*mut c_void, Write>(find(c"snd_pcm_writei")?),
                recover: core::mem::transmute::<*mut c_void, Recover>(find(c"snd_pcm_recover")?),
                drain: core::mem::transmute::<*mut c_void, Simple>(find(c"snd_pcm_drain")?),
                prepare: core::mem::transmute::<*mut c_void, Simple>(find(c"snd_pcm_prepare")?),
            };
            let mut handle = core::ptr::null_mut();
            if open(&mut handle, c"default".as_ptr(), 0, 0) < 0 {
                return None;
            }
            // Signed 16-bit little endian, interleaved, mono, 60 ms of latency.
            if set(handle, 2, 3, 1, RATE as c_uint, 1, 60_000) < 0 {
                return None;
            }
            Some(Pcm { handle, ..pcm })
        }
    }

    /// False when the device is gone for good.
    fn play(&self, samples: &[i16]) -> bool {
        // SAFETY: the handle is open and the buffer holds `len` mono frames.
        unsafe {
            let n = (self.write)(self.handle, samples.as_ptr().cast(), samples.len() as c_ulong);
            n >= 0 || (self.recover)(self.handle, n as c_int, 1) >= 0
        }
    }

    fn rest(&self) {
        // SAFETY: the handle is open.
        unsafe {
            (self.drain)(self.handle);
            (self.prepare)(self.handle);
        }
    }
}

impl Audio {
    pub fn new(muted: bool) -> Audio {
        let shared = Arc::new(Shared::default());
        shared.muted.store(muted, Relaxed);
        let (queue, inbox) = channel();
        let theirs = shared.clone();
        // Without a thread or a device the game is simply silent.
        let _ = std::thread::Builder::new().stack_size(128 * 1024).spawn(move || run(&theirs, &inbox));
        Audio { shared, queue }
    }

    pub fn play(&self, s: Sfx) {
        if !self.shared.muted.load(Relaxed) {
            let _ = self.queue.send(s);
        }
    }

    pub fn engine(&self, on: bool, rpm: f32, load: f32) {
        self.shared.rpm.store(rpm.to_bits(), Relaxed);
        self.shared.load.store(load.to_bits(), Relaxed);
        if self.shared.engine.swap(on, Relaxed) != on && on {
            let _ = self.queue.send(Sfx::Wake);
        }
    }

    pub fn music(&self, volume: f32) {
        let old = self.shared.music.swap(volume.to_bits(), Relaxed);
        if old == 0 && volume > 0.0 {
            let _ = self.queue.send(Sfx::Wake);
        }
    }

    pub fn mute(&self, muted: bool) {
        self.shared.muted.store(muted, Relaxed);
        let _ = self.queue.send(Sfx::Wake);
    }
}

fn run(shared: &Shared, inbox: &Receiver<Sfx>) {
    let Some(pcm) = Pcm::open() else { return };
    let mut voices: Vec<(Sfx, f32)> = Vec::new();
    let mut synth = Synth { wash: 0.0, phase: 0.0, rpm: 0.0, load: 0.0, volume: 0.0, seed: 1, low: 0.0 };
    let mut band = Band::new();
    let mut out = [0i16; CHUNK];
    loop {
        let on = shared.engine.load(Relaxed) && !shared.muted.load(Relaxed);
        let tune = if shared.muted.load(Relaxed) { 0.0 } else { f32::from_bits(shared.music.load(Relaxed)) };
        if !on && voices.is_empty() && synth.volume < 0.001 && tune == 0.0 && band.volume < 0.001 {
            // Nothing to play: sleep until the game sends something.
            pcm.rest();
            match inbox.recv() {
                Ok(Sfx::Wake) => continue,
                Ok(s) => voices.push((s, 0.0)),
                Err(_) => return,
            }
        }
        while let Ok(s) = inbox.try_recv() {
            if s != Sfx::Wake && voices.len() < 12 {
                voices.push((s, 0.0));
            }
        }
        if shared.muted.load(Relaxed) {
            voices.clear();
        }
        let rpm = f32::from_bits(shared.rpm.load(Relaxed));
        let load = f32::from_bits(shared.load.load(Relaxed));
        for s in &mut out {
            let mut mix = synth.engine(on, rpm, load) + band.next(tune);
            for (kind, t) in &mut voices {
                mix += synth.voice(*kind, *t);
                *t += 1.0 / RATE;
            }
            // Soft clip.
            *s = (mix / (1.0 + mix.abs()) * 30000.0) as i16;
        }
        voices.retain(|(k, t)| *t < length(*k));
        if !pcm.play(&out) {
            return;
        }
    }
}

fn length(s: Sfx) -> f32 {
    match s {
        Sfx::Coin(_) | Sfx::Land | Sfx::Low => 0.25,
        Sfx::Click => 0.06,
        Sfx::Buy => 0.5,
        Sfx::Boost => 1.5,
        Sfx::Power => 0.5,
        Sfx::Nope => 0.22,
        Sfx::Stamp => 0.35,
        Sfx::Gem | Sfx::Fuel => 0.6,
        Sfx::Flip | Sfx::Crash => 0.8,
        Sfx::Splash => 0.7,
        Sfx::Wake => 0.0,
    }
}

struct Synth {
    wash: f32,
    phase: f32,
    rpm: f32,
    load: f32,
    volume: f32,
    seed: u32,
    low: f32,
}

impl Synth {
    fn noise(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as i32 as f32 / i32::MAX as f32
    }

    fn engine(&mut self, on: bool, rpm: f32, load: f32) -> f32 {
        self.rpm += (rpm - self.rpm) * 0.0006;
        self.load += (load - self.load) * 0.0008;
        self.volume += ((on as u8 as f32) - self.volume) * 0.0006;
        if self.volume < 0.001 {
            return 0.0;
        }
        self.phase = (self.phase + 32.0 * 4.0f32.powf(self.rpm) / RATE).fract();
        let p = self.phase * TAU;
        let noise = self.noise();
        self.low += (noise - self.low) * 0.08;
        let raw = p.sin() + 0.6 * (2.0 * p + 0.6).sin() + 0.45 * (3.0 * p).sin() + 0.25 * (5.0 * p + 1.0).sin() + self.low * 0.8;
        let drive = 1.2 + 2.5 * self.load;
        let x = raw * drive;
        x / (1.0 + x.abs()) * (0.07 + 0.11 * self.load) * self.volume
    }

    fn voice(&mut self, s: Sfx, t: f32) -> f32 {
        let tone = |f: f32| (t * f * TAU).sin();
        let bell = |f: f32, at: f32, fall: f32| {
            let t = t - at;
            if t < 0.0 { 0.0 } else { ((t * f * TAU).sin() + 0.35 * (t * f * 2.0 * TAU).sin()) * (-t * fall).exp() }
        };
        match s {
            Sfx::Coin(n) => {
                let k = 2f32.powf([0.0, 2.0, 4.0, 7.0, 9.0, 12.0][n.min(5) as usize] / 12.0);
                0.16 * (bell(988.0 * k, 0.0, 30.0) + bell(1319.0 * k, 0.06, 18.0))
            }
            Sfx::Low => 0.12 * (bell(587.0, 0.0, 22.0) + bell(440.0, 0.09, 18.0)),
            Sfx::Gem => 0.16 * (bell(1047.0, 0.0, 9.0) + bell(1319.0, 0.07, 9.0) + bell(1568.0, 0.14, 9.0) + bell(2093.0, 0.21, 8.0)),
            Sfx::Fuel => {
                let f = 180.0 + 420.0 * t + 40.0 * (t * 11.0 * TAU).sin();
                0.3 * (t * f * TAU).sin() * (1.0 - t / 0.6).max(0.0)
            }
            Sfx::Flip => 0.17 * (bell(523.0, 0.0, 6.0) + bell(659.0, 0.09, 6.0) + bell(784.0, 0.18, 6.0) + bell(1047.0, 0.27, 5.0)),
            Sfx::Land => 0.5 * (-t * 22.0).exp() * (tone(62.0) + 0.4 * self.noise()),
            Sfx::Crash => {
                let n = self.noise();
                (-t * 6.0).exp() * (0.4 * n + 0.5 * (t * (110.0 - 70.0 * t) * TAU).sin())
            }
            Sfx::Stamp => {
                let n = self.noise();
                0.9 * (-t * 16.0).exp() * (tone(74.0) + 0.5 * n * (-t * 40.0).exp())
            }
            Sfx::Click => 0.14 * tone(640.0) * (1.0 - t / 0.06).max(0.0),
            Sfx::Buy => 0.17 * (bell(784.0, 0.0, 14.0) + bell(1175.0, 0.08, 12.0) + bell(1568.0, 0.16, 9.0)),
            Sfx::Nope => 0.12 * (tone(150.0) + 0.5 * tone(301.0)).signum() * (1.0 - t / 0.22).max(0.0),
            Sfx::Boost => {
                // A bang, then a roar that fades with the bottle.
                let swell = (t * 14.0).min(1.0) * ((1.5 - t) * 2.5).clamp(0.0, 1.0);
                0.3 * swell * (0.7 * self.noise() + 0.5 * tone(74.0) + 0.3 * tone(148.0 + 40.0 * t)) + 0.4 * (-t * 25.0).exp() * tone(52.0)
            }
            Sfx::Power => 0.15 * (bell(659.0, 0.0, 12.0) + bell(880.0, 0.06, 12.0) + bell(1319.0, 0.12, 8.0)),
            Sfx::Splash => {
                // A slap, then water falling back: noise that gets duller as it fades.
                let n = self.noise();
                self.wash += (n - self.wash) * (0.06 + 0.4 * (-t * 7.0).exp());
                self.wash * (0.75 * (-t * 5.0).exp() * (t * 60.0).min(1.0)) + 0.22 * (-t * 26.0).exp() * tone(120.0 - 60.0 * t)
            }
            Sfx::Wake => 0.0,
        }
    }
}

/// An original hill-country stomp in G: a whistled tune over rolling banjo, upright bass,
/// stomps and claps. Eight sections of eight bars, a little over two minutes before it repeats.
struct Band {
    volume: f32,
    /// Samples until the next sixteenth, and its index in the song.
    wait: f32,
    step: usize,
    notes: [Note; 24],
    slot: usize,
    strings: Vec<Str>,
    seed: u32,
    room: Room,
    last: f32,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Part {
    #[default]
    Stomp,
    Snare,
    Shaker,
    Clap,
    Bass,
    Whistle,
    Marimba,
    Reed,
}

#[derive(Clone, Copy, Default)]
struct Note {
    /// Phase step per sample, phase, age and length in seconds.
    f: f32,
    p: f32,
    t: f32,
    hold: f32,
    level: f32,
    /// Filter memory.
    lp: [f32; 2],
    part: Part,
}

/// A plucked string: a burst of noise going round a loop that softens it.
#[derive(Clone)]
struct Str {
    line: [f32; 512],
    pos: usize,
    delay: f32,
    /// How much the loop softens, and how much it keeps, while held.
    soft: f32,
    keep: f32,
    left: f32,
    level: f32,
    prev: f32,
}

impl Str {
    fn next(&mut self) -> f32 {
        let whole = self.delay as usize;
        let part = self.delay - whole as f32;
        let a = self.line[(self.pos + 512 - whole) % 512];
        let b = self.line[(self.pos + 511 - whole) % 512];
        let x = a + (b - a) * part;
        self.left -= 1.0 / RATE;
        let keep = if self.left > 0.0 { self.keep } else { 0.9 };
        let y = (x * (1.0 - self.soft) + self.prev * self.soft) * keep;
        self.prev = x;
        self.line[self.pos] = y;
        self.pos = (self.pos + 1) % 512;
        y * self.level
    }
}

/// A small wooden room: echoes of different lengths, smeared into one another.
struct Room {
    loops: [(Vec<f32>, usize, f32); 4],
    smear: [(Vec<f32>, usize); 2],
}

impl Room {
    fn new() -> Room {
        Room {
            loops: [1557, 1617, 1491, 1422].map(|n| (vec![0.0; n], 0, 0.0)),
            smear: [225, 556].map(|n| (vec![0.0; n], 0)),
        }
    }

    fn next(&mut self, x: f32) -> f32 {
        let mut out = 0.0;
        for (line, at, low) in &mut self.loops {
            let y = line[*at];
            // Each time round, the wood soaks up some of the brightness.
            *low += (y - *low) * 0.6;
            line[*at] = x + *low * 0.74;
            *at = (*at + 1) % line.len();
            out += y * 0.25;
        }
        for (line, at) in &mut self.smear {
            let y = line[*at];
            let v = out + y * 0.5;
            line[*at] = v;
            *at = (*at + 1) % line.len();
            out = y - v * 0.5;
        }
        out
    }
}

const BPM: f32 = 118.0;
const STEPS: usize = 16;

/// Eight bars: chord roots in semitones from G, the tune, and who plays.
struct Section {
    roots: [i32; 8],
    /// One base-36 digit per sixteenth, semitones above G3. `-` holds, `.` rests.
    lead: [&'static [u8; STEPS]; 8],
    voice: Part,
    /// Which string the banjo picks on each sixteenth.
    roll: &'static [u8; STEPS],
    /// 0 is just the banjo and stomps, 1 the whole band, 2 the band at full tilt.
    drive: u8,
}

const REST: &[u8; STEPS] = b"................";
const ROLL: &[u8; STEPS] = b"0130130130130312";
const EASY: &[u8; STEPS] = b"0.1.3.1.2.1.3.1.";

const INTRO: Section = Section {
    roots: [0, 0, 5, 0, 0, 0, 7, 0],
    lead: [REST, REST, REST, b"........j.l.o-..", REST, REST, REST, b"........j.g.c-.."],
    voice: Part::Marimba,
    roll: ROLL,
    drive: 0,
};
const VERSE: Section = Section {
    roots: [0, 0, 5, 0, 0, -3, 7, 7],
    lead: [
        b"j-.jl-j-g-..c-..", b"e-.eg-e-c-......", b"h-.hl-h-l-..h-..", b"j---g-..j-......",
        b"j-.jl-j-g-..c-..", b"e-.eg-e-l---j---", b"j-.jn-l-j-..e-..", b"h-g-e-..j-......",
    ],
    voice: Part::Whistle,
    roll: EASY,
    drive: 1,
};
const ANSWER: Section = Section {
    roots: [0, 0, 5, 0, 0, -3, 7, 0],
    lead: [
        b"j-.jl-j-g-..c-..", b"e-.eg-e-c-......", b"h-.hl-h-l-..h-..", b"j---g-..j-......",
        b"j-.jl-j-g-..c-..", b"e-.eg-e-l---j---", b"j-.jl-j-h-g-e-..", b"c---..gjo---....",
    ],
    ..VERSE
};
const CHORUS: Section = Section {
    roots: [5, 0, 7, -3, 5, 0, 7, 0],
    lead: [
        b"l---l-h-l-j-h-..", b"j---j-g-j-h-g-..", b"e-.gh-g-e-..j-..", b"l-----j-g-......",
        b"l---l-h-l-j-h-..", b"o---n-l-j-..g-..", b"h-.hj-h-e-h-n-..", b"o---..j.g-..c-..",
    ],
    voice: Part::Whistle,
    roll: ROLL,
    drive: 2,
};
const BREAK: Section = Section {
    roots: [-3, 5, 0, 7, -3, 5, 0, 7],
    lead: [
        b"g...l...j...g...", b"h.l.o.l.h.......", b"g...j...o...j...", b"n.l.j.e.n.......",
        b"g...l...j...g...", b"h.j.l.o.l.......", b"j.g.j.o.j.g.....", b"e.e.h.h.j.j.n.n.",
    ],
    voice: Part::Marimba,
    roll: EASY,
    drive: 0,
};
const SONG: [&Section; 8] = [&INTRO, &VERSE, &ANSWER, &CHORUS, &VERSE, &BREAK, &CHORUS, &CHORUS];

impl Band {
    fn new() -> Band {
        let quiet = Str { line: [0.0; 512], pos: 0, delay: 100.0, soft: 0.5, keep: 0.0, left: -1.0, level: 0.0, prev: 0.0 };
        Band {
            volume: 0.0,
            wait: 0.0,
            step: 0,
            notes: Default::default(),
            slot: 0,
            strings: vec![quiet; 8],
            seed: 77,
            room: Room::new(),
            last: 0.0,
        }
    }

    fn noise(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as i32 as f32 / i32::MAX as f32
    }

    /// Semitones relative to G3.
    fn hz(semis: i32) -> f32 {
        196.0 * 2f32.powf(semis as f32 / 12.0)
    }

    fn play(&mut self, part: Part, semis: i32, hold: f32, level: f32) {
        self.notes[self.slot] = Note { f: Self::hz(semis) / RATE, hold, level, part, ..Note::default() };
        self.slot = (self.slot + 1) % self.notes.len();
    }

    /// The first four strings are the banjo's, the rest the guitar's.
    fn pluck(&mut self, n: usize, semis: i32, hold: f32, level: f32) {
        let banjo = n < 4;
        let soft = if banjo { 0.16 } else { 0.42 };
        let delay = RATE / Self::hz(semis) - soft;
        let mut low = 0.0;
        let mut line = [0.0; 512];
        for x in &mut line {
            // A softer pick has less fizz.
            low += (self.noise() - low) * if banjo { 0.62 } else { 0.5 };
            *x = low;
        }
        // Without this the string would sit off centre and thump.
        let turn = delay as usize + 2;
        let mean = line[512 - turn..].iter().sum::<f32>() / turn as f32;
        line.iter_mut().for_each(|x| *x -= mean);
        self.strings[n] = Str { line, pos: 0, delay, soft, keep: if banjo { 0.985 } else { 0.994 }, left: hold, level, prev: 0.0 };
    }

    fn sixteenth(&mut self) {
        let (bar, i) = (self.step / STEPS, self.step % STEPS);
        let (part, bar) = (bar / 8, bar % 8);
        let s = SONG[part];
        let beat = 15.0 / BPM;
        let root = s.roots[bar];
        let digit = |c: u8| (c as char).to_digit(36).map(|n| n as i32);
        let fill = bar == 7 && i >= 12;
        let (band, full) = (s.drive > 0, s.drive > 1);

        // Boots and hands.
        if i % 8 == 0 || (full && i == 10) || (fill && i == 14) {
            self.play(Part::Stomp, 0, 0.3, if i == 0 { 0.44 } else { 0.36 });
        }
        if i % 8 == 4 {
            self.play(Part::Clap, 0, 0.25, 0.26);
            if band {
                self.play(Part::Snare, 0, 0.2, 0.13);
            }
        }
        if fill {
            self.play(Part::Snare, 0, 0.12, 0.07 + 0.035 * (i - 12) as f32);
        }
        if band && i % 2 == 0 {
            self.play(Part::Shaker, 0, 0.07, if i % 4 == 2 { 0.075 } else { 0.03 });
        }

        // Root and fifth, with a run up into the next chord.
        let low = if root > 4 { root - 24 } else { root - 12 };
        let next = SONG[(part + (bar + 1) / 8) % SONG.len()].roots[(bar + 1) % 8];
        let next = if next > 4 { next - 24 } else { next - 12 };
        match i {
            0 => self.play(Part::Bass, low, beat * 5.0, 0.34),
            8 => self.play(Part::Bass, if low < -14 { low + 7 } else { low - 5 }, beat * 4.0, 0.3),
            12 if band && next != low => self.play(Part::Bass, next + if next > low { -3 } else { 4 }, beat * 1.8, 0.26),
            14 if band && next != low => self.play(Part::Bass, next + if next > low { -1 } else { 2 }, beat * 1.8, 0.26),
            _ => {}
        }

        let third = if root == -3 { 3 } else { 4 };
        // Every chord sits in the same octave, whatever its root.
        let mut chord = [root, root + third, root + 7].map(|n| n.rem_euclid(12));
        chord.sort_unstable();
        // The banjo's top string always rings the same high G.
        let strings = [chord[0], chord[1], chord[2], 12];
        if let Some(n) = digit(s.roll[i]) {
            let loud = if i % 3 == 0 || !band { 0.5 } else { 0.36 };
            self.pluck(n as usize, strings[n as usize], beat * 3.0, loud * if s.drive == 1 { 0.8 } else { 1.0 });
        }
        // The guitar answers the bass with a short chop.
        if band && (i % 8 == 4 || (full && i % 8 == 7)) {
            for (k, n) in chord.into_iter().enumerate() {
                self.pluck(4 + k, n, beat * 0.8, 0.3);
            }
        }
        if full && i == 0 {
            for n in chord {
                self.play(Part::Reed, n, beat * 15.0, 0.016);
            }
        }
        if let Some(n) = digit(s.lead[bar][i]) {
            let hold = beat * (1 + s.lead[bar][i + 1..].iter().take_while(|c| **c == b'-').count()) as f32;
            match s.voice {
                Part::Whistle => {
                    self.play(Part::Whistle, n + 12, hold * 0.96, 0.15);
                    // At full tilt a second player joins below, and the marimba doubles the tune.
                    if full {
                        let under = (3..12).map(|d| n - d).find(|m| chord.contains(&m.rem_euclid(12))).unwrap_or(n - 12);
                        self.play(Part::Whistle, under + 12, hold * 0.96, 0.06);
                        self.play(Part::Marimba, n, 0.6, 0.13);
                    }
                }
                _ => self.play(Part::Marimba, n, 0.7, 0.3),
            }
        }
        self.step = (self.step + 1) % (SONG.len() * 8 * STEPS);
    }

    fn next(&mut self, volume: f32) -> f32 {
        self.volume += (volume - self.volume) * 0.0002;
        if self.volume < 0.001 {
            return 0.0;
        }
        self.wait -= 1.0;
        if self.wait <= 0.0 {
            // The swing makes it bounce.
            let swing = if self.step % 2 == 0 { 1.17 } else { 0.83 };
            self.wait += RATE * 15.0 / BPM * swing;
            self.sixteenth();
        }
        let hiss = self.noise();
        // Only the fizz, for the shaker.
        let bright = hiss - self.last;
        self.last = hiss;
        // What stays dry, and what fills the room.
        let (mut dry, mut wet) = (0.0, 0.0);
        for n in &mut self.notes {
            if n.level == 0.0 {
                continue;
            }
            let p = n.p * TAU;
            let t = n.t;
            // Held notes start and stop softly, struck ones ring out.
            let shape = (t * 60.0).min(1.0) * ((n.hold + 0.05 - t) * 20.0).clamp(0.0, 1.0);
            let end = ((n.hold + 0.05 - t) * 50.0).clamp(0.0, 1.0);
            let mut bend = 1.0;
            let x = n.level
                * match n.part {
                    Part::Stomp => {
                        n.lp[0] += (hiss - n.lp[0]) * 0.12;
                        (TAU * (52.0 * t + 3.2 * (1.0 - (-t * 34.0).exp()))).sin() * (-t * 14.0).exp() + 0.9 * n.lp[0] * (-t * 60.0).exp()
                    }
                    Part::Snare => (0.75 * hiss * (-t * 24.0).exp() + 0.5 * (t * 196.0 * TAU).sin() * (-t * 30.0).exp()) * (t * 900.0).min(1.0),
                    Part::Shaker => bright * (t * 60.0).min(1.0) * (-t * 45.0).exp(),
                    Part::Clap => {
                        // Three hands, almost together.
                        let beat = if t < 0.024 { (-(t % 0.012) * 180.0).exp() } else { (-(t - 0.024) * 24.0).exp() };
                        n.lp[0] += (hiss - n.lp[0]) * 0.35;
                        n.lp[1] += (n.lp[0] - n.lp[1]) * 0.08;
                        1.9 * (n.lp[0] - n.lp[1]) * beat
                    }
                    Part::Bass => {
                        // A thick gut string: round, with a thud from the finger.
                        n.lp[0] += (hiss - n.lp[0]) * 0.05;
                        let ring = (-t * 3.2).exp();
                        (p.sin() + 0.5 * (2.0 * p).sin() * (-t * 5.0).exp() + 0.22 * (3.0 * p).sin() * (-t * 9.0).exp()) * ring * (t * 350.0).min(1.0) * end
                            + 1.2 * n.lp[0] * (-t * 70.0).exp()
                    }
                    Part::Whistle => {
                        // Slides up into the note, then wavers. A little breath around it.
                        bend = 1.0 - 0.035 * (-t * 38.0).exp() + 0.0065 * (t * 5.6 * TAU).sin() * ((t - 0.12) * 5.0).clamp(0.0, 1.0);
                        n.lp[0] += (hiss - n.lp[0]) * 0.3;
                        n.lp[1] += (n.lp[0] - n.lp[1]) * 0.12;
                        (p.sin() + 0.07 * (2.0 * p).sin() + 0.02 * (3.0 * p).sin() + 0.09 * (n.lp[0] - n.lp[1])) * shape
                    }
                    Part::Marimba => {
                        (p.sin() * (-t * 6.5).exp() + 0.32 * (4.0 * p).sin() * (-t * 20.0).exp() + 0.1 * (9.2 * p).sin() * (-t * 45.0).exp()) * (t * 900.0).min(1.0) * end
                    }
                    Part::Reed => {
                        let sway = 1.0 + 0.2 * (t * 5.2 * TAU).sin();
                        (p.sin() + 0.6 * (2.0 * p).sin() + 0.45 * (3.0 * p).sin() + 0.25 * (4.0 * p).sin() + 0.15 * (5.0 * p).sin()) * shape * sway
                    }
                };
            if matches!(n.part, Part::Stomp | Part::Bass) { dry += x } else { wet += x }
            // Overtones that are not whole multiples need the phase to run on.
            n.p += n.f * bend;
            if n.part != Part::Marimba {
                n.p = n.p.fract();
            }
            n.t += 1.0 / RATE;
            if n.t > n.hold + 0.05 {
                n.level = 0.0;
            }
        }
        for s in &mut self.strings {
            if s.left > -0.12 {
                wet += s.next();
            }
        }
        let room = self.room.next(wet);
        (dry + wet * 0.82 + room * 0.34) * 0.62 * self.volume
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loop_is_audible_and_never_clips() {
        let mut band = Band::new();
        let samples: Vec<f32> = (0..(RATE * 132.0) as usize).map(|_| band.next(1.0)).collect();
        let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((0.15..0.9).contains(&peak), "peak {peak}");
        if let Ok(path) = std::env::var("NF_MUSIC") {
            let raw: Vec<u8> = samples.iter().flat_map(|s| ((s / (1.0 + s.abs()) * 30000.0) as i16).to_le_bytes()).collect();
            std::fs::write(path, raw).unwrap();
        }
    }

    #[test]
    fn strings_are_in_tune() {
        for semis in [0, 7, 12, 24] {
            for n in [0, 4] {
                let mut band = Band::new();
                band.pluck(n, semis, 9.0, 1.0);
                let x: Vec<f32> = (0..9000).map(|_| band.strings[n].next()).collect();
                // The best match with itself, ten turns later.
                let turn = 10.0 * RATE / Band::hz(semis);
                let score = |lag: usize| (2000..5000).map(|i| x[i] * x[i + lag]).sum::<f32>();
                let span = (turn * 0.97) as usize..(turn * 1.03) as usize;
                let best = span.max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap() as f32;
                let cents = 1200.0 * (turn / best).log2();
                assert!(cents.abs() < 8.0, "{semis} {n}: {cents} cents off");
            }
        }
    }
}
