//! The pets, ported line by line from `blip/sprites.py` (tests check they draw the same pixels).
//! A sprite is a map of grid cells (x, y) to colours on a GW x GH grid, feet on the bottom row.
//! Cells can be outside the grid (ears and antennas poke out above the top).

use std::collections::{HashMap, HashSet};

pub const GW: i32 = 32;
pub const GH: i32 = 28;

pub type Color = u32; // 0xRRGGBB
pub type Cell = (i32, i32);
pub type Sprite = HashMap<Cell, Color>;
type Shape = HashSet<Cell>;

pub mod col {
    use super::Color;
    pub const OUT: Color = 0x2b2340;
    pub const WHITE: Color = 0xffffff;
    pub const CHEEK: Color = 0xff8fab;
    pub const TEAR: Color = 0x5ec8ff;
    pub const RED: Color = 0xe5484d;
    pub const HEART: Color = 0xff4d6d;
    pub const Z: Color = 0x6b7fd7;
    pub const SPARK: Color = 0xffd23f;
    pub const EGG: Color = 0xfff3d6;
    pub const EGG2: Color = 0xefd9a8;
    pub const SPOT: Color = 0xf4a6c0;
    pub const POOP: Color = 0x8b5a2b;
    pub const ALERT: Color = 0xff4d6d;
}

/// (body, shade, antenna tip)
pub fn palette(name: &str) -> (Color, Color, Color) {
    match name {
        "baby" => (0x9be8c8, 0x6cc9a5, 0xff8fab),
        "child" => (0x8fd3f0, 0x5fb0d6, 0xff8fab),
        "sky" => (0x8fb4ff, 0x6688e0, 0xffd166),
        "plum" => (0xc3a6e8, 0x9a7cc8, 0x7ee0c3),
        "sick" => (0xc4dc9a, 0x9cba70, 0x9cba70),
        "ghost" => (0xeef1ff, 0xc9d0f0, 0xc9d0f0),
        "mint" => (0x9be8c8, 0x6cc9a5, 0xff8fab),
        "peach" => (0xffc29e, 0xf09a6c, 0xff6f91),
        "pink" => (0xffb8d6, 0xec8bb4, 0x7ee0c3),
        "snow" => (0xf6f6fb, 0xd6d6e6, 0xff8fab),
        "cocoa" => (0xd6ae86, 0xab805a, 0xffd166),
        "lime" => (0xcdea7a, 0xa3c654, 0xff8fab),
        _ => (0xffd166, 0xe9a93c, 0xff5d73), // gold
    }
}

pub const PALETTES: [&str; 13] =
    ["baby", "child", "gold", "sky", "plum", "sick", "ghost", "mint", "peach", "pink", "snow", "cocoa", "lime"];
pub const SPECIES: [&str; 7] = ["blip", "kitty", "bunny", "bear", "pup", "chick", "bot"];
pub const MOODS: [&str; 8] = ["normal", "happy", "sad", "eat", "sleep", "sick", "held", "alert"];

pub const HEART: [Cell; 11] = [(1, 0), (3, 0), (0, 1), (1, 1), (2, 1), (3, 1), (4, 1), (1, 2), (2, 2), (3, 2), (2, 3)];
pub const ZED: [Cell; 7] = [(0, 0), (1, 0), (2, 0), (1, 1), (0, 2), (1, 2), (2, 2)];
pub const SPARK: [Cell; 5] = [(1, 0), (0, 1), (1, 1), (2, 1), (1, 2)];
pub const BANG: [Cell; 4] = [(0, 0), (0, 1), (0, 2), (0, 4)];

// ---------------------------------------------------------------- shape helpers
fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Shape {
    let mut s = Shape::new();
    for y in 0..GH {
        for x in 0..GW {
            let (dx, dy) = ((x as f64 + 0.5 - cx) / rx, (y as f64 + 0.5 - cy) / ry);
            if dx * dx + dy * dy <= 1.0 {
                s.insert((x, y));
            }
        }
    }
    s
}

fn rrect(cx: f64, cy: f64, rx: f64, ry: f64, corner: f64) -> Shape {
    let mut s = Shape::new();
    for y in 0..GH {
        for x in 0..GW {
            let (dx, dy) = ((x as f64 + 0.5 - cx).abs(), (y as f64 + 0.5 - cy).abs());
            if dx <= rx && dy <= ry {
                let (ex, ey) = (dx - (rx - corner), dy - (ry - corner));
                if ex > 0.0 && ey > 0.0 && ex * ex + ey * ey > corner * corner {
                    continue;
                }
                s.insert((x, y));
            }
        }
    }
    s
}

/// Python's int(): truncate toward zero.
fn int(v: f64) -> i32 {
    v as i32
}

fn tri(apex_x: f64, apex_y: i32, base_cx: f64, base_y: i32, half: f64) -> Shape {
    let mut s = Shape::new();
    let h = (base_y - apex_y).max(1);
    for i in 0..=h {
        let t = i as f64 / h as f64;
        let mx = apex_x + (base_cx - apex_x) * t;
        let hw = half * t;
        let y = apex_y + i;
        for x in int(mx - hw - 2.0)..int(mx + hw + 2.0) {
            if (x as f64 + 0.5 - mx).abs() <= hw + 0.5 {
                s.insert((x, y));
            }
        }
    }
    s
}

fn outline(g: &mut Sprite, shape: &Shape) {
    for &(x, y) in shape {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let p = (x + dx, y + dy);
            if !shape.contains(&p) && (0..GW).contains(&p.0) && (0..GH).contains(&p.1) {
                g.entry(p).or_insert(col::OUT);
            }
        }
    }
}

pub fn darker(c: Color, f: f64) -> Color {
    let (r, g, b) = ((c >> 16) & 255, (c >> 8) & 255, c & 255);
    ((r as f64 * f) as u32) << 16 | ((g as f64 * f) as u32) << 8 | (b as f64 * f) as u32
}

// ---------------------------------------------------------------- egg
pub fn build_egg(frame: u32, progress: f64) -> Sprite {
    let wob = if progress > 0.8 {
        [1.0, -1.0][(frame % 2) as usize]
    } else if progress > 0.3 {
        [0.0, 1.0, 0.0, -1.0][(frame % 4) as usize]
    } else {
        0.0
    };
    let (cx, rx, ry) = (GW as f64 / 2.0 + wob, 6.0, 7.5);
    let cy = (GH - 1) as f64 - ry;
    let shape = ellipse(cx, cy, rx, ry);
    let mut g: Sprite =
        shape.iter().map(|&p| (p, if p.1 as f64 + 0.5 > cy + ry * 0.5 { col::EGG2 } else { col::EGG })).collect();
    let (ci, cj) = (int(cx), int(cy));
    for (dx, dy) in [(-3, -3), (-2, -3), (2, 1), (3, 1), (2, 2), (-2, 3), (-1, 3)] {
        if shape.contains(&(ci + dx, cj + dy)) {
            g.insert((ci + dx, cj + dy), col::SPOT);
        }
    }
    let hl = (int(cx - rx * 0.5), int(cy - ry * 0.5));
    if shape.contains(&hl) {
        g.insert(hl, col::WHITE);
    }
    if progress > 0.6 {
        for (i, dx) in (-4..4).enumerate() {
            let p = (ci + dx, cj - 1 + (i as i32 % 2));
            if shape.contains(&p) {
                g.insert(p, col::OUT);
            }
        }
    }
    outline(&mut g, &shape);
    g
}

// ---------------------------------------------------------------- pets
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Baby,
    Child,
    Adult,
}

impl Stage {
    pub fn from_name(s: &str) -> Stage {
        match s {
            "baby" => Stage::Baby,
            "child" => Stage::Child,
            _ => Stage::Adult,
        }
    }
}

pub struct PetLook<'a> {
    pub stage: Stage,
    pub palette: &'a str,
    pub mood: &'a str,
    pub frame: u32,
    pub facing: i32,
    pub squash: bool,
    pub blink: bool,
    pub species: &'a str,
}

pub fn build_pet(look: &PetLook) -> Sprite {
    let PetLook { stage, palette: pal, mood, frame, facing, squash, blink, species } = *look;
    let species = if SPECIES.contains(&species) { species } else { "blip" };
    let (mut rx, mut ry) = match stage {
        Stage::Baby => (5.0, 4.5),
        Stage::Child => (7.0, 6.0),
        Stage::Adult => (9.0, 7.5),
    };
    let k: i32 = match stage {
        Stage::Baby => 0,
        Stage::Child => 1,
        Stage::Adult => 2,
    };
    let kf = k as f64;
    if squash {
        rx += 0.7;
        ry -= 0.8;
    }
    let (base, shade, tip) = palette(pal);
    let o = col::OUT;
    let cx = GW as f64 / 2.0;
    let cy = (GH - 1) as f64 - ry;
    let mut shape = if species == "bot" { rrect(cx, cy, rx, ry, 2.0 + kf) } else { ellipse(cx, cy, rx, ry) };
    if pal == "ghost" {
        let bottom = shape.iter().map(|p| p.1).max().unwrap_or(0);
        shape.retain(|&(x, y)| !(y == bottom && (x + frame as i32).rem_euclid(3) == 0));
    }
    let top = shape.iter().map(|p| p.1).min().unwrap_or(0);
    let mut g: Sprite =
        shape.iter().map(|&p| (p, if p.1 as f64 + 0.5 > cy + ry * 0.45 { shade } else { base })).collect();

    // ears and other bits that share the outline
    let mut extra: Vec<(Cell, Color)> = Vec::new();
    let mut inner: Vec<(Cell, Color)> = Vec::new();
    match species {
        "kitty" => {
            let (h, half) = (2 + k, 1.0 + 0.6 * kf);
            for s in [-1.0, 1.0] {
                let ecx = cx + s * rx * 0.55;
                for p in tri(ecx + s * 1.0, top - h, ecx, top + 1, half) {
                    extra.push((p, base));
                }
                if k > 0 {
                    for p in tri(ecx + s * 1.0, top - h + 1, ecx, top + 1, half - 1.0) {
                        if top - h < p.1 && p.1 < top + 1 {
                            inner.push((p, col::CHEEK));
                        }
                    }
                }
            }
            if k > 0 {
                let side = if facing <= 0 { 1 } else { -1 };
                let tx = int(cx + side as f64 * rx) - if side > 0 { 0 } else { 1 };
                for i in 0..(2 + k) {
                    extra.push(((tx + side * (i / 2), GH - 3 - i), shade));
                }
            }
        }
        "bunny" => {
            let (length, erx) = ((4 + 2 * k) as f64, 1.2 + 0.4 * kf);
            for s in [-1.0, 1.0] {
                let droop = if s > 0.0 && frame % 8 < 4 { 0.5 } else { 0.0 };
                let ecx = cx + s * ((rx * 0.35).max(1.6) + droop);
                for p in ellipse(ecx, top as f64 - length / 2.0 + 1.0, erx, length / 2.0) {
                    extra.push((p, base));
                    if (p.0 as f64 + 0.5 - ecx).abs() < erx * 0.5 && p.1 < top && k > 0 {
                        inner.push((p, col::CHEEK));
                    }
                }
            }
        }
        "bear" => {
            let r = 1.6 + 0.5 * kf;
            for s in [-1.0, 1.0] {
                let ecx = cx + s * rx * 0.72;
                for p in ellipse(ecx, top as f64 + 1.0, r, r) {
                    extra.push((p, base));
                    let (a, b) = (p.0 as f64 + 0.5 - ecx, p.1 as f64 + 0.5 - top as f64 - 1.0);
                    if a * a + b * b < (r * 0.55) * (r * 0.55) {
                        inner.push((p, shade));
                    }
                }
            }
        }
        "pup" => {
            let (erx, ery) = (1.1 + 0.45 * kf, 2.4 + 1.1 * kf);
            let ear = darker(shade, 0.85);
            let swing = if matches!(frame % 4, 1 | 2) { 0.4 } else { 0.0 };
            for s in [-1.0, 1.0] {
                let ecx = cx + s * (rx * 0.78 + swing);
                for p in ellipse(ecx, top as f64 + ery * 0.9, erx, ery) {
                    extra.push((p, ear));
                }
            }
        }
        "chick" => {
            let (wrx, wry) = (1.0 + 0.35 * kf, 1.7 + 0.5 * kf);
            let flap = if frame % 4 == 0 { -1.0 } else { 0.0 };
            for s in [-1.0, 1.0] {
                for p in ellipse(cx + s * (rx - 0.6), cy + ry * 0.2 + flap, wrx, wry) {
                    extra.push((p, shade));
                }
            }
        }
        _ => {}
    }
    // a dict in Python: the last value for a cell wins
    let extra: HashMap<Cell, Color> = extra.into_iter().collect();
    let inner: HashMap<Cell, Color> = inner.into_iter().collect();
    let mut full = shape.clone();
    full.extend(extra.keys().copied());
    for (&p, &c) in &extra {
        if !shape.contains(&p) || species == "pup" || species == "chick" {
            g.insert(p, c);
        }
    }
    let (hx, hy) = if species == "bot" { (int(cx - rx + 1.0), int(cy - ry + 1.0)) } else { (int(cx - rx * 0.55), int(cy - ry * 0.55)) };
    for p in [(hx, hy), (hx + 1, hy), (hx, hy + 1)] {
        if shape.contains(&p) && !extra.contains_key(&p) {
            g.insert(p, col::WHITE);
        }
    }
    for (&p, &c) in &inner {
        if full.contains(&p) {
            g.insert(p, c);
        }
    }
    outline(&mut g, &full);

    // antenna / tuft
    let ax = if facing > 0 { 16 } else { 15 };
    let sway = [0, 1, 0, -1][(frame % 4) as usize];
    if species == "blip" || species == "bot" {
        if stage == Stage::Baby {
            g.insert((ax, top - 2), o);
            g.insert((ax + 1, top - 3), o);
        } else {
            let n = if stage == Stage::Child { 2 } else { 3 };
            for i in 0..n {
                g.insert((ax + if i == n - 1 { sway } else { 0 }, top - 2 - i), o);
            }
            let (tx, ty) = (ax + sway, top - 2 - n);
            let tips: Vec<Cell> =
                if stage == Stage::Child { vec![(tx, ty)] } else { vec![(tx, ty), (tx + 1, ty), (tx, ty - 1), (tx + 1, ty - 1)] };
            for &p in &tips {
                g.insert(p, if mood == "alert" && frame % 2 == 1 { col::ALERT } else { tip });
            }
            for &(x, y) in &tips {
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let q = (x + dx, y + dy);
                    if !tips.contains(&q) && (0..GW).contains(&q.0) && q.1 >= 0 {
                        g.entry(q).or_insert(o);
                    }
                }
            }
        }
    } else if species == "chick" {
        for p in [(ax, top - 2), (ax - 1, top - 3), (ax + 1, top - 3), (ax + 1 + sway.rem_euclid(2), top - 4)] {
            g.insert(p, o);
        }
    }

    // face
    let mut fc = o;
    if species == "bot" {
        fc = 0x7df9ff;
        for x in int(cx - rx + 2.0)..int(cx + rx - 1.0) {
            for y in int(cy - ry + 2.0 + if k > 0 { 1.0 } else { 0.0 })..=int(cy + ry * 0.35) {
                if shape.contains(&(x, y)) {
                    g.insert((x, y), 0x263049);
                }
            }
        }
        for s in [-1.0, 1.0] {
            let bolt = (int(cx + s * rx) - if s > 0.0 { 1 } else { 0 }, int(cy + ry * 0.55));
            if shape.contains(&bolt) {
                g.insert(bolt, 0xc9c9d6);
            }
        }
    }
    let put = |g: &mut Sprite, cells: &[Cell], c: Color| {
        for p in cells {
            if shape.contains(p) {
                g.insert(*p, c);
            }
        }
    };

    let f = facing.signum();
    let d = 3.max(int(rx * 0.45));
    let ey = int(cy - ry * 0.15);
    let eh = if stage == Stage::Baby { 1 } else { 2 };
    let (l, r) = (16 - d + f, 15 + d + f);
    let big = stage == Stage::Adult && species != "bot";
    let mut my = ey + eh + if stage == Stage::Baby { 1 } else { 2 };
    let m = 15 + f;

    if species == "bear" {
        for p in ellipse((16 + f) as f64, my as f64 + 0.8, 2.2 + 0.7 * kf, 1.4 + 0.4 * kf) {
            if shape.contains(&p) {
                g.insert(p, 0xfff1df);
            }
        }
    }
    for (ex, side) in [(l, -1), (r, 1)] {
        if mood == "happy" {
            put(&mut g, &[(ex - 1, ey + 1), (ex, ey), (ex + 1, ey + 1)], fc);
        } else if mood == "sleep" || (blink && (mood == "normal" || mood == "sad")) {
            put(&mut g, &[(ex - 1, ey + eh - 1), (ex, ey + eh - 1), (ex + 1, ey + eh - 1)], fc);
        } else if mood == "sick" {
            put(&mut g, &[(ex - 1, ey - 1), (ex + 1, ey - 1), (ex, ey), (ex - 1, ey + 1), (ex + 1, ey + 1)], fc);
        } else if mood == "held" {
            let kk = -side;
            put(&mut g, &[(ex + kk, ey - 1), (ex, ey), (ex + kk, ey + 1)], fc);
        } else if big || mood == "alert" {
            let x0 = if side < 0 { ex } else { ex - 1 };
            put(&mut g, &[(x0, ey), (x0 + 1, ey), (x0, ey + 1), (x0 + 1, ey + 1)], fc);
            if species != "bot" {
                put(&mut g, &[(if side < 0 { x0 } else { x0 + 1 }, ey)], col::WHITE);
            }
        } else {
            let cells: Vec<Cell> = (0..eh).map(|i| (ex, ey + i)).collect();
            put(&mut g, &cells, fc);
        }
    }
    if mood == "sad" {
        put(&mut g, &[(l, ey + eh + (frame % 3) as i32)], col::TEAR);
    }
    if matches!(mood, "normal" | "happy" | "eat" | "alert") && species != "bot" {
        let cyk = ey + eh;
        let off = if big { 2 } else { 1 };
        put(&mut g, &[(l - off, cyk), (r + off, cyk)], col::CHEEK);
    }
    if species == "chick" {
        let (orange, dark) = (0xffa53a, 0xe07b1a);
        put(&mut g, &[(m, my), (m + 1, my)], orange);
        if matches!(mood, "happy" | "eat" | "held" | "alert") && frame % 2 == 0 {
            put(&mut g, &[(m, my + 1), (m + 1, my + 1)], col::RED);
            put(&mut g, &[(m, my + 2), (m + 1, my + 2)], dark);
        } else {
            put(&mut g, &[(m, my + 1), (m + 1, my + 1)], dark);
        }
        return g;
    }
    if (species == "pup" || species == "bear") && stage != Stage::Baby {
        put(&mut g, &[(m, my - 1), (m + 1, my - 1)], o);
        my += 1;
    }
    match mood {
        "happy" => {
            put(&mut g, &[(m - 1, my), (m + 2, my), (m, my + 1), (m + 1, my + 1)], fc);
            put(&mut g, &[(m, my), (m + 1, my)], if species != "bot" { col::RED } else { fc });
            if species == "pup" {
                put(&mut g, &[(m + 1, my + 2)], 0xff7a93);
            }
        }
        "sad" => put(&mut g, &[(m - 1, my + 1), (m, my), (m + 1, my), (m + 2, my + 1)], fc),
        "eat" => {
            if frame % 2 == 0 {
                put(&mut g, &[(m, my), (m + 1, my), (m, my + 1), (m + 1, my + 1)], fc);
            } else {
                put(&mut g, &[(m, my), (m + 1, my)], fc);
            }
        }
        "sleep" => put(&mut g, &[(m, my)], fc),
        "sick" => put(&mut g, &[(m - 1, my + 1), (m, my), (m + 1, my + 1), (m + 2, my)], fc),
        "held" | "alert" => {
            put(&mut g, &[(m, my), (m + 1, my), (m, my + 1), (m + 1, my + 1)], fc);
            if mood == "alert" && species != "bot" {
                put(&mut g, &[(m, my + 1), (m + 1, my + 1)], col::RED);
            }
        }
        _ if species == "kitty" => put(&mut g, &[(m - 1, my), (m, my + 1), (m + 1, my), (m + 2, my + 1)], fc),
        _ => put(&mut g, &[(m - 1, my), (m, my + 1), (m + 1, my + 1), (m + 2, my)], fc),
    }
    g
}

// ---------------------------------------------------------------- the curled-up ball for throws
pub fn build_ball(colors: (Color, Color, Color), angle: f64, face: bool, squash: f64) -> Sprite {
    let (body, shade, accent) = colors;
    let out = col::OUT;
    let (cx, r) = (16.0, 7.5);
    let ry = r * (1.0 - squash);
    let cy2 = (GH - 1) as f64 - ry;
    let mut inside = Shape::new();
    for y in (int(cy2 - ry) - 1)..GH {
        for x in (int(cx - r) - 1)..(int(cx + r) + 2) {
            let (dx, dy) = ((x as f64 + 0.5 - cx) / r, (y as f64 + 0.5 - cy2) / ry);
            if dx * dx + dy * dy <= 1.0 {
                inside.insert((x, y));
            }
        }
    }
    let mut g = Sprite::new();
    for &(x, y) in &inside {
        let edge = [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)].iter().any(|n| !inside.contains(n));
        if edge {
            g.insert((x, y), out);
        } else {
            let (dx, dy) = ((x as f64 + 0.5 - cx) / r, (y as f64 + 0.5 - cy2) / ry);
            g.insert((x, y), if dx + dy > 0.75 { shade } else { body });
        }
    }
    let (hx, hy) = (int(cx - 3.5), int(cy2 - 3.5 * (1.0 - squash)));
    for p in [(hx, hy), (hx + 1, hy), (hx, hy + 1)] {
        if g.get(&p) == Some(&body) {
            g.insert(p, 0xffffff);
        }
    }
    let fill = |g: &mut Sprite, p: Cell, c: Color| {
        if matches!(g.get(&p), Some(v) if *v != out) {
            g.insert(p, c);
        }
    };
    for k in 0..5 {
        let a = angle + std::f64::consts::PI + 0.35 * k as f64;
        let rr = 2.0 + 0.8 * k as f64;
        let p = (int(cx + a.cos() * rr), int(cy2 + a.sin() * rr * (1.0 - squash)));
        fill(&mut g, p, shade);
    }
    if face {
        for side in [-0.45, 0.45] {
            let a = angle + side;
            let (ex, ey) = (int(cx + a.cos() * 4.2), int(cy2 + a.sin() * 4.2 * (1.0 - squash)));
            for p in [(ex, ey), (ex, ey + 1)] {
                fill(&mut g, p, out);
            }
        }
        let p = (int(cx + angle.cos() * 5.2), int(cy2 + angle.sin() * 5.2 * (1.0 - squash)));
        fill(&mut g, p, accent);
    }
    g
}


// ---------------------------------------------------------------- props (from blip/sprites.py)
pub const NOTE: [Cell; 6] = [(1, 0), (2, 0), (1, 1), (1, 2), (0, 3), (1, 3)];
pub const PILL: Color = 0xff6b6b;

/// Food as rows of cells (docs/care.md); `food_color` gives each letter's colour.
pub fn food_art(id: &str) -> &'static [&'static str] {
    match id {
        "meal" => &["..obooo.", ".obwbbbo", "obbbbwbo", "oWWWWWWo", "oWDDDDWo", ".oDDDDo.", "..oooo.."],
        "soup" => &["..z..z..", ".z..z...", "oooooooo", "oxgxlxxo", "oCCCCCCo", ".oVVVVo.", "..oooo.."],
        "fish" => &["..oooo.oo", ".ossssoso", "osossssso", ".ottttoso", "..oooo.oo"],
        "carrot" => &[".......l.l", "..oooool.l", "oogGgggoll", ".oogggGoll", "...oooo.l."],
        "pizza" => &[".oooooo.", "okkkkkko", "oeereeeo", ".oeeero.", "..oreo..", "...oo..."],
        "snack" => &["..ooo..", ".occho.", "occccco", "ohcchco", ".occco.", "..ooo.."],
        "donut" => &["..oooo..", ".opyppo.", "opvooppo", "oppooypo", ".okkkko.", "..oooo.."],
        "melon" => &["ooooooooo", "ommhmmhmo", "onmmhmmno", ".onmmmno.", "..onnno..", "...ooo..."],
        "lolly" => &[".oooo.", "orwrro", "orrrro", "ouuuuo", "oqqqqo", ".oooo.", "..kk..", "..kk.."],
        "cheese" => &[".....ooo", "..oooeeo", "ooeefeeo", "oeeeeefo", "oefeeeeo", "oooooooo"],
        _ => &[],
    }
}

pub fn food_color(ch: char) -> Option<Color> {
    Some(match ch {
        'o' => col::OUT,
        'w' => col::WHITE,
        'b' => 0xc2185b,
        'l' => 0x4caf50,
        'W' => 0xc0703a,
        'D' => 0x9c5628,
        'z' => 0xd3d9e8,
        'x' => 0xf2b05e,
        'g' => 0xff9f43,
        'G' => 0xe07b1a,
        'C' => 0x5b8def,
        'V' => 0x4673cc,
        's' => 0x6fb3d9,
        't' => 0xbfe3f2,
        'k' => 0xb5773c,
        'e' => 0xffcf4a,
        'f' => 0xe0a020,
        'r' => 0xe5484d,
        'c' => 0xe0a458,
        'h' => 0x5a3a1a,
        'p' => 0xff8fc0,
        'y' => 0xfff176,
        'v' => 0x7ee0ff,
        'm' => 0xff5d6c,
        'n' => 0x3fa34d,
        'u' => 0xfff1d0,
        'q' => 0xffb347,
        _ => return None,
    })
}

/// (width, height) of a food in cells.
pub fn food_size(id: &str) -> (i32, i32) {
    let a = food_art(id);
    (a.iter().map(|r| r.len()).max().unwrap_or(0) as i32, a.len() as i32)
}

/// Food cells (x, y, colour, stays): the bowl stays when what's in it has been eaten.
pub fn food(id: &str) -> Vec<(i32, i32, Color, bool)> {
    if id == "pill" {
        let (a, w) = (PILL, col::WHITE);
        return vec![(0, 0, a, false), (1, 0, a, false), (2, 0, w, false), (3, 0, w, false), (0, 1, a, false), (1, 1, a, false), (2, 1, w, false), (3, 1, w, false)];
    }
    let bowl = match id {
        "meal" => 3,
        "soup" => 4,
        _ => 99,
    };
    let mut out = vec![];
    for (y, row) in food_art(id).iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if let Some(c) = food_color(ch) {
                out.push((x as i32, y as i32, c, y >= bowl || (id == "soup" && y == 3 && ch == 'o')));
            }
        }
    }
    out
}

/// The poop: rows of '.', 'o' (outline) and 'b' (brown).
pub const POOP: [&str; 6] = ["...oo...", "..obbo..", "..obbbo.", ".obbbbo.", "obbbbbbo", ".oooooo."];

/// A stable fingerprint of a sprite, to compare with the Python version.
pub fn fingerprint(g: &Sprite) -> String {
    use std::fmt::Write;
    let mut cells: Vec<(&Cell, &Color)> = g.iter().collect();
    cells.sort();
    let mut s = String::new();
    for ((x, y), c) in cells {
        let _ = write!(s, "{x},{y},{c:06x};");
    }
    s
}

// ---------------------------------------------------------------- species balls
/// The pet curled into a ball. The outline stays perfectly round (it should bounce like a
/// basketball); each species shows who it is only in the markings on the ball, which spin with it.
pub fn build_species_ball(species: &str, colors: (Color, Color, Color), angle: f64, face: bool, squash: f64) -> Sprite {
    let (_body, shade, accent) = colors;
    let out = col::OUT;
    let mut g = if species == "bot" { build_ball((0xb8c4d0, 0x8a96a6, 0xff5a5a), angle, false, squash) } else { build_ball(colors, angle, face, squash) };
    let (cx, r) = (16.0, 7.5);
    let ry = r * (1.0 - squash);
    let cy = (GH - 1) as f64 - ry;
    let at = |a: f64, d: f64| -> Cell { ((cx + a.cos() * d).floor() as i32, (cy + a.sin() * d * (1.0 - squash)).floor() as i32) };
    let up = angle - std::f64::consts::FRAC_PI_2; // "top of the head" while it spins
    // only ever paint inside the ball, never past its outline
    let fill = |g: &mut Sprite, p: Cell, c: Color| {
        if matches!(g.get(&p), Some(v) if *v != out) {
            g.insert(p, c);
        }
    };
    match species {
        "kitty" => {
            // little ear patches near the rim and tabby stripes on the back
            for side in [-0.55, 0.55] {
                fill(&mut g, at(up + side, 5.8), shade);
                fill(&mut g, at(up + side, 4.9), accent);
            }
            for k in [-0.35, 0.0, 0.35] {
                let a = angle + std::f64::consts::PI + k;
                fill(&mut g, at(a, 3.2), shade);
                fill(&mut g, at(a, 4.2), shade);
            }
        }
        "bunny" => {
            // long ears folded flat along the ball
            for side in [-1.0, 1.0] {
                for k in 0..4 {
                    let a = up + side * (0.25 + 0.3 * k as f64);
                    fill(&mut g, at(a, 5.6), accent);
                }
            }
        }
        "bear" => {
            // round ear spots and a muzzle patch
            for side in [-0.8, 0.8] {
                let p = at(up + side, 5.4);
                for q in [p, (p.0 + 1, p.1), (p.0, p.1 + 1), (p.0 + 1, p.1 + 1)] {
                    fill(&mut g, q, shade);
                }
            }
            if face {
                fill(&mut g, at(angle, 2.6), accent);
            }
        }
        "pup" => {
            // floppy ear patches on both sides
            for side in [-1.4, 1.4] {
                for d in [4.6, 5.6] {
                    fill(&mut g, at(up + side, d), shade);
                    fill(&mut g, at(up + side * 0.85, d), shade);
                }
            }
        }
        "chick" => {
            // a tuft painted at the top and a wing curve
            for (da, d) in [(0.0, 5.8), (-0.25, 5.4), (0.25, 5.4)] {
                fill(&mut g, at(up + da, d), accent);
            }
            for k in 0..3 {
                fill(&mut g, at(angle + std::f64::consts::PI + 0.3 * k as f64 - 0.3, 4.4), shade);
            }
        }
        "bot" => {
            // a visor band with glowing eyes, a ring of rivets, a little light where the antenna folds in
            for k in -2..=2 {
                let a = angle + k as f64 * 0.28;
                fill(&mut g, at(a, 4.6), 0x24304a);
                fill(&mut g, at(a, 3.6), 0x24304a);
            }
            if face {
                fill(&mut g, at(angle - 0.25, 4.2), 0x5ef0ff);
                fill(&mut g, at(angle + 0.25, 4.2), 0x5ef0ff);
            }
            for k in 0..6 {
                fill(&mut g, at(angle + std::f64::consts::PI + k as f64 * 0.5 - 1.25, 6.0), 0x6b7787);
            }
            fill(&mut g, at(up, 5.8), 0xffd23f);
        }
        _ => {
            // blip: a sprout leaf painted near the top
            fill(&mut g, at(up, 5.8), 0x4caf50);
            fill(&mut g, at(up + 0.3, 5.2), 0x7ad97f);
        }
    }
    g
}

/// Parachute looks: (stripe A, stripe B, how often out of 100). The first is the usual one.
pub const CHUTES: [(Color, Color, u32); 6] = [
    (0xef5b6b, 0xfff4e6, 62), // classic red and cream
    (0x4ba3ff, 0xffffff, 16), // sky
    (0x7ad9b0, 0xff8fab, 9),  // mint and pink
    (0xffd23f, 0x2b2340, 6),  // gold and night
    (0x8a5cf6, 0x24164a, 4),  // galaxy (with stars)
    (0xff4d6d, 0x4ba3ff, 3),  // rainbow
];

/// Pick a parachute look by rarity (`roll` in 0..100).
pub fn chute_style(roll: u32) -> u8 {
    let mut acc = 0;
    for (i, c) in CHUTES.iter().enumerate() {
        acc += c.2;
        if roll < acc {
            return i as u8;
        }
    }
    0
}

// ---------------------------------------------------------------- things it wears (docs/coins.md)
/// Where the face and the top of the head are for a look (same maths as `build_pet`).
struct FaceGeo {
    /// left / right eye column, eye row, eye height
    l: i32,
    r: i32,
    ey: i32,
    eh: i32,
    /// first row of the head (not the ears), and the head's half width
    top: i32,
    rx: f64,
    f: i32,
}

fn face_geo(look: &PetLook) -> FaceGeo {
    let (mut rx, mut ry) = match look.stage {
        Stage::Baby => (5.0, 4.5),
        Stage::Child => (7.0, 6.0),
        Stage::Adult => (9.0, 7.5),
    };
    if look.squash {
        rx += 0.7;
        ry -= 0.8;
    }
    let cx = GW as f64 / 2.0;
    let cy = (GH - 1) as f64 - ry;
    let shape = ellipse(cx, cy, rx, ry);
    let top = shape.iter().map(|p| p.1).min().unwrap_or(0);
    let f = look.facing.signum();
    let d = 3.max(int(rx * 0.45));
    let ey = int(cy - ry * 0.15);
    let eh = if look.stage == Stage::Baby { 1 } else { 2 };
    FaceGeo { l: 16 - d + f, r: 15 + d + f, ey, eh, top, rx, f }
}

/// Put cells on (over whatever is there) and outline them where they touch nothing.
fn put_outlined(g: &mut Sprite, cells: &[(Cell, Color)]) {
    let mine: Shape = cells.iter().map(|c| c.0).collect();
    for &(p, c) in cells {
        g.insert(p, c);
    }
    for &p in &mine {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let n = (p.0 + dx, p.1 + dy);
            if !mine.contains(&n) && !g.contains_key(&n) && (0..GW).contains(&n.0) {
                g.insert(n, col::OUT);
            }
        }
    }
}

/// Draw what the pet wears (`head` / `face` item ids from blip_core::coins) onto a pet sprite.
pub fn add_wear(g: &mut Sprite, look: &PetLook, wear: &[String]) {
    if wear.is_empty() {
        return;
    }
    let fg = face_geo(look);
    let cx = 16 + fg.f; // the head's middle columns are cx-1 and cx
    for id in wear {
        match id.as_str() {
            "shades" => {
                // big dark lenses over the eyes (4 wide, one row taller), a shine and a bridge
                let dark = 0x14141c;
                let h = fg.eh.max(1);
                let mut cells = vec![];
                for (ex, out) in [(fg.l, -1), (fg.r, 1)] {
                    let (x0, x1) = if out < 0 { (ex - 2, ex + 1) } else { (ex - 1, ex + 2) };
                    for x in x0..=x1 {
                        for y in fg.ey - 1..fg.ey + h {
                            cells.push(((x, y), dark));
                        }
                    }
                    cells.push(((x0 + 1, fg.ey - 1), 0xa9c4ff));
                }
                for x in fg.l + 2..fg.r - 1 {
                    cells.push(((x, fg.ey - 1), dark));
                }
                for (p, c) in cells {
                    g.insert(p, c);
                }
            }
            "specs" => {
                let rim = 0x3a3550;
                let h = fg.eh.max(1);
                for ex in [fg.l, fg.r] {
                    for y in fg.ey - 1..=fg.ey + h {
                        for x in [ex - 2, ex + 2] {
                            if y > fg.ey - 1 && y < fg.ey + h {
                                g.insert((x, y), rim);
                            }
                        }
                    }
                    for x in ex - 1..=ex + 1 {
                        g.insert((x, fg.ey - 1), rim);
                        g.insert((x, fg.ey + h), rim);
                    }
                }
                for x in fg.l + 3..fg.r - 2 {
                    g.insert((x, fg.ey), rim);
                }
            }
            "party" => {
                let (a, b) = (0x4ba3ff, 0xffd23f);
                let mut cells = vec![];
                for (i, hw) in [0, 0, 1, 1, 2].iter().enumerate() {
                    let y = fg.top - 5 + i as i32;
                    for x in cx - 1 - hw..=cx + hw {
                        cells.push(((x, y), if (i + (x - cx).unsigned_abs() as usize) % 3 == 0 { b } else { a }));
                    }
                }
                cells.push(((cx - 1, fg.top - 6), 0xffffff));
                cells.push(((cx, fg.top - 6), 0xffffff));
                put_outlined(g, &cells);
            }
            "hardhat" => {
                let (y1, y2, rim) = (0xff9f1c, 0xe07f00, 0xb86200);
                let w = (fg.rx * 0.75).round() as i32;
                let mut cells = vec![];
                for (i, hw) in [w - 2, w - 1, w].iter().enumerate() {
                    let y = fg.top - 3 + i as i32;
                    for x in cx - 1 - hw..=cx + hw {
                        cells.push(((x, y), if i == 0 && x == cx - 2 { 0xfff1a8 } else if x > cx + hw - 2 { y2 } else { y1 }));
                    }
                }
                for x in cx - 2 - w..=cx + w + 1 {
                    cells.push(((x, fg.top), rim));
                }
                put_outlined(g, &cells);
            }
            "flower" => {
                let fx = cx + (fg.rx * 0.5).round() as i32;
                let fy = fg.top - 1;
                let (petal, light) = (0xff6fa5, 0xffb3cf);
                let mut cells = vec![];
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        let c = if dx == 0 && dy == 0 { 0xffd23f } else if dx != 0 && dy != 0 { light } else { petal };
                        cells.push(((fx + dx, fy + dy), c));
                    }
                }
                cells.push(((fx - 2, fy + 1), 0x4caf50));
                put_outlined(g, &cells);
            }
            "crown" => {
                let (gold, dark) = (0xffd23f, 0xd9a520);
                let w = 4;
                let mut cells = vec![];
                for x in cx - 1 - w..=cx + w {
                    cells.push(((x, fg.top - 1), dark));
                    cells.push(((x, fg.top - 2), gold));
                }
                for x in [cx - 1 - w, cx - 1 - w / 2, cx - 1, cx, cx + w / 2, cx + w] {
                    cells.push(((x, fg.top - 3), gold));
                }
                for x in [cx - 1 - w, cx - 1, cx, cx + w] {
                    cells.push(((x, fg.top - 4), gold));
                }
                cells.push(((cx - 1, fg.top - 2), 0xff4d6d));
                cells.push(((cx, fg.top - 2), 0xff4d6d));
                put_outlined(g, &cells);
            }
            _ => {}
        }
    }
}

/// Head colour of each pickaxe tier.
pub fn pick_color(tier: u8) -> Color {
    match tier {
        1 => 0xb98a52,
        2 => 0x9aa0a8,
        3 => 0xffd23f,
        _ => 0x6ff0ff,
    }
}

/// The pickaxe in the pet's paws while it digs: `up` = raised, else swung down in front.
pub fn add_pickaxe(g: &mut Sprite, look: &PetLook, tier: u8, up: bool) {
    let fg = face_geo(look);
    let side = if look.facing < 0 { -1 } else { 1 };
    let (handle, head) = (0x8a5a2b, pick_color(tier));
    let hx = 16 + side * (fg.rx as i32 + 1) - if side > 0 { 1 } else { 0 };
    let hy = GH - 4;
    let mut cells = vec![];
    if up {
        // raised over the shoulder: a long handle up and out, the head across its top
        for k in 0..7 {
            cells.push(((hx + side * (k / 3), hy - k), handle));
        }
        let (tx, ty) = (hx + side * 2, hy - 7);
        for dx in -2..=2 {
            cells.push(((tx + dx, ty), head));
        }
        cells.push(((tx - 3, ty + 1), head));
        cells.push(((tx + 3, ty + 1), head));
    } else {
        // swung down: the handle reaches out in front, the head bites into the ground
        for k in 0..6 {
            cells.push(((hx + side * k, hy - 2 + k / 3), handle));
        }
        let tx = hx + side * 6;
        for dy in -3..=1 {
            cells.push(((tx, hy + dy), head));
        }
        cells.push(((tx - side, hy - 4), head));
        cells.push(((tx + side, hy + 2), head));
    }
    let cells: Vec<_> = cells.into_iter().filter(|((x, y), _)| (0..GW).contains(x) && *y < GH).collect();
    put_outlined(g, &cells);
}

/// A coin lying on the taskbar: rows of '.', 'o' (outline), 'y' (gold), 'd' (dark gold), 'w' (shine).
pub const COIN: [&str; 6] = [".oooo.", "oywyyo", "oyyydo", "oyyydo", "oyddyo", ".oooo."];
pub fn coin_color(ch: char) -> Option<Color> {
    match ch {
        'o' => Some(0x7a4f10),
        'y' => Some(0xffd23f),
        'd' => Some(0xe0a020),
        'w' => Some(0xfff6c8),
        _ => None,
    }
}

// ---------------------------------------------------------------- how it's doing (docs/care.md)
/// Mud spots, as (x, y) from the middle of the body in body radii. The first ones show first.
const SPOTS: [(f64, f64); 8] = [(-0.55, 0.5), (0.55, 0.62), (0.62, -0.38), (-0.3, -0.72), (0.12, 0.8), (-0.82, -0.05), (0.3, -0.75), (0.85, 0.15)];

/// `n` (0 to 8) spots of mud on its fur. They stay off its face and sit still as it moves.
pub fn add_mud(g: &mut Sprite, look: &PetLook, n: u8) {
    if n == 0 {
        return;
    }
    let (rx, ry) = match look.stage {
        Stage::Baby => (5.0, 4.5),
        Stage::Child => (7.0, 6.0),
        Stage::Adult => (9.0, 7.5),
    };
    let (base, shade, _) = palette(look.palette);
    let cy = (GH - 1) as f64 - ry;
    for (i, (dx, dy)) in SPOTS.iter().take(n as usize).enumerate() {
        let (x, y) = (int(GW as f64 / 2.0 + dx * rx), int(cy + dy * ry));
        let blot: &[Cell] = if i % 2 == 0 { &[(0, 0), (1, 0), (0, 1), (1, 1), (-1, 1)] } else { &[(0, 0), (1, 0), (1, 1)] };
        for (bx, by) in blot {
            if let Some(c) = g.get_mut(&(x + bx, y + by)) {
                if *c == base || *c == shade {
                    *c = if by + bx > 1 { 0x5a3d26 } else { 0x74512f };
                }
            }
        }
    }
}

/// What an ailment looks like: a red nose with a cold, flies around an itchy one. (A tummy ache
/// turns it green, see `palette`.)
pub fn add_ailment(g: &mut Sprite, look: &PetLook, ill: &str) {
    match ill {
        "cold" => {
            let fg = face_geo(look);
            let y = fg.ey + fg.eh + if look.stage == Stage::Baby { 0 } else { 1 };
            for x in [15 + fg.f, 16 + fg.f] {
                if g.contains_key(&(x, y)) {
                    g.insert((x, y), 0xff4a4a);
                }
            }
        }
        "itchy" => {
            let fg = face_geo(look);
            for k in 0..3 {
                let a = look.frame as f64 * 0.8 + k as f64 * 2.1;
                let x = (16.0 + (fg.rx + 3.0) * a.cos()).round() as i32;
                let y = (fg.top as f64 - 1.0 + 3.0 * (a * 1.7).sin()).round() as i32;
                g.insert((x, y), col::OUT);
                let wing = if (look.frame + k) % 2 == 0 { (x - 1, y - 1) } else { (x + 1, y - 1) };
                g.insert(wing, 0xb9c8dc);
            }
        }
        _ => {}
    }
}
