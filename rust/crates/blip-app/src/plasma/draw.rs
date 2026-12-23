//! Plasma's looks. Everything is drawn small, a canvas pixel a cell, and blown up when it's shown
//! (`Overlay::present_cells`), so a glow all over the screen costs next to nothing.
//!
//! On the desktop only what's part of the game is drawn, the rest stays see-through. What's behind
//! it can be anything, so light alone won't do: everything that glows has a dark edge, and shows on
//! a white page as well as on a black one. In the box light simply adds up.
//!
//! The plasma is a sheet of heat: the bolt writes "white hot" wherever it goes, every cell cools
//! down on its own, and a cell's colour depends on how hot it is (white, then the bolt's colour,
//! then violet, then gone). That's the trail and the charge's glow. What a bounce leaves is drawn on
//! top of it (`Stage::bounce`): it has to be gone long before the trail is.

use blip_core::Rng;
use blip_pet::sprites::{Sprite, GH};
use blip_ui::Canvas;

use super::games::fx::{color, fill, mix, text, OUT};
use super::looks::{self, Place};
use super::world::{Block, Court, Kind, Level, Room, FLOOR, H, LEFT, RIGHT, TOP, W};

pub const CYAN: u32 = 0x35e4ff;
const VIOLET: u32 = 0x7d5cff;
const DEEP: u32 = 0x2b1a78;
const WARM: u32 = 0xffb02e;
const EMBER: u32 = 0xff5a26;
const PINK: u32 = 0xff3d8b;
const RED: u32 = 0xff2f5e;
pub const DIM: u32 = 0x8b86c4;

const HOT: f32 = 1000.0;
/// a trail cools to a third in this many seconds
const COOL: f64 = 0.42;

/// how long a level's walls take to come in from the screen's edges, and the last one's to leave
pub const COMES: f64 = 0.62;
const LEAVES: f64 = 0.26;

/// The first hue of the bolt's own colour, if it isn't the usual one: 8 of them, for the ones that
/// change on the way.
pub const OWN: u8 = 8;

/// The colours heat goes through, one row for each hue: 0 is the bolt's cyan (or its own colour), 2..=6
/// are the multipliers' colours, 7 is red (a void), and from `OWN` on it's the bolt's own colour. In the box they're added to what's there; over the
/// desktop they cover it, from a white core to a dark violet haze.
fn heat_colors(boxed: bool, glow: usize) -> Vec<[u32; 256]> {
    (0..16u64)
        .map(|h| {
            let own = looks::glow(glow, if h < 8 { 0.2 } else { (h - 8) as f64 / 8.0 });
            let c = match h {
                0 | 1 | 8.. => own.main,
                7 => RED,
                h => color(h),
            };
            // what it goes through as it cools: embers for the warm ones
            let low = if h < 2 || h > 7 { own.low } else { mix(c, if matches!(h, 3 | 4 | 7) { EMBER } else { VIOLET }, 0.55) };
            let cold = mix(low, if h < 2 || h > 7 { own.deep } else { DEEP }, 0.7);
            std::array::from_fn(|i| {
                let t = i as f64 / 255.0;
                if !boxed {
                    return match t {
                        t if t > 0.72 => ink(mix(c, 0xffffff, ((t - 0.72) / 0.2).min(1.0)), 1.0),
                        t if t > 0.34 => ink(mix(low, c, ((t - 0.34) / 0.3).min(1.0)), 0.8 + 0.2 * (t - 0.34) / 0.38),
                        t => ink(mix(cold, low, t / 0.34), 0.8 * (t / 0.34).powf(0.9)),
                    };
                }
                match t {
                    t if t > 0.7 => mix(c, 0xffffff, ((t - 0.7) / 0.2).min(1.0)),
                    t if t > 0.3 => mix(low, c, (t - 0.3) / 0.4),
                    t => mix(0, mix(cold, low, t / 0.3), (t / 0.3).powf(1.2)),
                }
            })
        })
        .collect()
}

struct Spark {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    age: f64,
    life: f64,
    c: u32,
}

struct Ring {
    x: f64,
    y: f64,
    age: f64,
    life: f64,
    to: f64,
    c: u32,
}

/// A thin line of light flying off a bounce.
struct Streak {
    x: f64,
    y: f64,
    /// how far it's come: it's never longer than that
    far: f64,
    vx: f64,
    vy: f64,
    age: f64,
    life: f64,
    c: u32,
}

/// The light that runs along a wall from where it was hit, both ways and round its corners.
struct Ripple {
    /// the cells it runs over: which, how far along the wall, and how bright it gets (1: the wall's
    /// own rim, less: right in front of it)
    cells: Vec<(usize, f32, f32)>,
    age: f64,
    life: f64,
    reach: f64,
    hue: u8,
}

/// The point where the path turns.
struct Glint {
    x: f64,
    y: f64,
    age: f64,
    size: f64,
    c: u32,
}

/// how long a glint shows
const GLINT: f64 = 0.26;

/// A little "x3" floating up from a bounce.
struct Pop {
    x: f64,
    y: f64,
    age: f64,
    what: String,
    c: u32,
}

/// One of a level's blocks on the desktop, drawn once.
struct Piece {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    px: Vec<u32>,
    /// the screen it's on: it doesn't show anywhere else
    room: Room,
    /// how far off it starts, out of sight
    from: (f64, f64),
    edges: Vec<((f64, f64), (f64, f64))>,
    hue: u8,
    here: bool,
}

pub struct Stage {
    boxed: bool,
    w: i32,
    h: i32,
    /// the box with its walls, drawn once a level
    back: Vec<u32>,
    /// on the desktop: the level's blocks, and the last one's on their way out
    pieces: Vec<Piece>,
    gone: Vec<Piece>,
    /// since the blocks changed
    t: f64,
    voids: Vec<usize>,
    heat: Vec<f32>,
    hue: Vec<u8>,
    /// the part of every row with any heat in it
    warm: Vec<(i32, i32)>,
    colors: Vec<[u32; 256]>,
    sparks: Vec<Spark>,
    rings: Vec<Ring>,
    streaks: Vec<Streak>,
    ripples: Vec<Ripple>,
    glints: Vec<Glint>,
    pops: Vec<Pop>,
    pub rng: Rng,
    shake: f64,
}

/// A cell of the box.
fn at(x: i32, y: i32) -> usize {
    (y * W + x) as usize
}

/// A colour with some strength, ready to lay over what's there.
fn ink(c: u32, a: f64) -> u32 {
    let a = (a.clamp(0.0, 1.0) * 255.0).round() as u32;
    let part = |s: u32| (((c >> s) & 255) * a / 255) << s;
    (a << 24) | part(16) | part(8) | part(0)
}

/// Lay it over.
fn over(d: u32, src: u32) -> u32 {
    let keep = 255 - (src >> 24);
    match keep {
        0 => src,
        255 => d,
        _ => {
            let (rb, ag) = (d & 0x00ff_00ff, (d >> 8) & 0x00ff_00ff);
            src + (((rb * keep) >> 8) & 0x00ff_00ff) + (((ag * keep) >> 8) & 0x00ff_00ff) * 256
        }
    }
}

fn add(d: u32, c: u32) -> u32 {
    let ch = |s: u32| (((d >> s) & 255) + ((c >> s) & 255)).min(255) << s;
    (d & 0xff00_0000) | ch(16) | ch(8) | ch(0)
}

/// Distance from a point to a line from a to b.
fn off_line(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (ex, ey) = (b.0 - a.0, b.1 - a.1);
    let k = (((p.0 - a.0) * ex + (p.1 - a.1) * ey) / (ex * ex + ey * ey).max(1e-9)).clamp(0.0, 1.0);
    (p.0 - a.0 - ex * k).hypot(p.1 - a.1 - ey * k)
}

impl Stage {
    pub fn new(c: &Court, l: &Level, glow: usize) -> Stage {
        let (w, h) = c.size();
        let n = (w * h) as usize;
        let mut s = Stage {
            boxed: c.boxed,
            w,
            h,
            back: vec![],
            pieces: vec![],
            gone: vec![],
            t: 9.0,
            voids: vec![],
            heat: vec![0.0; n],
            hue: vec![0; n],
            warm: vec![(0, 0); h as usize],
            colors: heat_colors(c.boxed, glow),
            sparks: vec![],
            rings: vec![],
            streaks: vec![],
            ripples: vec![],
            glints: vec![],
            pops: vec![],
            rng: Rng::new(),
            shake: 0.0,
        };
        s.set(c, l);
        s
    }

    /// A new level: the box is drawn again; on the desktop its blocks come in, and the old ones go.
    pub fn set(&mut self, c: &Court, l: &Level) {
        self.voids = vec![];
        if self.boxed {
            self.back = back(l);
        } else {
            self.clear();
            self.pieces = l.blocks.iter().filter(|b| b.kind != Kind::Edge).filter_map(|b| piece(b, c)).collect();
        }
        for b in l.blocks.iter().filter(|b| b.kind == Kind::Void) {
            let span = |f: fn(&(f64, f64)) -> f64, most: i32| b.pts.iter().map(f).fold((most, 0), |s, v| (s.0.min(v as i32), s.1.max(v.ceil() as i32).min(most)));
            let ((x0, x1), (y0, y1)) = (span(|p| p.0, self.w), span(|p| p.1, self.h));
            for (x, y) in (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))) {
                if b.distance(x as f64 + 0.5, y as f64 + 0.5) == 0.0 {
                    self.voids.push((y * self.w + x) as usize);
                }
            }
        }
        self.sparks.clear();
        self.streaks.clear();
        self.ripples.clear();
        self.glints.clear();
        self.pops.clear();
    }

    /// Everything goes back to where it came from.
    /// Another colour for the bolt.
    pub fn glow(&mut self, glow: usize) {
        self.colors = heat_colors(self.boxed, glow);
    }

    pub fn clear(&mut self) {
        self.gone = std::mem::take(&mut self.pieces);
        self.voids.clear();
        self.t = 0.0;
    }

    // ------------------------------------------------ heat
    /// Heat along a line: `hot` 0..1 in the middle, fading out `wide` cells to each side.
    pub fn burn(&mut self, a: (f64, f64), b: (f64, f64), wide: f64, hot: f64, hue: u8) {
        let (left, right, top, floor) = if self.boxed { (LEFT - 1.0, RIGHT + 1.0, TOP - 1.0, FLOOR + 1.0) } else { (0.0, self.w as f64, 0.0, self.h as f64) };
        let (y0, y1) = ((a.1.min(b.1) - wide).max(top) as i32, (a.1.max(b.1) + wide).min(floor) as i32);
        let (ex, ey) = (b.0 - a.0, b.1 - a.1);
        for y in y0..=y1.min(self.h - 1) {
            // only the part of this row that's near the line
            let (mut k0, mut k1) = (0.0f64, 1.0f64);
            if ey.abs() > 1e-6 {
                let (p, q) = ((y as f64 - wide - a.1) / ey, (y as f64 + 1.0 + wide - a.1) / ey);
                (k0, k1) = (p.min(q).clamp(0.0, 1.0), p.max(q).clamp(0.0, 1.0));
            }
            let (p, q) = (a.0 + ex * k0, a.0 + ex * k1);
            let (x0, x1) = ((p.min(q) - wide).max(left) as i32, ((p.max(q) + wide).min(right) as i32).min(self.w - 1));
            let mut hit = (i32::MAX, 0);
            for x in x0..=x1 {
                let d = off_line((x as f64 + 0.5, y as f64 + 0.5), a, b);
                if d >= wide {
                    continue;
                }
                let k = 1.0 - d / wide;
                let h = HOT * (hot * (k * 1.6).min(1.0) * k.sqrt()) as f32;
                let i = (y * self.w + x) as usize;
                if h > self.heat[i] {
                    self.heat[i] = h;
                    self.hue[i] = hue;
                    hit = (hit.0.min(x), x + 1);
                }
            }
            if hit.1 > 0 {
                let w = &mut self.warm[y as usize];
                *w = if w.1 > w.0 { (w.0.min(hit.0), w.1.max(hit.1)) } else { hit };
            }
        }
    }

    /// A crooked little lightning from a to b.
    pub fn arc(&mut self, a: (f64, f64), b: (f64, f64), hot: f64, hue: u8) {
        let n = ((b.0 - a.0).hypot(b.1 - a.1) / 5.0).ceil().max(2.0) as i32;
        let mut from = a;
        for i in 1..=n {
            let k = i as f64 / n as f64;
            let j = if i == n { 0.0 } else { 3.2 };
            let to = (a.0 + (b.0 - a.0) * k + self.rng.range(-j, j), a.1 + (b.1 - a.1) * k + self.rng.range(-j, j));
            self.burn(from, to, 1.3, hot, hue);
            from = to;
        }
    }

    pub fn spray(&mut self, x: f64, y: f64, n: u32, toward: Option<(f64, f64)>, speed: f64, c: u32) {
        for _ in 0..n {
            let a = match toward {
                Some(d) => d.1.atan2(d.0) + self.rng.range(-1.25, 1.25),
                None => self.rng.range(0.0, std::f64::consts::TAU),
            };
            let v = speed * self.rng.range(0.35, 1.0);
            let c = if self.rng.f() < 0.35 { 0xffffff } else { c };
            let life = self.rng.range(0.22, 0.6);
            self.sparks.push(Spark { x, y, vx: a.cos() * v, vy: a.sin() * v, age: 0.0, life, c });
        }
        let over = self.sparks.len().saturating_sub(260);
        self.sparks.drain(..over);
    }

    /// It bounced: hit the wall `at` this point, facing `n`, turned at `turn` and is off along `out`.
    /// `k` 0..1 is how far along a chain it is: the first one's quiet, each a little stronger.
    pub fn bounce(&mut self, l: &Level, at: (f64, f64), n: (f64, f64), turn: (f64, f64), out: (f64, f64), k: f64, hue: u8) {
        // the wall: light running off both ways
        let reach = 34.0 + 26.0 * k;
        self.ripples.push(Ripple { cells: rim(l, self.boxed, (self.w, self.h), at, reach), age: 0.0, life: 0.4 + 0.1 * k, reach, hue });
        // the path: a clean point where it turns, with nothing else lying about there
        self.sparks.retain(|s| (s.x - turn.0).hypot(s.y - turn.1) > 14.0);
        let c = color(hue as u64);
        self.glints.push(Glint { x: turn.0, y: turn.1, age: 0.0, size: 4.0 + 3.0 * k, c });
        // sparks the way it goes, between its path and the wall, and a few skidding along the wall
        let on = out.0 * -n.1 + out.1 * n.0;
        let steep = on.abs() < 0.25;
        let body = mix(c, if matches!(hue, 3 | 4) { EMBER } else { VIOLET }, 0.25);
        let many = (6.0 + 4.0 * k) as u32;
        for i in 0..many {
            // (straight at the wall there's no way on: some go either way)
            let side = if steep { if i % 2 == 0 { 1.0 } else { -1.0 } } else { on.signum() };
            let t = (-n.1 * side, n.0 * side);
            let skid = i % 4 == 3;
            // from the wall (0) up to straight off it (1)
            let up = (out.0 * n.0 + out.1 * n.1).clamp(0.0, 1.0).asin() / std::f64::consts::FRAC_PI_2;
            // (spread evenly, and neighbours never as fast as each other, or they clump)
            let fan = 0.2 + 0.74 * (i as f64 + self.rng.range(0.3, 0.7)) / many as f64;
            let a = if skid { self.rng.range(0.02, 0.06) } else { up * fan } * std::f64::consts::FRAC_PI_2;
            let v = ([1.0, 0.58, 0.8][i as usize % 3] + self.rng.range(-0.06, 0.06)) * (430.0 + 120.0 * k);
            let (vx, vy) = ((t.0 * a.cos() + n.0 * a.sin()) * v, (t.1 * a.cos() + n.1 * a.sin()) * v);
            let life = self.rng.range(0.2, 0.36);
            self.streaks.push(Streak { x: at.0 + n.0 * 1.5, y: at.1 + n.1 * 1.5, far: 0.0, vx, vy, age: 0.0, life, c: body });
        }
        self.shake(0.9 + 0.9 * k);
    }

    /// Bits of light drawn into the charging pet.
    pub fn gather(&mut self, x: f64, y: f64, c: u32) {
        let (a, d, life) = (self.rng.range(0.0, std::f64::consts::TAU), self.rng.range(20.0, 36.0), self.rng.range(0.18, 0.34));
        let v = d / life;
        self.sparks.push(Spark { x: x + a.cos() * d, y: y + a.sin() * d, vx: -a.cos() * v, vy: -a.sin() * v, age: 0.0, life: life * 0.86, c });
    }

    pub fn ring(&mut self, x: f64, y: f64, to: f64, life: f64, c: u32) {
        self.rings.push(Ring { x, y, age: 0.0, life, to, c });
    }

    pub fn pop(&mut self, x: f64, y: f64, what: String, c: u32) {
        self.pops.push(Pop { x, y, age: 0.0, what, c });
    }

    /// Take the little words away: something bigger is coming.
    pub fn quiet(&mut self) {
        self.pops.clear();
    }

    pub fn shake(&mut self, cells: f64) {
        self.shake = self.shake.max(cells);
    }

    pub fn busy(&self) -> bool {
        let bounced = !self.streaks.is_empty() || !self.ripples.is_empty() || !self.glints.is_empty();
        bounced || self.shake > 0.0 || !self.sparks.is_empty() || !self.rings.is_empty() || !self.pops.is_empty() || self.warm.iter().any(|w| w.1 > w.0) || (!self.boxed && self.t < COMES + 0.1)
    }

    /// Let `dt` seconds pass: heat cools, sparks fly.
    pub fn pass(&mut self, dt: f64) {
        let keep = (-dt / COOL).exp() as f32;
        let less = (110.0 * dt) as f32;
        for (y, warm) in self.warm.iter_mut().enumerate() {
            if warm.1 <= warm.0 {
                continue;
            }
            let row = y * self.w as usize;
            let mut left = (i32::MAX, 0);
            for (x, h) in self.heat[row + warm.0 as usize..row + warm.1 as usize].iter_mut().enumerate() {
                if *h > 0.0 {
                    *h = (*h * keep - less).max(0.0);
                    if *h > 0.0 {
                        let x = warm.0 + x as i32;
                        left = (left.0.min(x), x + 1);
                    }
                }
            }
            *warm = if left.1 > 0 { left } else { (0, 0) };
        }
        self.t += dt;
        if self.t > LEAVES {
            self.gone.clear();
        }
        // a wall that's in its place lights up for a moment
        let mut lit = vec![];
        for (i, p) in self.pieces.iter_mut().enumerate() {
            if !p.here && self.t >= arrives(i) {
                p.here = true;
                lit.extend(p.edges.iter().map(|e| (*e, p.hue)));
            }
        }
        for ((a, b), hue) in lit {
            self.burn(a, b, 3.4, 0.7, hue);
        }
        let drag = (-dt * 3.0).exp();
        self.sparks.retain_mut(|s| {
            s.age += dt;
            s.x += s.vx * dt;
            s.y += s.vy * dt;
            if s.age > 0.05 {
                s.vx *= drag;
                s.vy *= drag;
            }
            s.age < s.life
        });
        self.rings.retain_mut(|r| {
            r.age += dt;
            r.age < r.life
        });
        let slows = (-dt * 8.0).exp();
        self.streaks.retain_mut(|s| {
            s.age += dt;
            s.x += s.vx * dt;
            s.y += s.vy * dt;
            s.far += s.vx.hypot(s.vy) * dt;
            (s.vx, s.vy) = (s.vx * slows, s.vy * slows);
            s.age < s.life
        });
        self.ripples.retain_mut(|r| {
            r.age += dt;
            r.age < r.life
        });
        self.glints.retain_mut(|g| {
            g.age += dt;
            g.age < GLINT
        });
        self.pops.retain_mut(|p| {
            p.age += dt;
            p.age < 0.8
        });
        self.shake = if self.shake < 0.4 { 0.0 } else { self.shake * (-dt * 14.0).exp() };
    }

    // ------------------------------------------------ painting
    /// What's behind everything: the box, a bit darker while something charges up (`dark` 0..1);
    /// on the desktop just the level's blocks.
    pub fn paint_back(&mut self, cv: &mut Canvas, dark: f64, now: f64) {
        // a void crawls, slowly
        let tick = (now * 9.0) as u32;
        let crawl = |i: usize| (i as u32).wrapping_mul(2_654_435_761).wrapping_add(tick.wrapping_mul(0x9e37_79b9)).rotate_left(13).wrapping_mul(0x85eb_ca6b) >> 24;
        if self.boxed {
            cv.px.copy_from_slice(&self.back);
            if dark > 0.0 {
                let k = 256 - (dark * 120.0) as u32;
                for p in cv.px.iter_mut() {
                    let (rb, g) = (*p & 0x00ff_00ff, *p & 0x0000_ff00);
                    *p = (*p & 0xff00_0000) | (((rb * k) >> 8) & 0x00ff_00ff) | (((g * k) >> 8) & 0x0000_ff00);
                }
            }
        } else {
            cv.px.fill(0);
            for p in &self.gone {
                let k = (self.t / LEAVES).min(1.0);
                p.paint(cv, k * k);
            }
            for (i, p) in self.pieces.iter().enumerate() {
                let k = 1.0 - ((arrives(i) - self.t) / FLIES).clamp(0.0, 1.0);
                p.paint(cv, (1.0 - k).powi(3));
            }
            if self.t < COMES {
                return;
            }
        }
        for i in &self.voids {
            let r = crawl(*i);
            if r > 236 {
                cv.px[*i] = 0xff00_0000 | mix(0x3a0618, RED, (r - 236) as f64 / 19.0);
            }
        }
    }

    pub fn paint_heat(&self, cv: &mut Canvas) {
        for (y, warm) in self.warm.iter().enumerate() {
            let row = y * self.w as usize;
            for i in row + warm.0 as usize..row + warm.1 as usize {
                let h = self.heat[i];
                if h >= 4.0 {
                    let c = self.colors[self.hue[i] as usize & 15][(h * 0.255) as usize & 255];
                    cv.px[i] = if self.boxed { add(cv.px[i], c) } else { over(cv.px[i], c) };
                }
            }
        }
    }

    /// What bounces leave: light running along the walls, sparks, and the points of the path.
    pub fn paint_bounces(&self, cv: &mut Canvas) {
        for r in &self.ripples {
            let k = r.age / r.life;
            // (it's there at once, wider than the pet, and then runs)
            let front = 10.0 + (r.reach - 8.0) * (1.0 - (1.0 - k).powi(2));
            for (i, d, bright) in &r.cells {
                // a short bright piece runs ahead, weaker the farther it's come, and little stays behind
                let behind = front - *d as f64;
                if behind < 0.0 {
                    continue;
                }
                let far = *d as f64 / (r.reach + 2.0);
                let b = (-(behind - 6.0).max(0.0) / 6.0).exp() * (1.0 - far * far) * (1.0 - k * k);
                if b < 0.04 {
                    continue;
                }
                // (the colours of heat: they show on anything)
                let c = self.colors[r.hue as usize & 7][(b * *bright as f64 * 250.0) as usize & 255];
                let under = cv.px[*i];
                cv.px[*i] = match (self.boxed, *bright > 0.5) {
                    (false, _) => over(under, c),
                    (true, false) => add(under, c),
                    // (added to a bright rim, any colour would end up another one, or white)
                    (true, true) => under & 0xff00_0000 | mix(under & 0xff_ffff, self.colors[r.hue as usize & 7][(100.0 + 105.0 * b) as usize & 255], (b * 1.4).min(1.0)),
                };
            }
        }
        for s in &self.streaks {
            let k = s.age / s.life;
            let a = 1.0 - k * k;
            // from its head back along the way it came
            // (one cell per step the long way, so it's a clean line)
            let n = (s.vx.hypot(s.vy) * 0.022).min(s.far) + 1.0;
            let v = s.vx.abs().max(s.vy.abs()).max(1.0);
            let cell = |i: i32| ((s.x - s.vx / v * i as f64).floor() as i32, (s.y - s.vy / v * i as f64).floor() as i32);
            if !self.boxed {
                // (a thin shadow, to show on a white page)
                for i in 0..n as i32 {
                    let (x, y) = cell(i);
                    fill(cv, x, y + 1, x + 1, y + 2, DEEP, (110.0 * a * (1.0 - i as f64 / n)) as u32);
                }
            }
            for i in 0..n as i32 {
                let (x, y) = cell(i);
                let back = i as f64 / n;
                // (white hot at its head, less so where the page may be white)
                let hue = if self.boxed { 0.3 } else { 0.6 };
                fill(cv, x, y, x + 1, y + 1, mix(0xffffff, s.c, (hue + k + 1.5 * back).min(1.0)), (255.0 * a * (1.0 - 0.6 * back)) as u32);
            }
        }
        for g in &self.glints {
            let k = g.age / GLINT;
            let (x, y) = (g.x as i32, g.y as i32);
            let arm = g.size * (1.0 - k);
            let c = mix(0xffffff, g.c, 0.3 * k);
            for i in 0..=arm as i32 {
                let a = (255.0 * (1.0 - i as f64 / (arm + 1.0)) * (1.0 - k * k)) as u32;
                for (dx, dy) in [(i, 0), (-i, 0), (0, i), (0, -i)] {
                    fill(cv, x + dx, y + dy, x + dx + 1, y + dy + 1, c, a);
                }
            }
            if k < 0.5 {
                fill(cv, x - 1, y - 1, x + 2, y + 2, c, (230.0 * (1.0 - k)) as u32);
            }
        }
    }

    pub fn paint_bits(&self, cv: &mut Canvas) {
        for r in &self.rings {
            let k = r.age / r.life;
            let rad = r.to * (1.0 - (1.0 - k) * (1.0 - k));
            let n = (rad * 5.0).max(10.0) as i32;
            for i in 0..n {
                let a = i as f64 / n as f64 * std::f64::consts::TAU;
                let (x, y) = ((r.x + a.cos() * rad) as i32, (r.y + a.sin() * rad) as i32);
                let thick = 1 + (k < 0.45 && r.to > 17.0) as i32;
                fill(cv, x, y, x + thick, y + thick, mix(0xffffff, r.c, (k * 2.0).min(1.0)), (255.0 * (1.0 - k)) as u32);
            }
        }
        for s in &self.sparks {
            let k = s.age / s.life;
            let a = (255.0 * (1.0 - k * k)) as u32;
            let (x, y) = (s.x as i32, s.y as i32);
            let size = 1 + (k < 0.4 && s.life > 0.35) as i32;
            fill(cv, x, y, x + size, y + size, s.c, a);
            // a short streak behind the fast ones
            let (bx, by) = ((s.x - s.vx * 0.012) as i32, (s.y - s.vy * 0.012) as i32);
            fill(cv, bx, by, bx + 1, by + 1, s.c, a / 2);
        }
        for p in &self.pops {
            let a = (255.0 * ((0.8 - p.age) / 0.25).min(1.0)) as u32;
            let up = 12.0 * (1.0 - (1.0 - p.age / 0.8).powi(3));
            let w = blip_pet::pixfont::text_width(&p.what, 1);
            text(cv, (p.x as i32 - w / 2).clamp(7, (self.w - 8 - w).max(7)), ((p.y - up) as i32 - 3).clamp(if self.boxed { 20 } else { 4 }, self.h - 14), &p.what, 1, p.c, a);
        }
    }

    /// How far everything's shifted right now, in parts of a cell: on the desktop the windows are.
    pub fn shaken(&mut self) -> (f64, f64) {
        if self.shake <= 0.0 { (0.0, 0.0) } else { (self.rng.range(-self.shake, self.shake), self.rng.range(-self.shake, self.shake)) }
    }

    /// Everything in the box shifted a little, when something hits hard.
    pub fn paint_shake(&mut self, cv: &mut Canvas) {
        if self.shake <= 0.0 {
            return;
        }
        let (sx, sy) = (self.rng.range(-self.shake, self.shake).round() as i32, self.rng.range(-self.shake, self.shake).round() as i32);
        if (sx, sy) == (0, 0) {
            return;
        }
        // (the frame and the score stay where they are)
        let (x0, x1, y0, y1) = (LEFT as i32, RIGHT as i32, TOP as i32, FLOOR as i32);
        let from = cv.px.clone();
        for y in y0..y1 {
            for x in x0..x1 {
                cv.px[at(x, y)] = from[at((x - sx).clamp(x0, x1 - 1), (y - sy).clamp(y0, y1 - 1))];
            }
        }
    }
}

/// The cells along the walls around a point where one was hit, as far as `reach`: which, how far
/// along the wall, and how bright it gets (1: the wall's own rim). It goes round corners, from a wall
/// on to the floor it stands on, and from one screen's edge to the next one's.
fn rim(l: &Level, boxed: bool, (w, h): (i32, i32), hit: (f64, f64), reach: f64) -> Vec<(usize, f32, f32)> {
    #[derive(Clone, Copy, PartialEq)]
    enum Is {
        Air,
        Wall,
        /// the end of a screen: solid, but there's nothing there to draw on
        End,
        Void,
    }
    let is = |x: i32, y: i32| {
        let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
        if fx < l.room.left || fx > l.room.right || fy < l.room.top || fy > l.room.floor {
            // (the box has a frame)
            return if boxed { Is::Wall } else { Is::End };
        }
        match l.blocks.iter().find(|b| b.distance(fx, fy) == 0.0).map(|b| b.kind) {
            None => Is::Air,
            Some(Kind::Wall) => Is::Wall,
            Some(Kind::Edge) => Is::End,
            Some(Kind::Void) => Is::Void,
        }
    };
    let around = |x: i32, y: i32| (-1..=1).flat_map(move |dy| (-1..=1).map(move |dx| (x + dx, y + dy))).filter(move |p| *p != (x, y));
    // cells right in front of a wall, and how far along it they are
    let side = |x: i32, y: i32| is(x, y) == Is::Air && around(x, y).any(|(a, b)| !matches!(is(a, b), Is::Air | Is::Void));
    let (hx, hy) = (hit.0.floor() as i32, hit.1.floor() as i32);
    let near = (-3..=3).flat_map(|dy| (-3..=3).map(move |dx| (hx + dx, hy + dy)));
    let far = |p: &(i32, i32)| (p.0 as f64 + 0.5 - hit.0).hypot(p.1 as f64 + 0.5 - hit.1);
    let Some(start) = near.filter(|p| side(p.0, p.1)).min_by(|a, b| far(a).total_cmp(&far(b))) else { return vec![] };
    let mut been = std::collections::HashMap::from([(start, 0.0f32)]);
    let mut next = std::collections::VecDeque::from([start]);
    while let Some((x, y)) = next.pop_front() {
        let d = been[&(x, y)];
        for (a, b) in around(x, y) {
            let to = d + if a != x && b != y { 1.4 } else { 1.0 };
            if to as f64 <= reach && been.get(&(a, b)).map_or(true, |old| to < *old - 0.01) && side(a, b) {
                been.insert((a, b), to);
                next.push_back((a, b));
            }
        }
    }
    let mut out = std::collections::HashMap::new();
    let mut put = |x: i32, y: i32, d: f32, bright: f32| {
        if x >= 0 && y >= 0 && x < w && y < h {
            // (reached from two cells: the nearer one, as bright as the brighter one)
            let e = out.entry((y * w + x) as usize).or_insert((d, bright));
            *e = (e.0.min(d), e.1.max(bright));
        }
    };
    for ((x, y), d) in &been {
        let sides = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        let mut wall = false;
        for (dx, dy) in sides {
            if is(x + dx, y + dy) == Is::Wall {
                put(x + dx, y + dy, *d, 1.0);
                wall = true;
            }
        }
        let end = sides.iter().find(|s| is(x + s.0, y + s.1) == Is::End);
        // in front of a wall it covers the wall's dark edge; a screen's end has only these to show it
        put(*x, *y, *d, if wall { 0.74 } else if end.is_some() { 1.0 } else { 0.4 });
        if let (false, Some((dx, dy))) = (wall, end) {
            if is(x - dx, y - dy) == Is::Air {
                put(x - dx, y - dy, *d, 0.44);
            }
        }
    }
    let mut out: Vec<_> = out.into_iter().map(|(i, (d, bright))| (i, d, bright)).collect();
    out.sort_by_key(|c| c.0);
    out
}

/// a wall flies in for this long, each a little later than the last
const FLIES: f64 = 0.34;
fn arrives(i: usize) -> f64 {
    (0.1 + 0.045 * i as f64).min(COMES - FLIES) + FLIES
}

impl Piece {
    /// `k` of the way out of sight.
    fn paint(&self, cv: &mut Canvas, k: f64) {
        let (dx, dy) = ((self.from.0 * k).round() as i32, (self.from.1 * k).round() as i32);
        let r = &self.room;
        let (x0, x1) = (r.left.round() as i32, (r.right.ceil() as i32).min(cv.w));
        for y in 0..self.h {
            let to = self.y + y + dy;
            if to < r.top.floor() as i32 || to >= r.floor.ceil() as i32 || to < 0 || to >= cv.h {
                continue;
            }
            for x in 0..self.w {
                let at = self.x + x + dx;
                if at >= x0 && at < x1 {
                    let (src, i) = (self.px[(y * self.w + x) as usize], (to * cv.w + at) as usize);
                    cv.px[i] = over(cv.px[i], src);
                }
            }
        }
    }
}

/// Draw a block for the desktop: a solid thing with a bright rim and a dark edge.
fn piece(b: &Block, c: &Court) -> Option<Piece> {
    let room = c.rooms[..c.screens].iter().copied().find(|r| b.pts.iter().all(|p| r.has(p.0, p.1)))?;
    let span = |f: fn(&(f64, f64)) -> f64| b.pts.iter().map(f).fold((f64::MAX, f64::MIN), |s, v| (s.0.min(v), s.1.max(v)));
    let ((x0, x1), (y0, y1)) = (span(|p| p.0), span(|p| p.1));
    let (x, y) = (x0.floor() as i32 - 4, y0.floor() as i32 - 4);
    let (w, h) = (x1.ceil() as i32 + 4 - x, y1.ceil() as i32 + 4 - y);
    let edges: Vec<_> = b.edges().filter(|(p, q)| !along(*p, *q, &room)).collect();
    let void = b.kind == Kind::Void;
    let rim = if void { RED } else { VIOLET };
    let mut px = vec![0; (w * h) as usize];
    for i in 0..w * h {
        let p = ((x + i % w) as f64 + 0.5, (y + i / w) as f64 + 0.5);
        let d = b.distance(p.0, p.1);
        px[i as usize] = if d > 0.0 {
            match d {
                d if d < 1.2 => ink(OUT, 0.85),
                d if d < 4.0 => ink(mix(OUT, rim, 0.6), 0.3 * (1.0 - (d - 1.2) / 2.8)),
                _ => 0,
            }
        } else {
            let deep = edges.iter().map(|(a, b)| off_line(p, *a, *b)).fold(f64::MAX, f64::min);
            match (void, deep) {
                (false, d) if d < 1.0 => ink(mix(rim, 0xffffff, 0.45), 1.0),
                (false, d) if d < 2.0 => ink(rim, 1.0),
                (false, d) if d < 3.0 => ink(mix(0x1d1450, rim, 0.35), 0.97),
                (false, _) => ink(if (i % w + i / w).rem_euclid(7) == 0 { 0x3a2c90 } else { 0x241a60 }, 0.92),
                (true, d) if d < 1.0 => ink(mix(rim, 0xffffff, 0.2), 1.0),
                (true, _) => ink(0x14020a, 1.0),
            }
        };
    }
    // it comes from the nearest edge of the screen
    let ways = [
        (x0 - room.left, (room.left - x1 - 5.0, 0.0), (room.left - 1.0, (y0 + y1) / 2.0)),
        (room.right - x1, (room.right - x0 + 5.0, 0.0), (room.right + 1.0, (y0 + y1) / 2.0)),
        (y0 - room.top, (0.0, room.top - y1 - 5.0), ((x0 + x1) / 2.0, room.top - 1.0)),
        (room.floor - y1, (0.0, room.floor - y0 + 5.0), ((x0 + x1) / 2.0, room.floor + 1.0)),
    ];
    // (not from where another screen goes on, if it can be helped)
    let open = |p: (f64, f64)| if c.room_at(p.0, p.1).is_some() { 1e6 } else { 0.0 };
    let from = ways.iter().min_by(|a, b| (a.0 + open(a.2)).total_cmp(&(b.0 + open(b.2))))?.1;
    Some(Piece { x, y, w, h, px, room, from, edges, hue: if void { 7 } else { 6 }, here: false })
}

/// The empty box with a level's walls.
fn back(l: &Level) -> Vec<u32> {
    let mut px = vec![0u32; (W * H) as usize];
    let bar = TOP as i32 - 2;
    for y in 0..H {
        for x in 0..W {
            // pixel corners, a thin dark edge
            let (ex, ey) = (x.min(W - 1 - x), y.min(H - 1 - y));
            if ex + ey < 3 {
                continue;
            }
            let play = x >= LEFT as i32 && x < RIGHT as i32 && y >= TOP as i32 && y < FLOOR as i32;
            let c = if !play {
                // the frame: a bright line all round the inside, glowing outwards
                let gx = (LEFT as i32 - 1 - x).max(x - RIGHT as i32).max(0);
                let gy = (TOP as i32 - 1 - y).max(y - FLOOR as i32).max(0);
                let d = gx.max(gy);
                if y < bar && ex > 1 {
                    mix(0x0d0a26, 0x17123c, y as f64 / bar as f64)
                } else {
                    match d {
                        0 => mix(CYAN, 0xffffff, 0.25),
                        1 => mix(0x0b0922, CYAN, 0.45),
                        2 => mix(0x0b0922, CYAN, 0.18),
                        _ => 0x0b0922,
                    }
                }
            } else {
                let mut c = mix(0x080618, 0x150c33, (y as f64 - TOP) / (FLOOR - TOP));
                if (x - 10) % 20 == 0 || (y - 17) % 20 == 0 {
                    c = add(c, 0x070618);
                }
                if (x - 10) % 20 == 0 && (y - 17) % 20 == 0 {
                    c = add(c, 0x18204a);
                }
                // the frame's light on the inside
                let d = (x - LEFT as i32).min(RIGHT as i32 - 1 - x).min(y - TOP as i32).min(FLOOR as i32 - 1 - y);
                if d < 5 {
                    c = add(c, mix(0, CYAN, 0.16 * (1.0 - d as f64 / 5.0)));
                }
                let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
                for b in &l.blocks {
                    let d = b.distance(fx, fy);
                    let edge = if b.kind == Kind::Void { RED } else { VIOLET };
                    if d > 0.0 {
                        if d < 5.0 {
                            c = add(c, mix(0, edge, 0.3 * (1.0 - d / 5.0)));
                        }
                        continue;
                    }
                    // how deep inside (sides against the frame don't count as edges)
                    let deep = b
                        .edges()
                        .filter(|(p, q)| !on_frame(*p, *q))
                        .map(|(p, q)| off_line((fx, fy), p, q))
                        .fold(f64::MAX, f64::min);
                    c = match (b.kind, deep) {
                        (Kind::Wall, d) if d < 1.0 => mix(edge, 0xffffff, 0.45),
                        (Kind::Wall, d) if d < 2.0 => edge,
                        (Kind::Wall, d) if d < 3.0 => mix(0x1d1450, edge, 0.35),
                        (Kind::Wall | Kind::Edge, _) => if (x + y) % 7 == 0 { 0x2c2070 } else { 0x1d1450 },
                        (Kind::Void, d) if d < 1.0 => mix(edge, 0xffffff, 0.2),
                        (Kind::Void, _) => 0x14020a,
                    };
                }
                c
            };
            px[at(x, y)] = 0xff00_0000 | c;
        }
    }
    px
}

fn on_frame(p: (f64, f64), q: (f64, f64)) -> bool {
    along(p, q, &Room { left: LEFT, top: TOP, right: RIGHT, floor: FLOOR })
}

/// This side lies against an edge of the room.
fn along(p: (f64, f64), q: (f64, f64), r: &Room) -> bool {
    let same = |a: f64, b: f64, v: f64| (a - v).abs() < 0.5 && (b - v).abs() < 0.5;
    same(p.0, q.0, r.left) || same(p.0, q.0, r.right) || same(p.1, q.1, r.top) || same(p.1, q.1, r.floor)
}

/// The portal: a warm swirl in a cold place. `open` 0..1 (it can close), `glow` how excited it is.
/// `look`: one from the shop (`looks`).
pub fn portal(cv: &mut Canvas, c: &Court, l: &Level, look: usize, now: f64, open: f64, glow: f64) {
    if open <= 0.02 {
        return;
    }
    if look > 0 {
        let clip = if c.boxed { (LEFT as i32, RIGHT as i32, TOP as i32, FLOOR as i32) } else { (0, cv.w, 0, cv.h) };
        return looks::portal(cv, look, &Place { at: l.portal, r: l.portal_r, open, glow, now, clip });
    }
    let (px, py) = l.portal;
    // (as big as it is to the bolt, a little dressed up)
    let u = if c.boxed { 1.0 } else { (l.portal_r / 15.0).max(1.0) };
    let r = ((l.portal_r + 1.0) * open + (now * 3.1).sin() * 0.5 * u).max(1.0);
    let out = r + (6.0 + 5.0 * glow) * u;
    let (x0, x1, y0, y1) = if c.boxed { (LEFT as i32, RIGHT as i32, TOP as i32, FLOOR as i32) } else { (0, cv.w, 0, cv.h) };
    for y in ((py - out) as i32).max(y0)..((py + out) as i32 + 1).min(y1) {
        for x in ((px - out) as i32).max(x0)..((px + out) as i32 + 1).min(x1) {
            let (dx, dy) = (x as f64 + 0.5 - px, y as f64 + 0.5 - py);
            let (d, a) = (dx.hypot(dy), dy.atan2(dx));
            let i = (y * cv.w + x) as usize;
            if d > r + 1.0 {
                let k = 1.0 - (d - r - 1.0) / (out - r - 1.0);
                if k <= 0.0 {
                    continue;
                }
                let c1 = mix(PINK, WARM, 0.5);
                cv.px[i] = if c.boxed {
                    add(cv.px[i], mix(0, c1, k * k * (0.42 + 0.5 * glow)))
                } else if d < r + 2.2 {
                    over(cv.px[i], ink(mix(0x2a0a2e, c1, 0.6 * glow), 0.9))
                } else {
                    over(cv.px[i], ink(mix(0x8a1c5a, c1, 0.4 + 0.6 * k), k * k * (0.5 + 0.4 * glow)))
                };
            } else if d > r - 1.2 * u {
                let t = 0.5 + 0.5 * (a * 2.0 - now * (4.0 + 5.0 * glow)).sin();
                cv.px[i] = 0xff00_0000 | mix(mix(PINK, WARM, t), 0xffffff, 0.25 + 0.5 * glow * t);
            } else {
                // arms of light winding inwards
                let k = d / r;
                let arm = (0.5 + 0.5 * (a * 3.0 + d / u * 0.75 + now * (5.0 + 8.0 * glow)).sin()).powi(3);
                cv.px[i] = 0xff00_0000 | mix(mix(0x12041f, 0x3b0a45, k), mix(PINK, WARM, k), arm * (0.25 + 0.65 * k));
            }
        }
    }
}

/// How the slingshot is held right now.
pub struct Held {
    /// where the pet is
    pub ball: (f64, f64),
    /// which way it'll shoot
    pub dir: (f64, f64),
    /// 0..1
    pub charge: f64,
    /// the pet's in it (or the band is loose)
    pub loaded: bool,
}

/// The slingshot: two emitters that turn to face the shot, a band of light between them. In the
/// box it's on a little hovering base, on the desktop on a post, standing on `ground`.
/// `look`: one from the shop (`looks`); `light`: the plasma's colour.
pub fn sling(cv: &mut Canvas, look: usize, light: u32, sling: (f64, f64), ground: Option<f64>, h: &Held, now: f64) {
    let (ax, ay) = sling;
    let hold = if h.loaded { (h.ball.0 - h.dir.0 * 6.5, h.ball.1 - h.dir.1 * 6.5) } else { h.ball };
    if look > 0 {
        return looks::sling(cv, look, &looks::Hold { at: sling, hold, dir: h.dir, charge: h.charge, ground, now }, light);
    }
    let bob = (now * 2.2).sin() * 0.8;
    if let Some(ground) = ground {
        let (x, y0, y1) = (ax as i32, ay as i32 + 12, ground as i32);
        // foot, post, and its light going up with the charge
        fill(cv, x - 9, y1 - 4, x + 10, y1, OUT, 255);
        fill(cv, x - 3, y0 - 1, x + 4, y1 - 3, OUT, 255);
        fill(cv, x - 8, y1 - 3, x + 9, y1 - 1, 0x6a62b8, 255);
        fill(cv, x - 8, y1 - 3, x + 9, y1 - 2, 0xd6d2ff, 255);
        fill(cv, x - 2, y0, x + 3, y1 - 3, 0x4a4488, 255);
        fill(cv, x - 2, y0, x - 1, y1 - 3, 0xb9b4e8, 255);
        let (n, lit) = ((y1 - 5 - y0).max(1), h.charge * (y1 - 5 - y0) as f64);
        for i in 0..n {
            let on = (i as f64) < lit;
            let c = if on { mix(light, 0xffffff, 0.3 + 0.7 * h.charge * h.charge) } else { mix(0x2b2560, light, 0.25 + 0.15 * (now * 2.2 - i as f64 * 0.5).sin()) };
            fill(cv, x, y1 - 4 - i, x + 1, y1 - 3 - i, c, 255);
        }
        // the dark edge of the ring and the emitters
        for i in 0..64 {
            let a = i as f64 / 64.0 * std::f64::consts::TAU;
            let (x, y) = ((ax + a.cos() * 11.5).floor() as i32, (ay + a.sin() * 11.5).floor() as i32);
            fill(cv, x - 1, y, x + 2, y + 1, OUT, 90);
            fill(cv, x, y - 1, x + 1, y + 2, OUT, 90);
        }
    }
    // the hovering base and its light
    let by = ay + 16.0 + bob;
    for i in -8i32..=8 {
        if ground.is_some() {
            break;
        }
        let c = if i.abs() == 8 { 0x4a4488 } else { 0xb9b4e8 };
        fill(cv, ax as i32 + i, by as i32, ax as i32 + i + 1, by as i32 + 2, c, 255);
        if i.abs() < 7 {
            fill(cv, ax as i32 + i, by as i32 + 2, ax as i32 + i + 1, by as i32 + 3, 0x4a4488, 255);
        }
        if i.abs() < 5 {
            let k = (0.5 + 0.3 * (now * 17.0 + i as f64).sin()) * (1.0 - i.abs() as f64 / 6.0);
            fill(cv, ax as i32 + i, by as i32 + 3, ax as i32 + i + 1, by as i32 + 5, light, (150.0 * k) as u32);
        }
    }
    // a thin gimbal ring
    for i in 0..44 {
        let a = i as f64 / 44.0 * std::f64::consts::TAU;
        let (x, y) = ((ax + a.cos() * 11.5) as i32, (ay + a.sin() * 11.5) as i32);
        fill(cv, x, y, x + 1, y + 1, 0x6a62b8, 150);
    }
    let side = (-h.dir.1, h.dir.0);
    let tips = [(ax + side.0 * 11.5, ay + side.1 * 11.5), (ax - side.0 * 11.5, ay - side.1 * 11.5)];
    // the band, from tip to tip round the back of the pet
    let c = mix(mix(VIOLET, light, 0.6), 0xffffff, h.charge * 0.8);
    for tip in tips {
        if ground.is_some() {
            line(cv, (tip.0, tip.1 + 1.0), (hold.0, hold.1 + 1.0), OUT, 170);
        }
        line(cv, tip, hold, c, 170 + (85.0 * h.charge) as u32);
    }
    for (x, y) in tips {
        let (x, y) = (x as i32, y as i32);
        if ground.is_some() {
            fill(cv, x - 3, y - 3, x + 4, y + 4, OUT, 230);
        }
        fill(cv, x - 2, y - 2, x + 3, y + 3, 0x4a4488, 255);
        fill(cv, x - 1, y - 2, x + 2, y + 3, 0xd6d2ff, 255);
        fill(cv, x, y - 1, x + 1, y + 2, mix(light, 0xffffff, h.charge), 255);
    }
}

pub fn line(cv: &mut Canvas, a: (f64, f64), b: (f64, f64), c: u32, alpha: u32) {
    let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().max(1.0) as i32;
    for i in 0..=n {
        let k = i as f64 / n as f64;
        let (x, y) = ((a.0 + (b.0 - a.0) * k) as i32, (a.1 + (b.1 - a.1) * k) as i32);
        fill(cv, x, y, x + 1, y + 1, c, alpha);
    }
}

/// Dots along a path: `gap` apart, starting `from` cells in, for `len` cells. `look` gives each
/// one's colour and strength by how far along it is (0..1).
/// With `edge` they have a dark one, to show on anything.
pub fn dots(cv: &mut Canvas, pts: &[(f64, f64)], from: f64, len: f64, gap: f64, edge: bool, look: impl Fn(f64) -> (u32, u32)) {
    let mut at = from;
    let mut start = 0.0;
    for w in pts.windows(2) {
        let d = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
        while at <= start + d && at <= len {
            let k = (at - start) / d.max(1e-9);
            let (x, y) = ((w[0].0 + (w[1].0 - w[0].0) * k) as i32, (w[0].1 + (w[1].1 - w[0].1) * k) as i32);
            let (c, a) = look(at / len);
            if edge {
                fill(cv, x - 1, y, x + 2, y + 1, OUT, a * 6 / 10);
                fill(cv, x, y - 1, x + 1, y + 2, OUT, a * 6 / 10);
            }
            fill(cv, x, y, x + 1, y + 1, c, a);
            at += gap;
        }
        start += d;
    }
}

/// The energy in the shot, as a ring of arcs around the pet: one for every bounce it can make.
pub fn charge_ring(cv: &mut Canvas, light: u32, x: f64, y: f64, energy: u32, charge: f64, edge: bool, now: f64) {
    let n = energy.max(1) as f64;
    if edge {
        // something dark behind it
        for cy in (y - 16.0) as i32..=(y + 16.0) as i32 {
            for cx in (x - 16.0) as i32..=(x + 16.0) as i32 {
                let d = (cx as f64 + 0.5 - x).hypot(cy as f64 + 0.5 - y);
                if (11.2..15.4).contains(&d) {
                    fill(cv, cx, cy, cx + 1, cy + 1, OUT, 170);
                }
            }
        }
    }
    for i in 0..72 {
        let k = i as f64 / 72.0;
        let within = (k * n).fract();
        if within < 0.1 || within > 0.9 {
            continue;
        }
        let a = k * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
        let lit = k < charge;
        let full = ((k * n).floor() + 1.0) / n <= charge + 1e-9;
        let c = if full { mix(light, 0xffffff, if charge >= 1.0 { 0.5 + 0.5 * (now * 24.0).sin() } else { 0.25 }) } else { light };
        for r in [12.5, 13.5] {
            let (px, py) = ((x + a.cos() * r).floor() as i32, (y + a.sin() * r).floor() as i32);
            fill(cv, px, py, px + 1, py + 1, if lit { c } else { DIM }, if full { 255 } else if lit { 190 } else { 60 });
        }
    }
}

/// The pet as a ball with its middle at (x, y), `k` its size (it shrinks into portals).
pub fn ball(cv: &mut Canvas, g: &Sprite, x: f64, y: f64, k: f64, white: f64) {
    if k <= 0.05 {
        return;
    }
    let (mx, my) = (16.0, GH as f64 - 8.0);
    for (&(cx, cy), &c) in g {
        let (px, py) = (x + (cx as f64 - mx) * k, y + (cy as f64 - my) * k);
        let (px, py) = (px.round() as i32, py.round() as i32);
        if px >= 0 && py >= 0 && px < cv.w && py < cv.h {
            cv.px[(py * cv.w + px) as usize] = 0xff00_0000 | if white > 0.0 { mix(c, 0xffffff, white) } else { c };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::levels::level;
    use super::super::place::screens_for_tests;
    use super::super::world::{Bolt, Ev};
    use super::*;

    #[test]
    fn light_runs_along_the_wall_that_was_hit() {
        let (mut hits, mut both, mut slowest) = (0, 0, 0.0f64);
        for (name, c) in screens_for_tests().into_iter().chain([("box".to_string(), Court::chamber())]) {
            let (w, h) = c.size();
            for n in [2, 9, 14, 17, 25] {
                let l = level(n, &c);
                for angle in (-170..180).step_by(20) {
                    let mut b = Bolt::new(&l, angle as f64, 4);
                    while let (_, Some(Ev::Bounce { at, n, .. })) = b.fly(&l, 9999.0) {
                        let start = std::time::Instant::now();
                        let cells = rim(&l, c.boxed, (w, h), at, 60.0);
                        slowest = slowest.max(start.elapsed().as_secs_f64());
                        let mid = |i: usize| ((i as i32 % w) as f64 + 0.5, (i as i32 / w) as f64 + 0.5);
                        let what = format!("{name}, {angle} deg, hit at {at:?}");
                        assert!(cells.iter().any(|c| c.2 == 1.0), "no light: {what}");
                        for (i, d, _) in &cells {
                            let (x, y) = mid(*i);
                            assert!((x - at.0).hypot(y - at.1) <= *d as f64 + 6.0, "light out of nowhere: {what}");
                            // on a wall's rim or right in front of one
                            let edge = (x - l.room.left).min(l.room.right - x).min(y - l.room.top).min(l.room.floor - y);
                            let near = l.blocks.iter().map(|b| b.distance(x, y)).fold(edge, f64::min);
                            assert!(near < 2.5, "light in the middle of the air at {x},{y}: {what}");
                        }
                        // both ways from where it was hit
                        let way = |i: usize| (mid(i).0 - at.0) * -n.1 + (mid(i).1 - at.1) * n.0;
                        both += (cells.iter().any(|c| way(c.0) > 5.0) && cells.iter().any(|c| way(c.0) < -5.0)) as u32;
                        hits += 1;
                    }
                }
            }
        }
        println!("{hits} bounces, {both} of them lit both ways, {:.2} ms at most", slowest * 1000.0);
        assert!(hits > 1000 && both * 100 > hits * 85, "{both} of {hits}");
    }
}
