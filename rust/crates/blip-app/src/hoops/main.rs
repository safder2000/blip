//! Hoops: a little add-on game for Blip, downloaded only by people who get it in the shop.
//! The pet walks over to a slingshot standing on the ground at the left of the screen, hops in
//! and curls into its ball; pull it back, let go, and get it through a hoop hanging on the right
//! edge. Wherever it lands it gets up and makes its own way back to the slingshot. No end: play
//! until you stop (right-click, or the little x by the score). Drag the slingshot by its wood to
//! take the game to another screen.
//!
//! A basket pays 1 coin, a trick shot more (`sim::tricks`, `blip_core::games`), with its name,
//! its multiplier and more of a show the higher that is. An ordinary basket stays quiet.
//!
//!     blip-hoops --species bunny --palette peach --stage adult --wear party,shades --best 4
//!                --coins-left 20 --coins-hour 40 --at X,Y
//!
//! Prints a line of JSON for every single coin, {"coin":1}, and one when it ends:
//! {"score":N,"shots":M,"x":X,"y":Y} (where the pet is, for Blip to put its pet back there).
//! `--auto` plays by itself (tests); `--shots N` stops after N shots; `--move-to X,Y` (with
//! --auto) takes the game to the screen at X,Y after the second shot; `--tricks bank,below` has it
//! go for those tricks in turn.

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
mod sim;

use std::collections::VecDeque;
use std::time::Instant;

use blip_core::games::{Purse, Reward};
use blip_pet::body::{add_trail, Geo, Rect};
use blip_pet::sprites::{Sprite, GH};
use blip_ui::Canvas;
use games::fx::{self, mix, Show, OUT};
use games::{pay, say, Flags, Pet};
use overlay::Overlay;
use sim::{Ev, Hoop, Sim};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

pub fn log(msg: &str) {
    games::log("hoops", msg);
}

/// Test hook: BLIP_SHOT=dir saves what each window shows (latest frame) as PNGs, and
/// BLIP_HOOPS_SEQ=dir also keeps numbered frames of the pet window (to check the animations).
fn shot(name: &str, cv: &Canvas) {
    shot::canvas(&format!("hoops-{name}"), cv);
}

const WOOD: u32 = 0x8a5a2b;
const WOOD_D: u32 = 0x5e3b1a;
const BAND: u32 = 0x7a2a1a;
const MUTED: u32 = 0xb8b0c8;
const LEATHER: u32 = 0x7a3f1f;
const LEATHER_HI: u32 = 0x9a5a32;

/// green (gentle) through yellow to red (hard)
fn power_color(k: f64) -> u32 {
    if k < 0.5 { mix(0x5ec46a, 0xf2c94c, k * 2.0) } else { mix(0xf2c94c, 0xe5484d, (k - 0.5) * 2.0) }
}
/// a hoop this far up (of the highest one) is a corner hoop: about one in ten, with a gold rim
const CORNER_UP: f64 = 0.9;
/// rows of room above the pet's grid in its window (ears, stars, cheer hops)
const HEAD: i32 = 10;

struct Args {
    best: u32,
    /// Blip's size setting: the whole game grows or shrinks with the pet
    size: f64,
    at: (f64, f64),
    auto: bool,
    shots: Option<u32>,
    move_to: Option<(f64, f64)>,
    /// tests: walk back with these routines, in turn
    routines: Vec<usize>,
    /// tests: go for these tricks, in turn
    tricks: Vec<String>,
    /// the slingshot's power setting, 0..1 (remembered by Blip between games)
    power: f64,
    /// tests: pick the pet up after it lands (first time: drop it on the ground; then: on the sling)
    carry: bool,
}

fn args(f: &Flags) -> Args {
    Args {
        best: f.count("best").unwrap_or(0) as u32,
        size: f.size(),
        at: f.point("at").unwrap_or((800.0, 800.0)),
        auto: f.has("auto"),
        shots: f.count("shots").map(|n| n as u32),
        move_to: f.point("move-to"),
        routines: f.list("routines").iter().filter_map(|x| x.parse().ok()).collect(),
        tricks: f.list("tricks"),
        power: f.num("power").unwrap_or(0.5).clamp(0.0, 1.0),
        carry: f.has("carry"),
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    /// the pet is on the ground, doing its plan (walking back, seeing stars...)
    Walking,
    /// hopping up into the pouch (since)
    Hopping(f64),
    Ready,
    Pulling,
    /// the slingshot is being dragged somewhere else
    Moving,
    Flying,
    /// stopping: hopping down out of the pouch (since)
    Leaving(f64),
    /// picked up after it landed, held by the mouse at this offset from its feet
    Carried((f64, f64)),
    /// let go of somewhere off the slingshot: dropping to the ground
    Falling,
}

/// One bit of what the pet does on the ground. Speeds are screen px a second at 100%.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// stand a moment: its face, which way it looks (0 = at you), shaking itself off, seeing
    /// stars, or a little cheering hop
    Pose { secs: f64, mood: &'static str, face: i32, shake: bool, stars: bool, cheer: bool },
    /// walk (or hop along, `hop` px high) towards the slingshot; `part` < 1 stops partway
    Walk { speed: f64, hop: f64, part: f64, mood: &'static str },
    /// stay curled up and roll back
    Roll { speed: f64 },
}

fn pose(secs: f64, mood: &'static str) -> Step {
    Step::Pose { secs, mood, face: 0, shake: false, stars: false, cheer: false }
}

fn walk(speed: f64, mood: &'static str) -> Step {
    Step::Walk { speed, hop: 0.0, part: 1.0, mood }
}

/// A coin flying from the net up to the score after an ordinary basket.
struct CoinFx {
    t0: f64,
}

struct Game {
    a: Args,
    pet: Pet,
    s: f64,
    p: i32,
    geo: Geo,
    work: Rect,
    sim: Sim,
    anchor: (f64, f64),
    /// where the anchor sits inside the slingshot's window
    anchor_off: (f64, f64),
    pull_r: f64,
    vk: f64,
    sling: Overlay,
    sling_at: (i32, i32),
    sling_cv: Canvas,
    hoop_win: Overlay,
    pet_win: Overlay,
    /// a short dotted line showing where a pull would send it
    aim_win: Overlay,
    /// a trick shot's flash, name and coins; only there while it lasts
    fx_win: Overlay,
    show: Option<Show>,
    /// a basket was made: the hoop moves once the celebration is over
    move_hoop: bool,
    close_rect: (i32, i32, i32, i32),
    phase: Phase,
    pull: (f64, f64),
    shots: u32,
    score: u32,
    /// what Blip still pays this hour
    purse: Purse,
    /// coins earned (paid when a basket pops one; counted on the label when it gets there)
    coins_paid: u64,
    coins_shown: u64,
    /// the coin counter's place on the screen
    counter: (f64, f64),
    /// an ordinary basket's one coin
    coin_fx: Option<CoinFx>,
    t0: Instant,
    last: f64,
    released: f64,
    settled: f64,
    swish: f64,
    shake: f64,
    squash_until: f64,
    pop: f64,
    rng: u64,
    done: bool,
    /// auto player: aiming since (to show the pulled slingshot for a moment)
    aiming: Option<f64>,
    trick_v: (f64, f64),
    moved_once: bool,
    /// the power grip on the trunk is being slid
    adjusting: bool,
    /// the grip, on screen (for grabbing it)
    grip_rect: (f64, f64, f64, f64),
    /// the ball has touched the ground since it was shot (then it can be picked up)
    landed: bool,
    /// the pet's feet height while carried or dropping, and its fall speed
    py: f64,
    drop_vy: f64,
    carries: u32,
    /// cursor offset into the slingshot's window while dragging it
    grab: (f64, f64),
    // ---- the pet on the ground
    px: f64,
    dir: i32,
    frame: u32,
    next_frame: f64,
    blink: bool,
    plan: VecDeque<Step>,
    step_t0: f64,
    goal: Option<f64>,
    walked: f64,
    roll_spin: f64,
    last_routine: usize,
    hop_from: (f64, f64),
    seq: u32,
}

impl Game {
    fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    fn rand(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 / (1u64 << 53) as f64
    }

    fn new(el: &ActiveEventLoop, flags: &Flags) -> Option<Game> {
        let a = args(flags);
        let (work, scale) = platform::work_area_at(a.at.0, a.at.1);
        let geo = Geo::new(scale);
        let sling = Overlay::new(el, 10, 10, 0, 0, true)?;
        let hoop_win = Overlay::new(el, 10, 10, 0, 0, true)?;
        let pet_win = Overlay::new(el, 10, 10, 0, 0, true)?;
        let aim_win = Overlay::new(el, 10, 10, 0, 0, true)?;
        let fx_win = Overlay::new(el, 10, 10, 0, 0, true)?;
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7) | 1;
        let hoop = Hoop { x: 0.0, y: 0.0, w: 1.0, board_h: 1.0, board_left: false, corner: false };
        let mut g = Game {
            pet: Pet::from(flags),
            a,
            s: geo.s,
            p: geo.p,
            geo,
            work,
            sim: Sim::new(1.0, 0.0, 0.0, 1.0, 0.0, 1.0, hoop),
            anchor: (0.0, 0.0),
            anchor_off: (0.0, 0.0),
            pull_r: 1.0,
            vk: 1.0,
            sling,
            sling_at: (0, 0),
            sling_cv: Canvas::new(1, 1),
            hoop_win,
            pet_win,
            aim_win,
            fx_win,
            show: None,
            move_hoop: false,
            close_rect: (0, 0, 0, 0),
            phase: Phase::Walking,
            pull: (0.0, 0.0),
            shots: 0,
            score: 0,
            purse: flags.purse(),
            coins_paid: 0,
            coins_shown: 0,
            counter: (0.0, 0.0),
            coin_fx: None,
            t0: Instant::now(),
            last: 0.0,
            released: -9.0,
            settled: -9.0,
            swish: -9.0,
            shake: -9.0,
            squash_until: 0.0,
            pop: -9.0,
            rng: seed,
            done: false,
            aiming: None,
            trick_v: (0.0, 0.0),
            moved_once: false,
            adjusting: false,
            grip_rect: (0.0, 0.0, 0.0, 0.0),
            landed: false,
            py: 0.0,
            drop_vy: 0.0,
            carries: 0,
            grab: (0.0, 0.0),
            px: 0.0,
            dir: -1,
            frame: 0,
            next_frame: 0.0,
            blink: false,
            plan: VecDeque::new(),
            step_t0: 0.0,
            goal: None,
            walked: 0.0,
            roll_spin: 0.0,
            last_routine: 99,
            hop_from: (0.0, 0.0),
            seq: 0,
        };
        g.layout(work, scale);
        g.place_hoop();
        g.draw_hoop();
        // the pet comes over from wherever it was on the taskbar
        let (lo, hi) = (work.left + 20.0 * g.s, work.right - 20.0 * g.s);
        g.px = g.a.at.0.clamp(lo, hi);
        g.plan = VecDeque::from(vec![walk(420.0, "happy")]);
        Some(g)
    }

    /// Set the court up on the screen with work area `work`: slingshot on the left of its
    /// ground, hoop on its right edge.
    fn layout(&mut self, work: Rect, scale: f64) {
        let s = (scale.max(1.0) * self.a.size).max(0.5);
        self.geo = Geo::new(s);
        self.s = self.geo.s;
        self.p = self.geo.p;
        self.work = work;
        let r = 7.5 * self.p as f64;
        let floor = work.bottom;
        self.pull_r = 115.0 * s;
        // tall enough that pulling straight down never pushes the ball into the ground
        self.anchor = (work.left + 150.0 * s, floor - self.pull_r - r - 8.0 * s);
        // the slingshot's window: room for the ball pulled back all the way
        let half = self.pull_r + r + 30.0 * s;
        self.sling_at = ((self.anchor.0 - half) as i32, (self.anchor.1 - half) as i32);
        self.sling_cv = Canvas::new((half * 2.0) as i32, (floor - (self.anchor.1 - half)) as i32);
        self.anchor_off = (self.anchor.0 - self.sling_at.0 as f64, self.anchor.1 - self.sling_at.1 as f64);
        let hoop = Hoop { x: 0.0, y: 0.0, w: 2.0 * r * 1.6, board_h: 80.0 * s, board_left: false, corner: false };
        // no ceiling: a high shot can sail over the top of the screen and come back down
        let (w, h) = (work.right - work.left, work.bottom - work.top);
        self.sim = Sim::new(r, floor, work.left, work.right, work.top - 3.0 * h, 1500.0 * s, hoop);
        self.sim.sky = work.top;
        // enough power for the far corners, whatever the screen's shape
        self.vk = 24.0 * (w / (1920.0 * s)).max(h / (1040.0 * s)).max(0.6).sqrt();
        self.pull = self.anchor;
    }

    fn label_px(&self) -> i32 {
        2.max(self.p / 2)
    }

    /// Hang the hoop on the right edge of the screen at a new height, anywhere from near the
    /// ground to near the top, but only where a good pull can reach it.
    fn place_hoop(&mut self) {
        let pf = self.p as f64;
        let hw = self.sim.hoop.w;
        let x = self.work.right - 14.0 * self.s - hw * 1.08;
        let top = self.work.top + 16.0 * self.label_px() as f64 + self.sim.hoop.board_h * 0.8 + 8.0 * self.s;
        let bottom = self.work.bottom - 11.0 * pf - 2.0 * self.sim.r - 30.0 * self.s;
        let vmax = self.pull_r * self.vk * 0.9;
        let from = self.aim_from();
        let old = self.sim.hoop.y;
        self.sim.hoop.x = x;
        let span = (bottom - top).max(1.0);
        for tries in 0..50 {
            let y = top + self.rand() * span;
            if (y - old).abs() < span * 0.15 && tries < 35 {
                continue; // somewhere clearly new
            }
            self.sim.hoop.y = y;
            self.sim.hoop.corner = (bottom - y) / span > CORNER_UP;
            if self.sim.solve_step(from.0, from.1, vmax, 3).is_some() {
                log(&format!("hoop at {x:.0},{y:.0} ({:.0}% up)", (bottom - y) / span * 100.0));
                return;
            }
        }
        self.sim.hoop.y = top + span * 0.5;
        self.sim.hoop.corner = false;
        log("hoop at the fallback height");
    }

    /// Where the auto player (and the reach check) pulls back to.
    fn aim_from(&self) -> (f64, f64) {
        (self.anchor.0 - 0.6 * self.pull_r, self.anchor.1 + 0.4 * self.pull_r)
    }

    /// Where the pet stands to hop into the pouch: just right of the slingshot.
    fn stand_x(&self) -> f64 {
        self.anchor.0 + 46.0 * self.s
    }

    fn pet_sprite(&self, mood: &str, face: i32, squash: bool) -> Sprite {
        self.pet.stand(mood, face, self.frame, squash, self.blink)
    }

    /// Draw the ball sprite so its centre lands at (cx, cy) on `cv` (window px).
    fn put_ball(&self, cv: &mut Canvas, g: &Sprite, cx: f64, cy: f64) {
        let p = self.p as f64;
        cv.sprite(g, (cx - 16.0 * p) as i32, (cy + 8.0 * p - GH as f64 * p) as i32, self.p);
    }

    // ------------------------------------------------ drawing
    fn thick_line(cv: &mut Canvas, a: (f64, f64), b: (f64, f64), w: i32, c: u32) {
        let n = ((b.0 - a.0).hypot(b.1 - a.1) / 2.0).ceil().max(1.0) as i32;
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            cv.rect(x as i32 - w / 2, y as i32 - w / 2, x as i32 - w / 2 + w, y as i32 - w / 2 + w, c);
        }
    }

    fn in_pouch(&self) -> bool {
        matches!(self.phase, Phase::Ready | Phase::Pulling | Phase::Moving)
    }

    fn draw_sling(&mut self, now: f64) {
        let p = self.p;
        let pf = p as f64;
        let mut cv = std::mem::replace(&mut self.sling_cv, Canvas::new(1, 1));
        cv.clear();
        let (ax, ay) = self.anchor_off;
        let o = (self.anchor.0 - ax, self.anchor.1 - ay);
        let floor = cv.h as f64;
        let tips = [(ax - 7.0 * pf, ay - 1.0 * pf), (ax + 7.0 * pf, ay - 1.0 * pf)];
        let fork = (ax, ay + 7.0 * pf);
        // the pouch: on the ball when it's in, snapping back after a shot, dipping as it hops in
        let pouch = if self.in_pouch() {
            let t = now - self.settled;
            let dip = if t < 0.6 { (-(t * 7.0)).exp() * (t * 26.0).sin() * 9.0 * self.s } else { 0.0 };
            (self.pull.0 - o.0, self.pull.1 - o.1 + dip)
        } else {
            let t = now - self.released;
            let k = (-(t * 9.0)).exp() * (t * 38.0).cos();
            let d = (self.pull.0 - self.anchor.0, self.pull.1 - self.anchor.1);
            let k = if t < 1.5 { k.max(-0.4) * 0.6 } else { 0.0 };
            (ax + d.0 * k, ay + d.1 * k)
        };
        // back prong and band
        Self::thick_line(&mut cv, (fork.0, fork.1), tips[0], 2 * p, WOOD_D);
        Self::thick_line(&mut cv, tips[0], pouch, p, BAND);
        if self.in_pouch() {
            let g = self.pet.ball(0.0, if now - self.settled < 0.12 { 0.2 } else { 0.0 });
            self.put_ball(&mut cv, &g, pouch.0, pouch.1);
        }
        // trunk, front prong and band
        let trunk_w = 3 * p;
        let fx = fork.0 as i32;
        cv.rect(fx - trunk_w / 2 - p / 2, fork.1 as i32, fx + trunk_w / 2 + p / 2, floor as i32, OUT);
        cv.rect(fx - trunk_w / 2, fork.1 as i32, fx + trunk_w / 2, floor as i32, WOOD);
        cv.rect(fx + trunk_w / 2 - p, fork.1 as i32, fx + trunk_w / 2, floor as i32, WOOD_D);
        Self::thick_line(&mut cv, (fork.0, fork.1), tips[1], 2 * p, WOOD);
        Self::thick_line(&mut cv, tips[1], pouch, p, BAND);
        // the power grip: a leather wrap that slides along the trunk, with a column of little
        // notches beside it going from green (gentle) to red (hard)
        let (g_top, g_bot) = self.gauge(fork.1, floor);
        let notch_x = fx - trunk_w / 2 - p / 2 - 2 * p;
        let mut y = g_bot;
        while y >= g_top {
            let k = ((g_bot - y) / (g_bot - g_top)).clamp(0.0, 1.0);
            cv.rect(notch_x, y as i32, notch_x + p, y as i32 + p.max(2) / 2 + 1, power_color(k));
            y -= 2.0 * pf;
        }
        let gy = g_bot - self.a.power * (g_bot - g_top);
        let (wx0, wx1) = (fx - trunk_w / 2 - p, fx + trunk_w / 2 + p);
        let (wy0, wy1) = (gy as i32 - p - p / 2, gy as i32 + p + p / 2);
        cv.rect(wx0 - p / 2, wy0 - p / 2, wx1 + p / 2, wy1 + p / 2, OUT);
        cv.rect(wx0, wy0, wx1, wy1, LEATHER);
        cv.rect(wx0, wy0, wx1, wy0 + p / 2, LEATHER_HI);
        cv.rect(fx - p / 2, gy as i32 - p / 2, fx + p / 2 + (p % 2), gy as i32 + p / 2 + (p % 2), power_color(self.a.power));
        let o = (self.sling_at.0 as f64, self.sling_at.1 as f64);
        let pad = 4.0 * pf;
        self.grip_rect = (o.0 + wx0 as f64 - pad, o.1 + wy0 as f64 - pad, o.0 + wx1 as f64 + pad, o.1 + wy1 as f64 + pad);
        // a little grass tuft at its foot
        for (dx, h) in [(-3, 2), (-2, 3), (2, 3), (3, 2), (4, 1)] {
            let x = fx + dx * p;
            cv.rect(x, floor as i32 - h * p, x + p, floor as i32, 0x4caf50);
        }
        self.sling.present(&cv, self.sling_at.0, self.sling_at.1);
        games::film::shot("a-sling", Some(&cv), self.sling_at.0, self.sling_at.1, 1);
        shot(if self.phase == Phase::Pulling { "sling-pulled" } else { "sling" }, &cv);
        self.sling_cv = cv;
    }

    fn draw_hoop(&mut self) {
        let now = self.now();
        let p = self.p;
        let pf = p as f64;
        let h = self.sim.hoop;
        let bx = h.board_x();
        // the score, small and quiet, just above the backboard
        let lp = self.label_px();
        let best = self.a.best.max(self.score);
        let label = if best > 0 { format!("{} in  best {best}", self.score) } else { format!("{} in", self.score) };
        let coins_w = if self.coins_paid > 0 { 6 * lp + 3 * lp + (self.coins_shown.max(1).to_string().len() as i32) * 6 * lp + 4 * lp } else { 0 };
        // this hour's coins are used up: when there's more
        let more = self.purse.more_in(blip_core::now()).map(|m| format!("more in {m} min")).unwrap_or_default();
        let more_w = if more.is_empty() { 0 } else { more.len() as i32 * 6 * lp + 4 * lp };
        let label_w = label.chars().count() as i32 * 6 * lp + coins_w + more_w + 12 * lp;
        let x1 = bx + 4.0 * pf;
        let y0 = h.board_top() - 12.0 * lp as f64 - 2.0 * pf;
        let net_h = 11.0 * pf;
        let x0 = (h.x - 10.0 * pf).min(x1 - label_w as f64);
        let y1 = h.y + net_h + 6.0 * pf;
        let mut cv = Canvas::new((x1 - x0) as i32, (y1 - y0) as i32);
        let l = |x: f64| (x - x0) as i32;
        let t = |y: f64| (y - y0) as i32;
        // backboard on the wall side: white with a red square, dark outline
        cv.rect(l(bx) - p, t(h.board_top()) - p, l(bx) + 3 * p, t(h.board_bottom()) + p, OUT);
        cv.rect(l(bx), t(h.board_top()), l(bx) + 2 * p, t(h.board_bottom()), 0xf4f4f4);
        cv.rect(l(bx), t(h.y) - 5 * p, l(bx) + p, t(h.y), 0xef5b5b);
        // net: crisscross hanging under the rim, stretching down on a swish
        let sw = now - self.swish;
        // (up through the hoop: for a moment the net is thrown up with the ball)
        let thrown = self.sim.from_below && sw < 0.3;
        let stretch = if thrown { 0.75 * (sw / 0.3 * std::f64::consts::PI).sin().max(0.15) } else if sw < 0.6 { 1.0 + 0.45 * (1.0 - sw / 0.6) * (sw * 14.0).sin().abs() } else { 1.0 };
        let rows = (11.0 * stretch) as i32;
        for row in 0..rows {
            let k = row as f64 / rows as f64;
            let inset = h.w * 0.18 * k;
            let (a, b) = (h.x + inset, h.x + h.w - inset);
            let y = h.y + row as f64 * pf * if thrown { -1.0 } else { 1.0 };
            let mut x = a;
            let mut i = 0;
            while x < b {
                if (i + row) % 4 == 0 || (i - row).rem_euclid(4) == 0 {
                    cv.rect(l(x), t(y), l(x) + p, t(y) + p, 0xffffff);
                }
                x += pf;
                i += 1;
            }
        }
        // rim, from the board out to its open end
        let shake = if now - self.shake < 0.2 { ((now - self.shake) * 60.0).sin() * pf * 0.6 } else { 0.0 };
        let ry = t(h.y + shake);
        cv.rect(l(h.x) - p, ry - p, l(bx) + 1, ry + p, OUT);
        cv.rect(l(h.x), ry - p / 2 - 1, l(bx), ry + p / 2, if h.corner { 0xffd23f } else { 0xff7a1a });
        // sparkles after a basket
        let sp = now - self.swish;
        if sp < 0.7 {
            let k = sp / 0.7;
            for i in 0..6 {
                let a = i as f64 * 1.047 + 0.3;
                let d = (6.0 + 14.0 * k) * pf * 0.6;
                let (sx, sy) = (h.x + h.w / 2.0 + a.cos() * d, h.y - 4.0 * pf + a.sin() * d * 0.6);
                if t(sy) > 0 && l(sx) > 0 && l(sx) < cv.w - p {
                    cv.rect(l(sx), t(sy), l(sx) + p, t(sy) + p, if i % 2 == 0 { 0xffd23f } else { 0xffffff });
                }
            }
        }
        // the label, ending at the backboard: score, coins, and a tiny x to stop
        let lx = (l(bx) + 3 * p - label_w).max(0);
        let col = if now - self.pop < 0.4 { 0xffd23f } else { MUTED };
        // (pixel_text gives back the width it drew)
        let mut end = lx + cv.pixel_text(lx, lp, &label, lp, col);
        let mut coin_spot = None;
        if self.coins_paid > 0 {
            end += 4 * lp;
            let (cx, cy) = (end + 3 * lp, lp + 3 * lp + lp / 2);
            coin_spot = Some((cx, cy));
            end += 6 * lp + 2 * lp;
            // the coin and its count show once the first coin gets there
            if self.coins_shown > 0 {
                let bump = self.coin_fx.as_ref().is_some_and(|c| (now - c.t0 - 0.9).abs() < 0.12) || self.show.as_ref().is_some_and(|s| s.bump(now));
                fx::coin(&mut cv, cx, cy - if bump { lp } else { 0 }, lp, 0.0);
                end += cv.pixel_text(end, lp, &self.coins_shown.to_string(), lp, if bump { 0xffd23f } else { MUTED });
            }
        }
        if let Some((cx, cy)) = coin_spot {
            self.counter = (x0 + cx as f64, y0 + cy as f64);
        }
        if !more.is_empty() {
            end += 4 * lp + cv.pixel_text(end + 4 * lp, lp, &more, lp, 0x8a8299);
        }
        let xx = end + 6 * lp;
        cv.pixel_text(xx, lp, "x", lp, 0x8a8299);
        self.close_rect = (x0 as i32 + xx - 3 * lp, y0 as i32, x0 as i32 + xx + 9 * lp, y0 as i32 + 10 * lp);
        // an ordinary basket's coin on its way: out of the net, up and over to the label, spinning
        if let (Some((tx, ty)), Some(c)) = (coin_spot, &self.coin_fx) {
            let k = ((now - c.t0) / 0.9).clamp(0.0, 1.0);
            if k < 1.0 {
                let (sx, sy) = (l(h.x + h.w / 2.0) as f64, t(h.y + 6.0 * pf) as f64);
                let e = k * k * (3.0 - 2.0 * k);
                let x = sx + (tx as f64 - sx) * e;
                let y = sy + (ty as f64 - sy) * e - (4.0 * k * (1.0 - k)) * 30.0 * self.s;
                fx::coin(&mut cv, x as i32, y as i32, (lp + p) / 2, (now - c.t0) * 14.0);
            }
        }
        self.hoop_win.present(&cv, x0 as i32, y0 as i32);
        games::film::shot("hoop", Some(&cv), x0 as i32, y0 as i32, 1);
        shot("hoop", &cv);
        if std::env::var_os("BLIP_HOOPS_SEQ").is_some() && self.coin_fx.as_ref().is_some_and(|c| now - c.t0 < 1.1) && self.seq < 4000 {
            self.seq += 1;
            shot(&format!("hoopseq-{:04}", self.seq), &cv);
        }
    }

    /// A trick shot's celebration, in a window of its own around the hoop and the counter.
    fn draw_show(&mut self, now: f64) {
        let Some(show) = &self.show else { return };
        if show.over(now) {
            self.show = None;
            self.fx_win.hide();
            games::film::shot("fx", None, 0, 0, 1);
            return;
        }
        let (s, p) = (self.s, self.p);
        let (l, t) = ((show.at.0 - 420.0 * s).min(show.counter.0 - 30.0 * s), (show.at.1 - 230.0 * s).min(show.counter.1 - 20.0 * s));
        let (l, t) = (l.max(self.work.left), t.max(self.work.top));
        let (r, b) = (self.work.right, (show.at.1 + 190.0 * s).min(self.work.bottom));
        let mut cv = Canvas::new((r - l) as i32, (b - t) as i32);
        show.draw_flash(&mut cv, l, t, p, now);
        // its name goes to the left of the hoop, clear of the net and the score
        let by = show.at.1.clamp(t + 70.0 * s, b - 60.0 * s).max(show.counter.1 + 75.0 * s);
        show.draw_banner(&mut cv, (show.at.0 - 190.0 * s - l) as i32, (by - t) as i32, (p / 2 + 1).max(2), now);
        show.draw_coins(&mut cv, l, t, (p * 4 / 5).max(2), now);
        self.fx_win.present(&cv, l as i32, t as i32);
        games::film::shot("fx", Some(&cv), l as i32, t as i32, 1);
        shot("fx", &cv);
    }

    /// While pulling: a few dots along the start of the path it would take (just the first
    /// stretch, shrinking and fading, not the whole way).
    fn draw_aim(&mut self) {
        let aiming = self.phase == Phase::Pulling || (self.phase == Phase::Ready && self.aiming.is_some());
        let (dx, dy) = (self.anchor.0 - self.pull.0, self.anchor.1 - self.pull.1);
        if !aiming || dx.hypot(dy) < 18.0 * self.s {
            self.aim_win.hide();
            return;
        }
        let k = self.vk * self.power_k();
        let (vx, vy) = (dx * k, dy * k);
        let g = self.sim.g;
        // dots every 0.03 s of flight, for about the first 0.2 s: a short hint, not the whole way
        let pts: Vec<(f64, f64)> = (1..=6)
            .map(|i| {
                let t = 0.033 * i as f64;
                (self.pull.0 + vx * t, self.pull.1 + vy * t + 0.5 * g * t * t)
            })
            .filter(|p| p.1 < self.work.bottom - self.sim.r * 0.5)
            .collect();
        if pts.is_empty() {
            self.aim_win.hide();
            return;
        }
        let p = self.p;
        let pf = p as f64;
        let pad = 3.0 * pf;
        let (x0, y0) = (pts.iter().map(|q| q.0).fold(f64::MAX, f64::min) - pad, pts.iter().map(|q| q.1).fold(f64::MAX, f64::min) - pad);
        let (x1, y1) = (pts.iter().map(|q| q.0).fold(f64::MIN, f64::max) + pad, pts.iter().map(|q| q.1).fold(f64::MIN, f64::max) + pad);
        let mut cv = Canvas::new((x1 - x0) as i32 + 1, (y1 - y0) as i32 + 1);
        let put = |cv: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, c: u32, a: u32| {
            let m = |v: u32| v * a / 255;
            let px = (a << 24) | (m((c >> 16) & 255) << 16) | (m((c >> 8) & 255) << 8) | m(c & 255);
            for y in y0.max(0)..y1.min(cv.h) {
                for x in x0.max(0)..x1.min(cv.w) {
                    cv.px[(y * cv.w + x) as usize] = px;
                }
            }
        };
        for (i, (x, y)) in pts.iter().enumerate() {
            // pixel dots: bigger and brighter near the slingshot, smaller and fainter further out
            let size = if i < 2 { 2 * p } else if i < 4 { p + p / 2 } else { p };
            let a = (235 - i as u32 * 30).max(80);
            let (cx, cy) = ((x - x0) as i32 - size / 2, (y - y0) as i32 - size / 2);
            let o = (p / 2).max(1);
            put(&mut cv, cx - o, cy - o, cx + size + o, cy + size + o, OUT, a);
            put(&mut cv, cx, cy, cx + size, cy + size, 0xffffff, a);
        }
        self.aim_win.present(&cv, x0 as i32, y0 as i32);
        shot("aim", &cv);
    }

    /// The pet's own window: the pet on the ground, in the air, or the ball in flight.
    fn draw_pet(&mut self, now: f64) {
        let p = self.p;
        let pf = p as f64;
        let floor = self.work.bottom;
        // (sprite, centre x, grid bottom y, extras: stars, dust)
        let (g, cx, bottom, stars, dust) = match self.phase {
            Phase::Flying => {
                let squash = if now < self.squash_until { 0.22 } else { 0.0 };
                let mut g = self.pet.ball(self.sim.spin, squash);
                add_trail(&mut g, self.sim.vx * 0.035, self.sim.vy * 0.035, &self.geo, false);
                (g, self.sim.x, self.sim.y + 8.0 * pf, false, false)
            }
            Phase::Hopping(t0) | Phase::Leaving(t0) => {
                let up = matches!(self.phase, Phase::Hopping(_));
                let k = ((now - t0) / 0.5).clamp(0.0, 1.0);
                let (a, b) = if up { (self.hop_from, self.anchor) } else { (self.anchor, (self.stand_x(), floor - self.sim.r)) };
                let x = a.0 + (b.0 - a.0) * k;
                let y = a.1 + (b.1 - a.1) * k - 4.0 * k * (1.0 - k) * 70.0 * self.s;
                // it curls up on the way in, and uncurls on the way out
                let curled = if up { k > 0.55 } else { k < 0.35 };
                if curled {
                    (self.pet.ball(self.roll_spin + k * 6.0, 0.0), x, y + 8.0 * pf, false, false)
                } else {
                    let dir = if b.0 < a.0 { -1 } else { 1 };
                    (self.pet_sprite("happy", dir, false), x, y + self.sim.r, false, !up && k > 0.9)
                }
            }
            Phase::Carried(_) | Phase::Falling => {
                let wiggle = if (now * 6.0) as i64 % 2 == 0 { -1 } else { 1 };
                (self.pet_sprite("happy", if self.phase == Phase::Falling { 0 } else { wiggle }, false), self.px, self.py, false, false)
            }
            Phase::Walking => match self.plan.front().copied() {
                Some(Step::Roll { .. }) => (self.pet.ball(self.roll_spin, 0.0), self.px, floor + 0.5 * pf, false, false),
                Some(Step::Pose { mood, face, shake, stars, cheer, .. }) => {
                    let t = now - self.step_t0;
                    let face = if shake { if (t / 0.09) as i32 % 2 == 0 { -1 } else { 1 } } else { face };
                    let lift = if cheer { (t * std::f64::consts::PI / 0.42).sin().abs() * 16.0 * self.s * (t < 0.84) as i32 as f64 } else { 0.0 };
                    let squash = (cheer && lift < 2.0) || (!cheer && self.frame % 6 == 0);
                    // getting up out of the ball: squashed for a moment
                    let squash = squash || (t < 0.12 && !cheer);
                    (self.pet_sprite(mood, face, squash), self.px, floor - lift, stars, shake)
                }
                Some(Step::Walk { hop, mood, speed, .. }) => {
                    let lift = if hop > 0.0 { (self.walked / (40.0 * self.s) * std::f64::consts::PI).sin().abs() * hop * self.s } else { 0.0 };
                    let squash = if hop > 0.0 { lift < hop * self.s * 0.2 } else { self.frame % 2 == 0 };
                    (self.pet_sprite(mood, self.dir, squash), self.px, floor - lift, false, speed >= 700.0)
                }
                None => (self.pet_sprite("normal", self.dir, false), self.px, floor, false, false),
            },
            _ => {
                self.pet_win.hide();
                games::film::shot("pet", None, 0, 0, 1);
                return;
            }
        };
        let mut cv = Canvas::new(32 * p, (GH + HEAD) * p);
        cv.sprite(&g, 0, HEAD * p, p);
        if stars {
            // three little stars circling over its head
            let top = g.keys().map(|c| c.1).min().unwrap_or(10) + HEAD;
            for i in 0..3 {
                let a = now * 5.0 + i as f64 * 2.094;
                let (x, y) = (16.0 + a.cos() * 7.0, top as f64 - 3.0 + a.sin() * 1.6);
                cv.rect((x * pf) as i32, (y * pf) as i32, (x * pf) as i32 + p, (y * pf) as i32 + p, 0xffd23f);
            }
        }
        if dust {
            // a few puffs at its feet
            let base = (GH + HEAD) * p - p;
            for i in 0..4 {
                let k = ((now * 3.0 + i as f64 * 0.25) % 1.0) as f64;
                let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                let x = 16.0 + side * (5.0 + k * 6.0) - self.dir as f64 * 3.0;
                let y = base as f64 / pf - k * 2.0;
                if k < 0.8 {
                    cv.rect((x * pf) as i32, (y * pf) as i32, (x * pf) as i32 + p, (y * pf) as i32 + p, 0xd8d2c4);
                }
            }
        }
        let x = (cx - 16.0 * pf) as i32;
        let y = (bottom - (GH + HEAD) as f64 * pf) as i32;
        self.pet_win.present(&cv, x, y);
        games::film::shot("pet", Some(&cv), x, y, 1);
        shot("pet", &cv);
        if std::env::var_os("BLIP_HOOPS_SEQ").is_some() && self.seq < 4000 {
            self.seq += 1;
            let name = format!("seq-{:04}-{:?}", self.seq, self.phase).replace(['(', ')', '.'], "");
            shot(&name, &cv);
        }
    }

    // ------------------------------------------------ the pet on the ground
    /// What it does to get back to the slingshot: a different little routine every time.
    fn routine(&mut self, scored: bool) -> Vec<Step> {
        const N: usize = 8;
        let mut k = (self.rand() * N as f64) as usize % N;
        if k == self.last_routine {
            k = (k + 1 + (self.rand() * (N - 1) as f64) as usize) % N;
        }
        if !self.a.routines.is_empty() {
            k = self.a.routines[self.shots as usize % self.a.routines.len()] % N;
        }
        self.last_routine = k;
        let m = if scored { "happy" } else { "normal" };
        let up = pose(0.3, "normal");
        let r = match k {
            // a plain stroll back
            0 => vec![up, walk(380.0, m)],
            // a dash, kicking up dust
            1 => vec![pose(0.2, "happy"), walk(760.0, "happy")],
            // hopping along
            2 => vec![up, Step::Walk { speed: 470.0, hop: 13.0, part: 1.0, mood: m }],
            // sees stars for a moment, then walks it off
            3 => vec![Step::Pose { secs: 1.3, mood: "sick", face: 0, shake: false, stars: true, cheer: false }, walk(300.0, "normal")],
            // shakes itself off, then trots back
            4 => vec![Step::Pose { secs: 0.7, mood: "normal", face: 0, shake: true, stars: false, cheer: false }, walk(560.0, m)],
            // doesn't bother getting up: rolls back
            5 => vec![Step::Roll { speed: 900.0 }, pose(0.25, "happy")],
            // halfway there, stops to look back at the hoop
            6 => vec![
                up,
                Step::Walk { speed: 400.0, hop: 0.0, part: 0.5, mood: m },
                Step::Pose { secs: 0.8, mood: m, face: 1, shake: false, stars: false, cheer: false },
                walk(520.0, m),
            ],
            // a cheer after a basket (a sigh after a miss), then a skip back
            _ if scored => vec![
                Step::Pose { secs: 0.9, mood: "happy", face: 0, shake: false, stars: false, cheer: true },
                Step::Walk { speed: 520.0, hop: 6.0, part: 1.0, mood: "happy" },
            ],
            // after a miss: a look up at the hoop, then hopping back for another go
            _ => vec![
                Step::Pose { secs: 0.7, mood: "normal", face: 1, shake: false, stars: false, cheer: false },
                Step::Walk { speed: 470.0, hop: 10.0, part: 1.0, mood: "normal" },
            ],
        };
        log(&format!("walks back: routine {k}"));
        r
    }

    fn walk_tick(&mut self, now: f64, dt: f64) {
        let Some(step) = self.plan.front().copied() else {
            // there: hop into the pouch
            self.hop_from = (self.px, self.work.bottom - self.sim.r);
            self.phase = Phase::Hopping(now);
            return;
        };
        let t = now - self.step_t0;
        let stand = self.stand_x();
        let moving = |g: &mut Game, speed: f64, part: f64| -> bool {
            let goal = *g.goal.get_or_insert(g.px + (stand - g.px) * part);
            let v = speed * g.s * dt;
            let d = goal - g.px;
            if d.abs() > 1.0 {
                g.dir = if d < 0.0 { -1 } else { 1 };
            }
            g.walked += v.min(d.abs());
            if d.abs() <= v {
                g.px = goal;
                true
            } else {
                g.px += v * d.signum();
                false
            }
        };
        let done = match step {
            Step::Pose { secs, .. } => t >= secs,
            Step::Walk { speed, part, .. } => moving(self, speed, part),
            Step::Roll { speed } => {
                let before = self.px;
                let d = moving(self, speed, 1.0);
                self.roll_spin += (self.px - before) / self.sim.r;
                d
            }
        };
        // legs: quicker steps the faster it goes
        let every = match step {
            Step::Walk { speed, .. } => (40.0 / speed).clamp(0.05, 0.14),
            _ => 0.25,
        };
        if now >= self.next_frame {
            self.frame = self.frame.wrapping_add(1);
            self.blink = self.rand() < 0.08;
            self.next_frame = now + every;
        }
        if done {
            self.plan.pop_front();
            self.step_t0 = now;
            self.goal = None;
            self.walked = 0.0;
            if let Some(Step::Walk { .. }) = self.plan.front() {
                self.dir = if stand < self.px { -1 } else { 1 };
            }
        }
    }

    // ------------------------------------------------ the loop
    fn tick(&mut self) {
        let now = self.now();
        let dt = (now - self.last).clamp(0.0, 0.05);
        self.last = now;
        if self.move_hoop && (self.show.is_none() || matches!(self.phase, Phase::Ready | Phase::Pulling)) {
            // the celebration is over (or it's time for the next shot): the hoop goes somewhere new
            self.move_hoop = false;
            if let Some(show) = &mut self.show {
                show.t0 = f64::MIN;
            }
            self.place_hoop();
            self.draw_hoop();
        }
        match self.phase {
            Phase::Walking => self.walk_tick(now, dt),
            Phase::Hopping(t0) => {
                if now - t0 >= 0.5 {
                    self.phase = Phase::Ready;
                    self.pull = self.anchor;
                    self.settled = now;
                }
            }
            Phase::Ready => {
                if self.a.shots.map_or(false, |n| self.shots >= n) {
                    self.stop(now);
                } else if let (true, Some(to), false, 2) = (self.a.auto, self.a.move_to, self.moved_once, self.shots) {
                    // test: take the game to another screen
                    self.moved_once = true;
                    let (w, sc) = platform::work_area_at(to.0, to.1);
                    self.relocate(w, sc, now);
                } else if self.a.auto && now - self.settled > 0.4 {
                    self.auto_shot(now);
                }
            }
            Phase::Pulling => {
                let (mx, my) = platform::cursor();
                let (dx, dy) = (mx - self.anchor.0, my - self.anchor.1);
                let d = dx.hypot(dy).max(1e-6);
                let k = d.min(self.pull_r) / d;
                // never below the ground
                let low = self.work.bottom - self.sim.r - 2.0 * self.s;
                self.pull = (self.anchor.0 + dx * k, (self.anchor.1 + dy * k).min(low));
                if !platform::left_button_down() {
                    self.release(now);
                }
            }
            Phase::Moving => {
                let (mx, my) = platform::cursor();
                self.sling_at = ((mx - self.grab.0) as i32, (my - self.grab.1) as i32);
                self.anchor = (self.sling_at.0 as f64 + self.anchor_off.0, self.sling_at.1 as f64 + self.anchor_off.1);
                self.pull = self.anchor;
                if !platform::left_button_down() {
                    let (w, sc) = platform::work_area_at(mx, my);
                    self.relocate(w, sc, now);
                }
            }
            Phase::Flying => {
                for e in self.sim.step(dt) {
                    match e {
                        Ev::Score => self.basket(now),
                        Ev::Rim | Ev::Board => self.shake = now,
                        Ev::Wall | Ev::Ceiling => {}
                        Ev::Bounce(_) => {
                            self.squash_until = now + 0.08;
                            self.landed = true;
                        }
                        Ev::Stop => {
                            self.landed = true;
                            self.ball_done(now);
                        }
                    }
                }
            }
            Phase::Leaving(t0) => {
                if now - t0 >= 0.5 {
                    self.px = self.stand_x();
                    self.done = true;
                }
            }
            Phase::Carried(off) => {
                let (mx, my) = platform::cursor();
                self.px = mx - off.0;
                self.py = (my - off.1).min(self.work.bottom);
                if !platform::left_button_down() {
                    self.drop_pet(now);
                }
            }
            Phase::Falling => {
                self.drop_vy += 1500.0 * self.s * dt;
                self.py += self.drop_vy * dt;
                if self.py >= self.work.bottom {
                    self.py = self.work.bottom;
                    self.phase = Phase::Walking;
                    self.plan = VecDeque::from(vec![pose(0.25, "happy"), walk(480.0, "happy")]);
                    self.step_t0 = now;
                    self.goal = None;
                    self.walked = 0.0;
                    self.dir = if self.stand_x() < self.px { -1 } else { 1 };
                }
            }
        }
        // sliding the power grip
        if self.adjusting {
            let (_, my) = platform::cursor();
            let (top, bot) = self.gauge_screen();
            self.a.power = ((bot - my) / (bot - top)).clamp(0.0, 1.0);
            if !platform::left_button_down() {
                self.adjusting = false;
                log(&format!("power {:.2}", self.a.power));
            }
        }
        // test: pick it up after it lands
        if self.a.auto && self.a.carry && self.phase == Phase::Walking && self.shots > self.carries {
            self.carries += 1;
            self.py = self.work.bottom;
            self.phase = Phase::Carried((0.0, 0.0));
            let (x, y) = if self.carries == 1 { (self.px - 120.0 * self.s, self.work.bottom - 220.0 * self.s) } else { (self.anchor.0, self.anchor.1 + self.sim.r) };
            self.px = x;
            self.py = y;
            self.drop_pet(now);
        }
        // coins reach the label
        let flying = self.coin_fx.as_ref().is_some_and(|c| now - c.t0 < 0.9) as u64 + self.show.as_ref().map_or(0, |s| s.coins - s.arrived(now));
        self.coins_shown = self.coins_paid - flying;
        let busy_coins = self.coin_fx.as_ref().is_some_and(|c| now - c.t0 < 1.1) || self.show.is_some();
        self.draw_sling(now);
        self.draw_pet(now);
        self.draw_aim();
        self.draw_show(now);
        if now - self.swish < 0.8 || now - self.shake < 0.25 || now - self.pop < 0.45 || busy_coins {
            self.draw_hoop();
        }
    }

    /// The shot is over: it gets up where it stopped and makes its way back.
    fn ball_done(&mut self, now: f64) {
        self.sim.flying = false;
        self.px = self.sim.x;
        self.roll_spin = self.sim.spin;
        let scored = self.sim.scored;
        self.plan = VecDeque::from(self.routine(scored));
        self.step_t0 = now;
        self.goal = None;
        self.walked = 0.0;
        self.dir = if self.stand_x() < self.px { -1 } else { 1 };
        self.phase = Phase::Walking;
        self.move_hoop = scored;
        self.draw_hoop();
    }

    /// Let go of the carried pet: on the slingshot it goes straight into the pouch; anywhere
    /// else it drops to the ground and walks back from there.
    fn drop_pet(&mut self, now: f64) {
        let centre = (self.px, self.py - 7.5 * self.p as f64);
        if (centre.0 - self.anchor.0).hypot(centre.1 - self.anchor.1) < 80.0 * self.s {
            self.phase = Phase::Ready;
            self.pull = self.anchor;
            self.settled = now;
            self.plan.clear();
            log("carried back to the slingshot");
        } else {
            self.drop_vy = 0.0;
            self.phase = Phase::Falling;
            log("dropped on the way");
        }
    }

    /// The power grip's track along the trunk (slingshot window px): (top, bottom).
    fn gauge(&self, fork_y: f64, floor: f64) -> (f64, f64) {
        let pf = self.p as f64;
        (fork_y + 4.0 * pf, floor - 6.0 * pf)
    }

    /// The same, on screen.
    fn gauge_screen(&self) -> (f64, f64) {
        let fork_y = self.anchor_off.1 + 7.0 * self.p as f64;
        let floor = self.sling_cv.h.max(1) as f64;
        let (a, b) = self.gauge(fork_y, floor);
        (a + self.sling_at.1 as f64, b + self.sling_at.1 as f64)
    }

    /// Launch speed for the power setting: 60% to 140% of normal.
    fn power_k(&self) -> f64 {
        0.6 + 0.8 * self.a.power
    }

    fn basket(&mut self, now: f64) {
        self.score += 1;
        self.swish = now;
        self.pop = now;
        let reward = Reward::of(&self.sim.tricks());
        let coins = pay(&mut self.purse, reward.times);
        self.coins_paid += coins;
        if reward.special() {
            let h = self.sim.hoop;
            let at = (h.x + h.w / 2.0, h.y + if self.sim.from_below { -4.0 } else { 2.0 } * self.p as f64);
            self.show = Some(Show { t0: now, at, counter: self.counter, times: reward.times, name: reward.name(), coins, s: self.s });
        } else if coins > 0 {
            self.coin_fx = Some(CoinFx { t0: now + 0.15 });
        }
        self.draw_hoop(); // (so the counter's place is known)
        if let Some(show) = &mut self.show {
            show.counter = if coins > 0 { self.counter } else { show.at };
        }
        log(&format!("score! {} {:?} x{} (+{coins}, {} in all)", self.score, reward.name(), reward.times, self.coins_paid));
    }

    /// The slingshot was let go of at a new spot: set the game up on the screen it's over
    /// (or back where it was).
    fn relocate(&mut self, work: Rect, scale: f64, now: f64) {
        let moved = (work.left, work.top, work.right, work.bottom) != (self.work.left, self.work.top, self.work.right, self.work.bottom);
        self.layout(work, scale);
        if moved {
            self.place_hoop();
            log(&format!("moved to the screen at {:.0},{:.0}", work.left, work.top));
        }
        self.draw_hoop();
        self.phase = Phase::Ready;
        self.settled = now;
    }

    fn release(&mut self, now: f64) {
        let (dx, dy) = (self.anchor.0 - self.pull.0, self.anchor.1 - self.pull.1);
        if dx.hypot(dy) < 18.0 * self.s {
            // barely pulled: put it back
            self.pull = self.anchor;
            self.phase = Phase::Ready;
            return;
        }
        let k = self.vk * self.power_k();
        let (vx, vy) = (dx * k, dy * k);
        self.fire(now, vx, vy);
    }

    fn fire(&mut self, now: f64, vx: f64, vy: f64) {
        self.sim.launch(self.pull.0, self.pull.1, vx, vy);
        self.sim.spin = 0.0;
        self.shots += 1;
        self.released = now;
        self.landed = false;
        self.phase = Phase::Flying;
        log(&format!("shot {} v=({vx:.0},{vy:.0})", self.shots));
    }

    /// Stop the game: out of the pouch first if it's sitting in it.
    fn stop(&mut self, now: f64) {
        match self.phase {
            Phase::Ready | Phase::Pulling | Phase::Moving => {
                self.pull = self.anchor;
                self.released = now;
                self.phase = Phase::Leaving(now);
            }
            Phase::Leaving(_) => {}
            Phase::Carried(_) | Phase::Falling => {
                self.py = self.work.bottom;
                self.done = true;
            }
            Phase::Flying => {
                self.px = self.sim.x;
                self.done = true;
            }
            _ => self.done = true,
        }
    }

    /// Test player: go for one of the tricks (`--tricks`), the way that leaves most room for error.
    fn trick_shot(&mut self, now: f64) {
        let want = self.a.tricks[self.shots as usize % self.a.tricks.len()].to_uppercase();
        if self.aiming.is_none() {
            let vmax = self.pull_r * self.vk * 1.4;
            let hit = |a: i32, k: i32| -> bool {
                let (a, v) = ((a as f64).to_radians(), vmax * k as f64 / 100.0);
                let from = self.pulled(a);
                self.sim.shoot(from.0, from.1, v * a.cos(), -v * a.sin(), |_| false).is_some_and(|s| {
                    let t = s.tricks();
                    if want == "PLAIN" { t.is_empty() } else { t.iter().any(|t| t.short == want) }
                })
            };
            // the middle of the widest run of angles that work
            let mut best = (0, 45, 50);
            for k in (24..100).step_by(3) {
                let mut run = 0;
                for a in -60..172 {
                    run = if hit(a, k) { run + 1 } else { 0 };
                    if run > best.0 {
                        best = (run, a - run / 2, k);
                    }
                }
            }
            log(&format!("going for {want}: {} deg at {}% ({} deg of room)", best.1, best.2, best.0));
            let (a, v) = ((best.1 as f64).to_radians(), vmax * best.2 as f64 / 100.0);
            self.trick_v = (v * a.cos(), -v * a.sin());
            self.aiming = Some(self.now());
            return;
        }
        let from = self.pulled((-self.trick_v.1).atan2(self.trick_v.0));
        if self.pull_back(now, from) {
            self.fire(now, self.trick_v.0, self.trick_v.1);
        }
    }

    /// Pulled back most of the way, to shoot at this angle.
    fn pulled(&self, a: f64) -> (f64, f64) {
        let d = self.pull_r * 0.8;
        (self.anchor.0 - a.cos() * d, (self.anchor.1 + a.sin() * d).min(self.work.bottom - self.sim.r - 2.0 * self.s))
    }

    /// Pull back smoothly for a moment first, like a person would. True once it's there.
    fn pull_back(&mut self, now: f64, from: (f64, f64)) -> bool {
        let t0 = *self.aiming.get_or_insert(now);
        let k = ((now - t0) / 0.6).min(1.0);
        self.pull = (self.anchor.0 + (from.0 - self.anchor.0) * k, self.anchor.1 + (from.1 - self.anchor.1) * k);
        self.phase = Phase::Ready;
        if k < 1.0 {
            return false;
        }
        self.aiming = None;
        true
    }

    /// Test player: aim at the hoop (with a little wobble so it doesn't always score).
    fn auto_shot(&mut self, now: f64) {
        if !self.a.tricks.is_empty() {
            self.trick_shot(now);
            return;
        }
        let vmax = self.pull_r * self.vk;
        let from = self.aim_from();
        if !self.pull_back(now, from) {
            return;
        }
        match self.sim.solve(from.0, from.1, vmax) {
            Some((vx, vy)) => {
                let w = 1.0 + (self.rand() - 0.5) * 0.03;
                self.fire(now, vx * w, vy * w);
            }
            None => self.fire(now, 900.0, -900.0),
        }
    }

    fn press(&mut self, id: WindowId) {
        let (mx, my) = platform::cursor();
        if id == self.hoop_win.id() {
            let (x0, y0, x1, y1) = self.close_rect;
            if (mx as i32) >= x0 && (mx as i32) <= x1 && (my as i32) >= y0 && (my as i32) <= y1 {
                let now = self.now();
                self.stop(now);
            }
            return;
        }
        let (gx0, gy0, gx1, gy1) = self.grip_rect;
        if id == self.sling.id() && mx >= gx0 && mx <= gx1 && my >= gy0 && my <= gy1 && !matches!(self.phase, Phase::Pulling | Phase::Moving) {
            self.adjusting = true;
            return;
        }
        if id == self.pet_win.id() && (self.phase == Phase::Walking || (self.phase == Phase::Flying && self.landed)) {
            // picked up: carry it back (or anywhere)
            let now = self.now();
            if self.phase == Phase::Flying {
                let feet = self.sim.y + self.sim.r;
                self.ball_done(now);
                self.py = feet;
            } else {
                self.py = self.work.bottom;
            }
            self.phase = Phase::Carried((mx - self.px, my - self.py));
            log("picked up");
            return;
        }
        if id == self.sling.id() && self.phase == Phase::Ready {
            let r = self.sim.r * 1.4;
            if (mx - self.anchor.0).hypot(my - self.anchor.1) <= r {
                self.phase = Phase::Pulling;
            } else {
                // grabbed the wood: carry the whole slingshot (pet and all) somewhere else
                self.grab = (mx - self.sling_at.0 as f64, my - self.sling_at.1 as f64);
                self.phase = Phase::Moving;
            }
        }
    }

    fn overlay_size(&self, id: WindowId) -> Option<winit::dpi::PhysicalSize<u32>> {
        [&self.sling, &self.hoop_win, &self.pet_win, &self.fx_win]
            .into_iter()
            .find(|o| o.id() == id)
            .map(|o| winit::dpi::PhysicalSize::new(o.w.max(1) as u32, o.h.max(1) as u32))
    }
}

struct Runner {
    game: Option<Game>,
    reported: bool,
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
            if let Some(size) = g.overlay_size(id) {
                let _ = inner_size_writer.request_inner_size(size);
            }
        }
        if let WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } = event {
            g.press(id);
        }
        if let WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } = event {
            let now = g.now();
            g.stop(now); // right-click anywhere on the game: stop
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(g) = self.game.as_mut() else { return };
        g.tick();
        if g.done {
            if !std::mem::replace(&mut self.reported, true) {
                say(&format!("{{\"score\":{},\"shots\":{},\"x\":{:.0},\"y\":{:.0},\"power\":{:.2}}}", g.score, g.shots, g.px, g.work.bottom - 2.0, g.a.power));
            }
            el.exit();
            return;
        }
        el.set_control_flow(ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(15)));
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
    let mut runner = Runner { game: None, reported: false };
    let _ = event_loop.run_app(&mut runner);
    games::film::done();
}
