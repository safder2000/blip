//! The strip, painted: plants, the ground with everything on it, water, the vehicle, and what flies
//! about. Where there's nothing, there's nothing: the desktop shows. Everything comes from the track
//! and the time, so the same moment always looks the same.

use std::collections::HashSet;

use blip_core::Rng;
use blip_ui::Canvas;

use super::art::{banana_color, between, edge, look, Garden, Look, BANANA, EDGE};
use super::garage::{blit, tyre, Garage};
use super::games::fx::{fill, mix};
use super::kept::{Find, FINDS};
use super::sim::{Sim, PLANK};
use super::track::{smooth, Biome, Ground, Kind, Leg, Piece, Track, LEG, TOP};

/// one jungle turns into the next over this far on both sides
const TURN: f64 = 170.0;

/// A number for a place, always the same one.
fn dice(a: i64, b: i64) -> u32 {
    let mut z = (a as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (b as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    z = (z ^ (z >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    (z >> 32) as u32
}
fn part(a: i64, b: i64) -> f64 {
    dice(a, b) as f64 / 4294967296.0
}

/// Something small that flies: dust, mud, drops, leaves.
#[derive(Clone, Copy, Debug)]
pub struct Bit {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    /// seconds gone, and how many it has
    pub age: f64,
    pub life: f64,
    pub c: u32,
    pub size: f64,
    /// how much it falls (and how much the air holds it)
    pub falls: f64,
    /// it grows as it fades: dust and smoke
    pub puffs: bool,
}

#[derive(Default)]
pub struct Bits(pub Vec<Bit>);

impl Bits {
    pub fn add(&mut self, b: Bit) {
        if self.0.len() < 260 {
            self.0.push(b);
        }
    }

    pub fn step(&mut self, dt: f64, t: &Track) {
        for b in &mut self.0 {
            b.age += dt;
            b.vy -= b.falls * dt;
            let drag = if b.puffs { 2.4 } else { 0.5 };
            b.vx *= 1.0 - (drag * dt).min(1.0);
            b.vy *= 1.0 - (drag * dt).min(1.0);
            b.x += b.vx * dt;
            b.y += b.vy * dt;
            if b.falls > 0.0 && b.y < t.height(b.x) - 1.0 {
                b.age = b.life;
            }
        }
        self.0.retain(|b| b.age < b.life);
    }

    /// Dust, mud, chips or drops from a wheel at (x, y), thrown back by `push`.
    pub fn kick(&mut self, r: &mut Rng, g: Ground, l: &Look, x: f64, y: f64, vx: f64, push: f64) {
        let throw = |r: &mut Rng, c: u32, size: f64, k: f64| Bit {
            x: x + r.range(-2.0, 2.0),
            y: y + 1.0,
            vx: vx * 0.35 - push * r.range(0.2, 0.7) * k,
            vy: r.range(18.0, 62.0) * k,
            age: 0.0,
            life: r.range(0.3, 0.7),
            c,
            size,
            falls: 190.0,
            puffs: false,
        };
        match g {
            Ground::Mud => {
                for _ in 0..2 {
                    let c = l.mud[(r.f() * 2.2) as usize];
                    let size = 1.0 + (r.f() * 1.8).floor();
                    let b = throw(r, c, size, 1.25);
                    self.add(b);
                }
            }
            Ground::Stream => {
                for _ in 0..2 {
                    let c = l.water[(r.f() * 1.6) as usize];
                    let size = 1.0 + (r.f() * 1.5).floor();
                    let b = throw(r, c, size, 1.3);
                    self.add(b);
                }
            }
            Ground::Dirt => {
                self.puff(r, mix(l.soil[0], 0xe8d6b4, 0.35), x, y, vx * 0.2 - push * 0.12);
                if r.f() < 0.35 {
                    let c = if r.f() < 0.4 { l.grass[1] } else { l.soil[1] };
                    let b = throw(r, c, 1.0, 0.9);
                    self.add(b);
                }
            }
            Ground::Wood | Ground::Stone => {
                if r.f() < 0.4 {
                    self.puff(r, if g == Ground::Wood { l.trunk[0] } else { l.stone[0] }, x, y, -push * 0.1);
                }
            }
        }
    }

    pub fn puff(&mut self, r: &mut Rng, c: u32, x: f64, y: f64, vx: f64) {
        self.add(Bit {
            x: x + r.range(-2.0, 2.0),
            y: y + r.range(0.0, 2.0),
            vx: vx + r.range(-9.0, 9.0),
            vy: r.range(5.0, 20.0),
            age: 0.0,
            life: r.range(0.35, 0.8),
            c,
            size: r.range(1.5, 3.0),
            falls: 0.0,
            puffs: true,
        });
    }

    /// Water thrown up on both sides.
    pub fn splash(&mut self, r: &mut Rng, l: &Look, x: f64, y: f64, vx: f64, hard: f64) {
        for i in 0..(8.0 + hard * 14.0) as i32 {
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            self.add(Bit {
                x: x + side * r.range(0.0, 5.0),
                y,
                vx: vx * 0.4 + side * r.range(8.0, 58.0) * (0.5 + hard),
                vy: r.range(30.0, 105.0) * (0.5 + 0.6 * hard),
                age: 0.0,
                life: r.range(0.4, 0.9),
                c: l.water[(r.f() * 1.8) as usize],
                size: 1.0 + (r.f() * 1.7).floor(),
                falls: 210.0,
                puffs: false,
            });
        }
    }
}

/// What's to be seen.
pub struct View<'a> {
    pub track: &'a Track,
    pub sim: &'a Sim,
    /// the left edge
    pub cam: i32,
    pub now: f64,
    /// the jungle grows out of the bottom: 0 nothing's there, 1 all of it
    pub grown: f64,
    /// bananas that are gone: stretch and which one
    pub picked: &'a HashSet<(u32, usize)>,
    pub bits: &'a Bits,
    /// what stands by the way for you
    pub finds: &'a [(Find, Sim)],
    /// the vehicle's there, and somebody's in it
    pub car: bool,
    pub pet: bool,
    pub lean: f64,
    pub bob: f64,
    pub glow: f64,
}

pub struct Scene {
    gardens: Vec<Garden>,
    pub garage: Garage,
    banana: Canvas,
    /// a wind-blown copy of a plant isn't kept: only how the bottom of the canvas lies
    pub lift: i32,
}

fn garden(b: Biome) -> usize {
    match b {
        Biome::River => 0,
        Biome::Deep => 1,
        Biome::Ruins => 2,
        Biome::Rain => 3,
    }
}

/// The colours at `x`: near the border between two jungles, some of both. And which two, and how far
/// it's gone from the one to the other.
pub fn colours(t: &Track, x: f64) -> (Look, Biome, Biome, f64) {
    let (a, b) = (t.leg(x - TURN), t.leg(x + TURN));
    if a.biome == b.biome {
        return (*look(a.biome), a.biome, b.biome, 0.0);
    }
    let k = smooth((x - b.x0 + TURN) / (2.0 * TURN));
    (between(look(a.biome), look(b.biome), k), a.biome, b.biome, k)
}

/// Things in the ground.
const BURIED: [&[&str]; 6] = [
    &["oo..oo", ".oooo.", "oo..oo"],
    &[".ooo.", "ooooo", "o.o.o", ".ooo."],
    &["..ss.", ".sSSs", "sSSSs", ".sss."],
    &[".ss", "sSs", "ss."],
    &["r....", ".rr..", "...rr", "..r.."],
    &["sss..", "sSSs.", ".ssss"],
];

impl Scene {
    pub fn new() -> Scene {
        let gardens = [Biome::River, Biome::Deep, Biome::Ruins, Biome::Rain].map(Garden::new).into();
        let mut banana = Canvas::new(11, 11);
        for (y, row) in BANANA.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                if let Some(c) = banana_color(ch) {
                    banana.px[(y + 1) * 11 + x + 1] = 0xff00_0000 | c;
                }
            }
        }
        edge(&mut banana);
        Scene { gardens, garage: Garage::new(), banana, lift: 0 }
    }

    /// The row of the canvas right under height `y`.
    pub fn row(&self, cv: &Canvas, y: f64) -> i32 {
        cv.h - self.lift - y.round() as i32
    }

    pub fn draw(&mut self, cv: &mut Canvas, v: &View) {
        cv.clear();
        if v.grown <= 0.0 {
            return;
        }
        // (while it grows, the ground comes up from below)
        let down = ((1.0 - smooth(v.grown * 1.6)) * (TOP * 0.55)).round() as i32;
        let (x0, x1) = (v.cam as f64, (v.cam + cv.w) as f64);
        self.plants(cv, v, down);
        let near = |p: &&Piece| p.x1 > x0 - 30.0 && p.x0 < x1 + 30.0;
        let legs: Vec<&Leg> = v.track.legs.iter().filter(|l| l.x0 < x1 + 30.0 && l.x0 + LEG > x0 - 30.0).collect();
        let pieces: Vec<&Piece> = legs.iter().flat_map(|l| &l.pieces).filter(near).collect();
        for p in &pieces {
            match p.kind {
                Kind::Ramp => self.ramp(cv, v, p, down),
                Kind::Bridge => self.ropes(cv, v, p, down),
                _ => {}
            }
        }
        self.ground(cv, v, down);
        for p in &pieces {
            match p.kind {
                Kind::Trunks => self.trunks(cv, v, p, down),
                Kind::Stones => self.stones(cv, v, p, down),
                Kind::Bridge => self.deck(cv, v, p, down),
                _ => {}
            }
        }
        if v.grown > 0.6 {
            for l in &legs {
                for (i, f) in l.fruit.iter().enumerate() {
                    if f.0 > x0 - 8.0 && f.0 < x1 + 8.0 && !v.picked.contains(&(l.n, i)) {
                        let up = ((v.now * 2.6 + f.0 * 0.05).sin() * 1.4).round();
                        blit(cv, &self.banana, f.0.round() as i32 - v.cam - 5, self.row(cv, f.1 + up) - 5);
                    }
                }
            }
        }
        for (what, stands) in v.finds {
            self.find(cv, v, *what, stands, down);
        }
        if v.car {
            let (cx, cy) = (v.sim.x.round() - v.cam as f64, (cv.h - self.lift + down) as f64 - v.sim.y);
            self.garage.draw(cv, v.sim, cx, cy, v.lean, v.bob, v.pet, v.glow);
        }
        self.front(cv, v, down);
        if v.grown >= 1.0 {
            self.butterflies(cv, v);
            self.rain(cv, v);
        }
        for b in &v.bits.0 {
            let k = b.age / b.life;
            let size = if b.puffs { b.size * (1.0 + 1.6 * k) } else { b.size };
            let s = size.round().max(1.0) as i32;
            let (x, y) = ((b.x - v.cam as f64 - size / 2.0).round() as i32, self.row(cv, b.y + size / 2.0));
            let a = if b.puffs { 190.0 * (1.0 - k).powf(1.3) } else { 255.0 * (1.6 - 1.6 * k).min(1.0) };
            // (a puff has no corners)
            if b.puffs && s >= 3 {
                fill(cv, x + 1, y, x + s - 1, y + s, b.c, a as u32);
                fill(cv, x, y + 1, x + 1, y + s - 1, b.c, a as u32);
                fill(cv, x + s - 1, y + 1, x + s, y + s - 1, b.c, a as u32);
            } else {
                fill(cv, x, y, x + s, y + s, b.c, a as u32);
            }
        }
    }

    /// Everything that grows behind the way: tall ones now and then, low ones between them.
    fn plants(&self, cv: &mut Canvas, v: &View, down: i32) {
        let t = v.track;
        for (every, low, high, chance, lane) in [(52.0, 30, 200, 0.7, 1i64), (17.0, 0, 29, 0.62, 2)] {
            let (a, b) = (((v.cam as f64 - 60.0) / every).floor() as i64, ((v.cam + cv.w + 60) as f64 / every).ceil() as i64);
            for i in a..b {
                let place = (t.seed as i64) ^ (lane << 40);
                if part(i, place) > chance {
                    continue;
                }
                let x = (i as f64 + 0.15 + 0.7 * part(i, place + 1)) * every;
                let foot = t.soil(x - 3.0).min(t.soil(x + 3.0));
                // (nothing grows in the water or halfway down a gorge, and on steps only what's tall)
                if t.water(x - 5.0) > foot - 1.0 || t.water(x + 5.0) > foot - 1.0 || (t.ground(x) == Ground::Stone && (lane == 2 || t.height(x) > foot + 3.0)) || t.ground(x) == Ground::Mud || t.bridges(x - 2.0, x + 2.0).next().is_some() {
                    continue;
                }
                // (a clearing for what stands by the way)
                if FINDS.iter().any(|f| (x - f.0 as f64 * LEG - 30.0).abs() < 32.0) {
                    continue;
                }
                // (nor right behind a kicker: that has to be seen)
                if lane == 2 && t.leg(x).pieces.iter().any(|p| p.kind == Kind::Ramp && x > p.parts[0].0 - 6.0 && x < p.parts[0].1 + 12.0) {
                    continue;
                }
                let (_, from, to, k) = colours(t, x);
                let g = &self.gardens[garden(if part(i, place + 2) < k { to } else { from })];
                let room = (TOP as i32 + self.lift.min(20) - foot as i32 - 2).min(high);
                let Some(p) = g.pick(part(i, place + 3), low, room) else { continue };
                // one after another they come up
                let late = 0.12 + 0.4 * part(i, place + 4);
                let k = smooth((v.grown - late) / (1.0 - late).min(0.45));
                if k <= 0.0 {
                    continue;
                }
                let n = p.poses.len();
                let pose = if n > 1 { ((v.now * 0.55 + x * 0.013 + 1.6 * (v.now * 0.21 + x * 0.004).sin()).sin() * 1.45).round() as i32 + 1 } else { 0 };
                let pic = &p.poses[(pose.max(0) as usize).min(n - 1)];
                let sunk = ((1.0 - k) * (p.tall + 6) as f64).round() as i32;
                let y = self.row(cv, foot) + 2 - pic.h + sunk + down;
                blit(cv, pic, x.round() as i32 - v.cam - p.foot, y);
            }
        }
    }

    /// A vehicle, or a pile of tyres, that somebody left here long ago.
    fn find(&mut self, cv: &mut Canvas, v: &View, what: Find, s: &Sim, down: i32) {
        let (x, y) = (s.x.round() - v.cam as f64, (cv.h - self.lift + down) as f64 - s.y);
        if x < -40.0 || x > cv.w as f64 + 40.0 {
            return;
        }
        let l = colours(v.track, s.x).0;
        let base = (cv.h - self.lift + down) as f64 - v.track.height(s.x);
        let wide = match what {
            Find::Car(_) => {
                self.garage.draw(cv, s, x, y, 0.0, 0.0, false, 0.0);
                22
            }
            Find::Tyre(k) => {
                // two lying side by side, one on top
                for (dx, dy) in [(-8.0, 7.0), (8.0, 7.0), (0.0, 20.5)] {
                    tyre(cv, k, x + dx, base - dy, 7.0, dx * 0.4);
                }
                14
            }
        };
        // creepers have grown over it
        let seed = s.x as i64;
        for i in 0..6 {
            let from = -wide + (2 * wide + 1) * i / 5;
            let high = 8.0 + 13.0 * part(seed, i as i64) * if i % 5 == 0 { 0.5 } else { 1.0 };
            for d in 0..high as i32 {
                let (px, py) = (x as i32 + from + ((d as f64 * 0.35 + i as f64).sin() * 2.4) as i32, base as i32 - d);
                put(cv, px, py, l.leaf[2]);
                if d % 3 == 1 {
                    let side = if d % 2 == 0 { 1 } else { -1 };
                    put(cv, px + side, py, l.leaf[1]);
                    put(cv, px + side * 2, py - 1, l.leaf[0]);
                    put(cv, px + side, py - 1, l.leaf[1]);
                }
            }
        }
        // and here and there it still shines
        for i in 0..3i64 {
            let t = v.now * 0.8 + i as f64 * 0.37;
            let (n, k) = (t.floor() as i64, t.fract());
            if k < 0.35 {
                let (sx, sy) = (x as i32 + (part(n, i + 7) * 2.0 * wide as f64) as i32 - wide, base as i32 - 4 - (part(n, i + 11) * 20.0) as i32);
                let r = if (0.1..0.25).contains(&k) { 2 } else { 1 };
                for d in -r..=r {
                    put(cv, sx + d, sy, 0xffffff);
                    put(cv, sx, sy + d, 0xffffff);
                }
            }
        }
    }

    /// A thin rain, only where the jungle's made of it, and only in the strip.
    fn rain(&self, cv: &mut Canvas, v: &View) {
        let t = v.track;
        for i in (v.cam as f64 / 13.0).floor() as i64..=((v.cam + cv.w) as f64 / 13.0).ceil() as i64 {
            let at = i as f64 * 13.0;
            let (l, from, to, k) = colours(t, at);
            let much = (from == Biome::Rain) as i32 as f64 * (1.0 - k) + (to == Biome::Rain) as i32 as f64 * if from == to { 1.0 } else { k };
            let own = part(i, 91);
            if part(i, 92) > much * 0.8 {
                continue;
            }
            // every drop falls again and again, never in the same place
            let fall = 0.62 + 0.2 * own;
            let turn = v.now / fall + own * 7.0;
            let (n, k) = (turn.floor() as i64, turn.fract());
            let x = at + 13.0 * part(n, i);
            let ground = t.height(x).max(t.water(x));
            let y = TOP - (TOP - ground) * k * 1.12;
            let (sx, sy) = (x as i32 - v.cam, self.row(cv, y));
            if y > ground {
                for d in 0..4 {
                    fill(cv, sx - (d == 3) as i32, sy + d, sx + 1 - (d == 3) as i32, sy + d + 1, mix(l.water[0], l.water[1], 0.35), 90 + 40 * d as u32);
                }
            } else {
                let (r, y) = (1 + ((k - 0.89) * 30.0) as i32, self.row(cv, ground + 1.0));
                put(cv, sx - r, y - 1, l.water[0]);
                put(cv, sx + r, y - 1, l.water[0]);
            }
        }
    }

    /// A few of them, about their own business; they make way for the vehicle.
    fn butterflies(&self, cv: &mut Canvas, v: &View) {
        const EVERY: f64 = 190.0;
        let t = v.track;
        for i in (v.cam as f64 / EVERY).floor() as i64 - 1..=((v.cam + cv.w) as f64 / EVERY).ceil() as i64 {
            let place = t.seed as i64 ^ (3 << 40);
            if part(i, place) > 0.55 {
                continue;
            }
            let own = part(i, place + 1) * 40.0;
            let home = (i as f64 + part(i, place + 2)) * EVERY;
            let (n, w) = (v.now * 0.9 + own, v.now * 0.37 + own);
            let x = home + 17.0 * w.sin() + 5.0 * (n * 2.3).sin();
            let shy = (1.0 - ((x - v.sim.x) / 46.0).abs()).max(0.0);
            let y = t.height(home) + 25.0 + 7.0 * (n * 1.1).sin() + 2.0 * (n * 5.0).sin() + 26.0 * smooth(shy);
            let l = colours(t, x).0;
            let c = l.flower[(dice(i, place + 3) % 2) as usize];
            let (sx, sy) = (x.round() as i32 - v.cam, self.row(cv, y));
            let left = (w.cos() < 0.0) as i32 * 2 - 1;
            // wings up, half, down
            let wings: &[(i32, i32)] = match ((v.now * 11.0 + own) as i64).rem_euclid(4) {
                0 => &[(-1, -1), (-2, -2), (-1, -2), (1, -1), (2, -2), (1, -2)],
                2 => &[(-1, 0), (-2, 0), (-1, 1), (1, 0), (2, 0), (1, 1)],
                _ => &[(-1, 0), (-1, -1), (-2, -1), (1, 0), (1, -1), (2, -1)],
            };
            for (k, (dx, dy)) in wings.iter().enumerate() {
                put(cv, sx + dx, sy + dy, if k % 3 == 1 { mix(c, EDGE, 0.35) } else { c });
            }
            put(cv, sx, sy, EDGE);
            put(cv, sx, sy - 1, EDGE);
            put(cv, sx - left, sy - 2, EDGE);
        }
    }

    /// The earth, from the way (or what's under it) to the bottom.
    fn ground(&self, cv: &mut Canvas, v: &View, down: i32) {
        let t = v.track;
        let mut l = colours(t, v.cam as f64).0;
        let height = |wx: i32| t.soil(wx as f64 + 0.5).round() as i32;
        let (mut before, mut here) = (height(v.cam - 1), height(v.cam));
        let base = cv.h - self.lift + down;
        for sx in 0..cv.w {
            let wx = v.cam + sx;
            let x = wx as f64 + 0.5;
            if wx % 16 == 0 {
                l = colours(t, x).0;
            }
            let after = height(wx + 1);
            let (g, way, water) = (t.ground(x), t.height(x), t.water(x));
            let wet = water > here as f64;
            let deep = way - here as f64 > 2.0 && g == Ground::Wood && wet;
            let steps = g == Ground::Stone && way - (here as f64) < 1.5;
            // the dark line along the top
            for y in here..=here.max(before - 1).max(after - 1) {
                put(cv, sx, base - 1 - y, EDGE);
            }
            let n = dice(wx as i64, 7);
            let hang = 2 + (n % 3) as i32 + ((wx as f64 * 0.31).sin() + (wx as f64 * 0.13).sin()).round() as i32;
            let band = 9 + ((wx as f64 * 0.083).sin() * 2.5 + (wx as f64 * 0.19).sin() * 1.5).round() as i32;
            for y in -self.lift..here {
                let d = here - 1 - y;
                let grain = dice((wx / 2) as i64, (y / 2) as i64 + 1000) % 100;
                let mut c = if d < band { if grain < 9 { l.soil[0] } else { l.soil[1] } } else if grain < 6 { l.soil[1] } else { l.soil[2] };
                if d >= band && (d < band + 2) && (wx + y) % 2 == 0 {
                    c = l.soil[1];
                }
                if steps && d < 11 {
                    // blocks, laid like a wall
                    let row = d / 5;
                    let joint = (wx + row * 6).rem_euclid(13) == 0 || d % 5 == 4;
                    c = if d == 0 { l.stone[0] } else if joint { mix(l.stone[2], EDGE, 0.35) } else if grain < 12 { l.stone[0] } else if grain < 24 { l.stone[2] } else { l.stone[1] };
                    if d < 2 && n % 7 == 0 {
                        c = l.grass[1];
                    }
                } else if g == Ground::Mud {
                    c = match d {
                        0..=1 => l.mud[1],
                        2..=5 => if grain < 14 { l.mud[1] } else { l.mud[2] },
                        _ => c,
                    };
                } else if g == Ground::Stream || wet {
                    // the bed: sand and pebbles, or rock down in a gorge
                    if deep || g == Ground::Wood {
                        c = if d < 5 { if grain < 25 { l.stone[2] } else { mix(l.soil[2], l.stone[2], 0.5) } } else { c };
                    } else if d < 4 {
                        c = if grain < 16 { l.stone[0] } else if d < 2 { mix(l.soil[0], 0xf0dcae, 0.4) } else { l.soil[0] };
                    }
                } else if g == Ground::Wood && way - here as f64 > 6.0 && t.bridges(x, x + 0.1).next().is_some() {
                    c = if d < 4 { if grain < 25 { l.stone[2] } else { l.soil[2] } } else { c };
                } else if d < hang.max(2) {
                    c = if d == 0 { l.grass[0] } else if d == 1 { l.grass[1] } else { l.grass[2] };
                } else if d == hang.max(2) {
                    c = l.soil[2];
                }
                put(cv, sx, base - 1 - y, c);
            }
            // blades of grass standing up
            if g == Ground::Dirt && !wet && n % 9 < 2 {
                let sway = ((v.now * 1.3 + x * 0.05).sin() * 0.8).round() as i32;
                put(cv, sx, base - 1 - here, l.grass[1]);
                put(cv, sx + if n % 2 == 0 { 0 } else { sway }, base - 2 - here, l.grass[0]);
            }
            // water, behind whatever drives through it
            if wet {
                let top = self.surface(v, x, water);
                for y in here..top {
                    put(cv, sx, base - 1 - y, if y == top - 1 { l.water[0] } else if y > top - 4 { l.water[1] } else { l.water[2] });
                }
                if (here as f64) < water - 1.0 {
                    put(cv, sx, base - 1 - top, EDGE);
                }
            }
            (before, here) = (here, after);
        }
        // and what lies buried in it
        for i in ((v.cam - 20) as f64 / 46.0).floor() as i64..=((v.cam + cv.w) as f64 / 46.0).ceil() as i64 {
            let n = dice(i, t.seed as i64 + 5);
            let x = i as f64 * 46.0 + (n % 37) as f64;
            let top = (0..7).map(|k| t.soil(x + k as f64)).fold(1e9, f64::min) as i32;
            let kind = if n >> 8 & 15 < 2 { (n >> 12) as usize % 2 } else { 2 + (n >> 12) as usize % 4 };
            let y = top - 9 - (n >> 16) as i32 % 9;
            if y < 4 - self.lift || t.ground(x) == Ground::Stone {
                continue;
            }
            let l = colours(t, x).0;
            for (r, row) in BURIED[kind].iter().enumerate() {
                for (k, ch) in row.chars().enumerate() {
                    let c = match ch {
                        'o' => mix(0xefe6cf, l.soil[1], 0.25),
                        's' => mix(l.stone[2], l.soil[2], 0.35),
                        'S' => mix(l.stone[1], l.soil[1], 0.35),
                        'r' => l.trunk[2],
                        _ => continue,
                    };
                    put(cv, x as i32 + k as i32 - v.cam, base - y + r as i32, c);
                }
            }
        }
    }

    /// How high the water stands at `x` just now.
    fn surface(&self, v: &View, x: f64, level: f64) -> i32 {
        (level + 0.7 * (x * 0.16 + v.now * 2.1).sin() + 0.5 * (x * 0.07 - v.now * 1.3).sin()).round() as i32
    }

    /// What's in front of the wheels: water, mud, a few blades of grass.
    fn front(&self, cv: &mut Canvas, v: &View, down: i32) {
        let t = v.track;
        let base = cv.h - self.lift + down;
        let mut l = colours(t, v.cam as f64).0;
        for sx in 0..cv.w {
            let wx = v.cam + sx;
            let x = wx as f64 + 0.5;
            if wx % 16 == 0 {
                l = colours(t, x).0;
            }
            let g = t.ground(x);
            let water = t.water(x);
            let here = t.soil(x);
            if water > here {
                let top = self.surface(v, x, water);
                let y0 = here.round() as i32;
                // (a stepping stone sticks out of it, it isn't behind it)
                if !(g == Ground::Stone && t.height(x) > water) && top > y0 {
                    fill(cv, sx, base - top, sx + 1, base - y0, l.water[1], 120);
                    put(cv, sx, base - top, l.water[0]);
                    if dice((wx / 5) as i64, (v.now * 3.0) as i64) % 9 == 0 && top - y0 > 3 {
                        put(cv, sx, base - top + 2, l.water[0]);
                    }
                }
            } else if g == Ground::Mud {
                let h = t.height(x).round() as i32;
                let shine = ((x * 0.11 + v.now * 0.5).sin() + (x * 0.043).sin()) > 0.9;
                put(cv, sx, base - 1 - h, if shine { mix(l.mud[0], 0xffffff, 0.35) } else { l.mud[0] });
                put(cv, sx, base - h, l.mud[1]);
                if dice(wx as i64 / 3, 3) % 4 == 0 {
                    put(cv, sx, base - 2 - h, l.mud[1]);
                }
            }
        }
    }

    /// A kicker: planks on logs, on posts.
    fn ramp(&self, cv: &mut Canvas, v: &View, p: &Piece, down: i32) {
        let t = v.track;
        let (x0, x1) = p.parts[0];
        let l = colours(t, x0).0;
        let (base, cam) = ((cv.h - self.lift + down) as f64, v.cam as f64);
        // posts, the longest at the lip, and a beam across them
        let mut x = x1 - 4.0;
        while x > x0 + 8.0 {
            let (top, foot) = (t.height(x) - 3.0, t.soil(x - 1.0) - 2.0);
            slab(cv, x - 2.0 - cam, base - top, x + 2.0 - cam, base - foot, [l.trunk[1], l.trunk[2]]);
            x -= 12.0;
        }
        let (a, b) = (x0 + (x1 - x0) * 0.45, x1 - 4.0);
        for i in 0..=(b - a) as i32 {
            let (x, k) = (a + i as f64, i as f64 / (b - a));
            let y = t.soil(a) + 1.0 + (t.height(b) - 7.0 - t.soil(a)) * k;
            let (sx, sy) = ((x - cam) as i32, (base - y) as i32);
            for (d, c) in [(-2, EDGE), (-1, l.trunk[0]), (0, l.trunk[1]), (1, EDGE)] {
                put(cv, sx, sy + d, c);
            }
        }
        for wx in x0 as i32..=x1 as i32 {
            let top = (base - t.height((wx as f64 + 0.5).min(x1))).round() as i32;
            let end = wx == x0 as i32 || wx == x1 as i32;
            let seam = (x1 as i32 - wx) % 6 == 0;
            let light = mix(l.trunk[0], 0xf6dfae, 0.4);
            for (d, c) in [(-1, EDGE), (0, light), (1, light), (2, l.trunk[0]), (3, l.trunk[2]), (4, EDGE)] {
                put(cv, wx - v.cam, top + d, if end { EDGE } else if seam && (0..3).contains(&d) { l.trunk[2] } else { c });
            }
        }
    }

    /// A trunk lying across the way.
    fn trunks(&self, cv: &mut Canvas, v: &View, p: &Piece, down: i32) {
        for &(x, thick) in &p.parts {
            let l = colours(v.track, x).0;
            let y = v.track.height(x) - thick;
            // (what's below the earth stays there)
            let foot = cv.h - self.lift + down - v.track.soil(x).round() as i32;
            let mut own = Canvas::new(2 * thick as i32 + 6, 2 * thick as i32 + 6);
            let half = own.w as f64 / 2.0;
            log(&mut own, half, half, thick, &l.trunk);
            // moss on top of it
            for i in 0..own.w {
                if let Some(j) = (0..own.h).find(|j| own.px[(j * own.w + i) as usize] >> 24 != 0) {
                    if j < half as i32 - 2 && dice(i as i64, x as i64) % 5 != 0 {
                        put(&mut own, i, j + 1, l.grass[1]);
                        if dice(i as i64, x as i64 + 1) % 2 == 0 {
                            put(&mut own, i, j + 2, l.grass[2]);
                        }
                    }
                }
            }
            let (ox, oy) = ((x - half).round() as i32 - v.cam, cv.h - self.lift + down - y.round() as i32 - half as i32);
            let cut = (foot + 1 - oy).clamp(0, own.h);
            own.px.truncate((cut * own.w) as usize);
            own.h = cut;
            blit(cv, &own, ox, oy);
        }
    }

    /// Stepping stones.
    fn stones(&self, cv: &mut Canvas, v: &View, p: &Piece, down: i32) {
        let t = v.track;
        let base = cv.h - self.lift + down;
        for (i, &(x0, x1)) in p.parts.iter().enumerate() {
            let l = colours(t, x0).0;
            let (a, b) = (x0.round() as i32, x1.round() as i32);
            let foot = t.soil((x0 + x1) / 2.0) as i32 - 2;
            for wx in a - 2..b + 2 {
                let x = wx as f64 + 0.5;
                let out = ((a - wx).max(wx - b + 1)).max(0);
                let near = (wx - a).min(b - 1 - wx).max(0);
                let top = t.height(x.clamp(x0 + 1.0, x1 - 1.0)).round() as i32 - if near < 2 { 2 - near } else { 0 } - out * 3;
                for y in foot..=top {
                    let d = top - y;
                    let grain = dice((wx / 2) as i64, (y / 2) as i64 + i as i64 * 77) % 100;
                    let c = if d == 0 { EDGE } else if out > 1 { EDGE } else if d == 1 { l.stone[0] } else if d < 5 && grain < 40 { l.stone[0] } else if near < 3 && wx > a + 4 || grain < 14 { l.stone[2] } else { l.stone[1] };
                    put(cv, wx - v.cam, base - 1 - y, c);
                }
                if out == 0 && dice(wx as i64 / 4, 9) % 3 == 0 {
                    put(cv, wx - v.cam, base - top, l.grass[1]);
                }
            }
            // the water runs round their feet
            for wx in a - 2..b + 2 {
                let top = self.surface(v, wx as f64 + 0.5, t.water(x0 + 1.0));
                for y in foot..top {
                    let c = if y == top - 1 { l.water[0] } else { l.water[1] };
                    fill(cv, wx - v.cam, base - 1 - y, wx - v.cam + 1, base - y, c, if y == top - 1 { 255 } else { 150 });
                }
            }
        }
    }

    /// A bridge's posts and the rope along it, behind the vehicle.
    fn ropes(&self, cv: &mut Canvas, v: &View, p: &Piece, down: i32) {
        let t = v.track;
        let (x0, x1) = p.parts[0];
        let l = colours(t, x0).0;
        let base = (cv.h - self.lift + down) as f64;
        let at = |x: f64| t.height(x) + v.sim.decks.at(x);
        const RAIL: f64 = 14.0;
        let rope = [0xe3c68c, 0x9c7a44];
        for x in [x0 - 3.0, x1 + 3.0] {
            let y = t.height(x);
            slab(cv, x - 2.0 - v.cam as f64, base - y - RAIL - 4.0, x + 2.0 - v.cam as f64, base - y + 4.0, [l.trunk[0], l.trunk[2]]);
        }
        let k = |x: f64| (x - x0) / (x1 - x0);
        for wx in x0 as i32 - 2..=x1 as i32 + 2 {
            let x = wx as f64;
            let sag = 3.0 * 4.0 * k(x) * (1.0 - k(x));
            let y = at(x.clamp(x0, x1)) + RAIL - sag * 0.6;
            let (sx, sy) = (wx - v.cam, (base - y).round() as i32);
            put(cv, sx, sy, if (wx / 2) % 2 == 0 { rope[0] } else { rope[1] });
            put(cv, sx, sy + 1, mix(rope[1], EDGE, 0.5));
            if (wx - x0 as i32) % 12 == 6 {
                for s in sy + 2..(base - at(x)).round() as i32 {
                    put(cv, sx, s, if s % 2 == 0 { rope[0] } else { rope[1] });
                }
            }
        }
    }

    fn deck(&self, cv: &mut Canvas, v: &View, p: &Piece, down: i32) {
        let t = v.track;
        let (x0, x1) = p.parts[0];
        let l = colours(t, x0).0;
        let base = (cv.h - self.lift + down) as f64;
        let n = ((x1 - x0) / PLANK).round() as i32;
        for i in 0..n {
            let x = x0 + i as f64 * PLANK;
            let y = t.height(x + PLANK / 2.0) + v.sim.decks.at(x + PLANK / 2.0);
            let (sx, sy) = ((x - v.cam as f64).round() as i32, (base - y).round() as i32);
            let c = if dice(i as i64, x0 as i64) % 3 == 0 { [l.trunk[0], l.trunk[1]] } else { [mix(l.trunk[0], l.trunk[1], 0.5), l.trunk[2]] };
            cv.rect(sx, sy - 1, sx + 6, sy + 4, EDGE);
            cv.rect(sx, sy, sx + 5, sy + 2, c[0]);
            cv.rect(sx, sy + 2, sx + 5, sy + 3, c[1]);
        }
    }
}

fn put(cv: &mut Canvas, x: i32, y: i32, c: u32) {
    if x >= 0 && y >= 0 && x < cv.w && y < cv.h {
        cv.px[(y * cv.w + x) as usize] = 0xff00_0000 | c;
    }
}

/// An upright post with a dark edge.
fn slab(cv: &mut Canvas, x0: f64, y0: f64, x1: f64, y1: f64, c: [u32; 2]) {
    let (x0, y0, x1, y1) = (x0.round() as i32, y0.round() as i32, x1.round() as i32, y1.round() as i32);
    cv.rect(x0 - 1, y0 - 1, x1 + 1, y1 + 1, EDGE);
    cv.rect(x0, y0, x1, y1, c[0]);
    cv.rect(x1 - 1, y0, x1, y1, c[1]);
}

/// The end of a log: bark round rings.
fn log(cv: &mut Canvas, cx: f64, cy: f64, r: f64, t: &[u32; 3]) {
    let k = r.ceil() as i32 + 1;
    for j in -k..=k {
        for i in -k..=k {
            let (x, y) = ((cx + i as f64).floor(), (cy + j as f64).floor());
            let (dx, dy) = (x + 0.5 - cx, y + 0.5 - cy);
            let d = dx.hypot(dy);
            if d > r + 1.0 {
                continue;
            }
            let c = if d > r { EDGE } else if d > r - 1.1 { t[2] } else if r > 3.5 && (d % 2.0) < 0.75 && d > 0.8 { t[1] } else { mix(t[0], 0xf2dcae, if dy < 0.0 { 0.45 } else { 0.25 }) };
            put(cv, x as i32, y as i32, c);
        }
    }
}

/// A banana for a sign.
pub fn banana(cv: &mut Canvas, s: &Scene, x: i32, y: i32) {
    blit(cv, &s.banana, x, y);
}
