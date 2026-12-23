//! Small retro sounds for the games: made in code like Blip's own (`blip/src/sound.rs`), but
//! rounder, and mixed, so they can overlap. Using it:
//!
//!     let mut sound = Sound::new(&flags, kept.mute);       // silent unless Blip's own sound is on
//!     sound.play("bounce", &[Note::new(Shape::Soft(2.0), 523.0, 0.14, 0.5)]);
//!     sound.play("zap", &[Note::new(Shape::Soft(3.0), 1100.0, 0.1, 0.4).to(180.0).cut(2500.0)]);
//!     // a sound that keeps running (an engine, a hum): call it every frame with how it should
//!     // sound now, it glides there; None stops it. Each of the [`SLOTS`] is its own sound.
//!     sound.run(0, Some(Drone { shape: Shape::Soft(3.0), hz: 60.0 + 80.0 * speed, level: 0.2, cut: 700.0 }));
//!
//! A game can also bring a running sound of its own making, sample by sample ([`Machine`], `own`).
//!
//! Whether anything is heard is up to Blip: it starts the game with `--sound N` (its volume, 0 when
//! its sound is off, or on Do-not-disturb, or in a call) and says so on stdin when that changes in
//! the middle of a game (`blip_core::games::sound_line`). A game may have its own switch on top
//! (`mute`). No flag, no sound: an older Blip, or a game started by hand.
//!
//! Nothing here ever holds up a frame: `play` and `run` only send a message. The speakers are
//! opened on a thread of their own when there's something to hear for the first time, and rest when
//! it's been quiet for a while. No speakers, or unplugged ones: silence, and it tries again later.
//!
//! For tests: BLIP_WAV=file.wav writes everything that would have been heard to that file instead of
//! playing it, and what was played when to file.txt (also on the clock of BLIP_FILM).

use std::f32::consts::{PI, TAU};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use blip_core::Rng;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use super::Flags;

/// What a sound is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Sine,
    Triangle,
    /// a square wave with round corners: 1 is hardly more than a sine, 6 nearly Blip's own beep
    Soft(f32),
    /// wind and hiss: its pitch is how bright it is
    Noise,
}

/// One note. Several at once make a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    pub shape: Shape,
    /// its pitch in Hz, and where that glides to by the end
    pub from: f32,
    pub to: f32,
    pub secs: f32,
    /// 0..1: how loud, before Blip's volume
    pub level: f32,
    /// it starts this much later
    pub wait: f32,
    /// seconds until it's fully there
    pub attack: f32,
    /// how fast it dies away: 0 stays until the end, 3 is a pluck, 6 a tick
    pub fall: f32,
    /// nothing brighter than this gets through (Hz; 0: everything)
    pub cut: f32,
}

impl Note {
    pub const fn new(shape: Shape, hz: f32, secs: f32, level: f32) -> Note {
        Note { shape, from: hz, to: hz, secs, level, wait: 0.0, attack: 0.003, fall: 3.0, cut: 0.0 }
    }
    pub const fn to(self, hz: f32) -> Note {
        Note { to: hz, ..self }
    }
    pub const fn after(self, wait: f32) -> Note {
        Note { wait, ..self }
    }
    pub const fn attack(self, attack: f32) -> Note {
        Note { attack, ..self }
    }
    pub const fn fall(self, fall: f32) -> Note {
        Note { fall, ..self }
    }
    pub const fn cut(self, cut: f32) -> Note {
        Note { cut, ..self }
    }
}

/// How a running sound should sound right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drone {
    pub shape: Shape,
    pub hz: f32,
    pub level: f32,
    pub cut: f32,
}

/// A running sound a game makes itself, sample by sample. What the numbers mean is up to the game.
pub trait Machine: Send {
    /// how it should sound from now on; None: die away
    fn set(&mut self, how: Option<How>);
    fn next(&mut self, rate: f32) -> f32;
    /// it has died away
    fn over(&self) -> bool;
}
pub type How = [f32; 4];

/// Running sounds at a time.
pub const SLOTS: usize = 4;
/// Notes at a time: beyond that the oldest ones go.
const MOST: usize = 24;
/// a running sound glides to a new pitch and level in about this long
const GLIDE: f32 = 0.018;
/// and the volume
const FADE: f32 = 0.008;

// ------------------------------------------------ making sound
/// One tone going round: its place in the wave and what its filters remember.
#[derive(Clone, Copy, Default)]
struct Osc {
    turn: f32,
    low: (f32, f32),
}

impl Osc {
    fn next(&mut self, shape: Shape, hz: f32, cut: f32, rate: f32, noise: &mut u32) -> f32 {
        self.turn = (self.turn + hz / rate).fract();
        let x = match shape {
            Shape::Sine => (self.turn * TAU).sin(),
            Shape::Triangle => 1.0 - 4.0 * ((self.turn + 0.25).fract() - 0.5).abs(),
            Shape::Soft(edge) => (edge * (self.turn * TAU).sin()).tanh() / edge.max(0.1).tanh(),
            Shape::Noise => {
                *noise ^= *noise << 13;
                *noise ^= *noise >> 17;
                *noise ^= *noise << 5;
                *noise as f32 / u32::MAX as f32 * 2.0 - 1.0
            }
        };
        let cut = if shape == Shape::Noise { hz } else { cut };
        if cut <= 0.0 {
            return x;
        }
        // (twice, or it still hisses)
        let k = 1.0 - (-TAU * cut / rate).exp();
        self.low.0 += (x - self.low.0) * k;
        self.low.1 += (self.low.0 - self.low.1) * k;
        self.low.1
    }
}

struct Voice {
    note: Note,
    /// samples since it was asked for
    age: u32,
    osc: Osc,
}

impl Voice {
    /// None: it's over.
    fn next(&mut self, rate: f32, noise: &mut u32) -> Option<f32> {
        let n = &self.note;
        let t = self.age as f32 / rate - n.wait;
        self.age += 1;
        if t < 0.0 {
            return Some(0.0);
        }
        if t >= n.secs {
            return None;
        }
        // in and out in a curve, however short it is: no clicks
        let ease = |k: f32| 0.5 - 0.5 * (PI * k.clamp(0.0, 1.0)).cos();
        let end = (n.secs * 0.35).min(0.03);
        let env = ease(t / n.attack.max(0.001)) * ease((n.secs - t) / end) * (-n.fall * t / n.secs).exp();
        let hz = if n.to == n.from { n.from } else { n.from * (n.to / n.from).powf(t / n.secs) };
        Some(self.osc.next(n.shape, hz, n.cut, rate, noise) * env * n.level)
    }
}

struct Running {
    now: Drone,
    want: Drone,
    osc: Osc,
}

#[derive(Clone, Debug)]
enum Cmd {
    Play(Vec<Note>),
    Run(usize, Option<Drone>),
    Own(fn() -> Box<dyn Machine>, Option<How>),
    /// how loud it all is from now on (0: be quiet, and forget what was playing)
    Loud(f32),
}

/// Adds up everything that's playing.
struct Mixer {
    rate: f32,
    voices: Vec<Voice>,
    running: [Option<Running>; SLOTS],
    own: Option<Box<dyn Machine>>,
    amp: f32,
    want: f32,
    noise: u32,
}

impl Mixer {
    fn new(rate: f32) -> Mixer {
        Mixer { rate, voices: Vec::with_capacity(MOST + 8), running: Default::default(), own: None, amp: 0.0, want: 0.0, noise: 0x2545_f491 }
    }

    fn apply(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Play(notes) => {
                self.voices.extend(notes.into_iter().map(|note| Voice { note, age: 0, osc: Osc::default() }));
                let many = self.voices.len().saturating_sub(MOST);
                self.voices.drain(..many);
            }
            Cmd::Run(slot, Some(want)) => match &mut self.running[slot] {
                Some(r) => r.want = want,
                none => *none = Some(Running { now: Drone { level: 0.0, ..want }, want, osc: Osc::default() }),
            },
            Cmd::Run(slot, None) => {
                if let Some(r) = &mut self.running[slot] {
                    r.want.level = 0.0;
                }
            }
            Cmd::Own(make, how) => {
                if how.is_some() || self.own.is_some() {
                    self.own.get_or_insert_with(make).set(how);
                }
            }
            Cmd::Loud(amp) => {
                if self.quiet() {
                    self.amp = amp; // (nothing to fade)
                }
                self.want = amp;
            }
        }
    }

    /// Nothing to hear, now or in a moment.
    fn quiet(&self) -> bool {
        self.voices.is_empty() && self.running.iter().all(Option::is_none) && self.own.is_none()
    }

    fn hush(&mut self) {
        self.voices.clear();
        self.running = Default::default();
        self.own = None;
        self.amp = self.want;
    }

    fn next(&mut self) -> f32 {
        let (rate, noise) = (self.rate, &mut self.noise);
        let mut x = 0.0;
        self.voices.retain_mut(|v| v.next(rate, noise).map(|s| x += s).is_some());
        let glide = 1.0 - (-1.0 / (GLIDE * rate)).exp();
        for slot in &mut self.running {
            let Some(r) = slot else { continue };
            r.now.hz += (r.want.hz - r.now.hz) * glide;
            r.now.cut += (r.want.cut - r.now.cut) * glide;
            // (it stops faster than it starts)
            r.now.level += (r.want.level - r.now.level) * if r.want.level <= 0.0 { glide * 3.0 } else { glide };
            x += r.osc.next(r.want.shape, r.now.hz, r.now.cut, rate, noise) * r.now.level;
            if r.want.level <= 0.0 && r.now.level < 0.0005 {
                *slot = None;
            }
        }
        if let Some(o) = &mut self.own {
            x += o.next(rate);
            if o.over() {
                self.own = None;
            }
        }
        self.amp += (self.want - self.amp) * (1.0 - (-1.0 / (FADE * rate)).exp());
        if self.want <= 0.0 && self.amp < 0.0001 && !self.quiet() {
            self.hush();
        }
        // too much at once is rounded off, never cut
        let soft = if x.abs() > 0.7 { x.signum() * (0.7 + 0.3 * ((x.abs() - 0.7) / 0.3).tanh()) } else { x };
        soft * self.amp
    }
}

// ------------------------------------------------ whether it's heard
/// What Blip says, and the game's own switch. Shared with the thread that listens to Blip.
struct Says {
    /// Blip's volume, 0..100 (as bits of an f32)
    blip: AtomicU32,
    mute: AtomicBool,
}

/// Blip's volume -> how loud a full sound is. Round notes are softer than Blip's square ones, so
/// there's a bit more of them; what a game plays is still quieter than Blip's own "ding".
fn amplitude(volume: f64) -> f32 {
    1.5 * blip_core::volume::amplitude(volume)
}

impl Says {
    fn loud(&self) -> f32 {
        if self.mute.load(Ordering::Relaxed) { 0.0 } else { amplitude(self.volume()) }
    }
    fn volume(&self) -> f64 {
        f32::from_bits(self.blip.load(Ordering::Relaxed)) as f64
    }
    fn hear(&self, volume: f64) {
        self.blip.store((volume.clamp(0.0, 100.0) as f32).to_bits(), Ordering::Relaxed);
    }
}

/// Where the messages go: the speakers' thread, or a test's tape.
#[derive(Clone)]
enum Out {
    Speakers(Sender<Cmd>),
    Tape(Arc<Mutex<Tape>>),
    Nowhere,
}

impl Out {
    fn send(&self, name: &'static str, cmd: Cmd) {
        match self {
            Out::Speakers(tx) => {
                let _ = tx.send(cmd);
            }
            Out::Tape(t) => lock(t).note(name, cmd),
            Out::Nowhere => {}
        }
    }
}

pub struct Sound {
    says: Arc<Says>,
    out: Out,
    rng: Rng,
    /// which slots run now
    runs: [bool; SLOTS],
    owns: bool,
}

impl Sound {
    /// `mute`: the game's own switch is off.
    pub fn new(f: &Flags, mute: bool) -> Sound {
        let volume = f.num("sound").filter(|v| v.is_finite()).unwrap_or(0.0);
        let out = match std::env::var_os("BLIP_WAV") {
            Some(path) => Out::Tape(Arc::new(Mutex::new(Tape { path: path.into(), t0: Instant::now(), all: vec![] }))),
            None => {
                let (tx, rx) = channel();
                let ok = std::thread::Builder::new().name("game-sound".into()).spawn(move || speakers(rx)).is_ok();
                if ok { Out::Speakers(tx) } else { Out::Nowhere }
            }
        };
        let s = Sound::with(volume, mute, out);
        if f.has("sound") {
            let (says, out) = (s.says.clone(), s.out.clone());
            let _ = std::thread::Builder::new().name("game-listens".into()).spawn(move || listen(std::io::stdin().lock(), &says, &out));
        }
        s
    }

    fn with(volume: f64, mute: bool, out: Out) -> Sound {
        let says = Arc::new(Says { blip: AtomicU32::new(0), mute: AtomicBool::new(mute) });
        says.hear(volume);
        out.send("loud", Cmd::Loud(says.loud()));
        Sound { says, out, rng: Rng::new(), runs: [false; SLOTS], owns: false }
    }

    /// Nothing is heard now, because of Blip or the game's own switch.
    pub fn silent(&self) -> bool {
        self.says.loud() <= 0.0
    }

    /// Blip wants no sound now (it's off, or it's on Do-not-disturb, or in a call).
    pub fn blip_silent(&self) -> bool {
        self.says.volume() <= 0.0
    }

    /// The game's own switch.
    pub fn mute(&mut self, mute: bool) {
        self.says.mute.store(mute, Ordering::Relaxed);
        self.out.send("loud", Cmd::Loud(self.says.loud()));
        self.runs = [false; SLOTS];
        self.owns = false;
    }

    /// Play these notes together, never quite the same twice.
    pub fn play(&mut self, name: &'static str, notes: &[Note]) {
        if self.silent() {
            return;
        }
        let (hz, level) = (self.rng.range(0.994, 1.006) as f32, self.rng.range(0.92, 1.0) as f32);
        let notes = notes.iter().map(|n| Note { from: n.from * hz, to: n.to * hz, level: n.level * level, ..*n }).collect();
        self.out.send(name, Cmd::Play(notes));
    }

    /// Keep a sound running in this slot, like this from now on. None: stop it.
    pub fn run(&mut self, slot: usize, how: Option<Drone>) {
        let how = how.filter(|d| d.level > 0.0 && !self.silent());
        let ran = std::mem::replace(&mut self.runs[slot], how.is_some());
        if ran || how.is_some() {
            self.out.send("run", Cmd::Run(slot, how));
        }
    }

    /// Keep the game's own sound running (`make` starts it), like this from now on. None: it dies away.
    pub fn own(&mut self, make: fn() -> Box<dyn Machine>, how: Option<How>) {
        let how = how.filter(|_| !self.silent());
        let ran = std::mem::replace(&mut self.owns, how.is_some());
        if ran || how.is_some() {
            self.out.send("own", Cmd::Own(make, how));
        }
    }

    /// The game is over (for a test's tape: write it down).
    pub fn done(&mut self) {
        if let Out::Tape(t) = &self.out {
            lock(t).write();
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Blip says how loud it is now, a line each time, until it's gone.
fn listen(from: impl std::io::BufRead, says: &Says, out: &Out) {
    for line in from.lines().map_while(Result::ok) {
        if let Some(v) = blip_core::games::sound_in(&line) {
            says.hear(v);
            out.send("loud", Cmd::Loud(says.loud()));
        }
    }
}

// ------------------------------------------------ the speakers
/// quiet for this long, and they rest
const REST: Duration = Duration::from_secs(4);
/// no speakers: how soon to look again
const AGAIN: Duration = Duration::from_secs(3);
/// how often to look whether it should come out of others by now (headphones were plugged in)
const LOOK: Duration = Duration::from_secs(2);

struct Speakers {
    stream: cpal::Stream,
    name: String,
    /// unplugged, or something else went wrong
    broken: Arc<AtomicBool>,
}

impl Speakers {
    /// These are gone, or no longer the ones everything else plays on.
    fn past(&self) -> bool {
        self.broken.load(Ordering::Relaxed) || cpal::default_host().default_output_device().and_then(|d| d.name().ok()).as_ref() != Some(&self.name)
    }
}

fn open(mixer: &Arc<Mutex<Mixer>>) -> Option<Speakers> {
    if std::env::var_os("BLIP_NO_AUDIO").is_some() {
        return None; // (tests: a computer without any)
    }
    let dev = cpal::default_host().default_output_device()?;
    let cfg = dev.default_output_config().ok()?;
    lock(mixer).rate = cfg.sample_rate().0 as f32;
    let broken = Arc::new(AtomicBool::new(false));
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => stream::<f32>(&dev, &cfg.into(), mixer.clone(), broken.clone()),
        cpal::SampleFormat::I16 => stream::<i16>(&dev, &cfg.into(), mixer.clone(), broken.clone()),
        cpal::SampleFormat::I32 => stream::<i32>(&dev, &cfg.into(), mixer.clone(), broken.clone()),
        cpal::SampleFormat::U16 => stream::<u16>(&dev, &cfg.into(), mixer.clone(), broken.clone()),
        _ => return None,
    }?;
    stream.play().ok()?;
    Some(Speakers { stream, name: dev.name().unwrap_or_default(), broken })
}

fn stream<T: cpal::SizedSample + cpal::FromSample<f32>>(dev: &cpal::Device, cfg: &cpal::StreamConfig, mixer: Arc<Mutex<Mixer>>, broken: Arc<AtomicBool>) -> Option<cpal::Stream> {
    let ch = cfg.channels.max(1) as usize;
    let fill = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
        let mut m = lock(&mixer);
        for frame in out.chunks_mut(ch) {
            frame.fill(T::from_sample(m.next()));
        }
    };
    dev.build_output_stream(cfg, fill, move |_| broken.store(true, Ordering::Relaxed), None).ok()
}

/// The thread that has the speakers: asleep until there's something to play.
fn speakers(rx: Receiver<Cmd>) {
    let mixer = Arc::new(Mutex::new(Mixer::new(48000.0)));
    let mut out: Option<Speakers> = None;
    let mut resting = false;
    let mut looked: Option<Instant> = None;
    let (mut heard, mut checked) = (Instant::now(), Instant::now());
    loop {
        let cmd = if out.is_some() && !resting { rx.recv_timeout(Duration::from_millis(500)) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        match cmd {
            Ok(cmd) => {
                // (a running sound can wait the few ms this takes, a short one can't)
                let idle = resting || matches!(cmd, Cmd::Run(..) | Cmd::Own(..)) && checked.elapsed() > LOOK;
                {
                    let mut m = lock(&mixer);
                    m.apply(cmd);
                    if m.quiet() || m.want <= 0.0 {
                        if out.is_none() || resting {
                            m.hush();
                        }
                        continue;
                    }
                }
                heard = Instant::now();
                let mut moved = false;
                if let Some(o) = &out {
                    if idle {
                        checked = Instant::now();
                        moved = o.past();
                    }
                    moved |= o.broken.load(Ordering::Relaxed) || resting && !moved && o.stream.play().is_err();
                }
                if moved {
                    out = None;
                }
                resting = false;
                if out.is_none() && (moved || looked.map_or(true, |t| t.elapsed() > AGAIN)) {
                    looked = Some(Instant::now());
                    out = open(&mixer);
                    // (some take their time: what should have been heard meanwhile is too late now)
                    let mut m = lock(&mixer);
                    rx.try_iter().filter(|c| !matches!(c, Cmd::Play(_))).for_each(|c| m.apply(c));
                }
                if out.is_none() {
                    lock(&mixer).hush();
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if !lock(&mixer).quiet() {
                    heard = Instant::now();
                } else if heard.elapsed() > REST {
                    resting = out.as_ref().is_some_and(|o| o.stream.pause().is_ok());
                    if !resting {
                        out = None;
                    }
                }
                if out.as_ref().is_some_and(|o| o.broken.load(Ordering::Relaxed)) {
                    out = None;
                    lock(&mixer).hush();
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

// ------------------------------------------------ tests
/// Everything a game played, and when, to be made into a file at the end.
struct Tape {
    path: PathBuf,
    t0: Instant,
    /// (when, on the film's clock too, what)
    all: Vec<(f64, f64, &'static str, Cmd)>,
}

impl Tape {
    fn note(&mut self, name: &'static str, cmd: Cmd) {
        self.all.push((self.t0.elapsed().as_secs_f64(), super::film::clock(), name, cmd));
    }

    fn write(&mut self) {
        let mut list = String::new();
        for (t, film, name, cmd) in &self.all {
            match cmd {
                Cmd::Play(n) => list += &format!("{t:.4} {film:.4} {name} {:.0}\n", n.first().map_or(0.0, |n| n.from)),
                Cmd::Loud(a) => list += &format!("{t:.4} {film:.4} loud {a:.4}\n"),
                Cmd::Run(..) | Cmd::Own(..) => {}
            }
        }
        let len = self.t0.elapsed().as_secs_f64();
        let pcm = render(self.all.drain(..).map(|(t, _, _, c)| (t, c)), len);
        let _ = std::fs::write(&self.path, wav(&pcm));
        let _ = std::fs::write(self.path.with_extension("txt"), list);
    }
}

const TAPE: u32 = 48000;

/// What's heard when these are played at these times.
fn render(cmds: impl Iterator<Item = (f64, Cmd)>, secs: f64) -> Vec<f32> {
    let mut m = Mixer::new(TAPE as f32);
    let mut out = Vec::new();
    for (t, cmd) in cmds {
        while (out.len() as f64) < t * TAPE as f64 {
            out.push(m.next());
        }
        m.apply(cmd);
    }
    while (out.len() as f64) < secs * TAPE as f64 {
        out.push(m.next());
    }
    out
}

pub fn wav(pcm: &[f32]) -> Vec<u8> {
    let n = pcm.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + n as usize);
    b.extend(b"RIFF");
    b.extend((36 + n).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend([1, 0, 1, 0]); // PCM, one channel
    b.extend(TAPE.to_le_bytes());
    b.extend((TAPE * 2).to_le_bytes());
    b.extend([2, 0, 16, 0]);
    b.extend(b"data");
    b.extend(n.to_le_bytes());
    b.extend(pcm.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()));
    b
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const BEEP: Note = Note::new(Shape::Soft(2.0), 500.0, 0.1, 0.5);

    fn sound(volume: f64, mute: bool) -> (Sound, Receiver<Cmd>) {
        let (tx, rx) = channel();
        (Sound::with(volume, mute, Out::Speakers(tx)), rx)
    }

    fn plays(rx: &Receiver<Cmd>) -> usize {
        rx.try_iter().filter(|c| matches!(c, Cmd::Play(_) | Cmd::Run(_, Some(_)))).count()
    }

    /// These notes, as they'd be heard with Blip's volume at 60.
    pub fn heard(notes: &[Note]) -> Vec<f32> {
        let secs = notes.iter().map(|n| n.wait + n.secs).fold(0.0, f32::max) as f64 + 0.05;
        render([(0.0, Cmd::Loud(amplitude(60.0))), (0.01, Cmd::Play(notes.to_vec()))].into_iter(), secs)
    }

    /// A game's own sound, told these things at these times, with Blip's volume at 60.
    pub fn machine(make: fn() -> Box<dyn Machine>, says: &[(f64, Option<How>)], secs: f64) -> Vec<f32> {
        render(std::iter::once((0.0, Cmd::Loud(amplitude(60.0)))).chain(says.iter().map(|(t, how)| (*t, Cmd::Own(make, *how)))), secs)
    }

    fn peak(pcm: &[f32]) -> f32 {
        pcm.iter().fold(0.0, |a, b| a.max(b.abs()))
    }

    #[test]
    fn no_flag_no_sound() {
        let f = |s: &str| Flags::of(s.split(' ').map(str::to_string));
        for (args, silent) in [("--auto", true), ("--sound 0", true), ("--sound", true), ("--sound loud", true), ("--sound NaN", true), ("--sound 65", false)] {
            let volume = f(args).num("sound").filter(|v| v.is_finite()).unwrap_or(0.0);
            let (mut s, rx) = sound(volume, false);
            s.play("beep", &[BEEP]);
            s.run(0, Some(Drone { shape: Shape::Sine, hz: 100.0, level: 0.2, cut: 0.0 }));
            assert_eq!((s.silent(), plays(&rx) == 0), (silent, silent), "{args}");
        }
    }

    #[test]
    fn the_games_own_switch_only_ever_makes_it_quieter() {
        let (mut s, rx) = sound(65.0, true);
        s.play("beep", &[BEEP]);
        assert!(s.silent() && !s.blip_silent() && plays(&rx) == 0);
        s.mute(false);
        s.play("beep", &[BEEP]);
        assert_eq!(plays(&rx), 1);
        let (mut s, rx) = sound(0.0, false);
        s.mute(false);
        s.play("beep", &[BEEP]);
        assert!(s.silent() && s.blip_silent() && plays(&rx) == 0, "switched on in the game, but off in Blip");
    }

    /// A call or Do-not-disturb begins, and ends, while something is playing.
    #[test]
    fn blip_can_silence_it_in_the_middle() {
        let (mut s, rx) = sound(65.0, false);
        let from = |s: &Sound, text: String| listen(text.as_bytes(), &s.says, &s.out);
        s.play("beep", &[BEEP]);
        assert_eq!(plays(&rx), 1);
        from(&s, format!("not json\n{{\"new\":3}}\n{}\n", blip_core::games::sound_line(0)));
        assert!(s.silent());
        assert!(rx.try_iter().any(|c| matches!(c, Cmd::Loud(a) if a == 0.0)), "what's playing has to stop too");
        s.play("beep", &[BEEP]);
        assert_eq!(plays(&rx), 0);
        from(&s, format!("{}\n", blip_core::games::sound_line(40)));
        s.play("beep", &[BEEP]);
        assert_eq!(plays(&rx), 1);
        // and in the ears: gone within a few hundredths of a second, and it doesn't come back
        let long = Note { secs: 2.0, fall: 0.0, ..BEEP };
        let on = amplitude(65.0);
        let pcm = render([(0.0, Cmd::Loud(on)), (0.0, Cmd::Play(vec![long])), (0.5, Cmd::Loud(0.0)), (0.7, Cmd::Loud(on))].into_iter(), 1.5);
        let at = |t: f64| (t * TAPE as f64) as usize;
        assert!(peak(&pcm[at(0.3)..at(0.5)]) > 0.02 && peak(&pcm[at(0.56)..]) < 0.0005);
    }

    #[test]
    fn a_running_sound_glides_and_stops() {
        let hum = |hz| Cmd::Run(0, Some(Drone { shape: Shape::Soft(3.0), hz, level: 0.4, cut: 900.0 }));
        let pcm = render([(0.0, Cmd::Loud(0.2)), (0.0, hum(100.0)), (0.5, hum(300.0)), (1.0, Cmd::Run(0, None))].into_iter(), 1.3);
        let at = |t: f64| (t * TAPE as f64) as usize;
        let turns = |a: f64, b: f64| pcm[at(a)..at(b)].windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f64 / (b - a);
        assert!((turns(0.2, 0.5) - 100.0).abs() < 6.0 && (turns(0.7, 1.0) - 300.0).abs() < 6.0);
        // no jumps, neither where the pitch changes nor where it stops
        assert!(pcm.windows(2).all(|w| (w[1] - w[0]).abs() < 0.02));
        assert!(peak(&pcm[at(1.06)..]) < 0.0005);
    }

    #[test]
    fn sounds_overlap_and_are_never_cut_off_or_too_loud() {
        let loud = amplitude(100.0);
        let many: Vec<(f64, Cmd)> = std::iter::once((0.0, Cmd::Loud(loud))).chain((0..60).map(|i| (0.01 * i as f64, Cmd::Play(vec![Note { level: 1.0, secs: 0.4, ..BEEP }; 2])))).collect();
        let pcm = render(many.into_iter(), 1.2);
        assert!(peak(&pcm) <= loud && peak(&pcm) > loud * 0.9);
        // two at once: both are in there
        let (a, b) = (heard(&[BEEP]), heard(&[Note { from: 750.0, to: 750.0, ..BEEP }]));
        let both = heard(&[BEEP, Note { from: 750.0, to: 750.0, ..BEEP }]);
        assert!(both.iter().zip(a.iter().zip(&b)).all(|(x, (a, b))| (x - a - b).abs() < 0.02));
    }

    /// Playing something must never hold a frame up, speakers or not.
    #[test]
    fn playing_takes_no_time() {
        let mut s = Sound::with(65.0, false, Out::Speakers(channel().0)); // (nobody listens)
        let t = Instant::now();
        for _ in 0..1000 {
            s.play("beep", &[BEEP; 4]);
        }
        assert!(t.elapsed().as_secs_f64() / 1000.0 < 0.0002);
    }

    /// The real speakers, with everything at 0: opens, plays and rests without a sound.
    /// cargo test ... real_speakers -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_speakers() {
        let mixer = Arc::new(Mutex::new(Mixer::new(48000.0)));
        let t = Instant::now();
        let Some(o) = open(&mixer) else { return println!("no speakers here") };
        println!("{}: open after {:.1} ms, {} Hz", o.name, t.elapsed().as_secs_f64() * 1000.0, lock(&mixer).rate);
        let times = Arc::new(Mutex::new(vec![]));
        let dev = cpal::default_host().default_output_device().unwrap();
        let cfg = dev.default_output_config().unwrap();
        let (seen, ch) = (times.clone(), cfg.channels() as usize);
        let probe = dev
            .build_output_stream(
                &cfg.into(),
                move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    out.fill(0.0);
                    let ts = info.timestamp();
                    lock(&seen).push((out.len() / ch, ts.playback.duration_since(&ts.callback).map_or(-1.0, |d| d.as_secs_f64() * 1000.0)));
                },
                |_| {},
                None,
            )
            .unwrap();
        probe.play().unwrap();
        std::thread::sleep(Duration::from_millis(600));
        let v = lock(&times).clone();
        println!("{} callbacks, {:?} frames each, heard {:.1} ms later (middle of them)", v.len(), v.iter().map(|x| x.0).max(), { let mut l: Vec<f64> = v.iter().map(|x| x.1).collect(); l.sort_by(f64::total_cmp); l[l.len() / 2] });
        let t = Instant::now();
        o.stream.pause().unwrap();
        let p = t.elapsed();
        let t = Instant::now();
        let same = !o.past();
        let n = t.elapsed();
        let t = Instant::now();
        o.stream.play().unwrap();
        println!("rests in {p:?}, same speakers {same} ({n:?}), plays again in {:?}, broken {}", t.elapsed(), o.broken.load(Ordering::Relaxed));
    }
}
