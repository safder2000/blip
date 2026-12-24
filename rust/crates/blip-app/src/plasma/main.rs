//! Plasma: a second add-on game for Blip, downloaded only by people who get it in the shop.
//! A slingshot stands on the taskbar, a portal opens somewhere on the screen and walls come in from
//! its edges. The pet runs over, hops in and curls up. Hold and pull back: it charges up. Let go and
//! it's off across the whole screen like a bolt of plasma, leaving a trail, off the edges and the
//! walls and into the portal. Level after level, each harder; stop whenever you like (right-click,
//! or the little x) and go on from there next time. After a miss it's back in the slingshot at once.
//!
//! The game is played on the desktop itself: only its own things are drawn, everything else shows
//! and can be clicked as always. With more than one screen it can use all of them (the bolt flies
//! from one to the next), and there's a box to play in instead: a window of its own. Both are in the
//! little menu by the score, and so is the game's own sound switch. Drag the slingshot by its post to put it on the other side or another
//! screen, the box by its top edge.
//!
//! The way in is never straight. A few dots show how the shot starts, the rest is yours to work
//! out; whatever the level and the screen, there's a way (`levels`, checked by `world::solve`).
//!
//! Getting in pays 1 coin; more bounces, the first try and harder levels pay more
//! (`levels::tricks`, `blip_core::games`), celebrated like Hoops' trick shots (`games::fx`). A shot sounds like a little tune (`tunes`), if
//! Blip's sound is on (`games::sound`).
//!
//!     blip-plasma --species bunny --palette peach --stage adult --wear party --coins-left 20
//!                 --coins-hour 40 --at X,Y --keep "7.2 b1.0" --have plasma-lime,plasma-wood --sound 60
//!
//! Prints a line of JSON for every single coin, {"coin":1}; {"keep":"7.2 b1.0"} whenever it has got
//! further or is played another way (`kept`), which Blip hands back the next time; and one when it
//! ends: {"score":N,"shots":M,"x":X,"y":Y} (N: the last level done; where the pet is).
//! For tests: `--auto` plays by itself, `--miss N` misses the first N tries of every level,
//! `--have all` is everything from the shop, `--glow 2 --portal 1 --sling 1` what's on of it,
//! `--weak` lets go too early on those, `--way N` takes the Nth easiest way in, `--level N` starts
//! there, `--shots N` stops after N shots, `--idle` just sits there, `--runs` runs back after every
//! miss it can, `--mouse "2,45,115,1;3,20,140,0"` moves a pretend mouse: at 2 s it's at cell 45,115
//! with the button down, and so on. `--screens "0,0,1920,1080,1,48;1920,0,1920,1080,1,48|9:0,0,..."`
//! are made-up screens (`place::made_up`), and other ones from the 9th second.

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
mod kept;
mod levels;
mod looks;
mod place;
mod tunes;
mod world;

use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use blip_core::games::{Purse, Reward};
use blip_core::parts::Slot;
use blip_pet::body::Geo;
use blip_pet::pixfont::text_width;
use blip_pet::sprites::GH;
use blip_ui::Canvas;
use draw::{Held, Stage, CYAN, DIM};
use games::fx::{self, color, fill, mix, text, Show, OUT};
use games::sound::Sound;
use games::{pay, say, Flags, Pet};
use kept::Kept;
use overlay::Overlay;
use place::Place;
use platform::Screen;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;
use world::{trace, Bolt, Court, Ev, Level, FLOOR, GROUND, H, LEFT, RIGHT, TOP, W};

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
/// a new level: a line of light goes over the box; on the desktop its walls come in
const WIPE: f64 = 0.5;
/// a miss: it's seen at the wall for a moment, vanishes, and is in the slingshot this much later
const SEEN: f64 = 0.16;
const SNAP: f64 = 0.10;
/// how often it runs back instead, when nothing's in its way (never twice in a row)
const RUNS: f64 = 1.0 / 6.0;
/// a press this near to the slingshot's middle pulls it (cells)
const REACH: f64 = 16.0;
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
    /// it didn't make it
    Lost,
    /// vanished: it'll pop up in the slingshot
    Back,
    /// once in a while: down to the ground, to run back from there
    Dropping,
    /// the next level comes in
    Wiping,
    /// the slingshot (or the box) is carried somewhere else
    Moving,
    /// stopping: down and out
    Leaving,
}

struct Game {
    pet: Pet,
    sound: Sound,
    size: f64,
    /// the screens there are, when they were last looked at, and made-up ones for tests
    screens: Vec<Screen>,
    looked: f64,
    fakes: Vec<(f64, Vec<Screen>)>,
    /// what it's played on: the screens (or the box), and where the cells are
    place: Place,
    kept: Kept,
    geo: Geo,
    s: f64,
    /// on the desktop: a window over each screen that never catches a click, small ones where the
    /// slingshot can be pressed, for the score and for the slingshot on its way elsewhere
    panes: Vec<Overlay>,
    hit: Overlay,
    label: Overlay,
    carry: Overlay,
    /// the box
    win: Overlay,
    menu: Overlay,
    pet_win: Overlay,
    hit_cv: Canvas,
    label_cv: Canvas,
    /// what the label says now
    says: String,
    label_at: (i32, i32),
    cv: Canvas,
    stage: Stage,
    /// the box as it was, while the next level wipes over it, and when it opened
    before: Option<Canvas>,
    opened: f64,
    phase: Phase,
    /// when this phase began
    since: f64,
    t0: Instant,
    last: f64,
    /// last time something was going on
    lively: f64,

    n: u32,
    level: Level,
    /// the next one, being made
    coming: Option<(u32, JoinHandle<Level>)>,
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
    /// a ball that missed: where, and whether a void has it
    fell: (f64, f64, bool),
    /// how fast it drops, and how often it has bounced
    drop: (f64, u32),
    ran: bool,
    runs: bool,
    /// when and where it vanished, and when it popped up
    gone: (f64, (f64, f64)),
    popped: f64,
    /// it's in the slingshot while a level comes in
    seated: bool,
    /// the way it flew
    flown: Vec<(f64, f64)>,
    /// the last miss' path, faint, to learn from
    ghost: Vec<(f64, f64)>,
    show: Option<Show>,
    /// the box lights up
    flash: (f64, u32),

    purse: Purse,
    paid: u64,
    shown: u64,
    /// the counter's place (cells), and on the screen the x and the menu's button
    counter: (f64, f64),
    close: Area,
    gear: Area,
    /// the menu's rows, when it's open, and a change that waits for the shot to be over
    rows: Vec<(Area, Choice)>,
    change: Option<Choice>,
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
    /// a scripted mouse: when, where (cells of the first place) and the button
    script: Vec<(f64, f64, f64, bool)>,
    first: ((i32, i32), i32),
}

/// The windows' names in a film.
const PANES: [&str; 6] = ["a-stage", "a-stage2", "a-stage3", "a-stage4", "a-stage5", "a-stage6"];

/// Part of the screen: x0, y0, x1, y1.
type Area = (i32, i32, i32, i32);

/// how far apart the menu's little pictures are
const SIGN: i32 = 14;

fn within(a: &Area, x: f64, y: f64) -> bool {
    x >= a.0 as f64 && x < a.2 as f64 && y >= a.1 as f64 && y < a.3 as f64
}

/// The menu's switches.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Choice {
    InBox,
    AllScreens,
    Sound,
    /// what it looks like: one of the things bought for it
    Look(Slot),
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
        let mut kept = Kept::read(f.text("keep").unwrap_or(""));
        kept.bought(f.text("have").unwrap_or(""));
        for (name, on, most) in [("glow", &mut kept.looks.glow, looks::GLOWS), ("portal", &mut kept.looks.portal, looks::PORTALS), ("sling", &mut kept.looks.sling, looks::SLINGS)] {
            if let Some(n) = f.count(name) {
                *on = (n as usize).min(most - 1);
            }
        }
        if let Some(n) = f.count("level") {
            *kept.level() = ((n as u32).clamp(1, 9999), 0);
        }
        let (n, tries) = *kept.level();
        // (all of this is set up for real in `lay_out`)
        let court = Court::chamber();
        let level = levels::level(1, &court);
        let home = screens[place::nearest(&screens, at.0, at.1)];
        let small = |clicks: bool| Overlay::new(el, 10, 10, home.work.left as i32, home.work.top as i32, clicks);
        let mut g = Game {
            pet: Pet::from(f),
            sound: Sound::new(f, kept.mute),
            size: f.size(),
            looked: 0.0,
            fakes,
            kept,
            geo: Geo::new(1.0),
            s: 1.0,
            panes: vec![],
            hit: small(true)?,
            label: small(true)?,
            carry: small(true)?,
            win: small(true)?,
            menu: small(true)?,
            pet_win: small(true)?,
            hit_cv: Canvas::new(1, 1),
            label_cv: Canvas::new(1, 1),
            says: String::new(),
            label_at: (0, 0),
            cv: Canvas::new(W, H),
            stage: Stage::new(&court, &level, kept.looks.glow),
            place: Place { court, home, p: 1, at: (0, 0) },
            before: None,
            opened: 0.0,
            phase: Phase::Coming,
            since: 0.0,
            t0: Instant::now(),
            last: 0.0,
            lively: 0.0,
            bolt: Bolt::new(&level, 0.0, 0),
            n,
            level,
            coming: None,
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
            drop: (0.0, 0),
            ran: false,
            runs: f.has("runs"),
            gone: (-9.0, (0.0, 0.0)),
            popped: -9.0,
            seated: false,
            flown: vec![],
            ghost: vec![],
            show: None,
            flash: (-9.0, 0),
            purse: f.purse(),
            paid: 0,
            shown: 0,
            counter: (270.0, 9.0),
            close: (0, 0, 0, 0),
            gear: (0, 0, 0, 0),
            rows: vec![],
            change: None,
            grab: (0.0, 0.0),
            exit: (0.0, 0.0),
            px: at.0.clamp(home.work.left + 20.0, home.work.right - 20.0),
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
            first: ((0, 0), 1),
            screens,
        };
        g.lay_out(place::nearest(&g.screens, at.0, at.1), false, 0.0);
        g.first = (g.place.at, g.place.p);
        log(&format!("level {n}, try {}, {} px a cell, {} of {} screens{}", tries + 1, g.place.p, g.place.court.screens, g.screens.len(), if g.kept.in_box { ", in the box" } else { "" }));
        Some(g)
    }

    fn boxed(&self) -> bool {
        self.place.court.boxed
    }

    /// Set up the game on this screen (index into `screens`), with the slingshot on its right side
    /// if `flip`: the level is laid out for it, and its walls come in.
    fn lay_out(&mut self, home: usize, flip: bool, now: f64) {
        let s = self.screens[home.min(self.screens.len() - 1)];
        self.geo = Geo::new((s.scale.max(1.0) * self.size).max(0.5));
        self.s = self.geo.s;
        let w = s.work;
        self.place = if self.kept.in_box {
            // as big as the pet's pixels make it, but never most of the screen
            let most = (0.72 * (w.right - w.left) / W as f64).min(0.86 * (w.bottom - w.top) / H as f64);
            let p = self.geo.p.min(most as i32).max(2);
            Place { court: Court::chamber(), home: s, p, at: ((w.left + w.right) as i32 / 2 - W * p / 2, w.bottom as i32 - H * p) }
        } else {
            place::place(&self.screens, home, self.geo.p, flip, self.kept.all_screens)
        };
        let t = Instant::now();
        self.level = levels::level(self.n, &self.place.court);
        let (cw, ch) = self.place.court.size();
        self.cv = Canvas::new(cw, ch);
        self.stage = Stage::new(&self.place.court, &self.level, self.kept.looks.glow);
        self.coming = None;
        self.ghost.clear();
        self.before = None;
        self.opened = now;
        self.aim = if flip { std::f64::consts::PI } else { 0.0 };
        self.says.clear();
        self.draw_hit();
        log(&format!("laid out on {}x{} cells at {},{} in {} ms", cw, ch, self.place.at.0, self.place.at.1, t.elapsed().as_millis()));
        for (i, o) in self.panes.iter_mut().enumerate() {
            if self.place.court.boxed || i >= self.place.court.rooms.len() {
                o.hide();
                games::film::shot(PANES[i.min(5)], None, 0, 0, 1);
            }
        }
        if self.place.court.boxed {
            self.hit.hide();
            self.label.hide();
            games::film::shot("label", None, 0, 0, 1);
        } else {
            self.win.hide();
        }
    }

    /// How many windows it needs over the screens (made by [`Runner`]).
    fn panes_wanted(&self) -> usize {
        if self.boxed() { 0 } else { self.place.court.rooms.len() }
    }

    /// Laid out again: the pet's in the slingshot when it's ready (or popping up in it).
    fn settle(&mut self, seated: bool, now: f64) {
        self.show = None;
        self.charge = 0.0;
        self.seated = seated;
        self.rows.clear();
        self.go(Phase::Wiping, now);
    }

    /// A screen was added, taken away or changed, or its taskbar was: lay the game out again if it
    /// makes a difference to it. A shot in the air doesn't count then.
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
        // the slingshot's (or the box') own screen, or the nearest one if it's gone
        let (x, y) = if self.boxed() { self.on_screen(W as f64 / 2.0, H as f64 / 2.0) } else { self.on_screen(self.level.sling.0, self.level.sling.1) };
        let home = place::nearest(&self.screens, x, y);
        let same = if self.boxed() {
            self.screens[home] == self.place.home
        } else {
            let new = place::place(&self.screens, home, Geo::new((self.screens[home].scale.max(1.0) * self.size).max(0.5)).p, self.place.court.flip, self.kept.all_screens);
            (&new.court, new.at, new.p) == (&self.place.court, self.place.at, self.place.p)
        };
        self.says.clear();
        if same {
            return;
        }
        log(&format!("the screens changed: {} now", self.screens.len()));
        match self.phase {
            Phase::Leaving => {
                self.done = true;
                return;
            }
            Phase::Gulped => self.won(now),
            Phase::Flying => {
                self.tries = self.tries.saturating_sub(1);
                self.keep();
            }
            _ => {}
        }
        self.lay_out(home, self.place.court.flip, now);
        self.px = self.px.clamp(self.place.home.work.left + 20.0, self.place.home.work.right - 20.0);
        self.settle(false, now);
    }

    /// A cell on the screen.
    fn on_screen(&self, x: f64, y: f64) -> (f64, f64) {
        let p = &self.place;
        (p.at.0 as f64 + x * p.p as f64, p.at.1 as f64 + y * p.p as f64)
    }

    /// And the other way round.
    fn cell(&self, x: f64, y: f64) -> (f64, f64) {
        let p = &self.place;
        ((x - p.at.0 as f64) / p.p as f64, (y - p.at.1 as f64) / p.p as f64)
    }

    /// The mouse on the screen, and whether its button is down.
    fn cursor(&self) -> ((f64, f64), bool) {
        let Some(i) = self.script.iter().rposition(|s| s.0 <= self.last) else {
            return (platform::cursor(), self.script.is_empty() && platform::left_button_down());
        };
        // (tests: on its way from one point of the script to the next)
        let (a, b) = (self.script[i], *self.script.get(i + 1).unwrap_or(&self.script[i]));
        let k = if b.0 > a.0 { ((self.last - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
        let ((x, y), p) = (self.first.0, self.first.1 as f64);
        ((x as f64 + (a.1 + (b.1 - a.1) * k) * p, y as f64 + (a.2 + (b.2 - a.2) * k) * p), a.3)
    }

    /// The mouse (or the auto player's hand), in cells.
    fn mouse(&self) -> (f64, f64) {
        if let Some(h) = self.hand {
            return h;
        }
        let (x, y) = self.cursor().0;
        self.cell(x, y)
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
    fn keep(&mut self) {
        *self.kept.level() = (self.n, self.tries);
        say(&format!("{{\"keep\":\"{}\"}}", self.kept.line()));
    }

    // ------------------------------------------------ the loop
    fn tick(&mut self) {
        let now = self.now();
        let dt = (now - self.last).clamp(0.0, 0.05);
        let was = self.cursor().1;
        self.last = now;
        if !self.script.is_empty() && !was && self.cursor().1 {
            let (x, y) = self.cursor().0;
            self.touch(x, y);
        }
        self.look_at_screens(now);
        if self.phase == Phase::Ready {
            if let Some(c) = self.change.take() {
                self.switch(c, now);
            }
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
                if t >= SEEN {
                    let (x, y, void) = self.fell;
                    let run = !void && self.may_run((x, y)) && (self.runs || (!self.ran && self.stage.rng.f() < RUNS));
                    self.ran = run;
                    if run {
                        self.drop = (0.0, 0);
                        self.go(Phase::Dropping, now);
                    } else {
                        self.vanish((x, y), now);
                    }
                }
            }
            Phase::Back => {
                if t >= SNAP {
                    self.arrive(now);
                    self.popped = now;
                }
            }
            Phase::Dropping => self.dropping(now, dt),
            Phase::Wiping => {
                if t >= if self.boxed() { WIPE } else { draw::COMES } {
                    self.before = None;
                    self.title(now);
                    self.arrive(now);
                    if !std::mem::take(&mut self.seated) {
                        self.popped = now;
                    }
                }
            }
            Phase::Moving => {
                let ((mx, my), down) = self.cursor();
                if self.boxed() {
                    self.place.at = ((mx - self.grab.0) as i32, (my - self.grab.1) as i32);
                }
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
        let shown = self.paid - self.show.as_ref().map_or(0, |s| s.coins - s.arrived(now));
        if std::mem::replace(&mut self.shown, shown) < shown && self.show.is_some() {
            self.sound.play("coin", &tunes::coin());
        }
        if self.phase != Phase::Charging {
            tunes::hum_stops(&mut self.sound);
        }
        if now >= self.next_frame {
            self.frame = self.frame.wrapping_add(1);
            self.next_frame = now + if self.phase == Phase::Coming { 0.06 } else { 0.25 };
        }
        if !self.rows.is_empty() && platform::any_button_down() && self.script.is_empty() {
            // a press anywhere else closes the menu
            let (x, y) = platform::cursor();
            if !within(&self.gear, x, y) && !self.menu.contains(x, y, 0) {
                self.rows.clear();
            }
        }
        self.draw(now);
        self.draw_pet(now);
        self.draw_menu();
    }

    /// Nothing between here and the slingshot, down and along the ground?
    fn may_run(&self, at: (f64, f64)) -> bool {
        let c = &self.place.court;
        let (home, r) = (c.rooms[0], self.level.r);
        !c.boxed && home.has(at.0, at.1) && {
            let floor = home.floor - r;
            let clear = |x: f64, y: f64| self.level.blocks.iter().all(|b| b.distance(x, y) >= r - 0.5);
            let (from, to) = (at.0.min(self.level.sling.0) as i32, at.0.max(self.level.sling.0) as i32);
            (at.1 as i32..floor as i32).step_by(4).all(|y| clear(at.0, y as f64)) && (from..to).step_by(4).all(|x| clear(x as f64, floor))
        }
    }

    /// Down, a bounce or two, and it's on its feet.
    fn dropping(&mut self, now: f64, dt: f64) {
        let floor = self.place.court.rooms[0].floor - self.level.r;
        self.drop.0 += 900.0 * dt;
        self.fell.1 += self.drop.0 * dt;
        self.spin += dt * 9.0;
        if self.fell.1 >= floor {
            self.fell.1 = floor;
            self.drop = (-0.42 * self.drop.0, self.drop.1 + 1);
            if self.drop.1 >= 3 || self.drop.0 > -40.0 {
                self.px = self.on_screen(self.fell.0, 0.0).0;
                self.go(Phase::Coming, now);
            }
        }
    }

    /// Gone in a puff: it'll be in the slingshot in no time.
    fn vanish(&mut self, at: (f64, f64), now: f64) {
        self.gone = (now, at);
        self.go(Phase::Back, now);
    }

    /// How soon there's something new to see.
    fn wait(&self, now: f64) -> f64 {
        match self.phase {
            Phase::Ready if !self.stage.busy() && now - self.since > fx::POOF && self.rows.is_empty() => {
                if now - self.lively > 20.0 { 0.1 } else { 0.05 }
            }
            _ => 1.0 / 60.0,
        }
    }

    /// The pet's in the slingshot.
    fn arrive(&mut self, now: f64) {
        let (x, y) = self.level.sling;
        if matches!(self.phase, Phase::Hopping | Phase::Wiping) {
            self.stage.ring(x, y, 20.0, 0.35, self.light(now));
            self.stage.burn((x, y), (x, y), 13.0, 0.75, 0);
        }
        if self.shots == 0 && self.phase == Phase::Hopping {
            self.title(now);
        }
        self.go(Phase::Ready, now);
    }

    /// The level's number, for a moment.
    fn title(&mut self, _now: f64) {
        let c = if self.n >= levels::EXPERT { color(5) } else if self.n >= levels::HARD { color(3) } else { 0xffffff };
        // (over the slingshot; in the box in the middle)
        let (x, y) = if self.boxed() { (W as f64 / 2.0, 100.0) } else { (self.level.sling.0, self.level.sling.1 - 24.0) };
        self.stage.pop(x, y, format!("LEVEL {}", self.n), c);
        if self.n == levels::HARD || self.n == levels::EXPERT {
            let (what, times) = if self.n == levels::HARD { ("HARD LEVELS PAY", 2) } else { ("EXPERT LEVELS PAY", 3) };
            self.stage.pop(x, y - 12.0, format!("{what} x{times}"), color(times));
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
            if self.charge >= 1.0 && was < 1.0 {
                self.full_at = now;
            }
            tunes::hum(&mut self.sound, self.charge, if self.charge >= 1.0 { now - self.full_at } else { 0.0 });
            if pips > self.energy(was) {
                self.sound.play("loaded", &tunes::loaded(pips));
                // one more bounce in it
                let full = self.charge >= 1.0;
                self.stage.ring(x, y, if full { 30.0 } else { 19.0 }, if full { 0.4 } else { 0.28 }, if full { 0xffffff } else { self.light(now) });
                if full {
                    self.stage.shake(1.6);
                }
            }
            if self.stage.rng.f() < 0.35 + 0.65 * self.charge {
                let c = if self.stage.rng.f() < 0.5 { self.light(now) } else { 0xffffff };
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
        let weak = self.charge < 1.0;
        self.bolt = Bolt::new(&self.level, self.aim, self.energy(self.charge));
        // (a big screen is crossed as fast as a small one)
        self.speed = (SLOW + (FAST - SLOW) * self.charge * self.charge) * self.place.court.unit.max(1.0);
        self.flown = vec![(sx, sy)];
        self.hold = 0.0;
        self.stage.burn(from, (sx, sy), 7.0, 1.0, 0);
        self.stage.ring(sx, sy, 14.0 + 22.0 * self.charge, 0.3, 0xffffff);
        let d = self.dir();
        self.stage.spray(sx, sy, (8.0 + 22.0 * self.charge) as u32, Some((-d.0, -d.1)), 90.0 + 130.0 * self.charge, self.light(now));
        self.stage.shake(1.0 + 2.2 * self.charge);
        tunes::hum_stops(&mut self.sound);
        self.sound.play("zap", &tunes::zap(self.charge));
        if !weak {
            self.flash = (now, self.light(now));
        }
        log(&format!("shot {} at level {} (try {}): {:.1} deg, charge {:.2}", self.shots, self.n, self.tries, self.aim.to_degrees(), self.charge));
        self.go(Phase::Flying, now);
    }

    /// The colour of its trail: hotter with every bounce, like the multipliers.
    fn hue(&self) -> u8 {
        if self.bolt.bounces == 0 { 0 } else { (self.bolt.bounces + 1).min(6) as u8 }
    }

    /// The colour of the bolt and its trail. The usual one takes on the multipliers' colours; one from
    /// the shop stays as it is (the walls and the sparks at a bounce still show how many it's been).
    fn trail(&self, now: f64) -> u8 {
        if self.kept.looks.glow == 0 { self.hue() } else { draw::OWN + ((now * 9.0) as i64).rem_euclid(8) as u8 }
    }

    /// The plasma's colour, for everything else that's lit by it.
    fn light(&self, now: f64) -> u32 {
        looks::glow(self.kept.looks.glow, if self.kept.looks.glow == 5 { now * 0.3 } else { 0.0 }).main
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
            let hue = self.trail(now);
            let (d, e) = self.bolt.fly(&self.level, self.speed * dt);
            let to = (self.bolt.x, self.bolt.y);
            self.stage.burn(from, to, 7.5, 0.5, hue);
            self.stage.burn(from, to, 3.6, 1.0, hue);
            dt -= d / self.speed;
            let Some(e) = e else { break };
            self.flown.push(to);
            match e {
                Ev::Bounce { at, n, .. } => {
                    self.hold = HIT;
                    self.sound.play("bounce", &tunes::bounce(self.bolt.bounces));
                    // each a little stronger than the last, and none as big as the portal
                    let k = ((self.bolt.bounces - 1) as f64 / 4.0).min(1.0);
                    self.stage.bounce(&self.level, at, n, to, (self.bolt.dx, self.bolt.dy), k, self.hue());
                    if self.bolt.bounces >= 2 {
                        // what it would be worth now, clear of the corner it makes (it floats up)
                        let b = self.bolt.bounces.min(5);
                        let off = if n.1 > 0.5 { 36.0 } else { 26.0 };
                        let (x, y) = (at.0 + n.0 * off, at.1 + n.1 * off + 6.0 * n.0.abs());
                        self.stage.pop(x, y.max(self.level.room.top + 14.0), format!("x{b}"), color(b as u64));
                    }
                }
                Ev::In => {
                    self.stage.shake(1.0);
                    self.sound.play("swallow", &tunes::swallow());
                    self.go(Phase::Gulped, now);
                    return;
                }
                Ev::Fizzle { at, n, void } => {
                    self.lost(at, n, void, now);
                    return;
                }
            }
        }
        // sparks fall off it as it goes (not right where it turned: the corner stays clean)
        let (x, y, c) = (self.bolt.x, self.bolt.y, if self.kept.looks.glow == 0 { color(self.hue() as u64) } else { self.light(now * 4.0) });
        let off = self.flown.last().map_or(0.0, |t| (x - t.0).hypot(y - t.1));
        if off > 14.0 && self.stage.rng.f() < 0.7 {
            self.stage.spray(x, y, 1, None, 40.0, c);
        }
    }

    fn lost(&mut self, at: (f64, f64), n: (f64, f64), void: bool, now: f64) {
        self.ghost = std::mem::take(&mut self.flown);
        self.fell = (self.bolt.x, self.bolt.y, void);
        self.sound.play("fizzle", &tunes::fizzle(void));
        if void {
            self.stage.ring(at.0, at.1, 18.0, 0.4, 0xff2f5e);
            self.stage.burn(at, at, 13.0, 0.9, 7);
            self.stage.spray(at.0, at.1, 14, Some(n), 90.0, 0xff2f5e);
        } else {
            self.stage.ring(at.0, at.1, 11.0, 0.3, DIM);
            self.stage.spray(at.0, at.1, 12, Some(n), 100.0, DIM);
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
        self.sound.play("chord", &tunes::chord(reward.times));
        let (x, y) = self.level.portal;
        let c = color(reward.times);
        self.stage.quiet();
        // everything it flew through lights up gold (or in the plasma's own colour)
        let path = std::mem::take(&mut self.flown);
        let own = self.kept.looks.glow > 0;
        for (i, w) in path.windows(2).enumerate() {
            self.stage.burn(w[0], w[1], 6.0, 0.72, if own { draw::OWN + (i % 8) as u8 } else { 3 });
        }
        self.stage.burn((x, y), (x, y), 26.0 + 5.0 * big, 1.0, if own { self.trail(now) } else { 3 });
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
        let (n, court) = (self.n, self.place.court.clone());
        self.coming = Some((n, std::thread::spawn(move || levels::level(n, &court))));
        self.go(Phase::Won, now);
    }

    fn next(&mut self, now: f64) {
        self.show = None;
        self.ghost.clear();
        if self.boxed() {
            // the old level as it was, with nothing going on in it
            let mut old = Canvas::new(W, H);
            self.stage.paint_back(&mut old, 0.0, now);
            self.before = Some(old);
        }
        let t = Instant::now();
        let made = self.coming.take().filter(|c| c.0 == self.n).and_then(|c| c.1.join().ok());
        self.level = made.unwrap_or_else(|| levels::level(self.n, &self.place.court));
        log(&format!("level {} ready, waited {} ms for it", self.n, t.elapsed().as_millis()));
        self.stage.set(&self.place.court, &self.level);
        self.aim = if self.place.court.flip { std::f64::consts::PI } else { 0.0 };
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
                    let (x, y) = self.cursor().0;
                    self.put_down(x, y, now);
                }
                // from wherever it is
                self.exit = match self.phase {
                    Phase::Flying => (self.bolt.x, self.bolt.y),
                    Phase::Lost | Phase::Dropping => (self.fell.0, self.fell.1),
                    Phase::Back => self.gone.1,
                    Phase::Gulped | Phase::Won => self.level.portal,
                    _ => self.held(),
                };
                self.charge = 0.0;
                self.show = None;
                self.rows.clear();
                if !self.boxed() {
                    self.stage.clear();
                    // (it lands on the slingshot's own screen, wherever it was)
                    let home = self.place.court.rooms[0];
                    if !home.has(self.exit.0, self.exit.1) {
                        self.exit = self.level.sling;
                    }
                }
                self.go(Phase::Leaving, now);
            }
        }
    }

    /// Where the pet stands to hop in, and where it lands: on the taskbar, a bit to the side.
    fn stand_x(&self) -> f64 {
        let from = if self.phase == Phase::Leaving { self.exit.0 } else { self.level.sling.0 };
        let (x, _) = self.on_screen(from + if self.place.court.flip { -22.0 } else { 22.0 }, 0.0);
        let w = self.place.home.work;
        x.clamp(w.left + 30.0 * self.s, w.right - 30.0 * self.s)
    }

    /// The slingshot was let go of here: it stands on that screen now, on the nearer side of it.
    /// (The box stays right there, all of it on that screen.)
    fn put_down(&mut self, mx: f64, my: f64, now: f64) {
        let home = place::nearest(&self.screens, mx, my);
        let w = self.screens[home].work;
        if !self.boxed() {
            self.carry.hide();
            games::film::shot("carry", None, 0, 0, 1);
            self.lay_out(home, mx > (w.left + w.right) / 2.0, now);
            log(&format!("the slingshot's at {:?} now", self.on_screen(self.level.sling.0, self.level.sling.1)));
            self.settle(true, now);
            return;
        }
        let (at, p) = (self.place.at, self.place.p);
        let (gx, gy) = (self.grab.0 / p as f64, self.grab.1 / p as f64);
        if self.screens[home] != self.place.home {
            self.lay_out(home, false, now - 9.0);
        }
        self.place.at = if self.place.p != p { ((mx - gx * self.place.p as f64) as i32, (my - gy * self.place.p as f64) as i32) } else { at };
        let (bw, bh) = (W * self.place.p, H * self.place.p);
        self.place.at.0 = self.place.at.0.clamp(w.left as i32, (w.right as i32 - bw).max(w.left as i32));
        self.place.at.1 = self.place.at.1.clamp(w.top as i32, (w.bottom as i32 - bh).max(w.top as i32));
        log(&format!("put down at {},{}", self.place.at.0, self.place.at.1));
        self.go(Phase::Ready, now);
    }

    /// One of the menu's switches.
    fn switch(&mut self, c: Choice, now: f64) {
        (self.gone.0, self.popped) = (-9.0, -9.0);
        match c {
            Choice::InBox => {
                *self.kept.level() = (self.n, self.tries);
                self.kept.in_box = !self.kept.in_box;
                (self.n, self.tries) = *self.kept.level();
            }
            Choice::AllScreens => self.kept.all_screens = !self.kept.all_screens,
            Choice::Sound | Choice::Look(_) => {}
        }
        log(&format!("{c:?}: in the box {}, all screens {}", self.kept.in_box, self.kept.all_screens));
        self.keep();
        let (x, y) = self.on_screen(self.level.sling.0, self.level.sling.1);
        self.lay_out(place::nearest(&self.screens, x, y), self.place.court.flip, now);
        self.settle(false, now);
    }

    /// The game's own sound on or off. Whether there is any is up to Blip.
    fn switch_sound(&mut self) {
        if self.sound.blip_silent() {
            return;
        }
        self.kept.mute = !self.kept.mute;
        self.sound.mute(self.kept.mute);
        self.sound.play("switch", &tunes::bounce(3));
        log(&format!("sound {}", if self.kept.mute { "off" } else { "on" }));
        self.keep();
    }

    /// Another colour, portal or slingshot, of the ones that have been bought.
    fn put_on(&mut self, slot: Slot, n: usize) {
        if std::mem::replace(self.kept.look(slot), n) == n {
            return;
        }
        self.stage.glow(self.kept.looks.glow);
        self.sound.play("switch", &tunes::bounce(2));
        log(&format!("looks {:?}", self.kept.looks));
        self.keep();
    }

    /// The left button went down on one of the game's windows.
    fn press(&mut self, id: WindowId) {
        if [&self.win, &self.hit, &self.label, &self.menu, &self.pet_win].iter().any(|o| o.id() == id) {
            let (x, y) = platform::cursor();
            self.touch(x, y);
        }
    }

    fn touch(&mut self, mx: f64, my: f64) {
        let now = self.now();
        self.lively = now;
        if let Some((a, c)) = self.rows.iter().find(|r| within(&r.0, mx, my)) {
            if let Choice::Look(slot) = *c {
                // (it stays open: you see it change, and can try the next one)
                let q = 2.max(self.geo.p / 2);
                let hit = self.signs(a, slot, q).into_iter().find(|s| within(&s.0, mx, my));
                if let Some((_, n)) = hit {
                    self.put_on(slot, n);
                }
                return;
            }
            if *c == Choice::Sound {
                self.switch_sound(); // (no need to wait for anything)
            } else {
                self.change = Some(*c);
            }
            self.rows.clear();
            return;
        }
        if within(&self.gear, mx, my) {
            self.toggle_menu();
            return;
        }
        self.rows.clear();
        if within(&self.close, mx, my) {
            self.stop(now);
            return;
        }
        let (x, y) = self.cell(mx, my);
        let (sx, sy) = self.level.sling;
        let near = (x - sx).hypot(y - sy);
        match self.phase {
            Phase::Ready if self.boxed() && y < TOP - 1.0 => {
                self.grab = (mx - self.place.at.0 as f64, my - self.place.at.1 as f64);
                self.go(Phase::Moving, now);
            }
            // (in the box anywhere near the slingshot will do)
            Phase::Ready if near < if self.boxed() { 34.0 } else { REACH } => {
                self.charge = 0.0;
                self.reach = 0.0;
                self.go(Phase::Charging, now);
            }
            // by its post: carry it somewhere else
            Phase::Ready if !self.boxed() && y > sy && (x - sx).abs() < 12.0 => {
                self.grab = (x - sx, y - sy);
                self.stage.clear();
                self.ghost.clear();
                self.go(Phase::Moving, now);
            }
            // no need to wait for it: a press on the pet or the slingshot, and it's back
            Phase::Lost | Phase::Back => {
                self.gone = (now, (self.fell.0, self.fell.1));
                self.arrive(now);
                self.popped = now;
            }
            Phase::Dropping => self.vanish((self.fell.0, self.fell.1), now),
            Phase::Coming | Phase::Hopping => {
                let at = self.cell(self.px, self.place.home.work.bottom - 8.0 * self.geo.p as f64);
                self.vanish(at, now);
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
        let boxed = self.boxed();
        let mut cv = std::mem::replace(&mut self.cv, Canvas::new(1, 1));
        let charging = self.phase == Phase::Charging;
        self.stage.paint_back(&mut cv, if charging { self.charge } else { 0.0 }, now);
        // the portal: wide awake while something's coming, and shut once it's been fed
        let comes = if boxed { WIPE } else { draw::COMES };
        let (open, glow) = match self.phase {
            Phase::Flying => (1.0, 0.45),
            Phase::Charging => (1.0, 0.35 * self.charge),
            Phase::Gulped => (1.0 + 0.25 * (t / GULP), 1.0),
            Phase::Won => ((1.0 - (t - 0.1) / 0.3).clamp(0.0, 1.0), 1.0),
            Phase::Wiping => (((t - comes * 0.6) / 0.2).clamp(0.0, 1.0), 0.0),
            Phase::Moving if !boxed => ((1.0 - t / 0.2).max(0.0), 0.0),
            Phase::Leaving if !boxed => ((1.0 - t / 0.3).max(0.0), 0.0),
            Phase::Coming if !boxed && self.shots == 0 => (((now - 0.5) / 0.3).clamp(0.0, 1.0), 0.0),
            _ => (1.0, 0.0),
        };
        draw::portal(&mut cv, &self.place.court, &self.level, self.kept.looks.portal, now, open, glow);
        self.draw_paths(&mut cv, now);
        self.stage.paint_heat(&mut cv);
        self.stage.paint_bounces(&mut cv);
        self.draw_sling(&mut cv, now);
        self.draw_ball(&mut cv, now);
        // the puffs where it vanished and where it's popped up
        fx::poof(&mut cv, self.gone.1.0, self.gone.1.1, 1, now - self.gone.0);
        fx::poof(&mut cv, self.level.sling.0, self.level.sling.1, 1, now - self.popped);
        self.stage.paint_bits(&mut cv);
        if boxed {
            self.stage.paint_shake(&mut cv);
            // a wink of light over everything
            let k = 1.0 - (now - self.flash.0) / 0.22;
            if (0.0..=1.0).contains(&k) {
                fill(&mut cv, LEFT as i32, TOP as i32, RIGHT as i32, FLOOR as i32, self.flash.1, (70.0 * k * k) as u32);
            }
        }
        if boxed {
            if self.phase == Phase::Wiping {
                self.draw_wipe(&mut cv, t);
            }
            self.draw_top(&mut cv, now);
        } else {
            self.draw_label(now);
        }
        if let Some(s) = &self.show {
            s.draw_flash(&mut cv, 0.0, 0.0, 1, now);
            if s.times > 1 {
                // clear of the portal, on the screen it's on
                let (x, y) = if boxed {
                    (W / 2, if s.at.1 > 95.0 { 58 } else { 132 })
                } else {
                    let r = self.place.court.room_at(s.at.0, s.at.1).unwrap_or(self.place.court.all);
                    let off = self.level.portal_r + 30.0;
                    let half = (text_width(&s.name, 1) / 2 + 4) as f64;
                    let y = if s.at.1 - r.top > r.h() / 2.0 { s.at.1 - off } else { s.at.1 + off };
                    (s.at.0.clamp(r.left + half, (r.right - half).max(r.left + half)) as i32, y as i32)
                };
                s.draw_banner(&mut cv, x, y, 1, now);
            }
            s.draw_coins(&mut cv, 0.0, 0.0, if boxed { 2 } else { 1 }, now);
        }
        let (p, at) = (self.place.p, self.place.at);
        shot::canvas("plasma", &cv);
        if boxed {
            // it unfolds from a line, and folds up again
            let k = match self.phase {
                Phase::Leaving => 1.0 - (t - (HOP - 0.2)) / OPEN,
                _ => (now - self.opened) / OPEN,
            };
            if k < 1.0 {
                fold(&mut cv, k.max(0.0));
            }
            self.win.present_cells(&cv, p, at.0, at.1);
            games::film::shot(PANES[0], Some(&cv), at.0, at.1, p);
        } else {
            let k = self.stage.shaken();
            let shift = ((k.0 * p as f64) as i32, (k.1 * p as f64) as i32);
            for (i, (pane, r)) in self.panes.iter_mut().zip(&self.place.court.rooms).enumerate() {
                let (x0, y0) = (r.left.floor().max(0.0) as i32, r.top.floor().max(0.0) as i32);
                let (x1, y1) = (((r.right - 0.01).ceil() as i32).min(cv.w), ((r.floor - 0.01).ceil() as i32).min(cv.h));
                let part = (x0, y0, x1 - x0, y1 - y0);
                let (x, y) = (at.0 + x0 * p + shift.0, at.1 + y0 * p + shift.1);
                pane.present_part(&cv, part, p, x, y);
                games::film::part(PANES[i.min(5)], &cv, part, x, y, p);
            }
            self.draw_hands(now);
        }
        self.cv = cv;
    }

    /// The see-through window that takes the presses at the slingshot, and the slingshot while it's
    /// carried about.
    fn draw_hands(&mut self, now: f64) {
        let p = self.place.p;
        if self.phase == Phase::Moving {
            self.hit.hide();
            let (w, h, x, y) = (64, 40 + GROUND as i32, 32.0, 38.0);
            let mut cv = Canvas::new(w, h);
            draw::sling(&mut cv, self.kept.looks.sling, self.light(now), (x, y), Some(y + GROUND), &Held { ball: (x, y), dir: self.dir(), charge: 0.0, loaded: true }, now);
            draw::ball(&mut cv, &self.pet.ball(0.0, 0.0), x, y, 1.0, 0.0);
            let (mx, my) = self.cursor().0;
            let (x, y) = ((mx - (self.grab.0 + x) * p as f64) as i32, (my - (self.grab.1 + y) * p as f64) as i32);
            self.carry.present_cells(&cv, p, x, y);
            games::film::shot("carry", Some(&cv), x, y, p);
        } else if self.phase == Phase::Leaving {
            self.hit.hide();
        } else {
            let (x, y) = self.on_screen(self.level.sling.0, self.level.sling.1);
            let r = (REACH * p as f64) as i32;
            self.hit.place(&self.hit_cv, x as i32 - r, y as i32 - r);
        }
    }

    /// Its picture: as good as see-through, but not to the mouse.
    fn draw_hit(&mut self) {
        let p = self.place.p;
        let r = (REACH * p as f64) as i32;
        let mut cv = Canvas::new(2 * r, r + GROUND as i32 * p);
        for y in 0..cv.h {
            for x in 0..cv.w {
                let round = (x - r).pow(2) + (y - r).pow(2) < r * r;
                if round || (y > r && (x - r).abs() < 11 * p) {
                    cv.px[(y * cv.w + x) as usize] = 0x0100_0000;
                }
            }
        }
        self.hit_cv = cv;
    }

    /// The score on the desktop: small and quiet, on the ground beside the slingshot.
    fn draw_label(&mut self, now: f64) {
        if matches!(self.phase, Phase::Moving | Phase::Leaving) || (self.phase == Phase::Coming && self.shots == 0) {
            self.label.hide();
            games::film::shot("label", None, 0, 0, 1);
            self.says.clear();
            (self.close, self.gear) = ((0, 0, 0, 0), (0, 0, 0, 0));
            return;
        }
        let q = 2.max(self.geo.p / 2);
        let (level, c, try_) = self.score_line();
        let more = self.purse.more_in(blip_core::now()).map(|m| format!("MORE IN {m} MIN")).unwrap_or_default();
        let coins = if self.paid > 0 && self.shown > 0 { self.shown.to_string() } else { String::new() };
        let bump = self.show.as_ref().is_some_and(|s| s.bump(now));
        let says = format!("{level}|{try_}|{more}|{coins}|{bump}|{}", self.rows.is_empty());
        if says != self.says {
            self.says = says;
            let w = |s: &str| if s.is_empty() { 0 } else { text_width(s, q) };
            let (l1, l2) = (w(&level) + 26 * q, w(&try_) + if coins.is_empty() { 0 } else { w(&coins) + 16 * q });
            let (cw, lines) = (l1.max(l2).max(w(&more)) + 4 * q, 2 + !more.is_empty() as i32);
            let mut cv = Canvas::new(cw, lines * 11 * q + 2 * q);
            let (x0, mut y) = (2 * q, 2 * q);
            text(&mut cv, x0, y, &level, q, c, 255);
            // the menu and the x, easy to hit
            let (gx, cx) = (x0 + w(&level) + 7 * q, x0 + w(&level) + 19 * q);
            for x in [gx, cx] {
                fill(&mut cv, x - 3 * q, 0, x + 8 * q, y + 9 * q, 0, 1);
            }
            gear(&mut cv, gx, y, q, if self.rows.is_empty() { DIM } else { 0xffffff });
            text(&mut cv, cx, y, "x", q, DIM, 255);
            y += 11 * q;
            text(&mut cv, x0, y, &try_, q, 0xc9c5ee, 255);
            let mut coin_at = (x0 + w(&try_) + 10 * q, y + 4 * q);
            if try_.is_empty() {
                coin_at.0 = x0 + 4 * q;
            }
            if !coins.is_empty() {
                text(&mut cv, coin_at.0 + 6 * q, y, &coins, q, if bump { 0xffd23f } else { 0xffffff }, 255);
                fx::coin(&mut cv, coin_at.0, coin_at.1 - bump as i32 * 2 * q, q, 0.0);
            }
            if !more.is_empty() {
                text(&mut cv, x0, y + 11 * q, &more, q, DIM, 255);
            }
            // beside the post, on the side the slingshot shoots to
            let (sx, ground) = self.on_screen(self.level.sling.0, self.place.court.rooms[0].floor);
            let off = 13 * self.place.p;
            let (lx, ly) = (if self.place.court.flip { sx as i32 - off - cv.w } else { sx as i32 + off }, ground as i32 - cv.h - q);
            self.label_at = (lx, ly);
            self.gear = (lx + gx - 3 * q, ly, lx + gx + 8 * q, ly + 11 * q);
            self.close = (lx + cx - 3 * q, ly, lx + cx + 8 * q, ly + 11 * q);
            self.counter = self.cell((lx + coin_at.0) as f64, (ly + coin_at.1) as f64);
            self.label_cv = cv;
        }
        self.label.place(&self.label_cv, self.label_at.0, self.label_at.1);
        if games::film::on() {
            games::film::shot("label", Some(&self.label_cv), self.label_at.0, self.label_at.1, 1);
        }
    }

    /// "LEVEL 7" in its colour, and "TRY 2".
    fn score_line(&self) -> (String, u32, String) {
        // (while the coins fly it's still the level that was just done)
        let n = if self.phase == Phase::Won { self.n - 1 } else { self.n };
        let c = if n >= levels::EXPERT { color(5) } else if n >= levels::HARD { color(3) } else { 0xffffff };
        let shooting = matches!(self.phase, Phase::Flying | Phase::Gulped | Phase::Lost | Phase::Back | Phase::Dropping);
        let tried = if self.phase == Phase::Won { String::new() } else { format!("TRY {}", (self.tries + !shooting as u32).max(1)) };
        (format!("LEVEL {n}"), c, tried)
    }

    // ------------------------------------------------ the menu
    fn toggle_menu(&mut self) {
        if !self.rows.is_empty() {
            self.rows.clear();
            return;
        }
        let q = 2.max(self.geo.p / 2);
        let home = place::nearest(&self.screens, self.place.home.work.left + 9.0, self.place.home.work.bottom - 9.0);
        // (all screens: only for who has more than one, and not in the box)
        let several = !self.boxed() && place::reachable(&self.screens, home, self.geo.p) > 1;
        // (looks: only for who has bought some)
        let looks = [Slot::Glow, Slot::Portal, Slot::Sling].into_iter().filter(|s| self.kept.choice(*s).len() > 1).map(Choice::Look);
        let choices: Vec<Choice> = looks.chain(several.then_some(Choice::AllScreens)).chain([Choice::InBox, Choice::Sound]).collect();
        let wide = |c: &Choice| text_width(self.name(*c), q) + if let Choice::Look(s) = c { (12 + SIGN * self.kept.choice(*s).len() as i32) * q } else { 30 * q };
        let widest = choices.iter().map(wide).max().unwrap_or(0);
        let (w, h) = (widest, (choices.len() as i32 * 13 + 5) * q);
        let work = self.place.home.work;
        // above the button on the desktop; in the box below it, and inside
        let x = if self.boxed() { self.place.at.0 + (W - 8) * self.place.p - w } else { self.gear.0 - 6 * q };
        let x = x.clamp(work.left as i32 + q, (work.right as i32 - w - q).max(work.left as i32 + q));
        let y = if self.boxed() { self.gear.3 + q } else { self.gear.1 - h - 2 * q };
        self.rows = choices.iter().enumerate().map(|(i, c)| ((x, y + (2 + 13 * i as i32) * q, x + w, y + (15 + 13 * i as i32) * q), *c)).collect();
    }

    fn name(&self, c: Choice) -> &'static str {
        match c {
            Choice::Look(Slot::Portal) => "Portal",
            Choice::Look(Slot::Sling) => "Slingshot",
            Choice::Look(_) => "Plasma",
            Choice::InBox => "Play in a box",
            Choice::AllScreens => "Use all my screens",
            Choice::Sound if self.sound.blip_silent() => "Sound is off in Blip",
            Choice::Sound => "Sound",
        }
    }

    /// Where the little pictures of a look are in its row, and which is which.
    fn signs(&self, row: &Area, slot: Slot, q: i32) -> Vec<(Area, usize)> {
        let all = self.kept.choice(slot);
        let x0 = row.2 - (4 + SIGN * all.len() as i32) * q;
        all.into_iter().enumerate().map(|(i, n)| ((x0 + SIGN * i as i32 * q, row.1, x0 + SIGN * (i as i32 + 1) * q, row.3), n)).collect()
    }

    fn draw_menu(&mut self) {
        let (Some(first), Some(last)) = (self.rows.first(), self.rows.last()) else {
            self.menu.hide();
            games::film::shot("menu", None, 0, 0, 1);
            return;
        };
        let q = 2.max(self.geo.p / 2);
        let (x, y) = (first.0 .0, first.0 .1 - 2 * q);
        let (w, h) = (first.0 .2 - x, last.0 .3 + 3 * q - y);
        let mut cv = Canvas::new(w, h);
        // (corners cut off)
        for (i, c) in [OUT, 0x6a62b8, 0x1a1440].iter().enumerate() {
            let i = i as i32 * q;
            let cut = if i == 0 { q } else { 0 };
            fill(&mut cv, i + cut, i, w - i - cut, h - i, *c, 255);
            fill(&mut cv, i, i + cut, w - i, h - i - cut, *c, 255);
        }
        let ((mx, my), _) = self.cursor();
        for (a, c) in &self.rows {
            let (ry, on) = (a.1 - y, match c {
                Choice::InBox => self.kept.in_box,
                Choice::AllScreens => self.kept.all_screens,
                Choice::Sound => !self.sound.silent(),
                Choice::Look(_) => true,
            });
            if let Choice::Look(slot) = c {
                text(&mut cv, 6 * q, ry + 4 * q, self.name(*c), q, 0xffffff, 255);
                let on = *self.kept.clone().look(*slot);
                for (s, n) in self.signs(a, *slot, q) {
                    let (sx, over) = (s.0 - x, within(&s, mx, my));
                    // the one that's on has a frame
                    if n == on || over {
                        let c = if n == on { 0xffffff } else { 0x6a62b8 };
                        fill(&mut cv, sx, ry + q, sx + 13 * q, ry + 13 * q, c, 255);
                        fill(&mut cv, sx + q / 2 + q % 2, ry + q + q / 2 + q % 2, sx + 13 * q - q / 2 - q % 2, ry + 13 * q - q / 2 - q % 2, if over { 0x3a2c90 } else { 0x1a1440 }, 255);
                    }
                    let pic = looks::sign(*slot, n);
                    for (i, c) in pic.px.iter().enumerate().filter(|c| c.1 >> 24 > 0) {
                        let (px, py) = (sx + (2 + i as i32 % pic.w) * q, ry + (2 + i as i32 / pic.w) * q + q / 2);
                        fill(&mut cv, px, py, px + q, py + q, c & 0xff_ffff, 255);
                    }
                }
                continue;
            }
            let works = *c != Choice::Sound || !self.sound.blip_silent();
            let over = works && within(a, mx, my);
            if over {
                fill(&mut cv, 3 * q, ry + q, w - 3 * q, ry + 13 * q, 0x3a2c90, 255);
            }
            text(&mut cv, 6 * q, ry + 4 * q, self.name(*c), q, if works { 0xffffff } else { DIM }, 255);
            // a little switch
            let sx = w - 18 * q;
            fill(&mut cv, sx, ry + 4 * q, sx + 12 * q, ry + 11 * q, OUT, 255);
            fill(&mut cv, sx + q, ry + 5 * q, sx + 11 * q, ry + 10 * q, if on { 0x2fb8d6 } else { 0x4a4488 }, 255);
            let k = if on { sx + 6 * q } else { sx + q };
            fill(&mut cv, k, ry + 5 * q, k + 5 * q, ry + 10 * q, if works { 0xffffff } else { DIM }, 255);
        }
        self.menu.present(&cv, x, y);
        games::film::shot("menu", Some(&cv), x, y, 1);
    }

    /// The start of the way this shot would take, and faintly how the last one went.
    fn draw_paths(&self, cv: &mut Canvas, now: f64) {
        if matches!(self.phase, Phase::Ready | Phase::Charging) && !self.ghost.is_empty() {
            draw::dots(cv, &self.ghost, 14.0, 1e9, 5.0, !self.boxed(), |_| (0x8f86e8, if self.boxed() { 80 } else { 120 }));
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
        // (never further than about half a screen)
        let len = if self.boxed() { len } else { len.min(230.0 * self.place.court.unit) };
        let len = len * (0.45 + 0.55 * (self.charge * 2.5).min(1.0));
        let c = mix(self.light(now), 0xffffff, 0.35 + 0.5 * self.charge);
        draw::dots(cv, &p.pts, 15.0 + (now * 26.0) % 6.0, len, 6.0, !self.boxed(), |k| (c, (235.0 * (1.0 - k * k * 0.85)) as u32));
    }

    fn draw_sling(&self, cv: &mut Canvas, now: f64) {
        let t = now - self.since;
        let boxed = self.boxed();
        if (boxed && self.phase == Phase::Wiping && t < WIPE * 0.3) || (!boxed && self.phase == Phase::Moving) {
            return;
        }
        // on the desktop it comes up out of the ground, and goes back into it
        let down = match self.phase {
            _ if boxed => 0.0,
            Phase::Leaving => ((t - 0.15) / 0.3).clamp(0.0, 1.0).powi(2),
            _ if self.shots == 0 => (1.0 - now / 0.45).max(0.0).powi(2),
            _ => 0.0,
        } * 50.0;
        let loaded = matches!(self.phase, Phase::Ready | Phase::Charging | Phase::Moving) || (self.phase == Phase::Wiping && self.seated);
        // the band snaps forward after a shot and trembles
        let ball = if loaded {
            self.held()
        } else {
            let k = if self.phase == Phase::Flying { (-t * 9.0).exp() * (t * 60.0).cos() * 9.0 } else { 0.0 };
            let (d, (x, y)) = (self.dir(), self.level.sling);
            (x + d.0 * k, y + d.1 * k + down)
        };
        let (x, y) = self.level.sling;
        let ground = (!boxed).then(|| self.place.court.rooms[0].floor + down);
        draw::sling(cv, self.kept.looks.sling, self.light(now), (x, y + down), ground, &Held { ball, dir: self.dir(), charge: if self.phase == Phase::Charging { self.charge } else { 0.0 }, loaded }, now);
    }

    fn draw_ball(&mut self, cv: &mut Canvas, now: f64) {
        let t = now - self.since;
        let (sx, sy) = self.level.sling;
        match self.phase {
            Phase::Moving if !self.boxed() => {}
            Phase::Ready | Phase::Moving => {
                let dip = if self.phase == Phase::Ready && t < 0.5 { (-t * 8.0).exp() * (t * 28.0).sin() * 3.0 } else { 0.0 };
                let g = self.pet.ball(0.0, if self.phase == Phase::Ready && t < 0.1 { 0.2 } else { 0.0 });
                // the mouse is over it: it's ready when you are
                let (mx, my) = self.mouse();
                if self.phase == Phase::Ready && (mx - sx).hypot(my - sy) < if self.boxed() { 34.0 } else { REACH } {
                    draw::charge_ring(cv, self.light(now), sx, sy, self.level.energy, 0.0, !self.boxed(), now);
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
                draw::charge_ring(cv, self.light(now), x, y, self.level.energy, self.charge, !self.boxed(), now);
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
                // flat against what stopped it, and fading; a void swallows it
                let (x, y, void) = self.fell;
                let k = (t / SEEN).min(1.0);
                let g = self.pet.ball(self.spin, if void { 0.0 } else { 0.3 * (1.0 - k) });
                draw::ball(cv, &g, x, y, if void { 1.0 - 0.7 * k } else { 1.0 }, 0.5 * (1.0 - k));
            }
            Phase::Dropping => {
                let g = self.pet.ball(self.spin, 0.0);
                draw::ball(cv, &g, self.fell.0, self.fell.1, 1.0, 0.0);
            }
            Phase::Wiping if self.seated => draw::ball(cv, &self.pet.ball(0.0, 0.0), sx, sy, 1.0, 0.0),
            Phase::Wiping if self.boxed() => {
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

    /// The box' top edge: level and try on the left, coins, the menu and a small x on the right.
    fn draw_top(&mut self, cv: &mut Canvas, now: f64) {
        let y = 5;
        let (level, c, try_) = self.score_line();
        text(cv, 9, y, &level, 1, c, 255);
        text(cv, 9 + text_width(&level, 1) + 9, y, &try_, 1, DIM, 255);
        let (gx, cx) = (W - 25, W - 13);
        text(cv, cx, y, "x", 1, DIM, 255);
        gear(cv, gx, y, 1, if self.rows.is_empty() { DIM } else { 0xffffff });
        let (p, at) = (self.place.p, self.place.at);
        let area = |x: i32| (at.0 + (x - 4) * p, at.1, at.0 + (x + 8) * p, at.1 + (TOP as i32 - 1) * p);
        (self.gear, self.close) = (area(gx), area(cx));
        let mut x = gx - 8;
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

    /// The pet on its feet: running over, hopping in, hopping out.
    fn draw_pet(&mut self, now: f64) {
        let t = now - self.since;
        let p = self.geo.p;
        let pf = p as f64;
        let ground = self.place.home.work.bottom;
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
        let few = [&self.win, &self.pet_win, &self.hit, &self.label, &self.carry, &self.menu];
        few.into_iter().chain(&self.panes).find(|o| o.id() == id).map(|o| winit::dpi::PhysicalSize::new(o.w.max(1) as u32, o.h.max(1) as u32))
    }
}


/// A little cogwheel: the menu.
fn gear(cv: &mut Canvas, x: i32, y: i32, q: i32, c: u32) {
    const ROWS: [&str; 7] = ["..#.#..", ".#####.", "##...##", ".#...#.", "##...##", ".#####.", "..#.#.."];
    for (edge, c) in [(1, OUT), (0, c)] {
        for (j, row) in ROWS.iter().enumerate() {
            for (i, _) in row.bytes().enumerate().filter(|b| b.1 == b'#') {
                let (gx, gy, e) = (x + i as i32 * q, y + j as i32 * q, edge * (q / 2).max(1));
                fill(cv, gx - e, gy - e, gx + q + e, gy + q + e, c, 255);
            }
        }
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
            // (a window for every screen it's played on)
            while g.panes.len() < g.panes_wanted() {
                let w = g.place.home.work;
                let Some(mut o) = Overlay::new(el, 10, 10, w.left as i32, w.top as i32, true) else { break };
                o.never_catch_clicks();
                g.panes.push(o);
            }
            g.tick();
            if g.done {
                if !std::mem::replace(&mut self.reported, true) {
                    g.sound.done();
                    say(&format!("{{\"score\":{},\"shots\":{},\"x\":{:.0},\"y\":{:.0}}}", g.cleared, g.shots, g.px, g.place.home.work.bottom - 2.0));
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
