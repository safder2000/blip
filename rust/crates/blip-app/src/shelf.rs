//! Pictures for the shop (`shop.rs`): everything it sells, on its own, and each game as a small scene
//! of itself with your own pet in it. All drawn here in cells, like the pet: nothing is loaded.
//! (What there is for the games is drawn by the games' own code, so it looks just like it does there.)

use std::collections::HashMap;
use std::sync::OnceLock;

use blip_pet::sprites::{self, PetLook, Sprite, Stage, GH};
use blip_ui::Canvas;

use crate::plasma_things::looks::{self, mix};
use crate::vehicles::{cars::Setup, garage};

const OUT: u32 = 0x2b2340;

fn put(cv: &mut Canvas, x: i32, y: i32, c: u32) {
    if (0..cv.w).contains(&x) && (0..cv.h).contains(&y) {
        cv.px[(y * cv.w + x) as usize] = 0xff00_0000 | c;
    }
}

fn rect(cv: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, c: u32) {
    for (x, y) in (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))) {
        put(cv, x, y, c);
    }
}

/// Paint every cell of a picture by what's at it.
fn paint(w: i32, h: i32, f: impl Fn(f64, f64) -> Option<u32>) -> Canvas {
    let mut cv = Canvas::new(w, h);
    for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
        if let Some(c) = f(x as f64 + 0.5 - w as f64 / 2.0, y as f64 + 0.5 - h as f64 / 2.0) {
            put(&mut cv, x, y, c);
        }
    }
    cv
}

/// A dark line round it.
fn edged(from: &Canvas) -> Canvas {
    let mut cv = Canvas::new(from.w + 2, from.h + 2);
    let on = |x: i32, y: i32| (0..from.w).contains(&x) && (0..from.h).contains(&y) && from.px[(y * from.w + x) as usize] != 0;
    let (w, h) = (cv.w, cv.h);
    for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
        let (fx, fy) = (x - 1, y - 1);
        if on(fx, fy) {
            put(&mut cv, x, y, from.px[(fy * from.w + fx) as usize] & 0xff_ffff);
        } else if on(fx - 1, fy) || on(fx + 1, fy) || on(fx, fy - 1) || on(fx, fy + 1) {
            put(&mut cv, x, y, OUT);
        }
    }
    cv
}

/// A picture of letters; what isn't in `inks` is empty.
fn letters(rows: &[&str], inks: &[(char, u32)]) -> Canvas {
    let mut cv = Canvas::new(rows.iter().map(|r| r.len()).max().unwrap_or(1) as i32, rows.len() as i32);
    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if let Some((_, c)) = inks.iter().find(|i| i.0 == ch) {
                put(&mut cv, x as i32, y as i32, *c);
            }
        }
    }
    cv
}

/// A drawing in the pet's cells, cut to size.
pub fn cells(g: &Sprite) -> Canvas {
    let (bx, by, w, h) = blip_ui::sprite_bounds(g);
    let mut cv = Canvas::new(w.max(1), h.max(1));
    for (&(x, y), &c) in g {
        put(&mut cv, x - bx, y - by, c);
    }
    cv
}

// ------------------------------------------------ one thing at a time
/// A capsule leaning to the right: this half and that half, with a shine along it.
fn capsule(a: u32, b: u32) -> Canvas {
    edged(&paint(20, 20, |x, y| {
        let (s, t) = ((x - y) * 0.7071, (x + y) * 0.7071); // along it, and across
        let over = (s.abs() - 5.0).max(0.0);
        let d = over.hypot(t);
        if d > 4.6 {
            return None;
        }
        let c = if s > 0.0 { a } else { b };
        if (t + 2.0).abs() < 0.75 && s.abs() < 5.5 && (s - 0.5).abs() > 1.0 {
            return Some(mix(c, 0xffffff, 0.75));
        }
        Some(if s.abs() < 0.8 { mix(c, 0x000000, 0.18) } else if t > 2.2 { mix(c, OUT, 0.3) } else if t < -0.6 { mix(c, 0xffffff, 0.22) } else { c })
    }))
}

fn energy() -> Canvas {
    let mut cv = capsule(0xffd23f, 0xff7a3a);
    let bolt = letters(&["...y", "..yy", ".yyy", "yyyy", "..yy", ".yy.", ".y.."], &[('y', 0xffe98a)]);
    garage::blit(&mut cv, &edged(&bolt), 0, 1);
    cv
}

fn dream() -> Canvas {
    let mut cv = capsule(0xb9a6ff, 0x5a6fd8);
    let moon = letters(&[".yy..", "yy...", "yy...", "yyy.y", ".yyy."], &[('y', 0xfff0b0)]);
    garage::blit(&mut cv, &edged(&moon), 0, 0);
    for (x, y) in [(19, 14), (15, 19), (20, 19)] {
        put(&mut cv, x, y, 0xfff0b0);
    }
    cv
}

fn cap() -> Canvas {
    edged(&paint(18, 18, |x, y| {
        let (d, a) = (x.hypot(y), y.atan2(x));
        let teeth = 7.6 + 0.7 * (a * 13.0).cos();
        if d > teeth {
            return None;
        }
        let light = (-(a + 0.8).sin() * 0.5 + 0.2).clamp(0.0, 0.6);
        if d > 6.0 {
            return Some(mix(0xc23648, 0xffffff, light));
        }
        // a star in the middle
        let star = 2.0 + 1.6 * ((a + std::f64::consts::FRAC_PI_2) * 5.0).cos();
        Some(if d < star { 0xfff3d0 } else if d > 5.0 { 0x9c2438 } else { mix(0xe5484d, 0xffffff, light * 0.4) })
    }))
}

fn key() -> Canvas {
    edged(&letters(
        &[
            "...ggg..........",
            ".gglllgg........",
            ".gl...lg........",
            "gl.....lg.......",
            "gl.....lgggggggg",
            "gd.....dllllllll",
            "gd.....dgddggddg",
            ".gd...dg.gg..gg.",
            ".ggdddgg.gg..gd.",
            "...ggg...dd.....",
        ],
        &[('g', 0xb98a3a), ('l', 0xe8c878), ('d', 0x7d5a22)],
    ))
}

fn shell() -> Canvas {
    let mut cv = edged(&paint(20, 17, |x, y| {
        // the foot it stands on, and the winding
        let (x, y) = (x + 0.5, y + 0.5);
        if y > 5.6 && y < 7.6 && x > -7.5 && x < 8.0 - (y - 5.6) {
            return Some(if y > 6.6 { 0xc98f58 } else { 0xf0cfa0 });
        }
        let (dx, dy) = (x - 0.3, y + 1.0);
        let (d, a) = (dx.hypot(dy), dy.atan2(dx));
        if d > 7.3 {
            return None;
        }
        let turn = ((d / 2.5 - a / std::f64::consts::TAU).rem_euclid(1.0) - 0.5).abs();
        let c = if turn > 0.34 { 0x9a5a34 } else { mix(0xf3c88c, 0xd98f56, d / 8.0) };
        Some(if dx + dy < -5.0 && turn < 0.2 { mix(c, 0xffffff, 0.5) } else { c })
    }));
    put(&mut cv, 7, 5, 0xffffff);
    cv
}

fn fossil() -> Canvas {
    let mut cv = edged(&paint(21, 16, |x, y| {
        let a = y.atan2(x * 0.75);
        let edge = 7.2 + 0.7 * (a * 3.0 + 0.6).sin() + 0.4 * (a * 7.0).cos();
        let d = (x * 0.75).hypot(y);
        (d < edge).then(|| if y > 4.2 { 0x7d7a86 } else if y < -4.0 && x < 3.0 { 0xc3c0ca } else { 0xa29fab })
    }));
    // a little fish that was there once
    let fish = letters(
        &["......b.b.....", "b...bbbbbbb...", "bb.b.b.b.bbb..", ".bbbbbbbbbb.b.", "bb.b.b.b.bbbb.", "b...bbbbbbb...", "......b.b....."],
        &[('b', 0xf4ead2)],
    );
    let dark = letters(&["......b.b.....", "b...bbbbbbb...", "bb.b.b.b.bbb..", ".bbbbbbbbbb.b.", "bb.b.b.b.bbbb.", "b...bbbbbbb...", "......b.b....."], &[('b', 0x6d6a78)]);
    garage::blit(&mut cv, &dark, 5, 6);
    garage::blit(&mut cv, &fish, 4, 5);
    cv
}

fn gem() -> Canvas {
    edged(&letters(
        &[
            "...wlllllmm...",
            "..wlllmllmmd..",
            ".wwllmmmlmmdd.",
            "wwwwmmmmmddddd",
            "llllllmmmmmddd",
            ".lllmllmmmddd.",
            "..lllmlmmmdd..",
            "...llmmlmdd...",
            "....lmmmdd....",
            ".....lmmd.....",
            "......md......",
        ],
        &[('w', 0xffffff), ('l', 0xa8f4ff), ('m', 0x4fc7ff), ('d', 0x4a7be0)],
    ))
}

/// Glasses and the flower are only a few cells on the pet; on the shelf there's room to see them.
fn close_up(id: &str) -> Option<Canvas> {
    let shine = |x: f64, y: f64| (x + y * 0.8 + 1.8).abs() < 0.8 || (x + y * 0.8 + 3.6).abs() < 0.4;
    Some(edged(&match id {
        "shades" => paint(28, 12, |x, y| {
            let dx = x.abs() - 6.8;
            let low = 4.2 - (dx + 0.6).powi(2) * 0.09;
            if y < -3.0 && y > -5.0 && x.abs() < 13.0 {
                return Some(0x4a4a63);
            }
            let side = if x < 0.0 { x + 6.8 } else { x - 6.8 };
            (dx.abs() < 5.6 && y < low && y > -4.0).then(|| if dx.abs() > 4.6 || y > low - 1.1 { 0x4a4a63 } else if shine(side, y) { 0x7d8fc8 } else { mix(0x14141c, 0x2c3050, (y + 4.0) / 8.0) })
        }),
        "specs" => paint(28, 14, |x, y| {
            let side = if x < 0.0 { x + 6.8 } else { x - 6.8 };
            let d = side.hypot(y);
            if d < 5.7 {
                return Some(if d > 4.3 { if y < -2.0 { 0x8f7a5a } else { 0x6b5638 } } else if shine(side, y) { 0xffffff } else { 0xcfe8f7 });
            }
            ((x.abs() < 1.6 && (y + 1.5 - x * x * 0.3).abs() < 0.8) || (x.abs() > 12.0 && (y + 1.5).abs() < 0.8)).then_some(0x6b5638)
        }),
        "hearts" => paint(28, 13, |x, y| {
            let side = if x < 0.0 { x + 6.8 } else { x - 6.8 };
            let (u, v) = (side / 5.3, -(y - 0.6) / 5.0);
            let k = (u * u + v * v - 0.8).powi(3) - u * u * v.powi(3) * 1.6;
            if k < 0.0 {
                return Some(if k > -0.035 { 0xd42a5c } else if shine(side, y) { 0xffc6d6 } else { mix(0xff6b92, 0xff3f73, (y + 5.0) / 10.0) });
            }
            (x.abs() < 1.9 && (y + 1.5).abs() < 0.8).then_some(0xd42a5c)
        }),
        "monocle" => paint(20, 20, |x, y| {
            let (x, y) = (x + 2.0, y + 2.5);
            let d = x.hypot(y);
            if d < 7.0 {
                return Some(if d > 5.3 { if x + y < -2.0 { 0xffe27a } else if x + y > 5.0 { 0xa8761a } else { 0xe8b83a } } else if shine(x, y) { 0xffffff } else { 0xd3ecf8 });
            }
            // (its chain)
            let chain = 7.0 + 3.4 * ((y - 1.0) * 0.3).sin();
            (y > 1.0 && (x - chain).abs() < 0.8 && (y as i32) % 3 != 0).then_some(0xe8b83a)
        }),
        "flower" => paint(18, 20, |x, y| {
            let y = y + 3.0;
            let (d, a) = (x.hypot(y), y.atan2(x));
            if d < 2.4 {
                return Some(if x + y < -0.8 { 0xffe98a } else { 0xffc531 });
            }
            let petal = 5.0 + 1.9 * (a * 5.0 + 1.6).cos();
            if d < petal {
                return Some(if d < 3.3 { 0xe0508f } else if x + y < -4.0 { 0xffb3d4 } else { 0xff7db4 });
            }
            if x.abs() < 0.9 && y > 4.0 {
                return Some(0x4f9a3a);
            }
            let leaf = ((x - 3.6) * 0.8 - (y - 8.6) * 0.6).abs() * 0.9 + ((x - 3.6) * 0.6 + (y - 8.6) * 0.8).abs() * 1.7;
            (leaf < 3.6).then_some(if y < 8.4 { 0x7cc552 } else { 0x4f9a3a })
        }),
        _ => return None,
    }))
}

/// One thing the shop has (or the finds shelf), on its own. A hat as if it stood there by itself.
pub fn thing(id: &str) -> Option<&'static Canvas> {
    static ALL: OnceLock<HashMap<&'static str, Canvas>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        use blip_core::coins::{Kind, ITEMS};
        let mut all = HashMap::new();
        for it in &ITEMS {
            let cv = match it.kind {
                Kind::Head | Kind::Face if close_up(it.id).is_some() => close_up(it.id).unwrap_or_else(|| Canvas::new(1, 1)),
                Kind::Head | Kind::Face => {
                    let look = PetLook { stage: Stage::Adult, palette: "gold", mood: "happy", frame: 0, facing: 0, squash: false, blink: false, species: "blip" };
                    let mut g = Sprite::new();
                    sprites::add_wear(&mut g, &look, &[it.id.to_string()]);
                    cells(&g)
                }
                Kind::Pick(tier) => cells(&sprites::pickaxe(tier)),
                Kind::Pill => {
                    if it.id == "energy" {
                        energy()
                    } else {
                        dream()
                    }
                }
                Kind::Thing => cells(&crate::basket::preview()),
                Kind::Game => continue,
            };
            all.insert(it.id, cv);
        }
        for (id, cv) in [("cap", cap()), ("key", key()), ("shell", shell()), ("fossil", fossil()), ("gem", gem())] {
            all.insert(id, cv);
        }
        all.extend(garage::pictures());
        all.extend(looks::pictures());
        all
    });
    all.get(id)
}

// ------------------------------------------------ the games
pub const SCENE: (i32, i32) = (96, 60);

/// Who's in the picture: your own pet.
#[derive(Clone, Debug, Hash, PartialEq)]
pub struct Who {
    pub species: String,
    pub palette: String,
    pub stage: String,
    pub wear: Vec<String>,
}

impl Who {
    fn palette(&self) -> &str {
        if sprites::PALETTES.contains(&self.palette.as_str()) { &self.palette } else { "gold" }
    }

    pub fn look<'a>(&'a self, mood: &'a str, frame: u32, facing: i32) -> PetLook<'a> {
        PetLook { stage: Stage::from_name(&self.stage), palette: self.palette(), mood, frame, facing, squash: false, blink: false, species: &self.species }
    }

    pub fn standing(&self, mood: &str, frame: u32, facing: i32) -> Sprite {
        let look = self.look(mood, frame, facing);
        let mut g = sprites::build_pet(&look);
        sprites::add_wear(&mut g, &look, &self.wear);
        g
    }

    fn ball(&self, turn: f64) -> Sprite {
        sprites::build_species_ball(&self.species, sprites::palette(self.palette()), turn, true, 0.0)
    }
}

/// Paste a pet's ball with its middle there.
fn ball_at(cv: &mut Canvas, g: &Sprite, cx: i32, cy: i32) {
    for (&(x, y), &c) in g {
        put(cv, cx + x - 16, cy + y - (GH - 8), c);
    }
}

fn sky(cv: &mut Canvas, y1: i32, stops: &[u32]) {
    for y in 0..y1 {
        // (in steps, like everything here)
        let t = (y / 4 * 4) as f64 / y1 as f64 * (stops.len() - 1) as f64;
        let i = (t as usize).min(stops.len() - 2);
        rect(cv, 0, y, cv.w, y + 1, mix(stops[i], stops[i + 1], t - i as f64));
    }
}

/// A game as a small scene of itself (`SCENE`).
pub fn scene(id: &str, who: &Who) -> Canvas {
    let mut cv = Canvas::new(SCENE.0, SCENE.1);
    match id {
        "hoops" => hoops(&mut cv, who),
        "plasma" => plasma(&mut cv),
        "jungle" => jungle(&mut cv, who),
        _ => basket(&mut cv, who),
    }
    cv
}

fn cloud(cv: &mut Canvas, x: i32, y: i32, c: u32) {
    rect(cv, x + 3, y, x + 9, y + 2, c);
    rect(cv, x, y + 2, x + 15, y + 4, c);
}

/// On the desktop, over the taskbar: a shot on its way in.
fn hoops(cv: &mut Canvas, who: &Who) {
    let bar = 52;
    sky(cv, bar, &[0x5b7fe0, 0x8fb4f4, 0xffd9b8]);
    cloud(cv, 8, 9, 0xc9dcff);
    cloud(cv, 44, 26, 0xf4e6e6);
    // the taskbar
    rect(cv, 0, bar, cv.w, cv.h, 0x2b2f4a);
    rect(cv, 0, bar, cv.w, bar + 1, 0x4a5078);
    for (i, c) in [0x6f9bff, 0xffc65c, 0x7dd69a, 0xe98ad0].into_iter().enumerate() {
        rect(cv, 34 + 8 * i as i32, bar + 2, 38 + 8 * i as i32, bar + 6, c);
    }
    // where it came from: a forked stick
    for (x0, y0, x1, y1) in [(8, 40, 12, bar), (4, 32, 7, 41), (13, 32, 16, 41), (5, 39, 15, 43)] {
        rect(cv, x0 - 1, y0 - 1, x1 + 1, y1, OUT);
    }
    for (x0, y0, x1, y1) in [(8, 40, 12, bar), (4, 32, 7, 41), (13, 32, 16, 41), (5, 39, 15, 43)] {
        rect(cv, x0, y0, x1, y1, 0x8a5a2b);
        rect(cv, x0, y0, x0 + 1, y1, 0xb9813f);
    }
    rect(cv, 4, 33, 7, 35, 0x7a2a1a);
    rect(cv, 13, 33, 16, 35, 0x7a2a1a);
    // the way it flew
    for i in 1..11 {
        let t = i as f64 / 14.0;
        let (x, y) = (10.0 + 66.0 * t, 30.0 - 92.0 * t * (1.0 - t) * 0.92 - 4.0 * t);
        let s = 1 + (i > 5) as i32;
        rect(cv, x as i32, y as i32, x as i32 + s, y as i32 + s, 0xffffff);
    }
    // the board, the net, the rim
    let (l, r, y) = (68, 88, 29);
    rect(cv, r, y - 18, r + 4, y + 5, OUT);
    rect(cv, r + 1, y - 17, r + 3, y + 4, 0xf4f4f4);
    rect(cv, r + 1, y - 7, r + 2, y - 1, 0xef5b5b);
    rect(cv, r + 4, y - 9, cv.w, y - 6, OUT);
    for row in 0..11 {
        let inset = row / 3;
        for x in l + 1 + inset..r - 1 - inset {
            if (x - l + row) % 4 == 0 || (x - l - row).rem_euclid(4) == 0 {
                put(cv, x, y + 2 + row, 0xffffff);
            }
        }
    }
    ball_at(cv, &who.ball(0.5), 74, 15);
    rect(cv, l - 1, y - 1, r + 1, y + 3, OUT);
    rect(cv, l, y, r, y + 2, 0xff7a1a);
    rect(cv, l, y, r, y + 1, 0xffa04a);
}

/// In its box: off the wall and into the portal.
fn plasma(cv: &mut Canvas) {
    sky(cv, cv.h, &[0x120a2c, 0x1d1244, 0x2c1a5c]);
    for (x, y) in [(9, 8), (20, 20), (35, 34), (50, 24), (62, 9), (72, 50), (88, 7), (30, 6), (84, 30), (44, 50), (6, 30)] {
        put(cv, x, y, 0x6a5cc0);
    }
    // what it bounces off
    for (x0, y0, x1, y1) in [(34, 3, 58, 9), (50, 40, 57, 60)] {
        rect(cv, x0 - 1, y0 - 1, x1 + 1, y1 + 1, 0x0c0620);
        rect(cv, x0, y0, x1, y1, 0x3a2f86);
        rect(cv, x0, y0, x1, y0 + 1, 0x8f86ff);
        rect(cv, x0, y0, x0 + 1, y1, 0x6a60d8);
    }
    // the portal
    let (px, py, r) = (76.0, 38.0, 10.0);
    for y in 0..cv.h {
        for x in 0..cv.w {
            let (dx, dy) = (x as f64 + 0.5 - px, y as f64 + 0.5 - py);
            let (d, a) = (dx.hypot(dy), dy.atan2(dx));
            let c = if d < r {
                let arm = (0.5 + 0.5 * (a * 2.0 + d * 0.55).sin()).powi(2);
                mix(0x12041f, 0xff3d8b, arm * d / r * 0.75)
            } else if d < r + 4.0 {
                let hot = 0.5 + 0.5 * (a * 1.0 - 0.8).sin();
                let c = mix(0xff3d8b, 0xffb02e, hot);
                if d < r + 1.6 { mix(c, 0xffffff, 0.45) } else { c }
            } else if d < r + 9.0 {
                let k = 1.0 - (d - r - 4.0) / 5.0;
                mix(cv.px[(y * cv.w + x) as usize] & 0xff_ffff, 0xc02c8a, k * 0.5)
            } else {
                continue;
            };
            put(cv, x, y, c);
        }
    }
    looks::streak(cv, 0, &[(6.0, 56.0), (45.0, 12.0), (68.0, 32.0)], 7.0);
    for (i, (x, y)) in [(41, 13), (49, 14), (52, 11), (37, 17), (45, 18), (57, 31), (24, 27), (16, 50)].into_iter().enumerate() {
        let s = 1 + (i % 3 == 0) as i32;
        rect(cv, x, y, x + s, y + s, if i % 2 == 0 { 0xffffff } else { 0x8ff2ff });
    }
}

/// The jeep on its way through the trees.
fn jungle(cv: &mut Canvas, who: &Who) {
    sky(cv, cv.h, &[0xffd98a, 0xffeec2, 0xc9ebc4, 0x9fdcb0]);
    // the sun, and hills far off
    for y in 0..cv.h {
        for x in 0..cv.w {
            let (fx, fy) = (x as f64, y as f64);
            if (fx - 71.0).hypot(fy - 13.0) < 7.0 {
                put(cv, x, y, 0xfff8df);
            }
            if fy > 30.0 + 5.0 * (fx * 0.07 + 1.0).sin() + 2.0 * (fx * 0.19).sin() {
                put(cv, x, y, 0x86cf9a);
            }
            if fy > 37.0 + 3.0 * (fx * 0.11 + 4.0).sin() + 1.5 * (fx * 0.31).cos() {
                put(cv, x, y, 0x57b07a);
            }
        }
    }
    let palm = |cv: &mut Canvas, x: i32, top: i32, foot: i32, lean: f64, trunk: u32, leaf: u32| {
        for y in top..foot {
            let k = (foot - y) as f64 / (foot - top) as f64;
            let cx = x + (lean * k * k) as i32;
            rect(cv, cx, y, cx + 2, y + 1, if y % 3 == 0 { mix(trunk, 0x000000, 0.2) } else { trunk });
        }
        let cx = x + lean as i32 + 1;
        for (a, len) in [(-2.9, 11), (-2.4, 10), (-1.6, 6), (-0.7, 10), (-0.2, 11), (0.35, 8), (2.8, 8)] {
            let a: f64 = a;
            for i in 0..len {
                let k = i as f64;
                let (px, py) = (cx as f64 + a.cos() * k, top as f64 + a.sin() * k * 0.7 + k * k * 0.055);
                rect(cv, px as i32, py as i32, px as i32 + 2, py as i32 + 2 - (i > len - 3) as i32, if i % 3 == 2 { mix(leaf, 0x000000, 0.15) } else { leaf });
            }
        }
    };
    palm(cv, 60, 20, 44, 4.0, 0x6a9a6a, 0x3f9a68);
    palm(cv, 14, 14, 50, -5.0, 0x8a6a3f, 0x2f8f4f);
    palm(cv, 87, 17, 50, 3.0, 0x8a6a3f, 0x2f8f4f);
    // the way
    for x in 0..cv.w {
        let y = 48 + (1.6 * (x as f64 * 0.09 + 2.4).sin() * ((x - 44).abs() as f64 / 24.0).min(1.0)) as i32;
        for k in y..cv.h {
            let c = match k - y {
                0 => 0x9be05a,
                1 | 2 => 0x5fb53a,
                3 if x % 5 < 2 => 0x5fb53a,
                _ if (x * 7 + k * 13) % 23 == 0 => 0xb98a55,
                _ => mix(0x9a6a3a, 0x6b4526, (k - y) as f64 / 12.0),
            };
            put(cv, x, k, c);
        }
    }
    let mut g = garage::Garage::new();
    g.seat(&who.standing("happy", 1, 1));
    let mut car = Canvas::new(92, 92);
    g.draw(&mut car, &garage::Stance::still(Setup::default()), 46.0, 46.0, 0.0, 0.0, true, 0.0);
    let low = car.px.iter().rposition(|c| *c != 0).map_or(60, |i| i as i32 / 92);
    garage::blit(cv, &car, 44 - 46, 49 - low);
    // dust behind it, leaves in front
    for (x, y, s) in [(20, 46, 3), (16, 43, 2), (12, 45, 2), (9, 42, 1)] {
        rect(cv, x, y, x + s, y + s, 0xe9d2a4);
    }
    for (x0, dir) in [(0, 1), (cv.w - 1, -1)] {
        for (i, len) in [9, 13, 8, 11, 6].into_iter().enumerate() {
            for k in 0..len {
                let (x, y) = (x0 + dir * k, i as i32 * 2 + k * k / 14);
                rect(cv, x, y, x + 1, y + 2, if k % 4 == 3 { 0x1f6b3d } else { 0x2a8049 });
            }
        }
    }
}

/// Home: a rug, a window with the evening in it, and somebody already in the basket.
fn basket(cv: &mut Canvas, who: &Who) {
    rect(cv, 0, 0, cv.w, 46, 0xe9d3c4);
    for x in (0..cv.w).step_by(8) {
        rect(cv, x, 0, x + 1, 46, 0xdfc4b4);
    }
    rect(cv, 0, 44, cv.w, 46, 0xb98a68);
    rect(cv, 0, 46, cv.w, cv.h, 0xc99a6c);
    for y in [50, 55] {
        rect(cv, 0, y, cv.w, y + 1, 0xb5875a);
    }
    // the window
    rect(cv, 8, 6, 36, 32, 0x8a5f45);
    for y in 8..30 {
        rect(cv, 10, y, 34, y + 1, mix(0x3f4a9a, 0xf2a08a, (y / 3 * 3 - 8) as f64 / 22.0));
    }
    for (x, y) in [(13, 11), (19, 14), (30, 10), (26, 17)] {
        put(cv, x, y, 0xfff3c0);
    }
    rect(cv, 21, 8, 23, 30, 0x8a5f45);
    rect(cv, 10, 18, 34, 20, 0x8a5f45);
    rect(cv, 6, 31, 38, 34, 0xa87455);
    // a lamp
    rect(cv, 84, 20, 86, 50, 0x6a4a3a);
    rect(cv, 80, 49, 90, 51, 0x6a4a3a);
    for y in 0..9 {
        rect(cv, 81 - y / 2, 12 + y, 89 + y / 2, 13 + y, if y < 7 { 0xffe0a0 } else { 0xf2bd6a });
    }
    // the rug
    for (y, w, c) in [(50, 26, 0x7f6fc8), (51, 32, 0x9a8be0), (52, 34, 0x9a8be0), (53, 35, 0xc9bff4), (54, 34, 0x9a8be0), (55, 32, 0x9a8be0), (56, 26, 0x7f6fc8)] {
        rect(cv, 50 - w, y, 50 + w, y + 1, c);
    }
    let b = cells(&crate::basket::preview());
    let g = who.standing("happy", 1, 0);
    let (_, by, _, bh) = blip_ui::sprite_bounds(&g);
    let top = 54 - b.h;
    // (it looks out over the rim)
    let head = top - (bh * 3 / 4).max(10);
    for (&(x, y), &c) in g.iter().filter(|c| c.0 .1 - by + head < 52) {
        put(cv, 50 + x - 16, y - by + head, c);
    }
    garage::blit(cv, &b, 50 - b.w / 2, top);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(species: &str, stage: &str) -> Who {
        Who { species: species.into(), palette: "gold".into(), stage: stage.into(), wear: vec![] }
    }

    #[test]
    fn everything_in_the_shop_has_its_own_picture() {
        use blip_core::{coins, games::GAMES, parts::PARTS};
        let mut seen: Vec<(&str, &Canvas)> = vec![];
        let ids = coins::ITEMS.iter().filter(|i| i.kind != coins::Kind::Game).map(|i| i.id).chain(coins::FINDS.iter().map(|f| f.0)).chain(PARTS.iter().map(|p| p.id));
        for id in ids {
            let cv = thing(id).unwrap_or_else(|| panic!("no picture of {id}"));
            assert!(cv.px.iter().filter(|c| *c >> 24 > 0).count() >= 24, "{id} is hardly there");
            assert!(cv.w <= 96 && cv.h <= 60, "{id} is too big: {}x{}", cv.w, cv.h);
            if let Some((other, _)) = seen.iter().find(|o| o.1.px == cv.px) {
                panic!("{id} looks just like {other}");
            }
            seen.push((id, cv));
        }
        for g in &GAMES {
            for species in blip_pet::sprites::SPECIES {
                for stage in ["baby", "child", "adult"] {
                    let cv = scene(g.id, &who(species, stage));
                    assert!(cv.px.iter().all(|c| c >> 24 == 255), "{} has a hole", g.id);
                }
            }
        }
        assert!(scene("hoops", &who("nobody", "never")).px.len() == 96 * 60);
    }

    /// To look at: all of it on a light and on a dark page, into BLIP_SHOT.
    #[test]
    #[ignore]
    fn sheet() {
        use blip_core::{coins, parts::PARTS};
        let ids: Vec<&str> = coins::ITEMS.iter().filter(|i| i.kind != coins::Kind::Game).map(|i| i.id).chain(coins::FINDS.iter().map(|f| f.0)).chain(PARTS.iter().filter(|p| p.game == "jungle").map(|p| p.id)).collect();
        let (w, h, across) = (50, 40, 10);
        let rows = (ids.len() as i32 + across - 1) / across;
        let mut cv = Canvas::new(w * across, rows * h * 2 + 124);
        for (half, page) in [0xf7f5fb, 0x262626].into_iter().enumerate() {
            let y0 = half as i32 * h * rows;
            rect(&mut cv, 0, y0, w * across, y0 + h * rows, page);
            for (i, id) in ids.iter().enumerate() {
                let p = thing(id).unwrap();
                garage::blit(&mut cv, p, (i as i32 % across) * w + (w - p.w) / 2, y0 + (i as i32 / across) * h + (h - p.h) / 2);
            }
        }
        for (i, id) in ["hoops", "plasma", "jungle", "basket", "hoops", "plasma", "jungle", "basket"].iter().enumerate() {
            let p = scene(id, &if i < 4 { Who { wear: vec!["beanie".into()], ..who("kitty", "adult") } } else { who("bunny", "baby") });
            garage::blit(&mut cv, &p, (i as i32 % 4) * 98, h * rows * 2 + 2 + (i as i32 / 4) * 62);
        }
        crate::shot::canvas("shelf", &cv);
    }
}
