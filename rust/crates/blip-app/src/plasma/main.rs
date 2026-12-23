//! Plasma: a second add-on game for Blip, downloaded only by people who get it in the shop.
//! A chamber of light opens on the taskbar; the pet runs over, hops into the slingshot floating in
//! it and curls up. Hold and pull back: it charges up. Let go and it's off like a bolt of plasma,
//! leaving a trail, off the walls and into the portal. Level after level, each harder; stop
//! whenever you like (right-click, or the little x) and go on from there next time. Drag the
//! chamber by its top edge to put it somewhere else, on any screen.
//!
//! The way in is never straight. A few dots show how the shot starts, the rest is yours to work
//! out; whatever the level, there's a way (`levels`, checked by `world::solve`).
//!
//! Getting in pays 1 coin; more bounces, the first try and harder levels pay more
//! (`levels::tricks`, `blip_core::games`), celebrated like Hoops' trick shots (`games::fx`).
//!
//!     blip-plasma --species bunny --palette peach --stage adult --wear party --coins-left 20
//!                 --coins-hour 40 --at X,Y --keep 7.2
//!
//! Prints a line of JSON for every single coin, {"coin":1}; {"keep":"7.2"} whenever it has got
//! further (level 7, 2 tries so far), which Blip hands back the next time; and one when it ends:
//! {"score":N,"shots":M,"x":X,"y":Y} (N: the last level done; where the pet is).
//! For tests: `--auto` plays by itself, `--miss N` misses the first N tries of every level,
//! `--weak` lets go too early on those, `--way N` takes the Nth easiest way in, `--level N` starts
//! there, `--shots N` stops after N shots, `--idle` just sits there, `--mouse "2,45,115,1;3,20,140,0"`
//! moves a pretend mouse: at 2 s it's at cell 45,115 with the button down, and so on.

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

mod draw;
mod levels;
mod world;

use std::time::{Duration, Instant};

use blip_core::games::{Purse, Reward};
use blip_pet::body::{Geo, Rect};
use blip_pet::pixfont::text_width;
use blip_pet::sprites::GH;
use blip_ui::Canvas;
use draw::{Held, Stage, CYAN, DIM};
use games::fx::{self, color, fill, mix, text, Show};
use games::{pay, say, Flags, Pet};
use overlay::Overlay;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;
use world::{trace, Bolt, Ev, Level, FLOOR, H, LEFT, RIGHT, TOP, W};

pub fn log(msg: &str) {
    games::log("plasma", msg);
}

/// from the first pull to a full charge
const CHARGE: f64 = 1.05;
/// how fast it flies, in cells a second: barely charged, and fully
const SLOW: f64 = 520.0;
const FAST: f64 = 2600.0;
/// it stands still this long at every bounce, so you feel it hit
const HIT: f64 = 0.040;
/// how far the pet is pulled back at most
const PULL: f64 = 22.0;
/// closer than this to the slingshot, the mouse isn't aiming yet (or doesn't want to any more)
const AIM: f64 = 6.0;
/// a shot charged less than this is a slip of the hand
const LEAST: f64 = 0.12;
const OPEN: f64 = 0.42;
const HOP: f64 = 0.55;
const WIPE: f64 = 0.5;
const BACK: f64 = 0.62;
/// into the portal: held for a moment, then the bang
const GULP: f64 = 0.17;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// the pet's on its way to the chamber
    Coming,
    /// up and into the slingshot
    Hopping,
    Ready,
    Charging,
    Flying,
    /// into the portal
    Gulped,
    /// the coins fly
    Won,
    /// it didn't make it: dropping, then back into the slingshot
    Lost,
    /// the next level comes in
    Wiping,
    /// the chamber is carried somewhere else
    Moving,
    /// stopping: down and out
    Leaving,
}

struct Game {
    pet: Pet,
    size: f64,
    work: Rect,
    geo: Geo,
    s: f64,
    /// screen pixels a cell, and the chamber's place
    p: i32,
    at: (i32, i32),
    win: Overlay,
    pet_win: Overlay,
    cv: Canvas,
    stage: Stage,
    /// the last level's picture, while the next one wipes over it
    before: Option<Canvas>,
    phase: Phase,
    /// when this phase began
    since: f64,
    t0: Instant,
    last: f64,
    /// last time something was going on
    lively: f64,

    n: u32,
    level: Level,
    /// shots taken at this level
    tries: u32,
    shots: u32,
    cleared: u32,

    /// aiming: which way it'll go, how far the mouse is from the slingshot
    aim: f64,
    reach: f64,
    charge: f64,
    full_at: f64,
    bolt: Bolt,
    speed: f64,
    hold: f64,
    spin: f64,
    /// a ball that dropped: where, and how it got there
    fell: (f64, f64, bool),
    /// the way it flew, and whether it was only partly charged
    flown: Vec<(f64, f64)>,
    weak: bool,
    /// the last miss' path, faint, to learn from
    ghost: Vec<(f64, f64)>,
    show: Option<Show>,
    /// the screen lights up
    flash: (f64, u32),

    purse: Purse,
    paid: u64,
    shown: u64,
    /// the counter's place, and the x's
    counter: (f64, f64),
    close: (i32, i32),
    grab: (f64, f64),

    // ---- the pet outside
    /// the cell it hops out from when the game stops
    exit: (f64, f64),
    px: f64,
    dir: i32,
    frame: u32,
    next_frame: f64,
    done: bool,

    // ---- tests
    auto: bool,
    idle: bool,
    miss: u32,
    early: bool,
    way: usize,
    max_shots: Option<u32>,
    /// the auto player's hand: where the mouse would be
    hand: Option<(f64, f64)>,
    /// and where it'll aim (degrees), and whether to let go too early
    plan: (f64, bool),
    /// a scripted mouse: when, where (cells of the chamber's first place) and the button
    script: Vec<(f64, f64, f64, bool)>,
    first_at: (i32, i32),
}

impl Game {
    fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    fn new(el: &ActiveEventLoop, f: &Flags) -> Option<Game> {
        let at = f.point("at").unwrap_or((800.0, 800.0));
        let (work, scale) = platform::work_area_at(at.0, at.1);
        // how far it had got: "level.tries"
        let mut keep = f.text("keep").unwrap_or("").split('.').map(|x| x.parse::<u32>().unwrap_or(0));
        let n = f.count("level").map(|n| n as u32).or(keep.next()).unwrap_or(1).clamp(1, 9999);
        let tries = if f.has("level") { 0 } else { keep.next().unwrap_or(0) };
        let level = levels::level(n);
        let win = Overlay::new(el, 10, 10, 0, 0, true)?;
        let pet_win = Overlay::new(el, 10, 10, 0, 0, true)?;
        let geo = Geo::new(scale);
        let mut g = Game {
            pet: Pet::from(f),
            size: f.size(),
            work,
            s: geo.s,
            geo,
            p: 1,
            at: (0, 0),
            win,
            pet_win,
            cv: Canvas::new(W, H),
            stage: Stage::new(&level),
            before: None,
            phase: Phase::Coming,
            since: 0.0,
            t0: Instant::now(),
            last: 0.0,
            lively: 0.0,
            bolt: Bolt::new(&level, 0.0, 0),
            n,
            level,
            tries,
            shots: 0,
            cleared: 0,
            aim: 0.0,
            reach: 0.0,
            charge: 0.0,
            full_at: 0.0,
            speed: 0.0,
            hold: 0.0,
            spin: 0.0,
            fell: (0.0, 0.0, false),
            flown: vec![],
            weak: false,
            ghost: vec![],
            show: None,
            flash: (-9.0, 0),
            purse: f.purse(),
            paid: 0,
            shown: 0,
            counter: (270.0, 9.0),
            close: (W - 12, 8),
            grab: (0.0, 0.0),
            exit: (0.0, 0.0),
            px: at.0.clamp(work.left + 20.0, work.right - 20.0),
            dir: 1,
            frame: 0,
            next_frame: 0.0,
            done: false,
            auto: f.has("auto"),
            idle: f.has("idle"),
            miss: f.count("miss").unwrap_or(0) as u32,
            early: f.has("weak"),
            way: f.count("way").unwrap_or(1).max(1) as usize - 1,
            max_shots: f.count("shots").map(|n| n as u32),
            hand: None,
            plan: (0.0, false),
            script: f.text("mouse").unwrap_or("").split(';').filter_map(|s| {
                let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                (v.len() == 4).then(|| (v[0], v[1], v[2], v[3] > 0.0))
            }).collect(),
            first_at: (0, 0),
        };
        g.fit(work, scale);
        g.at = ((work.left + work.right) as i32 / 2 - W * g.p / 2, work.bottom as i32 - H * g.p);
        g.first_at = g.at;
        log(&format!("level {n}, try {}, {} px a cell", tries + 1, g.p));
        Some(g)
    }

    /// The chamber's size on this screen: with the pet's, but never most of the screen.
    fn fit(&mut self, work: Rect, scale: f64) {
        self.work = work;
        self.geo = Geo::new((scale.max(1.0) * self.size).max(0.5));
        self.s = self.geo.s;
        let most = (0.72 * (work.right - work.left) / W as f64).min(0.86 * (work.bottom - work.top) / H as f64);
        self.p = self.geo.p.min(most as i32).max(2);
    }

    /// A cell of the chamber, on the screen.
    fn on_screen(&self, x: f64, y: f64) -> (f64, f64) {
        (self.at.0 as f64 + x * self.p as f64, self.at.1 as f64 + y * self.p as f64)
    }

    /// The mouse on the screen, and whether its button is down.
    fn cursor(&self) -> ((f64, f64), bool) {
        let Some(i) = self.script.iter().rposition(|s| s.0 <= self.last) else {
            return (platform::cursor(), self.script.is_empty() && platform::left_button_down());
        };
        // (tests: on its way from one point of the script to the next)
        let (a, b) = (self.script[i], *self.script.get(i + 1).unwrap_or(&self.script[i]));
        let k = if b.0 > a.0 { ((self.last - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
        let p = self.p as f64;
        ((self.first_at.0 as f64 + (a.1 + (b.1 - a.1) * k) * p, self.first_at.1 as f64 + (a.2 + (b.2 - a.2) * k) * p), a.3)
    }

    /// The mouse (or the auto player's hand), in cells.
    fn mouse(&self) -> (f64, f64) {
        if let Some(h) = self.hand {
            return h;
        }
        let (x, y) = self.cursor().0;
        ((x - self.at.0 as f64) / self.p as f64, (y - self.at.1 as f64) / self.p as f64)
    }

    fn go(&mut self, phase: Phase, now: f64) {
        self.phase = phase;
        self.since = now;
        self.lively = now;
    }

    /// Bounces a shot with this much charge has energy for.
    fn energy(&self, charge: f64) -> u32 {
        world::charged(charge, self.level.energy)
    }

    fn dir(&self) -> (f64, f64) {
        (self.aim.cos(), -self.aim.sin())
    }

    /// Where the pet is held.
    fn held(&self) -> (f64, f64) {
        let (d, (sx, sy)) = (self.dir(), self.level.sling);
        let pull = if self.phase == Phase::Charging && self.reach >= AIM { self.reach.min(10.0 + (PULL - 10.0) * self.charge) } else { 0.0 };
        (sx - d.0 * pull, sy - d.1 * pull)
    }

    /// Tell Blip how far we are.
    fn keep(&self) {
        say(&format!("{{\"keep\":\"{}.{}\"}}", self.n, self.tries));
    }

    // ------------------------------------------------ the loop
    fn tick(&mut self) {
        let now = self.now();
        let dt = (now - self.last).clamp(0.0, 0.05);
        let was = self.cursor().1;
        self.last = now;
        if !self.script.is_empty() && !was && self.cursor().1 {
            self.press(self.win.id());
        }
        let t = now - self.since;
        self.stage.pass(dt);
        match self.phase {
            Phase::Coming => {
                let goal = self.stand_x();
                let v = 900.0 * self.s * dt;
                let d = goal - self.px;
                if d != 0.0 {
                    self.dir = if d < 0.0 { -1 } else { 1 };
                }
                self.px = if d.abs() <= v { goal } else { self.px + v * d.signum() };
                if self.px == goal && t > OPEN {
                    self.go(Phase::Hopping, now);
                }
            }
            Phase::Hopping => {
                if t >= HOP {
                    self.arrive(now);
                }
            }
            Phase::Ready => {
                if self.max_shots.is_some_and(|n| self.shots >= n) {
                    self.stop(now);
                } else if self.auto && !self.idle && t > 0.5 {
                    self.plan = self.target();
                    self.charge = 0.0;
                    self.go(Phase::Charging, now);
                }
            }
            Phase::Charging => self.charging(now, dt),
            Phase::Flying => self.flying(now, dt),
            Phase::Gulped => {
                if t >= GULP {
                    self.won(now);
                }
            }
            Phase::Won => {
                if self.show.as_ref().map_or(true, |s| s.over(now)) {
                    self.next(now);
                }
            }
            Phase::Lost => {
                if t >= BACK {
                    self.arrive(now);
                }
            }
            Phase::Wiping => {
                if t >= WIPE {
                    self.before = None;
                    self.title(now);
                    self.arrive(now);
                }
            }
            Phase::Moving => {
                let ((mx, my), down) = self.cursor();
                self.at = ((mx - self.grab.0) as i32, (my - self.grab.1) as i32);
                if !down {
                    self.put_down(mx, my, now);
                }
            }
            Phase::Leaving => {
                if t >= HOP.max(OPEN) {
                    self.done = true;
                }
            }
        }
        self.shown = self.paid - self.show.as_ref().map_or(0, |s| s.coins - s.arrived(now));
        if now >= self.next_frame {
            self.frame = self.frame.wrapping_add(1);
            self.next_frame = now + if self.phase == Phase::Coming { 0.06 } else { 0.25 };
        }
        self.draw(now);
        self.draw_pet(now);
    }

    /// How soon there's something new to see.
    fn wait(&self, now: f64) -> f64 {
        match self.phase {
            Phase::Ready if !self.stage.busy() && now - self.since > 0.4 => {
                if now - self.lively > 20.0 { 0.1 } else { 0.05 }
            }
            _ => 1.0 / 60.0,
        }
    }

    /// The pet's in the slingshot.
    fn arrive(&mut self, now: f64) {
        let (x, y) = self.level.sling;
        self.stage.ring(x, y, 20.0, 0.35, CYAN);
        self.stage.burn((x, y), (x, y), 13.0, 0.75, 0);
        if self.shots == 0 && self.phase == Phase::Hopping {
            self.title(now);
        }
        self.go(Phase::Ready, now);
    }

    /// The level's number, for a moment.
    fn title(&mut self, _now: f64) {
        let c = if self.n >= levels::EXPERT { color(5) } else if self.n >= levels::HARD { color(3) } else { 0xffffff };
        self.stage.pop(W as f64 / 2.0, 100.0, format!("LEVEL {}", self.n), c);
        if self.n == levels::HARD || self.n == levels::EXPERT {
            let (what, times) = if self.n == levels::HARD { ("HARD LEVELS PAY", 2) } else { ("EXPERT LEVELS PAY", 3) };
            self.stage.pop(W as f64 / 2.0, 112.0, format!("{what} x{times}"), color(times));
        }
    }

    fn charging(&mut self, now: f64, dt: f64) {
        if self.auto {
            self.move_hand(now);
        }
        let (mx, my) = self.mouse();
        let (sx, sy) = self.level.sling;
        self.reach = (mx - sx).hypot(my - sy);
        if self.reach >= AIM {
            // (pulled back this way, it goes that way)
            self.aim = (my - sy).atan2(sx - mx);
            let was = self.charge;
            self.charge = (self.charge + dt / CHARGE).min(1.0);
            let (x, y) = self.held();
            let pips = self.energy(self.charge);
            if pips > self.energy(was) {
                // one more bounce in it
                let full = self.charge >= 1.0;
                self.stage.ring(x, y, if full { 30.0 } else { 19.0 }, if full { 0.4 } else { 0.28 }, if full { 0xffffff } else { CYAN });
                if full {
                    self.full_at = now;
                    self.stage.shake(1.6);
                }
            }
            if self.stage.rng.f() < 0.35 + 0.65 * self.charge {
                let c = if self.stage.rng.f() < 0.5 { CYAN } else { 0xffffff };
                self.stage.gather(x, y, c);
            }
            let hum = 0.86 + 0.14 * (now * (18.0 + 30.0 * self.charge)).sin();
            self.stage.burn((x, y), (x, y), 9.0 + 7.0 * self.charge, (0.3 + 0.55 * self.charge) * hum, 0);
            if self.charge >= 1.0 {
                // it can hardly be held
                self.stage.shake(0.55);
                if self.stage.rng.f() < 0.4 {
                    let a = self.stage.rng.range(0.0, std::f64::consts::TAU);
                    self.stage.arc((x + a.cos() * 7.0, y + a.sin() * 7.0), (x + a.cos() * 19.0, y + a.sin() * 19.0), 0.8, 0);
                }
            }
        }
        let down = if self.auto { !self.let_go() } else { self.cursor().1 };
        if !down {
            if self.reach < AIM || self.charge < LEAST {
                // changed your mind
                self.charge = 0.0;
                self.go(Phase::Ready, now);
            } else {
                self.fire(now);
            }
        }
    }

    fn fire(&mut self, now: f64) {
        let from = self.held();
        let (sx, sy) = self.level.sling;
        self.tries += 1;
        self.shots += 1;
        self.keep();
        self.weak = self.charge < 1.0;
        self.bolt = Bolt::new(&self.level, self.aim, self.energy(self.charge));
        self.speed = SLOW + (FAST - SLOW) * self.charge * self.charge;
        self.flown = vec![(sx, sy)];
        self.hold = 0.0;
        self.stage.burn(from, (sx, sy), 7.0, 1.0, 0);
        self.stage.ring(sx, sy, 14.0 + 22.0 * self.charge, 0.3, 0xffffff);
        let d = self.dir();
        self.stage.spray(sx, sy, (8.0 + 22.0 * self.charge) as u32, Some((-d.0, -d.1)), 90.0 + 130.0 * self.charge, CYAN);
        self.stage.shake(1.0 + 2.2 * self.charge);
        if !self.weak {
            self.flash = (now, CYAN);
        }
        log(&format!("shot {} at level {} (try {}): {:.1} deg, charge {:.2}", self.shots, self.n, self.tries, self.aim.to_degrees(), self.charge));
        self.go(Phase::Flying, now);
    }

    /// The colour of its trail: hotter with every bounce, like the multipliers.
    fn hue(&self) -> u8 {
        if self.bolt.bounces == 0 { 0 } else { (self.bolt.bounces + 1).min(6) as u8 }
    }

    fn flying(&mut self, now: f64, mut dt: f64) {
        self.spin += dt * 26.0;
        while dt > 0.0 {
            if self.hold > 0.0 {
                // just hit something
                let d = self.hold.min(dt);
                self.hold -= d;
                dt -= d;
                continue;
            }
            let from = (self.bolt.x, self.bolt.y);
            let hue = self.hue();
            let (d, e) = self.bolt.fly(&self.level, self.speed * dt);
            let to = (self.bolt.x, self.bolt.y);
            self.stage.burn(from, to, 7.5, 0.5, hue);
            self.stage.burn(from, to, 3.6, 1.0, hue);
            dt -= d / self.speed;
            let Some(e) = e else { break };
            self.flown.push(to);
            match e {
                Ev::Bounce { at, n } => {
                    let c = color(self.hue() as u64);
                    self.hold = HIT;
                    self.stage.spray(at.0, at.1, 16, Some(n), 190.0, c);
                    self.stage.ring(at.0, at.1, 15.0, 0.25, c);
                    self.stage.shake(1.7);
                    // the wall lights up along where it was hit
                    let along = (-n.1 * 13.0, n.0 * 13.0);
                    self.stage.burn((at.0 - along.0, at.1 - along.1), (at.0 + along.0, at.1 + along.1), 3.2, 0.9, self.hue());
                    if self.bolt.bounces >= 2 {
                        // what it would be worth now
                        let b = self.bolt.bounces.min(5);
                        self.stage.pop(at.0 + n.0 * 12.0, at.1 + n.1 * 12.0, format!("x{b}"), color(b as u64));
                    }
                }
                Ev::In => {
                    self.stage.shake(1.0);
                    self.go(Phase::Gulped, now);
                    return;
                }
                Ev::Fizzle { at, n, void } => {
                    self.lost(at, n, void, now);
                    return;
                }
            }
        }
        // sparks fall off it as it goes
        if self.stage.rng.f() < 0.7 {
            let (x, y, c) = (self.bolt.x, self.bolt.y, color(self.hue() as u64));
            self.stage.spray(x, y, 1, None, 40.0, c);
        }
    }

    fn lost(&mut self, at: (f64, f64), n: (f64, f64), void: bool, now: f64) {
        self.ghost = std::mem::take(&mut self.flown);
        self.fell = (self.bolt.x, self.bolt.y, void);
        if void {
            self.stage.ring(at.0, at.1, 18.0, 0.4, 0xff2f5e);
            self.stage.burn(at, at, 13.0, 0.9, 7);
            self.stage.spray(at.0, at.1, 14, Some(n), 90.0, 0xff2f5e);
        } else {
            self.stage.ring(at.0, at.1, 11.0, 0.3, DIM);
            self.stage.spray(at.0, at.1, 12, Some(n), 100.0, DIM);
            // it had no bounces left: say so if holding on longer would have helped
            if self.weak {
                self.stage.pop(self.bolt.x, self.bolt.y - 10.0, "HOLD LONGER!".into(), CYAN);
            }
        }
        log(&format!("missed after {} bounces{}", self.bolt.bounces, if void { ", into a void" } else { "" }));
        self.go(Phase::Lost, now);
    }

    /// In!
    fn won(&mut self, now: f64) {
        let reward = Reward::of(&levels::tricks(self.n, self.bolt.bounces, self.tries));
        let coins = pay(&mut self.purse, reward.times);
        self.paid += coins;
        let big = reward.times as f64;
        let (x, y) = self.level.portal;
        let c = color(reward.times);
        self.stage.quiet();
        // everything it flew through lights up gold
        let path = std::mem::take(&mut self.flown);
        for w in path.windows(2) {
            self.stage.burn(w[0], w[1], 6.0, 0.72, 3);
        }
        self.stage.burn((x, y), (x, y), 26.0 + 5.0 * big, 1.0, 3);
        self.stage.spray(x, y, 30 + 14 * reward.times as u32, None, 150.0 + 26.0 * big, c);
        self.stage.spray(x, y, 20, None, 110.0, 0xffd23f);
        self.stage.ring(x, y, 40.0 + 16.0 * big, 0.5, c);
        self.stage.ring(x, y, 26.0 + 9.0 * big, 0.38, 0xffffff);
        self.stage.shake(2.5 + 0.7 * big);
        self.flash = (now, c);
        let counter = if coins > 0 { self.counter } else { (x, y) };
        self.show = Some(Show { t0: now, at: (x, y), counter, times: reward.times, name: reward.name(), coins, s: 0.42 });
        self.cleared = self.n;
        log(&format!("level {} done: {} bounces, try {}: {:?} x{} (+{coins}, {} in all)", self.n, self.bolt.bounces, self.tries, reward.name(), reward.times, self.paid));
        // (on to the next one, whatever happens now)
        self.n += 1;
        self.tries = 0;
        self.keep();
        self.go(Phase::Won, now);
    }

    fn next(&mut self, now: f64) {
        self.show = None;
        self.ghost.clear();
        // the old level as it was, with nothing going on in it
        let mut old = Canvas::new(W, H);
        self.stage.paint_back(&mut old, 0.0, now);
        self.before = Some(old);
        let t = Instant::now();
        self.level = levels::level(self.n);
        log(&format!("level {} ready in {} ms", self.n, t.elapsed().as_millis()));
        self.stage.set(&self.level);
        self.aim = 0.0;
        self.charge = 0.0;
        self.go(Phase::Wiping, self.now());
    }

    /// Stop the game: the pet hops out and the chamber folds up.
    fn stop(&mut self, now: f64) {
        match self.phase {
            Phase::Leaving => {}
            Phase::Coming => self.done = true,
            _ => {
                if self.phase == Phase::Moving {
                    self.put_down(self.at.0 as f64 + self.grab.0, self.at.1 as f64 + self.grab.1, now);
                }
                // from wherever it is
                self.exit = match self.phase {
                    Phase::Flying => (self.bolt.x, self.bolt.y),
                    Phase::Lost => (self.fell.0, self.fell.1),
                    Phase::Gulped | Phase::Won => self.level.portal,
                    _ => self.held(),
                };
                self.charge = 0.0;
                self.show = None;
                self.go(Phase::Leaving, now);
            }
        }
    }

    /// Where the pet stands to hop in, and where it lands: on the taskbar, a bit to the right.
    fn stand_x(&self) -> f64 {
        let from = if self.phase == Phase::Leaving { self.exit.0 } else { self.level.sling.0 };
        let (x, _) = self.on_screen(from + 22.0, 0.0);
        x.clamp(self.work.left + 30.0 * self.s, self.work.right - 30.0 * self.s)
    }

    /// The chamber was let go of here: stay, all of it on that screen.
    fn put_down(&mut self, mx: f64, my: f64, now: f64) {
        let (work, scale) = platform::work_area_at(mx, my);
        let (gx, gy, p) = (self.grab.0 / self.p as f64, self.grab.1 / self.p as f64, self.p);
        self.fit(work, scale);
        if self.p != p {
            self.at = ((mx - gx * self.p as f64) as i32, (my - gy * self.p as f64) as i32);
        }
        let (w, h) = (W * self.p, H * self.p);
        self.at.0 = self.at.0.clamp(work.left as i32, (work.right as i32 - w).max(work.left as i32));
        self.at.1 = self.at.1.clamp(work.top as i32, (work.bottom as i32 - h).max(work.top as i32));
        log(&format!("put down at {},{}", self.at.0, self.at.1));
        self.go(Phase::Ready, now);
    }

    fn press(&mut self, id: WindowId) {
        if id != self.win.id() {
            return;
        }
        let now = self.now();
        let (x, y) = self.mouse();
        self.lively = now;
        if (x - self.close.0 as f64 - 2.5).abs() < 7.0 && y < TOP - 1.0 {
            self.stop(now);
            return;
        }
        match self.phase {
            Phase::Ready if y < TOP - 1.0 => {
                let (mx, my) = self.cursor().0;
                self.grab = (mx - self.at.0 as f64, my - self.at.1 as f64);
                self.go(Phase::Moving, now);
            }
            // (anywhere near the slingshot will do)
            Phase::Ready if (x - self.level.sling.0).hypot(y - self.level.sling.1) < 34.0 => {
                self.charge = 0.0;
                self.reach = 0.0;
                self.go(Phase::Charging, now);
            }
            // seen enough: on with the next one
            Phase::Won if now - self.since > 0.7 => self.next(now),
            _ => {}
        }
    }

    // ------------------------------------------------ the auto player
    /// Where to aim for this try: a way in, or just past it when it has to miss.
    fn target(&self) -> (f64, bool) {
        let mut ways = world::solve(&self.level, 0.1);
        ways.sort_by(|a, b| b.room.total_cmp(&a.room));
        let a = ways.get(self.way.min(ways.len().saturating_sub(1))).map_or(0.0, |w| w.angle);
        if self.tries < self.miss {
            if self.early {
                return (a, true);
            }
            // the nearest angle that doesn't get in
            let off = (1..60).map(|i| a + i as f64 * 1.5).find(|a| !trace(&self.level, a.to_radians(), self.level.energy).went_in);
            return (off.unwrap_or(a), false);
        }
        (a, false)
    }

    /// The auto player's hand: pulls back, swings round to the angle and holds it there.
    fn move_hand(&mut self, now: f64) {
        let deg = self.plan.0;
        let k = ((now - self.since) / 0.55).min(1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let a = (deg + 34.0 * (1.0 - k)).to_radians();
        let d = 8.0 + 42.0 * k;
        let (sx, sy) = self.level.sling;
        self.hand = Some((sx - a.cos() * d, sy + a.sin() * d));
    }

    fn let_go(&self) -> bool {
        if self.plan.1 { self.charge >= 0.34 && self.last - self.since > 0.56 } else { self.charge >= 1.0 && self.last - self.full_at > 0.35 }
    }

    // ------------------------------------------------ drawing
    fn draw(&mut self, now: f64) {
        let t = now - self.since;
        let mut cv = std::mem::replace(&mut self.cv, Canvas::new(1, 1));
        let charging = self.phase == Phase::Charging;
        self.stage.paint_back(&mut cv, if charging { self.charge } else { 0.0 }, now);
        // the portal: wide awake while something's coming, and shut once it's been fed
        let (open, glow) = match self.phase {
            Phase::Flying => (1.0, 0.45),
            Phase::Charging => (1.0, 0.35 * self.charge),
            Phase::Gulped => (1.0 + 0.25 * (t / GULP), 1.0),
            Phase::Won => ((1.0 - (t - 0.1) / 0.3).clamp(0.0, 1.0), 1.0),
            Phase::Wiping => (((t - WIPE * 0.6) / 0.2).clamp(0.0, 1.0), 0.0),
            _ => (1.0, 0.0),
        };
        draw::portal(&mut cv, &self.level, now, open, glow);
        self.draw_paths(&mut cv, now);
        self.stage.paint_heat(&mut cv);
        self.draw_sling(&mut cv, now);
        self.draw_ball(&mut cv, now);
        self.stage.paint_bits(&mut cv);
        self.stage.paint_shake(&mut cv);
        // a wink of light over everything
        let k = 1.0 - (now - self.flash.0) / 0.22;
        if (0.0..=1.0).contains(&k) {
            fill(&mut cv, LEFT as i32, TOP as i32, RIGHT as i32, FLOOR as i32, self.flash.1, (70.0 * k * k) as u32);
        }
        if self.shots == 0 && self.n <= 2 && matches!(self.phase, Phase::Ready | Phase::Charging) {
            let what: &[&str] = if !charging { &["PULL BACK AND HOLD", "THEN LET GO"] } else if self.charge >= 1.0 { &["LET GO!"] } else { &["HOLD ON..."] };
            let (x, y) = self.level.sling;
            for (i, what) in what.iter().enumerate() {
                text(&mut cv, (x as i32 - text_width(what, 1) / 2).max(9), y as i32 + 30 + i as i32 * 10, what, 1, if charging { CYAN } else { 0xd6d2ff }, 235);
            }
        }
        if self.phase == Phase::Wiping {
            self.draw_wipe(&mut cv, t);
        }
        self.draw_top(&mut cv, now);
        if let Some(s) = &self.show {
            s.draw_flash(&mut cv, 0.0, 0.0, 1, now);
            if s.times > 1 {
                // clear of the portal
                let y = if s.at.1 > 95.0 { 58 } else { 132 };
                s.draw_banner(&mut cv, W / 2, y, 1, now);
            }
            s.draw_coins(&mut cv, 0.0, 0.0, 2, now);
        }
        // it unfolds from a line, and folds up again
        let k = match self.phase {
            Phase::Coming => t / OPEN,
            Phase::Leaving => 1.0 - (t - (HOP - 0.2)) / OPEN,
            _ => 1.0,
        };
        if k < 1.0 {
            fold(&mut cv, k.max(0.0));
        }
        self.win.present_cells(&cv, self.p, self.at.0, self.at.1);
        games::film::shot("a-stage", Some(&cv), self.at.0, self.at.1, self.p);
        shot::canvas("plasma", &cv);
        self.cv = cv;
    }

    /// The start of the way this shot would take, and faintly how the last one went.
    fn draw_paths(&self, cv: &mut Canvas, now: f64) {
        if matches!(self.phase, Phase::Ready | Phase::Charging) && !self.ghost.is_empty() {
            draw::dots(cv, &self.ghost, 14.0, 1e9, 5.0, |_| (0x8f86e8, 80));
        }
        if self.phase != Phase::Charging || self.reach < AIM {
            return;
        }
        let p = trace(&self.level, self.aim, self.level.energy);
        // as far as the first bounce and a little on; one more on the first levels, and after
        // every few misses, so nobody stays stuck
        let bounces = 1 + (self.n <= 3) as usize + (self.tries / 4) as usize;
        let mut len: f64 = p.pts.windows(2).take(bounces).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
        if p.pts.len() > bounces + 1 {
            len += 34.0;
        }
        // (it reaches out as it charges)
        let len = len * (0.45 + 0.55 * (self.charge * 2.5).min(1.0));
        let c = mix(CYAN, 0xffffff, 0.35 + 0.5 * self.charge);
        draw::dots(cv, &p.pts, 15.0 + (now * 26.0) % 6.0, len, 6.0, |k| (c, (235.0 * (1.0 - k * k * 0.85)) as u32));
    }

    fn draw_sling(&self, cv: &mut Canvas, now: f64) {
        let t = now - self.since;
        if self.phase == Phase::Wiping && t < WIPE * 0.3 {
            return;
        }
        let loaded = matches!(self.phase, Phase::Ready | Phase::Charging | Phase::Moving);
        // the band snaps forward after a shot and trembles
        let ball = if loaded {
            self.held()
        } else {
            let k = if self.phase == Phase::Flying { (-t * 9.0).exp() * (t * 60.0).cos() * 9.0 } else { 0.0 };
            let (d, (x, y)) = (self.dir(), self.level.sling);
            (x + d.0 * k, y + d.1 * k)
        };
        draw::sling(cv, &self.level, &Held { ball, dir: self.dir(), charge: if self.phase == Phase::Charging { self.charge } else { 0.0 }, loaded }, now);
    }

    fn draw_ball(&mut self, cv: &mut Canvas, now: f64) {
        let t = now - self.since;
        let (sx, sy) = self.level.sling;
        match self.phase {
            Phase::Ready | Phase::Moving => {
                let dip = if self.phase == Phase::Ready && t < 0.5 { (-t * 8.0).exp() * (t * 28.0).sin() * 3.0 } else { 0.0 };
                let g = self.pet.ball(0.0, if self.phase == Phase::Ready && t < 0.1 { 0.2 } else { 0.0 });
                // the mouse is over it: it's ready when you are
                let (mx, my) = self.mouse();
                if self.phase == Phase::Ready && (mx - sx).hypot(my - sy) < 34.0 {
                    draw::charge_ring(cv, sx, sy, self.level.energy, 0.0, now);
                }
                draw::ball(cv, &g, sx, sy + dip, 1.0, 0.0);
            }
            Phase::Charging => {
                let (mut x, mut y) = self.held();
                if self.charge > 0.5 {
                    let j = (self.charge - 0.5) * 1.6;
                    x += self.stage.rng.range(-j, j);
                    y += self.stage.rng.range(-j, j);
                }
                self.spin -= 0.02 + 0.3 * self.charge;
                draw::charge_ring(cv, x, y, self.level.energy, self.charge, now);
                let g = self.pet.ball(self.spin, 0.0);
                let pulse = if self.charge >= 1.0 { 0.25 + 0.2 * (now * 24.0).sin() } else { 0.22 * self.charge };
                draw::ball(cv, &g, x, y, 1.0, pulse);
            }
            Phase::Flying => {
                let g = self.pet.ball(self.spin, if self.hold > 0.0 { 0.25 } else { 0.0 });
                draw::ball(cv, &g, self.bolt.x, self.bolt.y, 1.0, if self.hold > 0.0 { 0.8 } else { 0.5 });
            }
            Phase::Gulped => {
                // round and into it
                let k = (t / GULP).min(1.0);
                let (px, py) = self.level.portal;
                let (dx, dy) = (self.bolt.x - px, self.bolt.y - py);
                let (r, a) = (dx.hypot(dy) * (1.0 - k), dy.atan2(dx) + k * 4.0);
                let g = self.pet.ball(self.spin + k * 9.0, 0.0);
                draw::ball(cv, &g, px + a.cos() * r, py + a.sin() * r, 1.0 - k * 0.85, 0.5);
            }
            Phase::Lost => {
                // it drops, shrinks away into a spark, and pops back up in the slingshot
                let (x, y, void) = self.fell;
                let k = t / (BACK * 0.62);
                if k < 1.0 {
                    let drop = if void { 0.0 } else { 260.0 * t * t };
                    let y = (y + drop).min(FLOOR - 7.0);
                    let size = if void { 1.0 - k * 1.6 } else { 1.0 - ((k - 0.55) / 0.45).max(0.0) };
                    let g = self.pet.ball(self.spin + t * 5.0, 0.0);
                    draw::ball(cv, &g, x, y, size, 0.0);
                } else {
                    let k = (t - BACK * 0.62) / (BACK * 0.38);
                    let g = self.pet.ball(k * 4.0, 0.0);
                    draw::ball(cv, &g, sx, sy, k, 0.6 * (1.0 - k));
                }
            }
            Phase::Wiping => {
                let k = (t - WIPE * 0.55) / (WIPE * 0.45);
                if k > 0.0 {
                    let g = self.pet.ball(k * 4.0, 0.0);
                    draw::ball(cv, &g, sx, sy, k, 0.6 * (1.0 - k));
                }
            }
            _ => {}
        }
    }

    /// A line of light goes across, and the next level is behind it.
    fn draw_wipe(&self, cv: &mut Canvas, t: f64) {
        let Some(old) = &self.before else { return };
        let k = (t / (WIPE * 0.7)).min(1.0);
        let edge = LEFT + (RIGHT - LEFT) * k * k * (3.0 - 2.0 * k);
        for y in TOP as i32..FLOOR as i32 {
            let row = (y * W) as usize;
            let from = (edge as i32).clamp(LEFT as i32, RIGHT as i32) as usize;
            cv.px[row + from..row + RIGHT as usize].copy_from_slice(&old.px[row + from..row + RIGHT as usize]);
        }
        if k < 1.0 {
            for (d, a) in [(0, 255), (1, 200), (-1, 200), (2, 110), (-2, 110), (3, 50), (-3, 50), (4, 25), (-4, 25)] {
                let x = edge as i32 + d;
                if x >= LEFT as i32 && x < RIGHT as i32 {
                    fill(cv, x, TOP as i32, x + 1, FLOOR as i32, if d == 0 { 0xffffff } else { CYAN }, a);
                }
            }
        }
    }

    /// The top edge: level and try on the left, coins and a small x on the right.
    fn draw_top(&mut self, cv: &mut Canvas, now: f64) {
        let y = 5;
        // (while the coins fly it's still the level that was just done)
        let n = if self.phase == Phase::Won { self.n - 1 } else { self.n };
        let c = if n >= levels::EXPERT { color(5) } else if n >= levels::HARD { color(3) } else { 0xffffff };
        let level = format!("LEVEL {n}");
        text(cv, 9, y, &level, 1, c, 255);
        if self.phase != Phase::Won {
            let shooting = matches!(self.phase, Phase::Flying | Phase::Gulped | Phase::Lost);
            text(cv, 9 + text_width(&level, 1) + 9, y, &format!("TRY {}", (self.tries + !shooting as u32).max(1)), 1, DIM, 255);
        }
        self.close = (W - 13, y);
        text(cv, self.close.0, y, "x", 1, DIM, 255);
        let mut x = self.close.0 - 9;
        if let Some(m) = self.purse.more_in(blip_core::now()) {
            // this hour's coins are used up
            let what = format!("MORE IN {m} MIN");
            x -= text_width(&what, 1);
            text(cv, x, y, &what, 1, DIM, 255);
            x -= 9;
        }
        let count = self.shown.to_string();
        x -= text_width(&count, 1);
        let bump = self.show.as_ref().is_some_and(|s| s.bump(now));
        if self.paid > 0 && self.shown > 0 {
            text(cv, x, y, &count, 1, if bump { 0xffd23f } else { 0xffffff }, 255);
        }
        self.counter = (x as f64 - 6.0, y as f64 + 3.0);
        if self.paid > 0 && self.shown > 0 {
            fx::coin(cv, x - 6, y + 4 - bump as i32 * 2, 1, 0.0);
        }
    }

    /// The pet outside the chamber: running over, hopping in, hopping out.
    fn draw_pet(&mut self, now: f64) {
        let t = now - self.since;
        let p = self.geo.p;
        let pf = p as f64;
        let ground = self.work.bottom;
        let inside = if self.phase == Phase::Leaving { self.exit } else { self.level.sling };
        let inside = self.on_screen(inside.0, inside.1);
        let r = 7.5 * pf;
        let (g, x, bottom) = match self.phase {
            Phase::Coming => (self.pet.stand("happy", self.dir, self.frame, self.frame % 2 == 0, false), self.px, ground),
            Phase::Hopping | Phase::Leaving => {
                let k = (t / HOP).min(1.0);
                let inward = self.phase == Phase::Hopping;
                let (a, b) = if inward { ((self.px, ground - r), inside) } else { (inside, (self.stand_x(), ground - r)) };
                if !inward {
                    self.px = b.0;
                }
                let x = a.0 + (b.0 - a.0) * k;
                let y = a.1 + (b.1 - a.1) * k - 4.0 * k * (1.0 - k) * (60.0 * self.s + 0.12 * (a.1 - b.1).abs());
                // it curls up on the way in, and uncurls on the way out
                if if inward { k > 0.5 } else { k < 0.4 } {
                    (self.pet.ball(k * 7.0, 0.0), x, y + 8.0 * pf)
                } else {
                    (self.pet.stand("happy", if b.0 < a.0 { -1 } else { 1 }, self.frame, k > 0.95, false), x, y + r)
                }
            }
            _ => {
                self.pet_win.hide();
                games::film::shot("pet", None, 0, 0, 1);
                return;
            }
        };
        let mut cv = Canvas::new(32 * p, GH * p);
        cv.sprite(&g, 0, 0, p);
        let (x, y) = ((x - 16.0 * pf) as i32, (bottom - GH as f64 * pf) as i32);
        self.pet_win.present(&cv, x, y);
        games::film::shot("pet", Some(&cv), x, y, 1);
    }

    fn window_size(&self, id: WindowId) -> Option<winit::dpi::PhysicalSize<u32>> {
        [&self.win, &self.pet_win].into_iter().find(|o| o.id() == id).map(|o| winit::dpi::PhysicalSize::new(o.w.max(1) as u32, o.h.max(1) as u32))
    }
}

/// Only the middle of the picture, `k` of its height, between two bright lines.
fn fold(cv: &mut Canvas, k: f64) {
    // first a line grows sideways, then it opens up
    let (wide, high) = ((k / 0.35).min(1.0), ((k - 0.3) / 0.7).max(0.0));
    let ease = |k: f64| 1.0 - (1.0 - k) * (1.0 - k);
    let (hw, hh) = ((ease(wide) * W as f64 / 2.0) as i32, (ease(high) * H as f64 / 2.0) as i32);
    let (mx, my) = (W / 2, H / 2);
    for y in 0..H {
        for x in 0..W {
            let i = (y * W + x) as usize;
            let (dx, dy) = ((x - mx).abs(), (y - my).abs());
            if k <= 0.0 || dx > hw || dy > hh + 1 {
                cv.px[i] = 0;
            } else if dy >= hh - 1 && cv.px[i] != 0 {
                cv.px[i] = 0xff00_0000 | mix(CYAN, 0xffffff, 0.6);
            }
        }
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
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                g.press(id);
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
                    say(&format!("{{\"score\":{},\"shots\":{},\"x\":{:.0},\"y\":{:.0}}}", g.cleared, g.shots, g.px, g.work.bottom - 2.0));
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
