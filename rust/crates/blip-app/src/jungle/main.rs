//! Jungle drive: a third add-on game for Blip, downloaded only by people who get it in the shop.
//! A strip of jungle grows out of the taskbar, from one side of the screen to the other and never
//! higher than a third of it; the rest of the desktop stays free. The pet runs over, hops into its
//! jeep, and drives: hold the mouse button anywhere on the jungle and it's gas, let go and it rolls.
//! In the air, gas lifts the nose and letting go drops it. That's all there is to it.
//!
//! The track never ends and nobody drew it: hills, rope bridges, mud, stepping stones, trunks, ruins,
//! rivers to jump over, made up as you go (`track`), each stretch tried out by a simulated driver
//! first (`driver`). It goes on where you stopped the last time. Tipping over costs nothing but a
//! moment.
//!
//! It comes with the jeep. Other vehicles, tyres, paint, a bigger engine and longer springs are in Blip's
//! shop (`blip_core::parts`), and nothing of it is needed to get through. What you have you change on the
//! sign in the corner, or by a tap on the vehicle or a wheel while it stands still.
//!
//! Every ten bananas pay a coin; big jumps, flips, rivers cleared and wheelies pay more (`tricks`,
//! `blip_core::games`), celebrated like in the other games (`games::fx`).
//!
//!     blip-jungle --species bunny --palette peach --stage adult --wear party --coins-left 20
//!                 --coins-hour 40 --at X,Y --keep "4k2f9 1230 c1 t2 p0 b4 h11"
//!                 --have jungle-buggy,jungle-mud
//!
//! Prints a line of JSON for every single coin, {"coin":1}; {"keep":"..."} whenever it has got
//! further (`kept`), which Blip hands back the next time; and one when it ends:
//! {"score":N,"shots":M,"x":X,"y":Y} (N: how far, in kilometres; where the pet is).
//! `--sound N` is Blip's volume (`games::sound`); without it there's no sound.
//! For tests: `--auto` drives by itself and `--flat` with the pedal down all the time, `--tricks`
//! goes for flips and wheelies, `--seconds N` stops after that long, `--seed N` is a certain jungle,
//! `--from N` starts at metre N, `--have all` has everything, `--car N`, `--tyre N`, `--paint N`,
//! `--engine` and `--springs` put something on whether it's there or not, `--mouse "2,300,90,1;3,300,90,0"` moves a pretend mouse (at 2 s
//! it's at pixel 300,90 of the strip with the button down, and so on), `--screens
//! "0,0,1920,1080,1,48;1920,0,1920,1080,1,48|9:0,0,..."` are made-up screens (`place::made_up`), and
//! other ones from the 9th second.

#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(dead_code)]

#[path = "../games/mod.rs"]
mod games;
#[path = "../overlay.rs"]
mod overlay;
#[path = "../platform/mod.rs"]
mod platform;
#[path = "../shot.rs"]
mod shot;

mod art;
mod cars;
mod draw;
mod driver;
mod engine;
mod garage;
mod kept;
mod noises;
mod place;
mod sign;
mod sim;
mod track;
mod tricks;

use std::collections::HashSet;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use blip_core::games::{Purse, Reward};
use blip_core::parts::Slot;
use blip_core::Rng;
use blip_pet::body::Geo;
use blip_pet::pixfont::text_width;
use blip_pet::sprites::GH;
use blip_ui::Canvas;
use draw::{colours, Bit, Bits, Scene, View};
use driver::Style;
use games::fx::Show;
use games::sound::Sound;
use games::{pay, say, Flags, Pet};
use kept::{Have, Kept};
use overlay::Overlay;
use place::Strip;
use platform::Screen;
use sign::{Button, Says, Sign};
use sim::{Sim, STEP};
use track::{Track, LEG, METRE};
use tricks::Tricks;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

pub fn log(msg: &str) {
    games::log("jungle", msg);
}

/// bananas for a coin
pub const BUNCH: u32 = 10;
/// the jungle comes up out of the taskbar in this long, and goes back
const GROW: f64 = 0.8;
const SINK: f64 = 0.55;
const HOP: f64 = 0.5;
/// the pet rolls about this long after tipping over
const ROLL: f64 = 0.75;
/// a press on the standing vehicle shorter than this is a tap, not gas
const TAP: f64 = 0.2;
/// standing about for this long, the engine goes off; the next bit of gas starts it again
const IDLE: f64 = 5.0;
/// the vehicle's place across the strip
const AHEAD: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// the jungle grows, the pet's on its way
    Coming,
    /// up and into the vehicle
    Hopping,
    Driving,
    /// it tipped over, the pet fell out
    Tipped,
    /// the sign is carried to another screen
    Moving,
    /// stopping: out, and the jungle sinks
    Leaving,
}

/// The button is held.
#[derive(Clone, Copy)]
struct Hold {
    since: f64,
    /// it went down on the standing vehicle: maybe only a tap
    tap: Option<Slot>,
}

struct Game {
    pet: Pet,
    size: f64,
    screens: Vec<Screen>,
    looked: f64,
    fakes: Vec<(f64, Vec<Screen>)>,
    home: Screen,
    strip: Strip,
    /// a pixel of the pet outside, on this screen
    p: i32,
    s: f64,
    /// the strip, the pet on its way in and out, the sign on its way elsewhere
    view: Overlay,
    pet_win: Overlay,
    carry: Overlay,
    cv: Canvas,
    scene: Scene,
    kept: Kept,
    /// when the board next to the sign was last wanted
    board: f64,
    track: Track,
    /// the next stretch, being made
    coming: Option<JoinHandle<track::Leg>>,
    picked: HashSet<(u32, usize)>,
    sim: Sim,
    /// driving time not driven yet
    owed: f64,
    phase: Phase,
    since: f64,
    t0: Instant,
    last: f64,
    lively: f64,
    /// how far from the left edge the vehicle is
    off: f64,
    cam: i32,
    grown: f64,
    hold: Option<Hold>,
    gas: bool,
    bits: Bits,
    rng: Rng,
    /// the pet in its seat: how far it leans and bobs, and how fast that changes
    lean: (f64, f64),
    bob: (f64, f64),
    was: (f64, f64),
    /// fallen out: where, how fast, how far round
    ball: (f64, f64, f64, f64, f64),
    /// where it went wrong last, and how often there
    fails: (f64, u32),
    /// how far it was when it last got anywhere
    stuck: (f64, f64),
    tricks: Tricks,
    show: Option<Show>,
    sign: Sign,
    glow: f64,
    purse: Purse,
    paid: u64,
    shown: u64,
    tipped: u32,
    grab: (f64, f64),
    sound: Sound,
    /// when it last bumped and splashed, and the plank it was on
    bumped: (f64, f64, i64),

    // ---- the pet outside
    px: f64,
    dir: i32,
    frame: u32,
    next_frame: f64,
    done: bool,

    // ---- tests
    auto: Option<Style>,
    pedal: (f64, bool),
    seconds: Option<f64>,
    script: Vec<(f64, f64, f64, bool)>,
    first: Strip,
    drawn: (u32, f64),
}

impl Game {
    fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    fn new(el: &ActiveEventLoop, f: &Flags) -> Option<Game> {
        let at = f.point("at").unwrap_or((800.0, 800.0));
        let fakes: Vec<(f64, Vec<Screen>)> = f.text("screens").map_or(vec![], |s| {
            s.split('|').map(|s| s.split_once(':').map_or((0.0, place::made_up(s)), |(t, s)| (t.parse().unwrap_or(0.0), place::made_up(s)))).collect()
        });
        let screens = fakes.first().map_or_else(platform::screens, |f| f.1.clone());
        if screens.is_empty() {
            return None;
        }
        let mut rng = Rng::new();
        let mut kept = Kept::read(f.text("keep").unwrap_or(""), (rng.f() * 4294967296.0) as u64, Have::read(f.text("have").unwrap_or("")));
        if let Some(n) = f.count("seed") {
            kept.seed = n;
        }
        if let Some(n) = f.count("from") {
            kept.far = n as u32;
        }
        if let Some(n) = f.count("car") {
            kept.on.car = (n as usize).min(cars::CARS.len() - 1);
        }
        if let Some(n) = f.count("tyre") {
            kept.on.tyre = (n as usize).min(cars::TYRES.len() - 1);
        }
        if let Some(n) = f.count("paint") {
            kept.on.paint = (n as usize).min(cars::PAINTS - 1);
        }
        kept.on.engine |= f.has("engine");
        kept.on.springs |= f.has("springs");
        let t = Instant::now();
        // the stretch it goes on from, the one before and the one after
        let (n, seed) = (kept.stretch(), kept.seed);
        let legs: Vec<JoinHandle<track::Leg>> = (n.saturating_sub(1)..n + 2).map(|n| std::thread::spawn(move || driver::stretch(seed, n))).collect();
        let track = Track::new(seed, legs.into_iter().filter_map(|l| l.join().ok()).collect());
        if track.legs.is_empty() {
            return None;
        }
        // right where it was, or a bit back where it's flat
        let sim = Sim::new(kept.on, if kept.far == 0 { 40.0 } else { driver::back(&track, kept.far as f64 * METRE + 20.0) }, &track);
        log(&format!("track {seed}, {} m, made in {} ms", kept.far, t.elapsed().as_millis()));
        let home = screens[place::nearest(&screens, at.0, at.1)];
        let small = |clicks: bool| Overlay::new(el, 10, 10, home.work.left as i32, home.work.top as i32, clicks);
        let strip = place::strip(&home);
        let sound = Sound::new(f, kept.mute);
        let mut g = Game {
            pet: Pet::from(f),
            size: f.size(),
            looked: 0.0,
            fakes,
            home,
            strip,
            p: 1,
            s: 1.0,
            view: small(true)?,
            pet_win: small(true)?,
            carry: small(true)?,
            cv: Canvas::new(1, 1),
            scene: Scene::new(),
            kept,
            board: 0.0,
            track,
            coming: None,
            picked: HashSet::new(),
            sim,
            owed: 0.0,
            phase: Phase::Coming,
            since: 0.0,
            t0: Instant::now(),
            last: 0.0,
            lively: 0.0,
            off: 0.0,
            cam: 0,
            grown: 0.0,
            hold: None,
            gas: false,
            bits: Bits::default(),
            rng,
            lean: (0.0, 0.0),
            bob: (0.0, 0.0),
            was: (0.0, 0.0),
            ball: (0.0, 0.0, 0.0, 0.0, 0.0),
            fails: (-1e9, 0),
            stuck: (0.0, 0.0),
            tricks: Tricks::default(),
            show: None,
            sign: Sign::default(),
            glow: 0.0,
            purse: f.purse(),
            paid: 0,
            shown: 0,
            tipped: 0,
            grab: (0.0, 0.0),
            sound,
            bumped: (0.0, 0.0, 0),
            px: at.0.clamp(home.work.left + 20.0, home.work.right - 20.0),
            dir: 1,
            frame: 0,
            next_frame: 0.0,
            done: false,
            auto: if f.has("flat") { Some(Style::Flat) } else if f.has("tricks") { Some(Style::Tricks) } else { f.has("auto").then_some(Style::Careful) },
            pedal: (0.0, false),
            seconds: f.num("seconds"),
            script: f.text("mouse").unwrap_or("").split(';').filter_map(|s| {
                let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                (v.len() == 4).then(|| (v[0], v[1], v[2], v[3] > 0.0))
            }).collect(),
            first: strip,
            drawn: (0, 0.0),
            screens,
        };
        if !cfg!(windows) {
            // (there it's told by hand where the jungle is and where only the desktop)
            g.view.never_catch_clicks();
        }
        g.lay_out(home);
        Some(g)
    }

    /// Set up the strip on this screen.
    fn lay_out(&mut self, s: Screen) {
        self.home = s;
        self.strip = place::strip(&s);
        let geo = Geo::new((s.scale.max(1.0) * self.size).max(0.5));
        (self.p, self.s) = (geo.p, geo.s);
        self.cv = Canvas::new(self.strip.w, self.strip.h);
        self.scene.lift = self.strip.lift;
        self.off = self.strip.w as f64 * AHEAD;
        self.look_ahead(1e9);
        log(&format!("{}x{} pixels of {} at {},{}: {:.1}% of the screen's height", self.strip.w, self.strip.h, self.strip.f, self.strip.at.0, self.strip.at.1, 100.0 * (self.strip.h * self.strip.f) as f64 / (s.work.bottom - s.work.top)));
    }

    /// A screen was added, taken away or changed, or its taskbar was.
    fn look_at_screens(&mut self, now: f64) {
        if now - self.looked < 1.0 || self.phase == Phase::Moving {
            return;
        }
        self.looked = now;
        let screens = if self.fakes.is_empty() { platform::screens() } else { self.fakes.iter().rev().find(|f| f.0 <= now).map_or(vec![], |f| f.1.clone()) };
        if screens.is_empty() || screens == self.screens {
            return;
        }
        self.screens = screens;
        let f = self.home.full;
        let home = self.screens[place::nearest(&self.screens, (f.left + f.right) / 2.0, (f.top + f.bottom) / 2.0)];
        log(&format!("the screens changed: {} now", self.screens.len()));
        if home != self.home {
            self.lay_out(home);
            self.px = self.px.clamp(home.work.left + 20.0, home.work.right - 20.0);
        }
    }

    // ------------------------------------------------ places
    /// A place in the world, in pixels of the strip.
    fn cell(&self, x: f64, y: f64) -> (f64, f64) {
        (x - self.cam as f64, (self.strip.h - self.strip.lift) as f64 - y)
    }

    fn on_screen(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let s = &self.strip;
        (s.at.0 as f64 + x * s.f as f64, s.at.1 as f64 + y * s.f as f64)
    }

    /// The mouse on the screen, and whether its button is down.
    fn cursor(&self) -> ((f64, f64), bool) {
        let Some(i) = self.script.iter().rposition(|s| s.0 <= self.last) else {
            return (platform::cursor(), self.script.is_empty() && platform::left_button_down());
        };
        let (a, b) = (self.script[i], *self.script.get(i + 1).unwrap_or(&self.script[i]));
        let k = if b.0 > a.0 { ((self.last - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
        let (s, f) = (&self.first, self.first.f as f64);
        ((s.at.0 as f64 + (a.1 + (b.1 - a.1) * k) * f, s.at.1 as f64 + (a.2 + (b.2 - a.2) * k) * f), a.3)
    }

    /// The mouse in pixels of the strip.
    fn mouse(&self) -> (f64, f64) {
        let ((x, y), s) = (self.cursor().0, &self.strip);
        ((x - s.at.0 as f64) / s.f as f64, (y - s.at.1 as f64) / s.f as f64)
    }

    /// The sign's corner.
    fn sign_at(&self) -> (i32, i32) {
        // (it comes up with everything else)
        (5, self.strip.h - ((sign::TALL + 1) as f64 * track::smooth(self.grown * 1.5 - 0.5)) as i32)
    }

    fn button(&self) -> Option<Button> {
        let ((mx, my), at) = (self.mouse(), self.sign_at());
        if self.phase == Phase::Leaving { None } else { self.sign.button(mx.floor() as i32 - at.0, my.floor() as i32 - at.1) }
    }

    /// The part of the standing vehicle the mouse is on.
    fn over(&self) -> Option<Slot> {
        if self.phase != Phase::Driving || self.sim.speed() > 9.0 || !self.sim.grounded() {
            return None;
        }
        let (mx, my) = self.mouse();
        for i in 0..2 {
            let h = self.sim.hub(i);
            let (x, y) = self.cell(h.0, h.1);
            if (mx - x).hypot(my - y) < self.sim.radius(i) + 1.0 {
                return Some(Slot::Tyre);
            }
        }
        let (x, y) = self.cell(self.sim.x, self.sim.y + 5.0);
        ((mx - x).abs() < 23.0 && (my - y).abs() < 15.0).then_some(Slot::Car)
    }

    /// What there is to change, for the board next to the sign: it's there while the vehicle stands
    /// and while the mouse is near, and not in the way while driving.
    fn parts(&mut self, now: f64) -> Vec<(Slot, bool)> {
        let ((mx, my), at) = (self.mouse(), self.sign_at());
        let wide = self.sign.cv.as_ref().map_or(0, |c| c.w).max(210) as f64;
        let near = mx > at.0 as f64 - 20.0 && mx < at.0 as f64 + wide + 20.0 && my > at.1 as f64 - 16.0 && my < self.strip.h as f64 + 40.0;
        if near || self.sim.speed() < 30.0 {
            self.board = now;
        } else if now - self.board > 1.0 {
            return vec![];
        }
        let k = &self.kept;
        [(Slot::Car, true), (Slot::Tyre, true), (Slot::Paint, true), (Slot::Engine, k.on.engine), (Slot::Springs, k.on.springs)].into_iter().filter(|p| k.choice(p.0)).collect()
    }

    // ------------------------------------------------ the loop
    fn go(&mut self, phase: Phase, now: f64) {
        self.phase = phase;
        self.since = now;
        self.lively = now;
    }

    fn keep(&self) {
        say(&format!("{{\"keep\":\"{}\"}}", self.kept.line()));
    }

    /// More track ahead, less behind.
    fn lay_track(&mut self) {
        if self.coming.as_ref().is_some_and(|c| c.is_finished() || self.track.end() < self.sim.x + self.strip.w as f64) {
            if let Some(l) = self.coming.take().and_then(|c| c.join().ok()) {
                self.track.legs.push(l);
            }
        }
        if self.coming.is_none() && self.track.end() < self.sim.x + 2.2 * LEG {
            let (seed, n) = (self.track.seed, self.track.legs.last().map_or(0, |l| l.n + 1));
            self.coming = Some(std::thread::spawn(move || driver::stretch(seed, n)));
        }
        while self.track.legs.len() > 2 && self.track.start() + LEG < self.cam as f64 - 200.0 && self.track.start() + LEG < self.sim.x - 300.0 {
            let old = self.track.legs.remove(0);
            self.picked.retain(|p| p.0 != old.n);
        }
    }

    /// The camera: the vehicle's a third of the way across, further back the faster it goes.
    fn look_ahead(&mut self, dt: f64) {
        let w = self.strip.w as f64;
        let want = w * AHEAD - (self.sim.vx * 0.22).clamp(-0.05 * w, 0.12 * w);
        self.off += (want - self.off) * (1.0 - (-dt * 1.6).exp());
        self.cam = self.sim.x.round() as i32 - self.off.round() as i32;
    }

    fn tick(&mut self) {
        let now = self.now();
        let dt = (now - self.last).clamp(0.0, 0.05);
        let was = self.cursor().1;
        self.last = now;
        if !self.script.is_empty() && !was && self.cursor().1 {
            self.touch();
        }
        if self.seconds.is_some_and(|s| now > s) {
            self.seconds = None;
            self.stop(now);
        }
        self.look_at_screens(now);
        self.lay_track();
        let t = now - self.since;
        self.grown = match self.phase {
            Phase::Leaving => (1.0 - (t - 0.12) / SINK).clamp(0.0, 1.0),
            Phase::Moving => (1.0 - t / SINK).max(0.0),
            _ => (self.grown + dt / GROW).min(1.0),
        };
        match self.phase {
            Phase::Coming => {
                let goal = self.stand_x();
                let v = 900.0 * self.s * dt;
                let d = goal - self.px;
                if d.abs() > 1.0 {
                    self.dir = if d < 0.0 { -1 } else { 1 };
                }
                self.px = if d.abs() <= v { goal } else { self.px + v * d.signum() };
                if self.px == goal && self.grown >= 1.0 {
                    self.go(Phase::Hopping, now);
                }
            }
            Phase::Hopping if t >= HOP => {
                self.bob.1 = -46.0;
                self.sim.vy -= 16.0;
                self.stuck = (self.sim.x, now);
                if std::mem::take(&mut self.kept.fresh) {
                    // the first drive with something from the shop
                    self.sound.play("fresh", &noises::fresh());
                    self.leaves(self.sim.x, self.sim.y);
                    self.glow = 1.0;
                    self.keep();
                }
                self.go(Phase::Driving, now);
            }
            Phase::Tipped => {
                self.roll(dt);
                if t >= ROLL {
                    self.stand_up(now);
                }
            }
            Phase::Moving => {
                if !self.cursor().1 {
                    self.put_down(now);
                }
            }
            Phase::Leaving if t >= HOP.max(SINK + 0.12) => self.done = true,
            _ => {}
        }
        if self.phase != Phase::Moving {
            self.drive(now, dt);
        }
        self.hum(now);
        self.look_ahead(dt);
        self.bits.step(dt, &self.track);
        if self.show.as_ref().is_some_and(|s| s.over(now)) {
            self.show = None;
        }
        self.shown = self.paid - self.show.as_ref().map_or(0, |s| s.coins - s.arrived(now));
        if now >= self.next_frame {
            self.frame = self.frame.wrapping_add(1);
            self.next_frame = now + if self.phase == Phase::Coming { 0.06 } else { 0.25 };
        }
        self.draw(now);
        self.draw_pet(now);
    }

    /// The engine: running while the pet's at the wheel, off when it's been standing about for a while.
    fn hum(&mut self, now: f64) {
        let quiet = if self.gas || self.sim.speed() > 3.0 { 0.0 } else { ((now - self.lively - IDLE) / 1.5).clamp(0.0, 1.0) };
        let on = self.phase == Phase::Driving && quiet < 1.0;
        let (rpm, work) = self.sim.heard();
        self.sound.own(engine::Engine::start, on.then(|| engine::how(self.sim.on, rpm, work, 1.0 - quiet)));
    }

    /// Gas?
    fn pedal(&mut self, now: f64) -> bool {
        if self.phase != Phase::Driving {
            self.hold = None;
            return false;
        }
        if let Some(style) = self.auto {
            if now >= self.pedal.0 {
                self.pedal = (now + 1.0 / 30.0, driver::gas(&self.sim, &self.track, style));
            }
            return self.pedal.1;
        }
        let Some(h) = self.hold else { return false };
        if self.cursor().1 {
            return h.tap.is_none() || now - h.since > TAP;
        }
        self.hold = None;
        if now - h.since <= TAP {
            if let Some(slot) = h.tap {
                self.change(slot, now);
            }
        }
        false
    }

    fn drive(&mut self, now: f64, dt: f64) {
        let gas = self.pedal(now);
        if gas != self.gas {
            self.lively = now;
        }
        if gas {
            self.lively = now;
            if self.sim.x > self.stuck.0 + 14.0 {
                self.stuck = (self.sim.x, now);
            }
        } else {
            self.stuck = (self.sim.x, now);
        }
        self.gas = gas;
        self.owed += dt;
        let (mut thud, mut splash) = (0.0f64, 0.0f64);
        let gear = self.sim.engine.gear;
        while self.owed >= STEP {
            self.owed -= STEP;
            self.sim.step(&self.track, gas);
            thud = thud.max(self.sim.hits.thud);
            splash = splash.max(self.sim.hits.splash);
            if self.phase == Phase::Driving {
                if let Some(tricks) = self.tricks.look(&self.sim, &self.track, STEP) {
                    self.celebrate(&tricks, now);
                }
            }
        }
        self.throw(dt, thud, splash, gear);
        if self.phase == Phase::Driving {
            if thud > 62.0 && now - self.bumped.0 > 0.25 {
                self.bumped.0 = now;
                self.sound.play("thud", &noises::thud(((thud - 62.0) / 120.0).min(1.0) as f32));
            }
            if splash > 24.0 && now - self.bumped.1 > 0.3 {
                self.bumped.1 = now;
                self.sound.play("splash", &noises::splash((splash / 190.0).min(1.0) as f32));
            }
            let plank = (self.sim.wheels[1].at.0 / 9.0).floor() as i64;
            if self.sim.wheels[1].on == Some(track::Ground::Wood) && plank != self.bumped.2 {
                self.sound.play("plank", &noises::plank(plank));
            }
            self.bumped.2 = plank;
        }
        // the pet's body follows late
        let (ax, ay) = if dt > 0.0 { ((self.sim.vx - self.was.0) / dt, (self.sim.vy - self.was.1) / dt) } else { (0.0, 0.0) };
        self.was = (self.sim.vx, self.sim.vy);
        let spring = |s: &mut (f64, f64), push: f64, k: f64, rub: f64, most: f64| {
            s.1 += (push - k * s.0 - rub * s.1) * dt;
            s.0 = (s.0 + s.1 * dt).clamp(-most, most);
        };
        spring(&mut self.lean, (ax * 0.12).clamp(-40.0, 40.0), 210.0, 15.0, 0.34);
        spring(&mut self.bob, (-ay * 0.35).clamp(-500.0, 500.0), 260.0, 15.0, 2.2);
        if self.phase != Phase::Driving {
            return;
        }
        self.pick_up(now);
        if self.sim.tipped {
            self.tip(now);
            return;
        }
        if now - self.stuck.1 > 6.0 {
            // it gets nowhere: on the other side of it, then
            log(&format!("stuck at {:.0} m", self.sim.x / METRE));
            let to = driver::past(&self.track, self.sim.x);
            self.set_down(to, now);
        }
        let far = (self.sim.x / METRE) as u32;
        if far > self.kept.far {
            let (had, next) = (self.kept.stretch(), far / 150);
            self.kept.far = far;
            if next > had {
                self.keep();
            }
        }
    }

    /// Dust, mud, drops and smoke.
    fn throw(&mut self, dt: f64, thud: f64, splash: f64, gear: usize) {
        if self.grown < 1.0 {
            return;
        }
        let l = colours(&self.track, self.sim.x).0;
        let (s, r) = (&self.sim, &mut self.rng);
        for w in &s.wheels {
            let Some(g) = w.on else { continue };
            let (x, y) = (w.at.0, w.at.1 - s.radius(0) + 1.0);
            let many = (w.slip.abs() / 26.0 + (s.vx.abs() - 60.0).max(0.0) / 420.0).min(1.3) * dt * 42.0;
            if r.f() < many {
                self.bits.kick(r, g, &l, x - 3.0, y, s.vx, (w.slip * 0.8).clamp(-70.0, 90.0));
            }
            if thud > 42.0 {
                for _ in 0..(thud / 14.0).min(8.0) as i32 {
                    let side = r.range(-26.0, 26.0);
                    self.bits.puff(r, games::fx::mix(l.soil[0], 0xe8d6b4, 0.35), x + side * 0.3, y, s.vx * 0.3 + side);
                }
            }
        }
        if splash > 24.0 {
            let at = s.wheels.iter().find(|w| w.on == Some(track::Ground::Stream)).map_or((s.x, s.y), |w| w.at);
            self.bits.splash(r, &l, at.0, self.track.water(at.0).max(at.1 - 3.0), s.vx, (splash / 190.0).min(1.0));
        }
        // out of the pipe: a little when it's working, a puff with each gear
        let pipe = s.at(s.spec().pipe);
        let puffs = if s.engine.gear > gear { 3 } else { (r.f() < dt * if self.gas { 9.0 } else { 2.2 }) as i32 };
        for _ in 0..puffs {
            let c = [0x9a9a94, 0xb9b8b0, 0x7d7c78][(r.f() * 3.0) as usize % 3];
            self.bits.add(Bit { x: pipe.0, y: pipe.1, vx: s.vx * 0.55 - r.range(10.0, 26.0), vy: r.range(4.0, 14.0), age: 0.0, life: r.range(0.35, 0.6), c, size: r.range(1.0, 2.0), falls: 0.0, puffs: true });
        }
    }

    /// A burst of leaves: something came or went.
    fn leaves(&mut self, x: f64, y: f64) {
        let l = colours(&self.track, x).0;
        let r = &mut self.rng;
        for i in 0..26 {
            let a = i as f64 / 26.0 * std::f64::consts::TAU;
            let v = r.range(40.0, 105.0);
            self.bits.add(Bit { x: x + a.cos() * 9.0, y: y + a.sin() * 7.0, vx: a.cos() * v, vy: a.sin() * v * 0.8 + 22.0, age: 0.0, life: r.range(0.45, 0.95), c: l.leaf[i % 3], size: 1.0 + (i % 3) as f64 * 0.6, falls: 90.0, puffs: false });
        }
        for _ in 0..12 {
            let v = r.range(-40.0, 40.0);
            self.bits.puff(r, 0xf3ead2, x + v * 0.35, y - 4.0, v);
        }
    }

    fn pick_up(&mut self, now: f64) {
        let mid = self.sim.at((0.0, 5.0));
        let leg = self.track.leg(self.sim.x);
        let got: Vec<(u32, usize, (f64, f64))> = leg.fruit.iter().enumerate().filter(|(i, f)| (f.0 - mid.0).abs() < 24.0 && (f.1 - mid.1).abs() < 17.0 && !self.picked.contains(&(leg.n, *i))).map(|(i, f)| (leg.n, i, *f)).collect();
        for (n, i, at) in got {
            self.picked.insert((n, i));
            for k in 0..7 {
                let a = k as f64 / 7.0 * std::f64::consts::TAU;
                self.bits.add(Bit { x: at.0, y: at.1, vx: a.cos() * 38.0 + self.sim.vx * 0.5, vy: a.sin() * 38.0, age: 0.0, life: 0.32, c: if k % 2 == 0 { 0xffec85 } else { 0xf7c92f }, size: 1.0, falls: 0.0, puffs: false });
            }
            self.kept.bananas += 1;
            if self.kept.bananas < BUNCH {
                self.sound.play("banana", &noises::banana(self.kept.bananas));
            } else {
                self.kept.bananas = 0;
                self.reward(&Reward::of(&[]), at, now);
                self.keep();
            }
        }
    }

    /// Something that pays.
    fn celebrate(&mut self, tricks: &[blip_core::games::Trick], now: f64) {
        let r = Reward::of(tricks);
        self.reward(&r, (self.sim.x, self.sim.y + 14.0), now);
    }

    fn reward(&mut self, r: &Reward, at: (f64, f64), now: f64) {
        let coins = pay(&mut self.purse, r.times);
        self.paid += coins;
        log(&format!("{} x{} (+{coins}, {} in all) at {:.0} m", if r.name().is_empty() { "bananas".into() } else { r.name() }, r.times, self.paid, self.sim.x / METRE));
        self.sound.play("paid", &noises::paid(r.times));
        // (a bunch of bananas doesn't push a trick's celebration away)
        if self.show.as_ref().is_some_and(|s| s.times > r.times && now - s.t0 < 1.0) {
            return;
        }
        let sign = self.sign_at();
        let at = self.cell(at.0, at.1);
        let counter = if coins > 0 { ((sign.0 + self.sign.counter.0) as f64, (sign.1 + self.sign.counter.1) as f64) } else { at };
        self.show = Some(Show { t0: now, at, counter, times: r.times, name: r.name(), coins, s: 0.36 });
    }

    /// Asked for on the sign or by a tap: the next vehicle, the next paint, an engine in or out.
    fn change(&mut self, slot: Slot, now: f64) {
        let on = self.kept.next(slot);
        if on == self.sim.on {
            return;
        }
        self.sound.play("swap", &noises::swap());
        self.kept.on = on;
        self.sim = self.sim.swap(on, &self.track);
        self.leaves(self.sim.x, self.sim.y);
        self.glow = 1.0;
        self.lively = now;
        self.keep();
        log(&format!("{on:?}"));
    }

    /// Over it went: the pet tumbles out.
    fn tip(&mut self, now: f64) {
        self.tipped += 1;
        self.sound.play("tumble", &noises::tumble());
        let head = self.sim.at(self.sim.spec().seat);
        self.ball = (head.0, head.1 + 4.0, self.sim.vx * 0.55 + 14.0, 62.0 + self.sim.vy.max(0.0) * 0.3, 0.0);
        self.fails = if (self.sim.x - self.fails.0).abs() < 130.0 { (self.fails.0, self.fails.1 + 1) } else { (self.sim.x, 1) };
        log(&format!("tipped over at {:.0} m (time {} here)", self.sim.x / METRE, self.fails.1));
        self.go(Phase::Tipped, now);
    }

    fn roll(&mut self, dt: f64) {
        let b = &mut self.ball;
        b.3 -= sim::GRAVITY * dt;
        b.0 += b.2 * dt;
        b.1 += b.3 * dt;
        b.4 += b.2 * dt / 7.5;
        let floor = self.track.height(b.0).max(self.track.water(b.0)) + 7.0;
        if b.1 < floor {
            b.1 = floor;
            b.2 *= 0.8;
            b.3 = if b.3 < -30.0 { -0.45 * b.3 } else { 0.0 };
        }
    }

    /// On its wheels again, the pet in it: right there, or past it when it keeps going wrong.
    fn stand_up(&mut self, now: f64) {
        self.leaves(self.ball.0, self.ball.1);
        let to = if self.fails.1 >= 3 { driver::past(&self.track, self.sim.x) } else { driver::back(&self.track, self.sim.x) };
        self.set_down(to, now);
    }

    fn set_down(&mut self, x: f64, now: f64) {
        let old = self.sim.x;
        self.sim = Sim::new(self.kept.on, x, &self.track);
        self.sim.y += 7.0;
        // (the camera glides there)
        self.off += x.round() - old.round();
        self.was = (0.0, 0.0);
        self.tricks = Tricks::default();
        self.stuck = (x, now);
        self.leaves(self.sim.x, self.sim.y);
        self.go(Phase::Driving, now);
    }

    /// How soon there's something new to see.
    fn wait(&self, now: f64) -> f64 {
        let calm = self.phase == Phase::Driving && !self.gas && self.sim.speed() < 0.6 && self.show.is_none() && now - self.lively > 1.5;
        if !calm {
            1.0 / 60.0
        } else if now - self.lively > 20.0 {
            0.1
        } else {
            0.05
        }
    }

    // ------------------------------------------------ the mouse
    /// The left button went down on the strip.
    fn touch(&mut self) {
        let now = self.now();
        self.lively = now;
        match self.button() {
            Some(Button::Close) => return self.stop(now),
            Some(Button::Sound) => {
                self.kept.mute = !self.kept.mute;
                self.sound.mute(self.kept.mute);
                return self.keep();
            }
            Some(Button::Part(slot)) => return if self.phase == Phase::Driving { self.change(slot, now) },
            None => {}
        }
        let ((mx, my), at) = (self.mouse(), self.sign_at());
        let on = (mx.floor() as i32 - at.0, my.floor() as i32 - at.1);
        match self.phase {
            Phase::Driving if self.sign.has(on.0, on.1) && on.1 < 14 => {
                self.grab = (on.0 as f64, on.1 as f64);
                self.go(Phase::Moving, now);
            }
            Phase::Driving => self.hold = Some(Hold { since: now, tap: self.over() }),
            // no need to wait for it
            Phase::Tipped => {
                self.stand_up(now);
                self.hold = Some(Hold { since: now, tap: None });
            }
            Phase::Coming if self.grown >= 1.0 => {
                self.px = self.stand_x();
                self.go(Phase::Hopping, now);
            }
            _ => {}
        }
    }

    /// The sign was let go of: the jungle grows on that screen now.
    fn put_down(&mut self, now: f64) {
        self.carry.hide();
        games::film::shot("sign", None, 0, 0, 1);
        let (x, y) = self.cursor().0;
        let home = self.screens[place::nearest(&self.screens, x, y)];
        if home != self.home {
            self.view.hide();
            self.lay_out(home);
            self.grown = 0.0;
        }
        self.go(Phase::Driving, now);
        self.stuck = (self.sim.x, now);
    }

    fn stop(&mut self, now: f64) {
        match self.phase {
            Phase::Leaving => return,
            Phase::Coming => {
                self.keep();
                self.go(Phase::Leaving, now - 9.0);
                self.done = self.grown <= 0.0;
                return;
            }
            Phase::Moving => self.put_down(now),
            _ => {}
        }
        self.keep();
        self.show = None;
        let seat = if self.phase == Phase::Tipped { (self.ball.0, self.ball.1) } else { self.sim.at(self.sim.spec().seat) };
        (self.ball.0, self.ball.1) = seat;
        self.go(Phase::Leaving, now);
    }

    // ------------------------------------------------ drawing
    fn draw(&mut self, now: f64) {
        if self.phase == Phase::Moving {
            self.draw_carried();
            if self.grown <= 0.0 {
                self.view.hide();
                games::film::shot("a-view", None, 0, 0, 1);
                return;
            }
        }
        let t0 = Instant::now();
        let mood = if self.sim.air > 0.45 { "held" } else if self.gas || self.show.is_some() || now - self.lively < 3.0 { "happy" } else { "normal" };
        let blink = self.frame % 15 == 0;
        self.scene.garage.seat(&self.pet.stand(mood, 1, self.frame, false, blink));
        let over = !self.gas && self.over().is_some_and(|slot| self.kept.choice(slot));
        self.glow = (self.glow - 0.05).max(if over { 0.16 } else { 0.0 });
        let mut cv = std::mem::replace(&mut self.cv, Canvas::new(1, 1));
        let v = View {
            track: &self.track,
            sim: &self.sim,
            cam: self.cam,
            now,
            grown: self.grown,
            picked: &self.picked,
            bits: &self.bits,
            car: true,
            pet: matches!(self.phase, Phase::Driving | Phase::Moving),
            lean: self.lean.0,
            bob: self.bob.0,
            glow: self.glow * 0.8,
        };
        self.scene.draw(&mut cv, &v);
        if self.phase == Phase::Tipped {
            let (x, y) = self.cell(self.ball.0, self.ball.1);
            cv.sprite(&self.pet.ball(self.ball.4, 0.0), x as i32 - 16, y as i32 - (GH - 8), 1);
        }
        let says = Says {
            metres: self.kept.far.max((self.sim.x / METRE) as u32),
            bananas: self.kept.bananas,
            coins: self.shown,
            more: self.purse.more_in(blip_core::now()).map(|m| m as u64),
            bump: self.show.as_ref().is_some_and(|s| s.bump(now)),
            parts: self.parts(now),
            // (nothing to switch when Blip itself is silent)
            mute: (!self.sound.blip_silent()).then_some(self.kept.mute),
        };
        let over = self.button();
        self.sign.paint(&says, over, &self.scene);
        let at = self.sign_at();
        if self.phase != Phase::Moving {
            if let Some(s) = &self.sign.cv {
                garage::blit(&mut cv, s, at.0, at.1);
            }
        }
        if let Some(s) = &self.show {
            if s.times > 1 {
                s.draw_flash(&mut cv, 0.0, 0.0, 1, now);
                let half = text_width(&s.name, 1) / 2 + 4;
                s.draw_banner(&mut cv, (s.at.0 as i32).clamp(half, (self.strip.w - half).max(half)), 16 + self.strip.lift / 2, 1, now);
            }
            s.draw_coins(&mut cv, 0.0, 0.0, 1, now);
        }
        let painted = t0.elapsed().as_secs_f64();
        let (s, f) = (self.strip.at, self.strip.f);
        self.view.present_cells(&cv, f, s.0, s.1);
        if !cfg!(windows) {
            let (mx, my) = self.mouse();
            let (x, y) = (mx.floor() as i32, my.floor() as i32);
            let on = x >= 0 && y >= 0 && x < cv.w && y < cv.h && cv.px[(y * cv.w + x) as usize] >> 24 != 0;
            let _ = self.view.window.set_cursor_hittest(on);
        }
        games::film::shot("a-view", Some(&cv), s.0, s.1, f);
        self.cv = cv;
        self.drawn = (self.drawn.0 + 1, self.drawn.1 + t0.elapsed().as_secs_f64());
        if self.drawn.0 >= 600 {
            log(&format!("a picture takes {:.2} ms ({:.2} to paint)", 1000.0 * self.drawn.1 / self.drawn.0 as f64, 1000.0 * painted));
            self.drawn = (0, 0.0);
        }
    }

    fn draw_carried(&mut self) {
        let Some(cv) = &self.sign.cv else { return };
        let f = self.strip.f;
        let (mx, my) = self.cursor().0;
        let (x, y) = ((mx - self.grab.0 * f as f64) as i32, (my - self.grab.1 * f as f64) as i32);
        self.carry.present_cells(cv, f, x, y);
        games::film::shot("sign", Some(cv), x, y, f);
    }

    /// Where the pet stands to hop in: a bit behind the vehicle.
    fn stand_x(&self) -> f64 {
        self.on_screen(self.cell(self.sim.x - 34.0, 0.0)).0.clamp(self.home.work.left + 30.0 * self.s, self.home.work.right - 30.0 * self.s)
    }

    /// The ground on the screen where the pet is: it comes up under its feet.
    fn floor(&self, px: f64) -> f64 {
        let x = (px - self.strip.at.0 as f64) / self.strip.f as f64 + self.cam as f64;
        let y = self.on_screen((0.0, self.cell(0.0, self.track.height(x)).1)).1;
        let k = track::smooth(self.grown * 1.6);
        self.home.work.bottom + (y - self.home.work.bottom) * k
    }

    /// The pet on its feet: running over, hopping in, hopping out.
    fn draw_pet(&mut self, now: f64) {
        let t = now - self.since;
        let hop = |a: (f64, f64), b: (f64, f64), k: f64, up: f64| (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k - 4.0 * k * (1.0 - k) * up);
        let (g, (x, y), p) = match self.phase {
            Phase::Coming => (self.pet.stand("happy", self.dir, self.frame, self.frame % 2 == 0, false), (self.px, self.floor(self.px)), self.p),
            Phase::Hopping | Phase::Leaving => {
                let k = (t / HOP).min(1.0);
                let inward = self.phase == Phase::Hopping;
                let seat = if inward { self.sim.at(self.sim.spec().seat) } else { (self.ball.0, self.ball.1) };
                let seat = self.on_screen(self.cell(seat.0, seat.1));
                let up = 46.0 * self.s;
                let (at, k) = if inward {
                    (hop((self.px, self.floor(self.px)), seat, k, up), k)
                } else {
                    let to = (self.stand_x(), self.home.work.bottom);
                    let at = hop(seat, to, k, up);
                    self.px = at.0;
                    (at, 1.0 - k)
                };
                // (it's smaller in there)
                let p = (self.p as f64 + (self.strip.f - self.p) as f64 * k).round() as i32;
                (self.pet.stand("happy", if inward { 1 } else { -1 }, self.frame, k > 0.9 && inward, false), at, p)
            }
            _ => {
                self.pet_win.hide();
                games::film::shot("pet", None, 0, 0, 1);
                return;
            }
        };
        let mut cv = Canvas::new(32 * p, GH * p);
        cv.sprite(&g, 0, 0, p);
        let (x, y) = ((x - 16.0 * p as f64) as i32, (y - (GH * p) as f64) as i32);
        self.pet_win.present(&cv, x, y);
        games::film::shot("pet", Some(&cv), x, y, 1);
    }

    fn window_size(&self, id: WindowId) -> Option<winit::dpi::PhysicalSize<u32>> {
        [&self.view, &self.pet_win, &self.carry].into_iter().find(|o| o.id() == id).map(|o| winit::dpi::PhysicalSize::new(o.w.max(1) as u32, o.h.max(1) as u32))
    }
}

struct Runner {
    game: Option<Game>,
    reported: bool,
    next: Instant,
}

impl ApplicationHandler for Runner {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.game.is_none() {
            match Game::new(el, &Flags::read()) {
                Some(g) => self.game = Some(g),
                None => el.exit(),
            }
        }
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, id: WindowId, mut event: WindowEvent) {
        let Some(g) = self.game.as_mut() else { return };
        if let WindowEvent::ScaleFactorChanged { inner_size_writer, .. } = &mut event {
            // the game's windows size themselves for each screen
            if let Some(size) = g.window_size(id) {
                let _ = inner_size_writer.request_inner_size(size);
            }
        }
        match event {
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if g.script.is_empty() => {
                g.touch();
                self.next = Instant::now();
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                let now = g.now();
                g.stop(now); // right-click anywhere on the game: stop
                self.next = Instant::now();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(g) = self.game.as_mut() else { return };
        // (mouse moves wake this up too: they don't need a new picture)
        let now = Instant::now();
        if now + Duration::from_micros(300) >= self.next {
            g.tick();
            if g.done {
                if !std::mem::replace(&mut self.reported, true) {
                    say(&format!("{{\"score\":{},\"shots\":{},\"x\":{:.0},\"y\":{:.0}}}", g.kept.far / 1000, 1 + g.tipped, g.px, g.home.work.bottom - 2.0));
                    g.sound.done();
                }
                el.exit();
                return;
            }
            // an even beat, whatever a picture took to draw
            let wait = Duration::from_secs_f64(g.wait(g.now()));
            self.next = (self.next + wait).max(now + wait / 3);
        }
        el.set_control_flow(ControlFlow::WaitUntil(self.next));
    }
}

fn main() {
    #[allow(unused_mut)]
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        builder.with_activation_policy(ActivationPolicy::Accessory);
    }
    let Ok(event_loop) = builder.build() else { return };
    let mut runner = Runner { game: None, reported: false, next: Instant::now() };
    let _ = event_loop.run_app(&mut runner);
    games::film::done();
}

#[cfg(test)]
mod pictures {
    use super::*;
    use blip_ui::Canvas;

    pub fn save(name: &str, cv: &Canvas, back: u32, big: i32) {
        let Some(dir) = std::env::var_os("BLIP_SHOT") else { return };
        let mut out = vec![];
        for y in 0..cv.h * big {
            for x in 0..cv.w * big {
                let p = cv.px[(y / big * cv.w + x / big) as usize];
                let a = p >> 24;
                for s in [16, 8, 0] {
                    out.push((((p >> s) & 255) + ((back >> s) & 255) * (255 - a) / 255).min(255) as u8);
                }
                out.push(255);
            }
        }
        let _ = std::fs::create_dir_all(&dir);
        shot::save_png(&std::path::Path::new(&dir).join(format!("{name}.png")), (cv.w * big) as u32, (cv.h * big) as u32, &out).unwrap();
    }

    #[test]
    #[ignore]
    fn plants() {
        for (i, b) in [track::Biome::River, track::Biome::Deep, track::Biome::Ruins, track::Biome::Rain].into_iter().enumerate() {
            let mut cv = Canvas::new(640, 100);
            let mut x = 4;
            for (what, _) in art::grows(b) {
                for k in 0..2 {
                    let p = art::plant(*what, art::look(b), 3 + k);
                    let c = &p.poses[0];
                    if x + c.w > cv.w { break }
                    for (j, px) in c.px.iter().enumerate() {
                        let (px_, py) = (x + j as i32 % c.w, 100 - c.h + j as i32 / c.w);
                        if *px != 0 && py >= 0 { cv.px[(py * cv.w + px_) as usize] = *px; }
                    }
                    x += c.w * 6 / 10;
                }
            }
            save(&format!("plants{i}"), &cv, if i % 2 == 0 { 0xf2f2f2 } else { 0x3a4a63 }, 3);
        }
    }

    #[test]
    #[ignore]
    fn garage() {
        let mut g = garage::Garage::new();
        let pets = [("blip", "gold", "party"), ("bunny", "peach", ""), ("kitty", "mint", "shades"), ("bear", "sky", "hardhat")];
        let mut cv = Canvas::new(560, 270);
        for tyre in 0..4 {
            for car in 0..4 {
                let (sp, pal, wear) = pets[(car + tyre) % 4];
                let f = games::Flags::of(format!("--species {sp} --palette {pal} --wear {wear}").split(' ').map(str::to_string));
                g.seat(&games::Pet::from(&f).stand(if tyre == 2 { "wow" } else { "happy" }, 1, 0, false, false));
                let t = track::Track::new(1, vec![track::Leg::make(1, 0, 0)]);
                let mut s = sim::Sim::new((car, tyre), 60.0, &t);
                for _ in 0..900 { s.step(&t, false) }
                s.a += [0.0, 0.35, -0.5, 1.9][tyre];
                s.wheels[0].turn = tyre as f64;
                g.draw(&mut cv, &s.stance(), 40.0 + 68.0 * car as f64 + if tyre % 2 == 1 { 276.0 } else { 0.0 }, 50.0 + 70.0 * tyre as f64 - if tyre > 2 { 10.0 } else { 0.0 }, 0.0, 0.0, true, 0.0);
            }
        }
        save("garage", &cv, 0xdfe6ea, 4);
    }

    /// What the shop shows, every paint on every vehicle, and what's built in.
    #[test]
    #[ignore]
    fn parts() {
        let mut all = Canvas::new(500, 400);
        for (i, (_, p)) in garage::pictures().iter().enumerate() {
            let (x, y) = if i < 9 { (2 + 55 * i as i32, 48) } else { (2 + 62 * (i as i32 - 9), 392) };
            garage::blit(&mut all, p, x, y - p.h);
        }
        let mut cv = Canvas::new(500, 50);
        let mut g = garage::Garage::new();
        g.seat(&games::Pet::from(&games::Flags::of(["--species", "bunny", "--palette", "peach"].map(str::to_string).into_iter())).stand("happy", 1, 0, false, false));
        for car in 0..4 {
            for k in 0..8 {
                let on = cars::Setup { car, tyre: 0, paint: k % 7, engine: k == 7, springs: k == 7 };
                g.draw(&mut all, &garage::Stance::still(on), 32.0 + 62.0 * k as f64, 85.0 + 56.0 * car as f64, 0.0, 0.0, k % 2 == 0, 0.0);
            }
        }
        for (k, (engine, springs)) in [(false, false), (true, false), (false, true), (true, true)].into_iter().enumerate() {
            let mut st = garage::Stance::still(cars::Setup { car: k, tyre: k, paint: 0, engine, springs });
            st.a = 0.4;
            g.draw(&mut cv, &st, 32.0 + 62.0 * k as f64, 25.0, 0.0, 0.0, true, 0.0);
        }
        garage::blit(&mut all, &cv, 0, 290);
        let mut s = sign::Sign::default();
        let k = kept::Kept::read("1 1234", 1, kept::Have::read("all"));
        let parts = [Slot::Car, Slot::Tyre, Slot::Paint, Slot::Engine, Slot::Springs].map(|p| (p, p != Slot::Engine)).into_iter().filter(|p| k.choice(p.0)).collect();
        s.paint(&sign::Says { metres: 1234, bananas: 3, coins: 12, parts, mute: Some(false), ..Default::default() }, None, &draw::Scene::new());
        garage::blit(&mut all, s.cv.as_ref().unwrap(), 260, 310);
        save("parts", &all, 0xdfe6ea, 3);
    }

    /// A long look at the track: `BLIP_LOOK=seed,stretch` picks where.
    #[test]
    #[ignore]
    fn scene() {
        let at = std::env::var("BLIP_LOOK").unwrap_or("1,0".into());
        let mut at = at.split(',').map(|v| v.parse::<u32>().unwrap());
        let (seed, n) = (at.next().unwrap() as u64, at.next().unwrap());
        let t = track::Track::new(seed, (n..n + 2).map(|n| driver::stretch(seed, n)).collect());
        let mut s = draw::Scene::new();
        s.garage.seat(&games::Pet::from(&games::Flags::of(["--species", "blip", "--palette", "gold"].map(str::to_string).into_iter())).stand("happy", 1, 0, false, false));
        println!("{:?} then {:?}: {:?}", t.legs[0].biome, t.legs[1].biome, t.legs[0].pieces.iter().map(|p| p.kind).collect::<Vec<_>>());
        let mut sheet = Canvas::new(640, 3 * 116);
        for i in 0..3 {
            let first = std::env::var("BLIP_X").ok().and_then(|x| x.parse().ok()).unwrap_or(180.0);
            let mut x = t.start() + first + 600.0 * i as f64;
            if let Ok(k) = std::env::var("BLIP_KIND") {
                let mut at = t.legs.iter().flat_map(|l| &l.pieces).filter(|p| format!("{:?}", p.kind) == k);
                x = at.nth(i).map_or(x, |p| p.parts.first().map_or(p.x0, |q| q.0) - 30.0);
            }
            let mut sim = sim::Sim::new((i % 4, i % 3), x, &t);
            for _ in 0..900 { sim.step(&t, false) }
            let mut cv = Canvas::new(640, 112);
            let v = draw::View { track: &t, sim: &sim, cam: x as i32 - 180, now: 3.0 + i as f64, grown: 1.0, picked: &Default::default(), bits: &Default::default(), car: true, pet: true, lean: 0.0, bob: 0.0, glow: 0.0 };
            s.draw(&mut cv, &v);
            garage::blit(&mut sheet, &cv, 0, 116 * i as i32);
        }
        save(&format!("scene{n}{}", std::env::var("BLIP_KIND").unwrap_or_default()), &sheet, if n % 2 == 0 { 0xf4f5f7 } else { 0x2b2f3a }, 3);
    }
}
