//! What grows in the jungle, and its colours. Everything is painted here in code, once, when the game
//! starts: each plant in a few poses, so it can sway a little. Pixels of the game; a plant stands on
//! the bottom row of its picture.

use std::f64::consts::{FRAC_PI_2, PI};

use blip_core::Rng;
use blip_ui::Canvas;

use super::games::fx::mix;
use super::track::Biome;

/// The dark edge round everything, so it shows on a white page as well as on a black one.
pub const EDGE: u32 = 0x16241c;

/// A jungle's colours. Three tones each, light to dark.
#[derive(Clone, Copy)]
pub struct Look {
    pub grass: [u32; 3],
    pub soil: [u32; 3],
    pub leaf: [u32; 3],
    pub bush: [u32; 3],
    pub trunk: [u32; 3],
    pub stone: [u32; 3],
    pub water: [u32; 3],
    pub mud: [u32; 3],
    pub flower: [u32; 2],
}

pub fn look(b: Biome) -> &'static Look {
    match b {
        Biome::River => &Look {
            grass: [0xa6d957, 0x6cb33e, 0x3f8431],
            soil: [0x9a673b, 0x744a2b, 0x543420],
            leaf: [0x8fd04f, 0x4fa53d, 0x2b7436],
            bush: [0x7cc64c, 0x429240, 0x256638],
            trunk: [0xb98a56, 0x8a5f38, 0x5c3d26],
            stone: [0xb9b6a4, 0x8b897a, 0x5f5e55],
            water: [0xc4f0ee, 0x4db3cf, 0x2a7fa8],
            mud: [0x8f6a45, 0x5b3d27, 0x402a1c],
            flower: [0xff7a59, 0xffd257],
        },
        Biome::Deep => &Look {
            grass: [0x5fae4c, 0x357f3f, 0x1f5836],
            soil: [0x6e4b35, 0x4e3527, 0x37261d],
            leaf: [0x58ad4d, 0x2c7a40, 0x195338],
            bush: [0x3f9a58, 0x22694a, 0x144638],
            trunk: [0x8c6a4b, 0x5f4633, 0x3f2e24],
            stone: [0x8f9a8a, 0x667064, 0x434b43],
            water: [0xa6e0cc, 0x3b8f86, 0x215f63],
            mud: [0x6f543a, 0x46311f, 0x302116],
            flower: [0xd77bf0, 0xff9fd2],
        },
        Biome::Ruins => &Look {
            grass: [0xc3cf5e, 0x8fa53f, 0x5e7431],
            soil: [0xa58358, 0x7d6143, 0x5a4531],
            leaf: [0xb4c95a, 0x739b3e, 0x476c33],
            bush: [0x93b64e, 0x5d8439, 0x3b5d30],
            trunk: [0xb39a6b, 0x86704a, 0x5b4b33],
            stone: [0xd6cba9, 0xa99e80, 0x736a55],
            water: [0xc9f0e0, 0x55afa9, 0x2f7c80],
            mud: [0x94764e, 0x644c30, 0x473522],
            flower: [0xff5a4a, 0xffb03a],
        },
        Biome::Rain => &Look {
            grass: [0x76c397, 0x449069, 0x29624e],
            soil: [0x6f5a4c, 0x504037, 0x382d28],
            leaf: [0x6cc090, 0x37876a, 0x1f5b50],
            bush: [0x59ac8c, 0x2d7363, 0x1a4d49],
            trunk: [0x8b7664, 0x5f5045, 0x40362f],
            stone: [0x9fb0b0, 0x6f8082, 0x4a585b],
            water: [0xc8e6f2, 0x5c9bbb, 0x366f93],
            mud: [0x7a6350, 0x4e3d31, 0x372a22],
            flower: [0x8fb4ff, 0xf4f7ff],
        },
    }
}

/// A picture of something that stands on the ground, in a few poses.
pub struct Plant {
    pub poses: Vec<Canvas>,
    /// where in it the foot is
    pub foot: i32,
    pub tall: i32,
}

/// Paints with soft numbers onto whole pixels.
pub struct Brush {
    pub cv: Canvas,
    /// where (0, 0) is: the foot
    ox: f64,
    oy: f64,
}

impl Brush {
    /// Room for `left`, `right` and `up` from the foot.
    pub fn new(left: i32, right: i32, up: i32) -> Brush {
        Brush { cv: Canvas::new(left + right + 4, up + 4), ox: left as f64 + 2.0, oy: up as f64 + 2.0 }
    }

    pub fn dot(&mut self, x: f64, y: f64, c: u32) {
        let (x, y) = ((x + self.ox).floor() as i32, (self.oy - y).floor() as i32);
        if x >= 1 && y >= 1 && x < self.cv.w - 1 && y < self.cv.h {
            self.cv.px[(y * self.cv.w + x) as usize] = 0xff00_0000 | c;
        }
    }

    fn there(&self, x: f64, y: f64) -> bool {
        let (x, y) = ((x + self.ox).floor() as i32, (self.oy - y).floor() as i32);
        x >= 0 && y >= 0 && x < self.cv.w && y < self.cv.h && self.cv.px[(y * self.cv.w + x) as usize] != 0
    }

    pub fn line(&mut self, a: (f64, f64), b: (f64, f64), c: u32) {
        let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().max(1.0) as i32;
        for i in 0..=n {
            let k = i as f64 / n as f64;
            self.dot(a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, c);
        }
    }

    /// `c` says the colour by where in the ellipse it is: across and up, -1..1.
    pub fn blob(&mut self, x: f64, y: f64, rx: f64, ry: f64, c: impl Fn(f64, f64) -> u32) {
        let (nx, ny) = (rx.ceil() as i32, ry.ceil() as i32);
        for j in -ny..=ny {
            for i in -nx..=nx {
                let (u, v) = (i as f64 / rx, j as f64 / ry);
                if u * u + v * v <= 1.0 {
                    self.dot(x + i as f64, y + j as f64, c(u, v));
                }
            }
        }
    }

    pub fn block(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: impl Fn(i32, i32) -> u32) {
        for y in y0..y1 {
            for x in x0..x1 {
                self.dot(x as f64, y as f64, c(x, y));
            }
        }
    }

    /// A palm's leaf: a rib that bends down with its weight, feathers hanging from it.
    fn frond(&mut self, from: (f64, f64), angle: f64, long: f64, droop: f64, t: &[u32; 3], back: bool) {
        let n = long.round() as i32;
        let at = |k: f64| (from.0 + angle.cos() * long * k, from.1 + angle.sin() * long * k - droop * k * k * long);
        let side = if angle.cos() >= 0.0 { 1.0 } else { -1.0 };
        for i in 1..=n {
            let k = i as f64 / n as f64;
            let p = at(k);
            // longest a third of the way out
            let l = 1.0 + 8.5 * (long / 30.0) * (PI * (0.12 + 0.88 * k)).sin().powf(0.8) * (1.0 - 0.45 * k);
            let c = if back { t[2] } else if i % 3 == 0 { t[2] } else { t[1] };
            self.line(p, (p.0 + side * l * 0.45, p.1 - l * 0.85), c);
            if i % 2 == 0 {
                let l = l * 0.55;
                self.line(p, (p.0 + side * l * 0.8, p.1 + l * 0.45), if back { t[2] } else { t[1] });
            }
        }
        for i in 0..=n {
            let p = at(i as f64 / n as f64);
            self.dot(p.0, p.1, if back { t[1] } else { t[0] });
        }
    }

    /// A broad leaf with a rib down its middle.
    fn leaf(&mut self, from: (f64, f64), angle: f64, long: f64, wide: f64, droop: f64, t: &[u32; 3]) {
        let n = (long * 1.5) as i32;
        let at = |k: f64| (from.0 + angle.cos() * long * k, from.1 + angle.sin() * long * k - droop * k * k * long);
        for i in 0..=n {
            let k = i as f64 / n as f64;
            let (p, q) = (at(k), at((k + 0.05).min(1.0)));
            let (dx, dy) = (q.0 - p.0, q.1 - p.1);
            let l = dx.hypot(dy).max(1e-6);
            let (nx, ny) = (-dy / l, dx / l);
            let (nx, ny) = if ny < 0.0 { (-nx, -ny) } else { (nx, ny) };
            // (torn a little here and there)
            let w = wide * (PI * k.powf(0.75)).sin().max(0.0) * if i % 7 == 5 { 0.7 } else { 1.0 };
            let m = (w * 1.6).ceil() as i32;
            for j in -m..=m {
                let s = j as f64 / m.max(1) as f64;
                self.dot(p.0 + nx * s * w, p.1 + ny * s * w, if s > 0.15 { t[1] } else { t[2] });
            }
        }
        for i in 0..=n {
            let p = at(i as f64 / n as f64);
            self.dot(p.0, p.1, t[0]);
        }
    }

    fn stem(&mut self, lean: f64, tall: f64, w0: f64, w1: f64, t: &[u32; 3], rings: i32) {
        for y in 0..tall.round() as i32 {
            let k = y as f64 / tall;
            let (x, w) = (lean * k * k, w0 + (w1 - w0) * k + (1.0 - k).powi(6) * 2.0);
            for i in 0..=(w.round() as i32) {
                let s = i as f64 / w.max(1.0);
                let c = if rings > 0 && y % rings == 0 { t[2] } else if s < 0.3 { t[0] } else if s < 0.72 { t[1] } else { t[2] };
                self.dot(x - w / 2.0 + i as f64, y as f64, c);
            }
        }
    }

    /// Put the dark edge round it.
    pub fn done(mut self) -> Canvas {
        edge(&mut self.cv);
        self.cv
    }
}

/// A dark edge round everything in the picture.
pub fn edge(cv: &mut Canvas) {
    let from = cv.px.clone();
    let (w, h) = (cv.w, cv.h);
    let on = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && from[(y * w + x) as usize] >> 24 == 255;
    for y in 0..h {
        for x in 0..w {
            if !on(x, y) && (on(x - 1, y) || on(x + 1, y) || on(x, y - 1) || on(x, y + 1)) {
                cv.px[(y * w + x) as usize] = 0xff00_0000 | EDGE;
            }
        }
    }
}

/// What can grow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Palm(i32),
    Fern,
    Broad,
    Tree(i32),
    Bamboo(i32),
    Reeds,
    Bush,
    Shroom,
    Flower,
    Rock,
    Column,
    Head,
    Tuft,
}

/// What grows where, and how often.
pub fn grows(b: Biome) -> &'static [(Sort, f64)] {
    use Sort::*;
    match b {
        Biome::River => &[(Palm(58), 1.0), (Palm(44), 1.1), (Palm(33), 0.7), (Reeds, 1.6), (Fern, 1.6), (Broad, 0.9), (Bush, 0.9), (Flower, 0.8), (Rock, 0.5), (Tuft, 1.5)],
        Biome::Deep => &[(Tree(62), 1.0), (Tree(50), 1.0), (Palm(40), 0.5), (Fern, 2.2), (Broad, 1.5), (Bush, 1.4), (Shroom, 1.2), (Flower, 0.6), (Tuft, 1.2)],
        Biome::Ruins => &[(Column, 1.1), (Head, 0.55), (Palm(50), 0.7), (Palm(36), 0.7), (Bush, 1.2), (Fern, 1.0), (Rock, 1.2), (Flower, 0.6), (Tuft, 1.7)],
        Biome::Rain => &[(Bamboo(60), 1.2), (Bamboo(46), 1.0), (Broad, 2.2), (Tree(52), 0.5), (Fern, 1.6), (Bush, 1.0), (Shroom, 0.6), (Flower, 0.5), (Tuft, 1.2)],
    }
}

/// `seed` makes each one a little different.
pub fn plant(what: Sort, l: &Look, seed: u64) -> Plant {
    let poses = match what {
        Sort::Rock | Sort::Column | Sort::Head | Sort::Shroom => 1,
        _ => 3,
    };
    let mut foot = 0;
    let poses: Vec<Canvas> = (0..poses)
        .map(|i| {
            let b = paint(what, l, &mut Rng::seeded(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x1234_5678_9abc), i as f64 - 1.0);
            foot = b.ox as i32;
            b.done()
        })
        .collect();
    let first = &poses[0];
    let top = first.px.iter().position(|p| *p != 0).unwrap_or(0) as i32 / first.w;
    Plant { foot, tall: first.h - top, poses }
}

/// `wind` bends it: -1, 0 or 1.
fn paint(what: Sort, l: &Look, r: &mut Rng, wind: f64) -> Brush {
    for _ in 0..5 {
        r.f();
    }
    match what {
        Sort::Palm(tall) => {
            let tall = tall as f64 - 14.0 + r.range(-3.0, 3.0);
            let lean = r.range(-10.0, 10.0);
            let mut b = Brush::new(50, 50, tall as i32 + 30);
            let crown = (lean, tall);
            let long = 21.0 + tall * 0.13 + r.range(-2.0, 2.0);
            // the ones behind, the trunk, then the ones in front
            for a in [0.35, 1.2, 1.95, 2.8] {
                b.frond(crown, a + r.range(-0.12, 0.12), long * 0.85, 0.55 + wind * 0.02, &l.leaf, true);
            }
            b.stem(lean, tall, 4.0, 3.0, &l.trunk, 4);
            for a in [-0.45, 3.55, 0.1, 3.02, 0.72, 2.4] {
                let a: f64 = a + r.range(-0.1, 0.1);
                b.frond(crown, a, long * r.range(0.88, 1.08), 0.6 + wind * 0.035 * a.cos().signum(), &l.leaf, false);
            }
            for (x, y) in [(-2.5, -2.0), (1.5, -3.0), (-0.5, -4.5)] {
                b.blob(crown.0 + x, crown.1 + y, 2.0, 2.0, |u, v| if v - u > 0.5 { l.trunk[0] } else { l.trunk[1] });
            }
            b
        }
        Sort::Fern => {
            let mut b = Brush::new(20, 20, 22);
            let n = 6 + (r.f() * 3.0) as i32;
            for i in 0..n {
                let a = 0.35 + (PI - 0.7) * (i as f64 + 0.5) / n as f64 + r.range(-0.08, 0.08);
                let long = r.range(12.0, 18.0);
                let at = |k: f64| (a.cos() * long * k + wind * 0.6 * k * k, a.sin() * long * k - 0.42 * k * k * long);
                for j in 0..=(long as i32) {
                    let k = j as f64 / long;
                    let p = at(k);
                    let w = 3.0 * (1.0 - k) + 0.6;
                    if j % 2 == 0 && j > 1 {
                        b.line((p.0 - w * 0.5, p.1 + w * 0.6), (p.0 + w * 0.5, p.1 - w * 0.6), if i % 2 == 0 { l.leaf[1] } else { l.leaf[2] });
                    }
                    b.dot(p.0, p.1, if i % 2 == 0 { l.leaf[0] } else { l.leaf[1] });
                }
            }
            b
        }
        Sort::Broad => {
            let mut b = Brush::new(30, 30, 36);
            let n = 5 + (r.f() * 2.0) as i32;
            for i in 0..n {
                // (from the outside in, the middle ones on top)
                let i = if i % 2 == 0 { i / 2 } else { n - 1 - i / 2 };
                let a = 0.4 + (PI - 0.8) * (i as f64 + 0.5) / n as f64 + r.range(-0.1, 0.1);
                let up = 3.0 + 6.0 * a.sin();
                b.line((0.0, 0.0), (a.cos() * 3.0, up), l.leaf[2]);
                b.leaf((a.cos() * 3.0, up), a, r.range(15.0, 21.0), r.range(3.4, 4.6), 0.5 + 0.03 * wind * a.cos().signum(), &l.bush);
            }
            b
        }
        Sort::Tree(tall) => {
            let tall = tall as f64;
            let mut b = Brush::new(38, 38, tall as i32 + 4);
            let lean = r.range(-5.0, 5.0);
            let trunk = tall - 16.0;
            b.stem(lean, trunk, 6.0, 4.0, &l.trunk, 0);
            for s in [-1.0, 1.0] {
                // roots like walls
                for i in 0..7 {
                    let h = (7 - i) as f64 * 1.1;
                    b.line((s * (2.0 + i as f64), 0.0), (s * (2.0 + i as f64), h), if s < 0.0 { l.trunk[0] } else { l.trunk[2] });
                }
                b.line((lean * 0.6, trunk * 0.72), (lean + s * 14.0, trunk + 2.0), l.trunk[1]);
            }
            // creepers, then the crown over them
            for i in 0..5 {
                let x = lean - 20.0 + 10.0 * i as f64 + r.range(-3.0, 3.0);
                let long = r.range(10.0, 26.0);
                for j in 0..long as i32 {
                    let y = trunk - j as f64;
                    b.dot(x + (j as f64 * 0.25 + i as f64).sin() * 0.8 + wind * j as f64 / 26.0, y, l.leaf[2]);
                    if j % 5 == 3 {
                        b.dot(x + 1.0 + wind * j as f64 / 26.0, y, l.leaf[1]);
                    }
                }
            }
            let mut puffs = vec![(0.0, 6.0, 14.0, 8.0), (-15.0, 2.0, 11.0, 6.5), (15.0, 2.5, 12.0, 6.5), (-7.0, 9.0, 9.0, 5.5), (8.0, 9.5, 8.0, 5.0)];
            for p in &mut puffs {
                p.0 += r.range(-2.0, 2.0);
                p.1 += r.range(-1.0, 0.5);
            }
            for p in &puffs {
                b.blob(lean + p.0, trunk + p.1 - 1.5, p.2, p.3, |_, _| l.leaf[2]);
            }
            for p in &puffs {
                let speck = r.range(0.0, 9.0);
                b.blob(lean + p.0 + wind * 0.3, trunk + p.1 + 0.5, p.2 - 1.5, p.3 - 1.5, |u, v| {
                    let n = ((u * 9.0 + speck).sin() + (v * 7.0 - u * 5.0 + speck).cos()) * 0.22;
                    if v + n > 0.5 { l.leaf[0] } else if v + n > -0.25 { l.leaf[1] } else { l.leaf[2] }
                });
            }
            b
        }
        Sort::Bamboo(tall) => {
            let mut b = Brush::new(20, 20, tall + 2);
            let n = 4 + (r.f() * 2.0) as i32;
            for i in 0..n {
                let x = -9.0 + 18.0 * i as f64 / (n - 1) as f64 + r.range(-1.5, 1.5);
                let h = tall as f64 * r.range(0.62, 0.98);
                let lean = x * 0.35 + wind * 0.7;
                for y in 0..h as i32 {
                    let k = y as f64 / h;
                    let at = x + lean * k * k;
                    let knot = (y + i * 3) % 9 == 0;
                    b.dot(at, y as f64, if knot { l.leaf[2] } else { l.leaf[0] });
                    b.dot(at + 1.0, y as f64, if knot { l.leaf[2] } else { l.leaf[1] });
                    if knot && y > 14 {
                        let s = if (y / 9 + i) % 2 == 0 { 1.0 } else { -1.0 };
                        b.line((at, y as f64), (at + s * 5.0, y as f64 + 2.0), l.leaf[1]);
                        b.line((at + s * 2.0, y as f64 + 1.0), (at + s * 7.0, y as f64 - 1.5), l.leaf[0]);
                        b.line((at + s * 2.0, y as f64), (at + s * 5.0, y as f64 - 3.0), l.leaf[2]);
                    }
                }
            }
            b
        }
        Sort::Reeds => {
            // blades leaning apart, a few with a brown head
            let mut b = Brush::new(14, 14, 28);
            for (i, back) in [(0, true), (2, true), (4, true), (6, true), (1, false), (3, false), (5, false)] {
                let x = -4.5 + 1.5 * i as f64;
                let h = r.range(13.0, 23.0) * if back { 0.8 } else { 1.0 };
                let lean = (i as f64 - 3.0) * 1.5 + r.range(-1.0, 1.0) + wind * h * 0.045;
                for y in 0..h as i32 {
                    let k = y as f64 / h;
                    let x = x + lean * k * k;
                    b.dot(x, y as f64, if back { l.leaf[2] } else { l.leaf[0] });
                    if k < 0.75 {
                        b.dot(x + 1.0, y as f64, if back { l.leaf[2] } else { l.leaf[1] });
                    }
                }
                if i == 1 || i == 5 {
                    let (x, h) = ((x + lean).floor() as i32, h as i32);
                    b.block(x, h - 6, x + 2, h, |c, _| if c == x { l.trunk[0] } else { l.trunk[1] });
                }
            }
            b
        }
        Sort::Bush => {
            let mut b = Brush::new(20, 20, 18);
            let mut puffs: Vec<(f64, f64, f64)> = (0..4).map(|i| (-9.0 + 6.0 * i as f64 + r.range(-1.0, 1.0), r.range(3.0, 7.0), r.range(5.0, 7.5))).collect();
            puffs.sort_by(|a, b| b.1.total_cmp(&a.1));
            let speck = r.range(0.0, 9.0);
            for p in puffs {
                b.blob(p.0 + wind * 0.3, p.1, p.2, p.2 * 0.85, |u, v| {
                    let n = ((u * 8.0 + speck).sin() + (v * 6.0 - u * 4.0 + speck).cos()) * 0.25;
                    if v - u * 0.3 + n > 0.55 { l.bush[0] } else if v + n > -0.35 { l.bush[1] } else { l.bush[2] }
                });
            }
            for _ in 0..4 {
                let (x, y) = (r.range(-9.0, 9.0), r.range(3.0, 10.0));
                if b.there(x, y) {
                    b.dot(x, y, l.flower[0]);
                }
            }
            b
        }
        Sort::Shroom => {
            let mut b = Brush::new(12, 12, 16);
            for (x, h, w) in [(-4.0, r.range(4.0, 6.0), 3.5), (3.0, r.range(7.0, 10.0), 5.5)] {
                b.block(x as i32 - 1, 0, x as i32 + 1, h as i32 + 1, |x, _| if x % 2 == 0 { 0xf3e6cd } else { 0xc9b795 });
                b.blob(x, h, w, w * 0.8, |_, v| if v < -0.05 { 0xe9d7b5 } else { l.flower[0] });
                b.block((x - w) as i32, h as i32 - 5, (x + w) as i32 + 1, h as i32 - 1, |_, _| 0);
                b.block(x as i32 - 1, 0, x as i32 + 1, h as i32 - 1, |x, _| if x % 2 == 0 { 0xf3e6cd } else { 0xc9b795 });
                for (u, v) in [(-0.45, 0.35), (0.3, 0.5), (0.05, 0.15), (0.62, 0.15)] {
                    b.dot(x + u * w, h + v * w * 0.8, 0xfff6e2);
                }
            }
            // (what was wiped out is see-through again)
            for p in &mut b.cv.px {
                if *p == 0xff00_0000 {
                    *p = 0;
                }
            }
            b
        }
        Sort::Flower => {
            // two or three big ones over broad leaves
            let mut b = Brush::new(14, 14, 24);
            for (a, long) in [(2.5, 10.0), (0.65, 10.0), (1.9, 8.0), (1.2, 8.0)] {
                b.leaf((0.0, 1.0), a, long, 2.4, 0.35, &l.leaf);
            }
            let n = 2 + (r.f() * 1.8) as i32;
            for i in 0..n {
                let x = (i as f64 - (n - 1) as f64 / 2.0) * 7.5 + r.range(-1.0, 1.0);
                let h = r.range(11.0, 18.0);
                let top = x + wind * 0.7;
                b.line((x * 0.3, 1.0), (top, h), l.leaf[1]);
                let (x, y) = (top.floor(), h.floor());
                for (dx, dy) in [(-2, 0), (-1, 1), (-1, 2), (0, 2), (1, 1), (2, 1), (2, 0), (1, -1), (0, -2), (-1, -1), (-2, 1), (1, 2), (0, 1), (1, 0), (-1, 0), (0, -1)] {
                    let c = if dy < 0 { mix(l.flower[0], EDGE, 0.28) } else { l.flower[0] };
                    b.dot(x + dx as f64, y + dy as f64, c);
                }
                b.dot(x, y, l.flower[1]);
                b.dot(x, y + 1.0, l.flower[1]);
            }
            b
        }
        Sort::Rock => {
            let mut b = Brush::new(16, 16, 14);
            let (w, h) = (r.range(8.0, 13.0), r.range(6.0, 10.0));
            b.blob(0.0, 0.0, w, h, |u, v| if v > 0.72 && u < 0.4 { l.grass[1] } else if v - u * 0.5 > 0.45 { l.stone[0] } else if v - u * 0.6 > -0.1 { l.stone[1] } else { l.stone[2] });
            b.line((w * 0.2, h * 0.5), (w * 0.45, 0.0), l.stone[2]);
            b
        }
        Sort::Column => {
            let drums = 2 + (r.f() * 3.0) as i32;
            let mut b = Brush::new(14, 14, drums * 10 + 12);
            let stone = |x: i32, y: i32| if y % 10 == 0 { l.stone[2] } else if x < -3 { l.stone[0] } else if (x + 40) % 4 == 2 { l.stone[2] } else if x > 3 { l.stone[2] } else { l.stone[1] };
            b.block(-9, 0, 9, 4, |x, y| if y == 3 || x < -6 { l.stone[0] } else if x > 5 { l.stone[2] } else { l.stone[1] });
            b.block(-6, 4, 6, 4 + drums * 10, |x, y| stone(x, y - 4));
            let top = 4 + drums * 10;
            if r.f() < 0.5 {
                b.block(-8, top, 8, top + 4, |x, y| if y == top + 3 { l.stone[0] } else if x > 4 { l.stone[2] } else { l.stone[1] });
            } else {
                // broken off
                for x in -6..6 {
                    let h = (2.5 + 2.5 * (x as f64 * 0.8).sin()) as i32;
                    b.block(x, top, x + 1, top + h, |x, _| if x < -2 { l.stone[0] } else { l.stone[1] });
                }
            }
            // a creeper winding up
            for y in 0..top {
                let x = (y as f64 * 0.28).sin() * 6.5;
                b.dot(x, y as f64, l.leaf[1]);
                if y % 4 == 0 {
                    b.dot(x + 1.0, y as f64 + 1.0, l.leaf[0]);
                    b.dot(x - 1.0, y as f64, l.leaf[2]);
                }
            }
            b
        }
        Sort::Head => {
            let mut b = Brush::new(18, 18, 36);
            let (s, w) = (l.stone, 12);
            b.block(-w, 0, w, 30, |x, y| {
                let edge = x < -w + 2;
                if edge || y > 27 { s[0] } else if x > w - 4 { s[2] } else { s[1] }
            });
            // a brow, eyes deep under it, a broad nose, a mouth with teeth
            b.block(-w - 2, 22, w + 2, 26, |x, y| if y == 25 { s[0] } else if x > 7 { s[2] } else { s[1] });
            for x in [-7, 3] {
                b.block(x, 16, x + 5, 21, |_, _| s[2]);
                b.block(x + 1, 17, x + 4, 20, |_, _| mix(s[2], EDGE, 0.6));
                b.dot(x as f64 + 2.0, 18.0, l.flower[1]);
            }
            b.block(-3, 11, 3, 20, |x, _| if x < -1 { s[0] } else if x > 1 { s[2] } else { s[1] });
            b.block(-8, 5, 8, 9, |x, y| if y == 5 || y == 8 { s[2] } else if (x + 20) % 3 == 0 { s[2] } else { s[0] });
            b.block(-w, 30, w, 33, |x, y| if (x + 30) % 6 < 3 { if y == 32 { s[0] } else { s[1] } } else if y == 30 { s[1] } else { s[2] });
            // moss on top, and a crack
            for x in -w..w {
                let h = 1 + ((x as f64 * 0.9).sin() * 1.6 + 1.6) as i32;
                b.block(x, 33 - h, x + 1, 33, |_, y| if y > 31 { l.grass[0] } else { l.grass[1] });
            }
            b.line((8.0, 14.0), (5.0, 9.0), s[2]);
            b
        }
        Sort::Tuft => {
            let mut b = Brush::new(9, 9, 12);
            for i in 0..7 {
                let a = FRAC_PI_2 + (i as f64 - 3.0) * 0.28 + r.range(-0.08, 0.08);
                let h = r.range(5.0, 9.0);
                b.line((i as f64 - 3.0, 0.0), (i as f64 - 3.0 + a.cos() * h + wind * 0.5, a.sin() * h), l.grass[(i % 3) as usize]);
            }
            b
        }
    }
}

/// All the plants of one kind of jungle, a few of each.
pub struct Garden {
    pub plants: Vec<Plant>,
    /// (which plant, how often)
    pub often: Vec<f64>,
}

impl Garden {
    pub fn new(b: Biome) -> Garden {
        let mut g = Garden { plants: vec![], often: vec![] };
        for (i, (what, w)) in grows(b).iter().enumerate() {
            let n = if matches!(what, Sort::Head) { 1 } else { 3 };
            for k in 0..n {
                g.plants.push(plant(*what, look(b), 1 + i as u64 * 17 + k as u64 * 5));
                g.often.push(w / n as f64);
            }
        }
        g
    }

    /// One of them, by a number 0..1, from `low` to `high` tall.
    pub fn pick(&self, k: f64, low: i32, high: i32) -> Option<&Plant> {
        let fits = |i: &usize| (low..=high).contains(&self.plants[*i].tall);
        let sum: f64 = (0..self.plants.len()).filter(fits).map(|i| self.often[i]).sum();
        let mut at = k * sum;
        let i = (0..self.plants.len()).filter(fits).find(|i| {
            at -= self.often[*i];
            at < 0.0
        })?;
        Some(&self.plants[i])
    }
}

/// A banana, or a bunch of what's left of the sun: what there is to pick up.
pub const BANANA: [&str; 9] = [
    "......bb.", //
    ".....yb..", //
    ".....yyo.", //
    ".....lyo.", //
    "....llyo.", //
    "...llyyo.", //
    "b.llyyo..", //
    ".yyyyo...", //
    "..ooo....", //
];

pub fn banana_color(ch: char) -> Option<u32> {
    match ch {
        'b' => Some(0x6b4a1f),
        'y' => Some(0xf7c92f),
        'l' => Some(0xffec85),
        'o' => Some(0xc98d17),
        _ => None,
    }
}

/// How a tone changes from one jungle to the next: `k` of the way.
pub fn between(a: &Look, b: &Look, k: f64) -> Look {
    let three = |a: &[u32; 3], b: &[u32; 3]| std::array::from_fn(|i| mix(a[i], b[i], k));
    Look {
        grass: three(&a.grass, &b.grass),
        soil: three(&a.soil, &b.soil),
        leaf: three(&a.leaf, &b.leaf),
        bush: three(&a.bush, &b.bush),
        trunk: three(&a.trunk, &b.trunk),
        stone: three(&a.stone, &b.stone),
        water: three(&a.water, &b.water),
        mud: three(&a.mud, &b.mud),
        flower: std::array::from_fn(|i| mix(a.flower[i], b.flower[i], k)),
    }
}
