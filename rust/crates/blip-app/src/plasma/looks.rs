//! What Plasma can look like: the colours of the bolt, the portals and the slingshots that are in the
//! shop (`blip_core::parts`). Number 0 of each is what the game comes with. Only looks: a portal is
//! as big as it always is, and a slingshot shoots the same. Like everything here they have to show on
//! a white page and on a black one, so they bring a dark edge along.
//!
//! The shop paints its pictures with the same code (`pictures`), so this needs nothing of the game.

use blip_ui::Canvas;

pub const GLOWS: usize = 6;
pub const PORTALS: usize = 4;
pub const SLINGS: usize = 3;

const EDGE: u32 = 0x1b1436;

/// What's on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Looks {
    pub glow: usize,
    pub portal: usize,
    pub sling: usize,
}

pub fn mix(a: u32, b: u32, t: f64) -> u32 {
    let ch = |s: u32| (((a >> s) & 255) as f64 * (1.0 - t) + ((b >> s) & 255) as f64 * t).round() as u32;
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// Paint a cell, `a` 0..1 strong, over what's there (which may be see-through).
fn put(cv: &mut Canvas, x: i32, y: i32, c: u32, a: f64) {
    if x < 0 || y < 0 || x >= cv.w || y >= cv.h {
        return;
    }
    let d = &mut cv.px[(y * cv.w + x) as usize];
    let ch = |s: u32| (((c >> s) & 255) as f64 * a + ((*d >> s) & 255) as f64 * (1.0 - a)).round() as u32;
    let up = (255.0 * a + (*d >> 24) as f64 * (1.0 - a)).round() as u32;
    *d = (up.min(255) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0);
}

fn rect(cv: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, c: u32) {
    for y in y0..y1 {
        for x in x0..x1 {
            put(cv, x, y, c, 1.0);
        }
    }
}

// ------------------------------------------------ colours
/// A colour of plasma: hot, as it cools down, and the last of it.
#[derive(Clone, Copy)]
pub struct Glow {
    pub main: u32,
    pub low: u32,
    pub deep: u32,
}

/// `at` 0..1: how far through its colours it is, for the one that has several.
pub fn glow(n: usize, at: f64) -> Glow {
    match n {
        1 => Glow { main: 0x7dff4a, low: 0x1fa64a, deep: 0x0b4030 },
        2 => Glow { main: 0xff86cf, low: 0xc2358f, deep: 0x4c1250 },
        3 => Glow { main: 0xff8a26, low: 0xd8301c, deep: 0x4c1018 },
        4 => Glow { main: 0xffd944, low: 0xc98810, deep: 0x4c300c },
        5 => {
            const ALL: [u32; 5] = [0x46f59a, 0x35d8ff, 0x7f7bff, 0xe06bff, 0xff7fb4];
            // (there and back, so it never jumps)
            let k = (1.0 - (2.0 * at.rem_euclid(1.0) - 1.0).abs()) * (ALL.len() - 1) as f64;
            let i = (k as usize).min(ALL.len() - 2);
            let main = mix(ALL[i], ALL[i + 1], k - i as f64);
            Glow { main, low: mix(main, 0x3a2ab0, 0.55), deep: mix(main, 0x140a3c, 0.8) }
        }
        _ => Glow { main: 0x35e4ff, low: mix(0x35e4ff, 0x7d5cff, 0.55), deep: 0x2b1a78 },
    }
}

// ------------------------------------------------ portals
/// Where a portal is and how it's doing.
#[derive(Clone, Copy)]
pub struct Place {
    pub at: (f64, f64),
    /// its size to the bolt
    pub r: f64,
    /// 0..1: it can close
    pub open: f64,
    /// 0..1: how excited it is
    pub glow: f64,
    pub now: f64,
    /// only paint in here: x0, x1, y0, y1
    pub clip: (i32, i32, i32, i32),
}

/// A little randomness that's the same every time.
fn noise(i: i32, k: i32) -> f64 {
    let mut h = (i as u32).wrapping_mul(0x9e37_79b1) ^ (k as u32).wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 13;
    (h & 0xffff) as f64 / 65536.0
}

/// One of the portals from the shop (1 and up; the game's own is in `draw`).
pub fn portal(cv: &mut Canvas, n: usize, p: &Place) {
    if p.open <= 0.02 {
        return;
    }
    let (px, py) = p.at;
    let r = ((p.r + 1.0) * p.open).max(1.0);
    // (as big as it is to the bolt; the rest grows with it)
    let u = (p.r / 15.0).max(0.8) * p.open.max(0.3);
    let out = r + 11.0 * u;
    let (x0, x1, y0, y1) = p.clip;
    for y in ((py - out) as i32 - 1).max(y0)..((py + out) as i32 + 2).min(y1) {
        for x in ((px - out) as i32 - 1).max(x0)..((px + out) as i32 + 2).min(x1) {
            let (dx, dy) = (x as f64 + 0.5 - px, y as f64 + 0.5 - py);
            let (d, a) = (dx.hypot(dy), dy.atan2(dx));
            let ink = match n {
                1 => doughnut(d, a, r, u, p),
                2 => stones(d, a, r, u, p),
                _ => hole(dx, dy, d, a, r, u, p),
            };
            if let Some((c, k)) = ink {
                put(cv, x, y, c, k);
            }
        }
    }
}

type Ink = Option<(u32, f64)>;

/// Pink icing with sprinkles, a baked edge, and a creamy whirl through the middle.
fn doughnut(d: f64, a: f64, r: f64, u: f64, p: &Place) -> Ink {
    let turn = a + p.now * 0.25;
    let (hole, rim) = (r - 1.5 * u, r + 7.0 * u);
    if d > rim + 1.2 {
        return (d < rim + 5.0 * u && p.glow > 0.05).then(|| (0xff8fc4, 0.5 * p.glow * (1.0 - (d - rim) / (5.0 * u))));
    }
    if d > rim {
        return Some((0x4a2616, 0.95));
    }
    if d < hole {
        let k = d / hole;
        let arm = (0.5 + 0.5 * (a * 2.0 + k * 5.0 + p.now * (3.0 + 7.0 * p.glow)).sin()).powi(2);
        return Some((mix(mix(0x3a1030, 0x7a2358, k), 0xffd9ec, arm * (0.25 + 0.55 * k)), 1.0));
    }
    if d < hole + 1.0 {
        return Some((0x7a3f1e, 1.0));
    }
    // the icing runs over the dough in waves
    let wave = rim - (2.0 + 1.1 * (turn * 7.0).sin()) * u;
    let k = (d - hole) / (rim - hole);
    let lit = (-(a + 2.2).cos() * 0.5).max(0.0);
    if d > wave {
        return Some((mix(0xd9954a, 0x9a5a24, ((d - wave) / (3.2 * u)).clamp(0.0, 1.0)), 1.0));
    }
    // sprinkles: one in each little field round the ring
    let (rows, fields) = ((k * 2.6) as i32, 13);
    let f = turn.rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * fields as f64 + rows as f64 * 0.5;
    let i = f.floor() as i32;
    let (fx, fy) = ((f.fract() - 0.5) * (d * std::f64::consts::TAU / fields as f64), (k * 2.6).fract() * 2.6 * u - 1.3 * u);
    let t = noise(i, rows) * 3.0;
    if (fx * t.cos() + fy * t.sin()).abs() < 1.5 * u.max(0.9) && (fy * t.cos() - fx * t.sin()).abs() < 0.62 * u.max(0.9) {
        return Some(([0xfff6c8, 0x5fd4ff, 0xffe14a, 0x7dea7a, 0xffffff][(noise(i, rows + 7) * 5.0) as usize % 5], 1.0));
    }
    let c = mix(0xff6fb5, 0xd8458e, k * 0.6);
    Some((mix(mix(c, 0xffffff, lit * (1.0 - (k - 0.35).abs()).max(0.0) * 0.7), 0xffffff, 0.3 * p.glow), 1.0))
}

/// A ring of old stones with moss on them. Their signs light up, and there's still water inside.
fn stones(d: f64, a: f64, r: f64, u: f64, p: &Place) -> Ink {
    let (hole, rim) = (r - 1.0, r + 8.0 * u);
    const N: f64 = 9.0;
    let f = (a + 0.2).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * N;
    let i = f.floor() as i32;
    let side = (0.5 - (f.fract() - 0.5).abs()) * d * std::f64::consts::TAU / N;
    let top = rim - noise(i, 1) * 2.4 * u;
    if d < hole {
        let k = d / hole;
        let wave = (0.5 + 0.5 * (d * 0.9 / u - p.now * (2.4 + 6.0 * p.glow)).sin()).powi(3);
        let c = mix(mix(0x0c3a4a, 0x14707a, k), 0x9ffff0, wave * (0.2 + 0.35 * k + 0.3 * p.glow));
        return Some((mix(c, 0xeafffb, ((0.3 - k).max(0.0) * 1.6 * (0.4 + p.glow)).min(1.0)), 1.0));
    }
    if d > top + 1.1 {
        let k = 1.0 - (d - top - 1.1) / (3.5 * u);
        return (k > 0.0 && p.glow > 0.05).then_some((0x5ff0d8, 0.55 * k * p.glow));
    }
    // (dark between them and round the outside)
    if d > top || side < 0.9 || d < hole + 1.0 {
        return Some((0x1c2430, 0.96));
    }
    let k = (d - hole) / (top - hole);
    // the sign in the middle of each: a stroke along, or across, or both
    let (sx, sy) = ((f.fract() - 0.5) * d * std::f64::consts::TAU / N, (k - 0.5) * (top - hole));
    let kind = (noise(i, 3) * 3.0) as i32;
    let on = match kind {
        0 => sx.abs() < 0.8 && sy.abs() < 2.3 * u,
        1 => sy.abs() < 0.8 && sx.abs() < 2.4 * u || sx.abs() < 0.7 && (0.0..2.4 * u).contains(&sy),
        _ => (sx.abs() - sy.abs()).abs() < 0.7 && sx.abs() < 2.0 * u,
    };
    let breath = 0.5 + 0.5 * (p.now * 1.6 + i as f64 * 0.7).sin();
    if on {
        return Some((mix(mix(0x2f6f70, 0x5ff0d8, 0.35 + 0.3 * breath), 0xf0fffb, p.glow), 1.0));
    }
    let light = 0.5 - 0.5 * (a + 0.9).sin();
    let mut c = mix(0x5c6674, 0xb4bcc6, light * 0.8 + 0.2 * noise((d * 1.3) as i32, i * 31 + (sx * 1.1) as i32));
    // moss on top
    if a < -0.5 && a > -2.6 && k > 0.62 + 0.25 * noise((sx * 0.9).floor() as i32, i) {
        c = mix(0x3f7a35, 0x83bf52, light);
    }
    Some((c, 1.0))
}

/// Nothing at all, with light bent round it.
fn hole(dx: f64, dy: f64, d: f64, a: f64, r: f64, u: f64, p: &Place) -> Ink {
    // the disc, seen nearly from the side: it passes in front of the lower half
    let (tilt, dark) = (0.24f64, r * 0.8);
    let (ex, ey) = (dx * tilt.cos() + dy * tilt.sin(), (dy * tilt.cos() - dx * tilt.sin()) * 4.2);
    let e = ex.hypot(ey);
    let reach = r + 10.5 * u;
    let swirl = 0.5 + 0.5 * ((ey.atan2(ex)) * 3.0 + e * 0.5 / u - p.now * (3.0 + 6.0 * p.glow)).sin();
    let disc = |k: f64| {
        let hot = mix(0xfff4d0, 0xff9a2e, (k * 1.5).min(1.0));
        mix(mix(hot, 0xc2307a, ((k - 0.55) * 2.2).clamp(0.0, 1.0)), 0xffffff, 0.35 * swirl * (1.0 - k) + 0.25 * p.glow)
    };
    let front = ey > 0.0 || d > r;
    if front && e > dark + 0.5 && e < reach {
        let k = (e - dark) / (reach - dark);
        let edge = (1.0 - k) * 3.0;
        return Some((if edge < 0.45 { EDGE } else { disc(k) }, if edge < 0.45 && d > r { 0.6 } else { 1.0 }));
    }
    if d < dark {
        // (a star or two falling in)
        let s = ((a * 5.0 + p.now * 2.0).sin() * (d * 0.8 - p.now * 9.0).sin()).abs();
        return Some((if s > 0.985 && d > 3.0 { 0x9a8cff } else { 0x030208 }, 1.0));
    }
    // the light that comes round from behind
    let ring = (d - dark) / (r + 1.5 * u - dark);
    if ring < 1.0 {
        let hot = 1.0 - (ring - 0.35).abs() * 1.4;
        return Some((mix(mix(0x3a1458, 0xffa24a, hot.clamp(0.0, 1.0)), 0xfffbe8, (hot * 1.5 - 0.75 + 0.4 * p.glow).clamp(0.0, 1.0)), 1.0));
    }
    let k = 1.0 - (d - r - 1.5 * u) / (6.0 * u);
    (k > 0.0).then(|| (mix(0x2a1050, 0x8a4ae0, p.glow), k * k * (0.75 + 0.2 * p.glow)))
}

// ------------------------------------------------ slingshots
/// How a slingshot is held.
#[derive(Clone, Copy)]
pub struct Hold {
    pub at: (f64, f64),
    /// where the band is held, and which way it'll shoot
    pub hold: (f64, f64),
    pub dir: (f64, f64),
    /// 0..1
    pub charge: f64,
    /// on the desktop: where its post stands. In the box it floats
    pub ground: Option<f64>,
    pub now: f64,
}

fn stroke(cv: &mut Canvas, a: (f64, f64), b: (f64, f64), wide: i32, c: u32, k: f64) {
    let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().max(1.0) as i32;
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let (x, y) = ((a.0 + (b.0 - a.0) * t).floor() as i32 - (wide - 1) / 2, (a.1 + (b.1 - a.1) * t).floor() as i32 - (wide - 1) / 2);
        for (dx, dy) in (0..wide).flat_map(|dy| (0..wide).map(move |dx| (dx, dy))) {
            put(cv, x + dx, y + dy, c, k);
        }
    }
}

/// One of the slingshots from the shop (1 and up; the game's own is in `draw`), with the band in the
/// colour of the plasma as it charges.
pub fn sling(cv: &mut Canvas, n: usize, h: &Hold, light: u32) {
    let (ax, ay) = h.at;
    let side = (-h.dir.1, h.dir.0);
    let tips = [(ax + side.0 * 11.5, ay + side.1 * 11.5), (ax - side.0 * 11.5, ay - side.1 * 11.5)];
    let bob = if h.ground.is_some() { 0.0 } else { (h.now * 2.2).sin() * 0.8 };
    let (top, foot) = (ay + 11.0, h.ground.unwrap_or(ay + 19.0 + bob));
    if n == 1 {
        // a forked branch: from the post round the back of the pet to both tips
        let back = h.dir.1.atan2(h.dir.0) + std::f64::consts::PI;
        let arc: Vec<(f64, f64)> = (0..=26).map(|i| back + (i as f64 / 26.0 - 0.5) * std::f64::consts::PI).map(|a| (ax + a.cos() * 11.5, ay + a.sin() * 11.5)).collect();
        // (and from its foot to the arc's lowest point, wherever it's turned)
        let low = arc.iter().copied().fold((ax, -1e9), |m, p| if p.1 > m.1 { p } else { m });
        let joint = (ax + (low.0 - ax) * 0.6, top + 1.0);
        for (wide, c, k) in [(6, 0x2c1a10, 1.0), (4, 0x8a5a2b, 1.0), (2, 0xb9813f, 1.0)] {
            let up = if wide == 2 { -1.0 } else { 0.0 };
            for w in arc.windows(2) {
                stroke(cv, (w[0].0 + up, w[0].1 + up), (w[1].0 + up, w[1].1 + up), wide, c, k);
            }
            stroke(cv, (low.0 + up, low.1), joint, wide, c, k);
            stroke(cv, (joint.0 + up, joint.1), (ax + up, foot - 2.0), wide, c, k);
        }
        // rings of bark, and a leaf it still has
        for (i, y) in ((top as i32 + 4)..foot as i32 - 3).step_by(6).enumerate() {
            rect(cv, ax as i32 - 1 + (i % 2) as i32, y, ax as i32 + 1 + (i % 2) as i32, y + 1, 0x6a4320);
        }
        let (lx, ly) = (ax as i32 + 3, top as i32 + 4);
        if h.ground.is_some() {
            for (x, y, c) in [(0, 0, 0x4f9a3a), (1, -1, 0x7cc552), (2, -2, 0x7cc552), (2, -1, 0x4f9a3a), (3, -2, 0x4f9a3a), (1, 0, 0x376f2b)] {
                put(cv, lx + x, ly + y, c, 1.0);
            }
        }
        // its foot: a bit of earth and grass, or a clod it floats on
        let (fx, fy) = (ax as i32, foot as i32);
        rect(cv, fx - 7, fy - 3, fx + 8, fy, 0x2c1a10);
        rect(cv, fx - 6, fy - 2, fx + 7, fy, 0x6a4320);
        for x in -6..7 {
            put(cv, fx + x, fy - 3, if x % 3 == 0 { 0x7cc552 } else { 0x4f9a3a }, 1.0);
        }
        // the rubber band, wound round both ends
        for tip in tips {
            stroke(cv, (tip.0, tip.1 + 1.0), (h.hold.0, h.hold.1 + 1.0), 2, 0x2c1a10, 0.75);
            stroke(cv, tip, h.hold, 1, mix(mix(0xd8493a, 0xff8f70, 0.3), light, h.charge * 0.8), 1.0);
        }
        for (x, y) in tips {
            let (x, y) = (x as i32, y as i32);
            rect(cv, x - 3, y - 3, x + 4, y + 4, 0x2c1a10);
            rect(cv, x - 2, y - 2, x + 3, y + 3, 0xb9813f);
            rect(cv, x - 2, y - 1, x + 3, y + 1, 0xd8493a);
            rect(cv, x - 2, y - 2, x, y - 1, 0xe0b070);
        }
        return;
    }
    // crystals: a cluster that has grown up from the ground, and two that float
    let shard = |cv: &mut Canvas, x: f64, y: f64, half: f64, up: f64, lean: f64, lit: f64| {
        for iy in (y - up) as i32 - 1..=y as i32 {
            let k = (y - iy as f64) / up;
            let w = half * if k > 0.72 { (1.0 - k) / 0.28 } else { 1.0 };
            let mid = x + lean * (y - iy as f64);
            for ix in (mid - w - 1.0).floor() as i32..=(mid + w + 1.0).ceil() as i32 {
                let t = ix as f64 + 0.5 - mid;
                if t.abs() > w + 1.0 || k > 1.05 {
                    continue;
                }
                let c = if t.abs() > w || k > 1.0 { EDGE } else if t < -w * 0.3 { 0xe9e2ff } else if t < w * 0.35 { 0xa78bff } else { 0x6a4fd0 };
                put(cv, ix, iy, if c == EDGE { c } else { mix(mix(c, light, 0.04 + 0.7 * lit), 0xffffff, 0.35 * lit * lit) }, 1.0);
            }
        }
    };
    let tall = (foot - top).max(6.0);
    let lit = |k: f64| ((h.charge * 1.3 - k) * 4.0).clamp(0.0, 1.0) * 0.9 + 0.12 * (h.now * 2.0 + k * 9.0).sin().max(0.0);
    let (a, b, c) = (lit(0.7), lit(0.15), lit(0.35));
    shard(cv, ax - 4.0, foot, 2.2, tall * 0.5, -0.12, b);
    shard(cv, ax + 4.5, foot, 2.4, tall * 0.62, 0.1, c);
    shard(cv, ax, foot, 3.0, tall, 0.0, a);
    // dust that circles where the ring would be
    for i in 0..14 {
        let t = i as f64 / 14.0 * std::f64::consts::TAU + h.now * (0.5 + 2.5 * h.charge);
        let (x, y) = ((ax + t.cos() * 11.5).floor() as i32, (ay + t.sin() * 11.5).floor() as i32);
        put(cv, x, y + 1, EDGE, 0.45);
        put(cv, x, y, mix(0xc9b8ff, light, h.charge), 0.55 + 0.4 * (i % 2) as f64);
    }
    let band = mix(mix(0xc9b8ff, light, 0.55), 0xffffff, h.charge * 0.7);
    for tip in tips {
        stroke(cv, (tip.0, tip.1 + 1.0), (h.hold.0, h.hold.1 + 1.0), 1, EDGE, 0.75);
        stroke(cv, tip, h.hold, 1, band, 0.75 + 0.25 * h.charge);
    }
    for (x, y) in tips {
        let (x, y) = (x.floor() as i32, y.floor() as i32);
        for dy in -5i32..=5 {
            let w: i32 = [2, 2, 1, 1, 0, 0][dy.unsigned_abs() as usize];
            for dx in -w - 1..=w + 1 {
                let edge = dx.abs() > w || dy.abs() == 5;
                let c = if dx < 0 { 0xf0eaff } else if dx == 0 { 0xb39bff } else { 0x7357d8 };
                put(cv, x + dx, y + dy, if edge { EDGE } else { mix(mix(c, light, 0.05 + 0.65 * h.charge), 0xffffff, 0.3 * h.charge) }, if edge { 0.95 } else { 1.0 });
            }
        }
    }
}

// ------------------------------------------------ pictures
/// The game's own portal and slingshot are drawn elsewhere, so the shop only has what it sells.
pub fn pictures() -> Vec<(&'static str, Canvas)> {
    use blip_core::parts::{of, Slot};
    of("plasma")
        .map(|p| {
            let n = p.n as usize;
            let cv = match p.slot {
                Slot::Portal => {
                    let mut cv = Canvas::new(42, 42);
                    portal(&mut cv, n, &Place { at: (21.0, 21.0), r: 12.0, open: 1.0, glow: 0.12, now: 0.6, clip: (0, 42, 0, 42) });
                    cv
                }
                Slot::Sling => sling_picture(n),
                _ => bolt_picture(n),
            };
            (p.id, cv)
        })
        .collect()
}

#[cfg(test)]
pub fn portal_picture(n: usize, now: f64) -> Canvas {
    let mut cv = Canvas::new(52, 52);
    portal(&mut cv, n, &Place { at: (26.0, 26.0), r: 15.0, open: 1.0, glow: 0.12, now, clip: (0, 52, 0, 52) });
    cv
}

fn sling_picture(n: usize) -> Canvas {
    let mut cv = Canvas::new(38, 42);
    let dir = (0.5f64, -0.866f64);
    sling(&mut cv, n, &Hold { at: (19.0, 15.0), hold: (19.0 - dir.0 * 11.0, 15.0 - dir.1 * 11.0), dir, charge: 0.35, ground: Some(41.0), now: 0.4 }, glow(0, 0.0).main);
    cv
}

/// A streak of plasma along a line: thin and cold where it starts, wide and hot at its end.
pub fn streak(cv: &mut Canvas, n: usize, line: &[(f64, f64)], wide: f64) {
    let (w, h) = (cv.w, cv.h);
    let long: f64 = line.windows(2).map(|s| (s[1].0 - s[0].0).hypot(s[1].1 - s[0].1)).sum::<f64>().max(1.0);
    let mut heat = vec![(0.0f64, 0.0f64); (w * h) as usize];
    let mut far = 0.0;
    for s in line.windows(2) {
        let (a, b) = (s[0], s[1]);
        let d = (b.0 - a.0).hypot(b.1 - a.1);
        for i in 0..=(d * 2.0) as i32 {
            let u = (i as f64 / 2.0 / d.max(0.01)).min(1.0);
            let t = (far + d * u) / long;
            let (px, py) = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
            let r = wide * (0.27 + 0.73 * t);
            for y in ((py - r) as i32).max(0)..((py + r) as i32 + 2).min(h) {
                for x in ((px - r) as i32).max(0)..((px + r) as i32 + 2).min(w) {
                    let k = (1.0 - (x as f64 + 0.5 - px).hypot(y as f64 + 0.5 - py) / r).max(0.0).sqrt() * t.powf(0.8);
                    let c = &mut heat[(y * w + x) as usize];
                    if k > c.0 {
                        *c = (k, t);
                    }
                }
            }
        }
        far += d;
    }
    for (i, (k, t)) in heat.iter().enumerate().filter(|c| c.1 .0 > 0.06) {
        let g = glow(n, 0.08 + t * 0.55);
        let c = match k {
            k if *k > 0.72 => mix(g.main, 0xffffff, ((k - 0.72) / 0.2).min(1.0)),
            k if *k > 0.36 => mix(g.low, g.main, (k - 0.36) / 0.36),
            k => mix(g.deep, g.low, k / 0.36),
        };
        put(cv, i as i32 % w, i as i32 / w, c, (k * 3.2).min(1.0));
    }
}

/// A bolt on its way up, with its trail and a few sparks.
fn bolt_picture(n: usize) -> Canvas {
    let mut cv = Canvas::new(56, 40);
    let line: Vec<(f64, f64)> = (0..=20).map(|i| i as f64 / 20.0).map(|t| (4.0 + 45.0 * t, 37.0 - 27.0 * t.powf(0.8))).collect();
    streak(&mut cv, n, &line, 7.5);
    for (i, (x, y)) in [(14, 14), (23, 7), (34, 35), (44, 29), (52, 22), (8, 25), (39, 4)].iter().enumerate() {
        let g = glow(n, i as f64 * 0.13);
        rect(&mut cv, x - 1, y - 1, x + 2 + (i % 2) as i32, y + 2 + (i % 2) as i32, g.deep);
        rect(&mut cv, *x, *y, x + 1 + (i % 2) as i32, y + 1 + (i % 2) as i32, if i % 3 == 0 { 0xffffff } else { g.main });
    }
    cv
}

/// A little sign for the game's menu, 9 by 9: what's in one of the slots.
pub fn sign(slot: blip_core::parts::Slot, n: usize) -> Canvas {
    use blip_core::parts::Slot;
    let mut cv = Canvas::new(9, 9);
    let dot = |cv: &mut Canvas, rows: [&str; 9], inks: &[u32]| {
        for (y, row) in rows.iter().enumerate() {
            for (x, ch) in row.bytes().enumerate().filter(|c| c.1 != b'.') {
                put(cv, x as i32, y as i32, inks[(ch - b'0') as usize], 1.0);
            }
        }
    };
    match slot {
        Slot::Portal => {
            let inks: [u32; 4] = [[0xff3d8b, 0xffb02e, 0x3b0a45, 0x12041f], [0xff6fb5, 0xfff6c8, 0x7a2358, 0xffd9ec], [0x9aa3b0, 0x6fae48, 0x14707a, 0x9ffff0], [0xffa24a, 0xfff4d0, 0x030208, 0x030208]][n.min(3)];
            let rows = match n {
                3 => ["...000...", "..00000..", ".0022200.", ".0222220.", "111111111", "001111100", ".0222220.", "..00000..", "...000..."],
                2 => ["..01.10..", ".10.0.01.", "0..222..0", ".12222210", "0.23332.0", ".02222200", "0..222..0", ".00.0.00.", "..00.00.."],
                _ => ["..00100..", ".0010000.", "001222010", "002222200", "102232201", "002222200", "010222100", ".0000010.", "..01000.."],
            };
            dot(&mut cv, rows, &inks);
        }
        Slot::Sling => match n {
            1 => dot(&mut cv, ["22.....22", "00.....00", "010...010", ".0100010.", "..00000..", "...010...", "...010...", "...010...", "..33333.."], &[0x8a5a2b, 0xc48c48, 0xd8493a, 0x4f9a3a]),
            2 => dot(&mut cv, ["0.......0", "01.....01", "01.....01", "1...0...1", "...001...", "...011...", ".0.011.0.", ".01011.01", ".01011011"], &[0xd8c9ff, 0x8a6cf0]),
            _ => dot(&mut cv, ["11.....11", "10.....01", "0.......0", ".2.....2.", "..22222..", "....0....", "....0....", "....0....", "..11111.."], &[0x6a62b8, 0xd6d2ff, 0x35e4ff]),
        },
        _ => {
            for (i, (x, y)) in (0..9).flat_map(|y| (0..9).map(move |x| (x, y))).enumerate() {
                let d = (x as f64 - 4.0).hypot(y as f64 - 4.0);
                let g = glow(n, (x + y) as f64 / 34.0);
                if d < 4.6 {
                    let c = if d < 1.5 { 0xffffff } else if d < 3.4 { g.main } else { g.low };
                    cv.px[i] = 0xff00_0000 | c;
                }
            }
        }
    }
    cv
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How much of a picture stands out from a page of this colour.
    fn shows(cv: &Canvas, page: u32) -> f64 {
        let light = |c: u32| 0.3 * ((c >> 16) & 255) as f64 + 0.59 * ((c >> 8) & 255) as f64 + 0.11 * (c & 255) as f64;
        let there: Vec<u32> = cv.px.iter().copied().filter(|c| c >> 24 > 128).collect();
        there.iter().filter(|c| (light(**c) - light(page)).abs() > 45.0).count() as f64 / there.len().max(1) as f64
    }

    #[test]
    fn every_look_shows_on_white_and_on_black() {
        for (id, cv) in pictures() {
            assert!(cv.px.iter().filter(|c| *c >> 24 > 128).count() > 250, "{id} is hardly there");
            for page in [0xffffff, 0x101014] {
                assert!(shows(&cv, page) > 0.3, "{id} on {page:06x}: {:.2}", shows(&cv, page));
            }
        }
    }

    /// As many as there are in the shop, none of them twice the same.
    #[test]
    fn there_is_one_for_everything_in_the_shop() {
        use blip_core::parts::{of, Slot};
        for (slot, n) in [(Slot::Glow, GLOWS), (Slot::Portal, PORTALS), (Slot::Sling, SLINGS)] {
            let mut all: Vec<usize> = of("plasma").filter(|p| p.slot == slot).map(|p| p.n as usize).collect();
            all.sort();
            assert_eq!(all, (1..n).collect::<Vec<_>>());
            for a in 0..n {
                assert!((a + 1..n).all(|b| sign(slot, a).px != sign(slot, b).px));
            }
        }
        assert_eq!(pictures().len(), GLOWS + PORTALS + SLINGS - 3);
    }

    /// A portal looks as big as it is: solid right up to where the bolt goes in, and little beyond.
    #[test]
    fn portals_are_as_big_as_they_look() {
        for n in 1..PORTALS {
            let cv = portal_picture(n, 1.0);
            for (i, c) in cv.px.iter().enumerate() {
                let d = ((i as i32 % cv.w) as f64 + 0.5 - 26.0).hypot((i as i32 / cv.w) as f64 + 0.5 - 26.0);
                assert!(d > 14.0 || c >> 24 == 255, "{n}: a gap {d:.1} from the middle");
                assert!(d < 28.5 || c >> 24 == 0, "{n}: still there {d:.1} from the middle");
            }
        }
    }

    /// To look at: every look on a white and on a dark page, into BLIP_SHOT.
    #[test]
    #[ignore]
    fn sheet() {
        use blip_core::parts::Slot;
        let mut all: Vec<Canvas> = pictures().into_iter().map(|p| p.1).collect();
        for n in 1..PORTALS {
            all.push(portal_picture(n, 2.1));
        }
        for (slot, n) in [(Slot::Glow, GLOWS), (Slot::Portal, PORTALS), (Slot::Sling, SLINGS)] {
            let mut row = Canvas::new(12 * n as i32, 12);
            for k in 0..n {
                let s = sign(slot, k);
                for (i, c) in s.px.iter().enumerate() {
                    row.px[((i as i32 / 9) * row.w + i as i32 % 9 + 12 * k as i32) as usize] = *c;
                }
            }
            all.push(row);
        }
        let (w, h, across) = (74, 54, 8);
        let rows = (all.len() as i32 + across - 1) / across;
        let mut cv = Canvas::new(w * across, h * rows * 2);
        for (half, page) in [0xffffff, 0x1e1e24].into_iter().enumerate() {
            let y0 = half as i32 * h * rows;
            rect(&mut cv, 0, y0, w * across, y0 + h * rows, page);
            for (i, p) in all.iter().enumerate() {
                let (x, y) = ((i as i32 % across) * w + (w - p.w) / 2, y0 + (i as i32 / across) * h + (h - p.h) / 2);
                for (k, c) in p.px.iter().enumerate().filter(|c| c.1 >> 24 > 0) {
                    let a = (c >> 24) as f64 / 255.0;
                    let un = |s: u32| ((((c >> s) & 255) as f64 / a).min(255.0) as u32) << s;
                    put(&mut cv, x + k as i32 % p.w, y + k as i32 / p.w, un(16) | un(8) | un(0), a);
                }
            }
        }
        crate::shot::canvas("looks", &cv);
    }
}
