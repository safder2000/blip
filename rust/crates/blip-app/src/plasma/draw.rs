//! Plasma's looks. Everything is drawn small, a canvas pixel a cell, and blown up when it's shown
//! (`Overlay::present_cells`), so a whole-chamber glow costs next to nothing.
//!
//! The plasma is a sheet of heat: the bolt writes "white hot" wherever it goes, every cell cools
//! down on its own, and a cell's colour depends on how hot it is (white, then the bolt's colour,
//! then violet, then gone). That's the trail, the charge's glow and the walls lighting up.

use blip_core::Rng;
use blip_pet::sprites::{Sprite, GH};
use blip_ui::Canvas;

use super::games::fx::{color, fill, mix, text};
use super::world::{Kind, Level, FLOOR, H, LEFT, RIGHT, TOP, W};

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

/// The colours heat goes through, one row for each hue: 0 is the bolt's cyan, 2..=6 are the
/// multipliers' colours, 7 is red (a void).
fn heat_colors() -> Vec<[u32; 256]> {
    (0..8u64)
        .map(|h| {
            let c = match h {
                0 | 1 => CYAN,
                7 => RED,
                h => color(h),
            };
            // what it goes through as it cools: embers for the warm ones
            let low = mix(c, if matches!(h, 3 | 4 | 7) { EMBER } else { VIOLET }, 0.55);
            let cold = mix(low, DEEP, 0.7);
            std::array::from_fn(|i| {
                let t = i as f64 / 255.0;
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

/// A little "x3" floating up from a bounce.
struct Pop {
    x: f64,
    y: f64,
    age: f64,
    what: String,
    c: u32,
}

pub struct Stage {
    /// the chamber with its walls, drawn once a level
    back: Vec<u32>,
    voids: Vec<usize>,
    heat: Vec<f32>,
    hue: Vec<u8>,
    /// rows with any heat in them
    warm: Vec<bool>,
    colors: Vec<[u32; 256]>,
    sparks: Vec<Spark>,
    rings: Vec<Ring>,
    pops: Vec<Pop>,
    pub rng: Rng,
    shake: f64,
}

fn at(x: i32, y: i32) -> usize {
    (y * W + x) as usize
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
    pub fn new(l: &Level) -> Stage {
        let n = (W * H) as usize;
        let mut s = Stage {
            back: vec![],
            voids: vec![],
            heat: vec![0.0; n],
            hue: vec![0; n],
            warm: vec![false; H as usize],
            colors: heat_colors(),
            sparks: vec![],
            rings: vec![],
            pops: vec![],
            rng: Rng::new(),
            shake: 0.0,
        };
        s.set(l);
        s
    }

    /// Draw the chamber for a level.
    pub fn set(&mut self, l: &Level) {
        self.back = back(l);
        self.voids = (0..(W * H) as usize)
            .filter(|i| {
                let (x, y) = ((*i as i32 % W) as f64 + 0.5, (*i as i32 / W) as f64 + 0.5);
                l.blocks.iter().any(|b| b.kind == Kind::Void && b.distance(x, y) == 0.0)
            })
            .collect();
        self.sparks.clear();
        self.pops.clear();
    }

    // ------------------------------------------------ heat
    /// Heat along a line: `hot` 0..1 in the middle, fading out `wide` cells to each side.
    pub fn burn(&mut self, a: (f64, f64), b: (f64, f64), wide: f64, hot: f64, hue: u8) {
        let (x0, x1) = ((a.0.min(b.0) - wide).max(LEFT - 1.0) as i32, (a.0.max(b.0) + wide).min(RIGHT + 1.0) as i32);
        let (y0, y1) = ((a.1.min(b.1) - wide).max(TOP - 1.0) as i32, (a.1.max(b.1) + wide).min(FLOOR + 1.0) as i32);
        for y in y0..=y1.min(H - 1) {
            for x in x0..=x1.min(W - 1) {
                let d = off_line((x as f64 + 0.5, y as f64 + 0.5), a, b);
                if d >= wide {
                    continue;
                }
                let k = 1.0 - d / wide;
                let h = HOT * (hot * (k * 1.6).min(1.0) * k.sqrt()) as f32;
                let i = at(x, y);
                if h > self.heat[i] {
                    self.heat[i] = h;
                    self.hue[i] = hue;
                    self.warm[y as usize] = true;
                }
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
        self.shake > 0.0 || !self.sparks.is_empty() || !self.rings.is_empty() || !self.pops.is_empty() || self.warm.iter().any(|w| *w)
    }

    /// Let `dt` seconds pass: heat cools, sparks fly.
    pub fn pass(&mut self, dt: f64) {
        let keep = (-dt / COOL).exp() as f32;
        let less = (110.0 * dt) as f32;
        for y in 0..H as usize {
            if !self.warm[y] {
                continue;
            }
            let mut any = false;
            for h in &mut self.heat[y * W as usize..(y + 1) * W as usize] {
                if *h > 0.0 {
                    *h = (*h * keep - less).max(0.0);
                    any |= *h > 0.0;
                }
            }
            self.warm[y] = any;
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
        self.pops.retain_mut(|p| {
            p.age += dt;
            p.age < 0.8
        });
        self.shake = if self.shake < 0.4 { 0.0 } else { self.shake * (-dt * 14.0).exp() };
    }

    // ------------------------------------------------ painting
    /// The chamber, a bit darker while something charges up (`dark` 0..1).
    pub fn paint_back(&mut self, cv: &mut Canvas, dark: f64, now: f64) {
        cv.px.copy_from_slice(&self.back);
        if dark > 0.0 {
            let k = 256 - (dark * 120.0) as u32;
            for p in cv.px.iter_mut() {
                let (rb, g) = (*p & 0x00ff_00ff, *p & 0x0000_ff00);
                *p = (*p & 0xff00_0000) | (((rb * k) >> 8) & 0x00ff_00ff) | (((g * k) >> 8) & 0x0000_ff00);
            }
        }
        // a void crawls, slowly
        let tick = (now * 9.0) as u32;
        for i in &self.voids {
            let r = (*i as u32).wrapping_mul(2_654_435_761).wrapping_add(tick.wrapping_mul(0x9e37_79b9)).rotate_left(13).wrapping_mul(0x85eb_ca6b) >> 24;
            if r > 236 {
                cv.px[*i] = 0xff00_0000 | mix(0x3a0618, RED, (r - 236) as f64 / 19.0);
            }
        }
    }

    pub fn paint_heat(&self, cv: &mut Canvas) {
        for y in 0..H as usize {
            if !self.warm[y] {
                continue;
            }
            for i in y * W as usize..(y + 1) * W as usize {
                let h = self.heat[i];
                if h >= 4.0 {
                    let c = self.colors[self.hue[i] as usize & 7][(h * 0.255) as usize & 255];
                    cv.px[i] = add(cv.px[i], c);
                }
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
            text(cv, (p.x as i32 - w / 2).clamp(7, W - 8 - w), ((p.y - up) as i32 - 3).clamp(20, H - 14), &p.what, 1, p.c, a);
        }
    }

    /// Everything shifted a little, when something hits hard.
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

/// The empty chamber with a level's walls.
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
                        (Kind::Wall, _) => if (x + y) % 7 == 0 { 0x2c2070 } else { 0x1d1450 },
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
    let same = |a: f64, b: f64, v: f64| (a - v).abs() < 0.5 && (b - v).abs() < 0.5;
    same(p.0, q.0, LEFT) || same(p.0, q.0, RIGHT) || same(p.1, q.1, TOP) || same(p.1, q.1, FLOOR)
}

/// The portal: a warm swirl in a cold place. `open` 0..1 (it can close), `glow` how excited it is.
pub fn portal(cv: &mut Canvas, l: &Level, now: f64, open: f64, glow: f64) {
    if open <= 0.02 {
        return;
    }
    let (px, py) = l.portal;
    let r = ((l.portal_r + 1.0) * open + (now * 3.1).sin() * 0.5).max(1.0);
    let out = r + 6.0 + 5.0 * glow;
    for y in (py - out) as i32..=(py + out) as i32 {
        for x in (px - out) as i32..=(px + out) as i32 {
            if x < LEFT as i32 || x >= RIGHT as i32 || y < TOP as i32 || y >= FLOOR as i32 {
                continue;
            }
            let (dx, dy) = (x as f64 + 0.5 - px, y as f64 + 0.5 - py);
            let (d, a) = (dx.hypot(dy), dy.atan2(dx));
            let i = at(x, y);
            if d > r + 1.0 {
                let k = 1.0 - (d - r - 1.0) / (out - r - 1.0);
                if k > 0.0 {
                    cv.px[i] = add(cv.px[i], mix(0, mix(PINK, WARM, 0.5), k * k * (0.42 + 0.5 * glow)));
                }
            } else if d > r - 1.2 {
                let t = 0.5 + 0.5 * (a * 2.0 - now * (4.0 + 5.0 * glow)).sin();
                cv.px[i] = 0xff00_0000 | mix(mix(PINK, WARM, t), 0xffffff, 0.25 + 0.5 * glow * t);
            } else {
                // arms of light winding inwards
                let k = d / r;
                let arm = (0.5 + 0.5 * (a * 3.0 + d * 0.75 + now * (5.0 + 8.0 * glow)).sin()).powi(3);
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

/// The slingshot: two emitters that turn to face the shot, a band of light between them, on a
/// little hovering base.
pub fn sling(cv: &mut Canvas, l: &Level, h: &Held, now: f64) {
    let (ax, ay) = l.sling;
    let bob = (now * 2.2).sin() * 0.8;
    // the hovering base and its light
    let by = ay + 16.0 + bob;
    for i in -8i32..=8 {
        let c = if i.abs() == 8 { 0x4a4488 } else { 0xb9b4e8 };
        fill(cv, ax as i32 + i, by as i32, ax as i32 + i + 1, by as i32 + 2, c, 255);
        if i.abs() < 7 {
            fill(cv, ax as i32 + i, by as i32 + 2, ax as i32 + i + 1, by as i32 + 3, 0x4a4488, 255);
        }
        if i.abs() < 5 {
            let k = (0.5 + 0.3 * (now * 17.0 + i as f64).sin()) * (1.0 - i.abs() as f64 / 6.0);
            fill(cv, ax as i32 + i, by as i32 + 3, ax as i32 + i + 1, by as i32 + 5, CYAN, (150.0 * k) as u32);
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
    let c = mix(mix(VIOLET, CYAN, 0.6), 0xffffff, h.charge * 0.8);
    let hold = if h.loaded { (h.ball.0 - h.dir.0 * 6.5, h.ball.1 - h.dir.1 * 6.5) } else { h.ball };
    for tip in tips {
        line(cv, tip, hold, c, 170 + (85.0 * h.charge) as u32);
    }
    for (x, y) in tips {
        let (x, y) = (x as i32, y as i32);
        fill(cv, x - 2, y - 2, x + 3, y + 3, 0x4a4488, 255);
        fill(cv, x - 1, y - 2, x + 2, y + 3, 0xd6d2ff, 255);
        fill(cv, x, y - 1, x + 1, y + 2, mix(CYAN, 0xffffff, h.charge), 255);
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
pub fn dots(cv: &mut Canvas, pts: &[(f64, f64)], from: f64, len: f64, gap: f64, look: impl Fn(f64) -> (u32, u32)) {
    let mut at = from;
    let mut start = 0.0;
    for w in pts.windows(2) {
        let d = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
        while at <= start + d && at <= len {
            let k = (at - start) / d.max(1e-9);
            let (x, y) = ((w[0].0 + (w[1].0 - w[0].0) * k) as i32, (w[0].1 + (w[1].1 - w[0].1) * k) as i32);
            let (c, a) = look(at / len);
            fill(cv, x, y, x + 1, y + 1, c, a);
            at += gap;
        }
        start += d;
    }
}

/// The energy in the shot, as a ring of arcs around the pet: one for every bounce it can make.
pub fn charge_ring(cv: &mut Canvas, x: f64, y: f64, energy: u32, charge: f64, now: f64) {
    let n = energy.max(1) as f64;
    for i in 0..72 {
        let k = i as f64 / 72.0;
        let within = (k * n).fract();
        if within < 0.1 || within > 0.9 {
            continue;
        }
        let a = k * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
        let lit = k < charge;
        let full = ((k * n).floor() + 1.0) / n <= charge + 1e-9;
        let c = if full { mix(CYAN, 0xffffff, if charge >= 1.0 { 0.5 + 0.5 * (now * 24.0).sin() } else { 0.25 }) } else { CYAN };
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
        if px >= 0 && py >= 0 && px < W && py < H {
            cv.px[at(px, py)] = 0xff00_0000 | if white > 0.0 { mix(c, 0xffffff, white) } else { c };
        }
    }
}
