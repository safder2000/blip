//! What the vehicles and the tyres look like. Each vehicle is painted once, much bigger than it's
//! shown, in two layers with the pet between them; for every picture it's turned to where it is
//! and brought down to the game's pixels, so it stays crisp at every angle.

use std::f64::consts::TAU;

use blip_pet::sprites::{Sprite, GH};
use blip_ui::Canvas;

use super::art::edge;
use super::cars::CARS;
use super::games::fx::mix;
use super::sim::Sim;

/// pixels of a layer a unit
const FINE: f64 = 6.0;
/// a layer reaches this far from the vehicle's middle, in units
const REACH: f64 = 32.0;

/// A big picture of a part of a vehicle, y up, its middle in the middle.
struct Layer {
    n: i32,
    px: Vec<u32>,
}

impl Layer {
    fn new() -> Layer {
        let n = (2.0 * REACH * FINE) as i32;
        Layer { n, px: vec![0; (n * n) as usize] }
    }

    fn at(&self, x: f64, y: f64) -> u32 {
        let (i, j) = (((x + REACH) * FINE) as i32, ((REACH - y) * FINE) as i32);
        if x < -REACH || y > REACH || i >= self.n || j >= self.n || j < 0 { 0 } else { self.px[(j * self.n + i) as usize] }
    }

    fn paint(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: u32, inside: impl Fn(f64, f64) -> bool) {
        let to = |v: f64| ((v + REACH) * FINE).clamp(0.0, self.n as f64) as i32;
        for j in to(-y1)..to(-y0) {
            for i in to(x0)..to(x1) {
                let (x, y) = ((i as f64 + 0.5) / FINE - REACH, REACH - (j as f64 + 0.5) / FINE);
                if inside(x, y) {
                    self.px[(j * self.n + i) as usize] = 0xff00_0000 | c;
                }
            }
        }
    }

    fn block(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: u32) {
        self.paint(x0, y0, x1, y1, c, |_, _| true);
    }

    fn disc(&mut self, x: f64, y: f64, r: f64, c: u32) {
        self.paint(x - r, y - r, x + r, y + r, c, |a, b| (a - x).hypot(b - y) <= r);
    }

    /// A shape by its corners.
    fn shape(&mut self, p: &[(f64, f64)], c: u32) {
        self.shape_where(p, c, |_, _| true);
    }

    fn shape_where(&mut self, p: &[(f64, f64)], c: u32, and: impl Fn(f64, f64) -> bool) {
        let lo = p.iter().fold((99.0f64, 99.0f64), |m, q| (m.0.min(q.0), m.1.min(q.1)));
        let hi = p.iter().fold((-99.0f64, -99.0f64), |m, q| (m.0.max(q.0), m.1.max(q.1)));
        self.paint(lo.0, lo.1, hi.0, hi.1, c, |x, y| {
            let mut odd = false;
            for i in 0..p.len() {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) {
                    odd = !odd;
                }
            }
            odd && and(x, y)
        });
    }

    /// A tube through these points.
    fn tube(&mut self, p: &[(f64, f64)], thick: f64, c: u32) {
        for w in p.windows(2) {
            let (a, b, r) = (w[0], w[1], thick / 2.0);
            let (ex, ey) = (b.0 - a.0, b.1 - a.1);
            self.paint(a.0.min(b.0) - r, a.1.min(b.1) - r, a.0.max(b.0) + r, a.1.max(b.1) + r, c, |x, y| {
                let k = (((x - a.0) * ex + (y - a.1) * ey) / (ex * ex + ey * ey).max(1e-9)).clamp(0.0, 1.0);
                (x - a.0 - ex * k).hypot(y - a.1 - ey * k) <= r
            });
        }
    }
}

struct Look {
    behind: Layer,
    front: Layer,
    /// the bars from the body to each wheel: where they start, their colour and how thick
    bars: &'static [(usize, f64, f64, u32, f64)],
    hub: [u32; 2],
}

pub struct Garage {
    looks: Vec<Look>,
    tmp: Canvas,
    /// the pet as it sits there, and what it was made from
    pet: Vec<u32>,
}

/// How a wheel looks at `r` of its own size (0..1.1) and angle `a` (it turns with it).
fn wheel(tyre: usize, hub: [u32; 2], size: f64, r: f64, a: f64, up: f64) -> Option<u32> {
    let a = a.rem_euclid(TAU) / TAU;
    // (knobs, how far they stick out, rubber light and dark, where the hub starts)
    let (n, out, rubber, dark, inner) = match tyre {
        1 => (9.0, 1.5, 0x4d3f33, 0x2f2620, 0.5),
        2 => (0.0, 0.0, 0x3b3d42, 0x26272b, 0.62),
        3 => (7.0, 0.8, 0xd8b886, 0xa07c50, 0.42),
        _ => (12.0, 0.8, 0x44443f, 0x2b2a27, 0.52),
    };
    let d = r * size;
    if d > size - 0.4 {
        // the tread
        return (n > 0.0 && d <= size - 0.4 + out && (a * n).fract() < 0.55).then_some(dark);
    }
    if r > inner {
        if tyre == 2 && (r - 0.76).abs() < 0.5 / size {
            return Some(0xf4efe2); // the white line on the fast ones
        }
        if tyre == 3 && (a * n).fract() < 0.16 {
            return Some(dark);
        }
        return Some(if up > 0.45 { mix(rubber, 0xffffff, 0.16) } else if up < -0.3 { dark } else { rubber });
    }
    let (light, deep) = (hub[0], hub[1]);
    if d < 1.1 {
        return Some(deep);
    }
    // spokes
    Some(if d < size * inner - 1.1 && (a * 5.0).fract() > 0.62 { deep } else { light })
}

impl Garage {
    pub fn new() -> Garage {
        Garage { looks: vec![jeep(), buggy(), monster(), bike()], tmp: Canvas::new(92, 92), pet: vec![0; 32 * GH as usize] }
    }

    /// The pet that's going to sit in it.
    pub fn seat(&mut self, g: &Sprite) {
        self.pet.fill(0);
        for (&(x, y), &c) in g {
            if (0..32).contains(&x) && (0..GH).contains(&y) {
                self.pet[(y * 32 + x) as usize] = 0xff00_0000 | c;
            }
        }
    }

    /// Paint it with its middle at (cx, cy) of `cv`. `lean`: how far the pet leans over (radians)
    /// and bobs up; without `pet` nobody's in it. `glow` 0..1 lightens it.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, cv: &mut Canvas, s: &Sim, cx: f64, cy: f64, lean: f64, bob: f64, pet: bool, glow: f64) {
        let (n, half) = (self.tmp.w, self.tmp.w as f64 / 2.0);
        let mut tmp = std::mem::replace(&mut self.tmp, Canvas::new(1, 1));
        tmp.clear();
        let (ox, oy) = ((cx - half).round(), (cy - half).round());
        let (sn, cs) = s.a.sin_cos();
        let look = &self.looks[s.car];
        let car = &CARS[s.car];
        let (ls, lc) = lean.sin_cos();
        let seat = (car.seat.0, car.seat.1 + bob);
        let pet_at = |u: f64, v: f64| {
            let (dx, dy) = (u - seat.0, v - seat.1);
            let (px, py) = (dx * lc + dy * ls + 16.0, GH as f64 - (dy * lc - dx * ls));
            if (0.0..32.0).contains(&px) && (0.0..GH as f64).contains(&py) { self.pet[(py as i32 * 32 + px as i32) as usize] } else { 0 }
        };
        let color = |x: f64, y: f64| {
            // where on the vehicle is this?
            let (dx, dy) = (x + ox - cx, cy - (y + oy));
            let (u, v) = (dx * cs + dy * sn, dy * cs - dx * sn);
            let c = look.front.at(u, v);
            if c != 0 {
                return c;
            }
            let c = if pet { pet_at(u, v) } else { 0 };
            if c != 0 { c } else { look.behind.at(u, v) }
        };
        for y in 0..n {
            for x in 0..n {
                let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
                let mid = color(fx, fy);
                // (thin parts don't come and go as it turns)
                let near = [color(fx - 0.33, fy - 0.33), color(fx + 0.33, fy - 0.33), color(fx - 0.33, fy + 0.33), color(fx + 0.33, fy + 0.33)];
                let on = (mid != 0) as i32 + near.iter().filter(|c| **c != 0).count() as i32;
                if on >= 3 {
                    tmp.px[(y * n + x) as usize] = if mid != 0 { mid } else { near.into_iter().find(|c| *c != 0).unwrap_or(0) };
                }
            }
        }
        let to = |p: (f64, f64)| (p.0 - s.x + cx - ox, s.y - p.1 + cy - oy);
        for &(i, x, y, c, thick) in look.bars {
            line(&mut tmp, to(s.at((x, y))), to(s.hub(i)), c, thick);
        }
        for i in 0..2 {
            let (hx, hy) = to(s.hub(i));
            let (r, turn) = (s.radius(i), s.wheels[i].turn);
            let k = r as i32 + 3;
            for y in (hy as i32 - k).max(0)..(hy as i32 + k + 1).min(n) {
                for x in (hx as i32 - k).max(0)..(hx as i32 + k + 1).min(n) {
                    let (dx, dy) = (x as f64 + 0.5 - hx, y as f64 + 0.5 - hy);
                    let d = dx.hypot(dy);
                    if let Some(c) = wheel(s.tyre, look.hub, r, d / r, dy.atan2(dx) - turn, (-dy - dx * 0.5) / (d + 0.01)) {
                        tmp.px[(y * n + x) as usize] = 0xff00_0000 | c;
                    }
                }
            }
        }
        if glow > 0.0 {
            for p in tmp.px.iter_mut().filter(|p| **p != 0) {
                *p = 0xff00_0000 | mix(*p & 0xff_ffff, 0xffffff, glow);
            }
        }
        edge(&mut tmp);
        blit(cv, &tmp, ox as i32, oy as i32);
        self.tmp = tmp;
    }
}

/// A tyre by itself, its middle at (cx, cy).
pub fn tyre(cv: &mut Canvas, kind: usize, cx: f64, cy: f64, r: f64, turn: f64) {
    let k = r as i32 + 4;
    let mut own = Canvas::new(2 * k, 2 * k);
    for y in 0..2 * k {
        for x in 0..2 * k {
            let (dx, dy) = ((x - k) as f64 + 0.5, (y - k) as f64 + 0.5);
            let d = dx.hypot(dy);
            if let Some(c) = wheel(kind, [STEEL[0], STEEL[2]], r, d / r, dy.atan2(dx) - turn, (-dy - dx * 0.5) / (d + 0.01)) {
                own.px[(y * 2 * k + x) as usize] = 0xff00_0000 | c;
            }
        }
    }
    edge(&mut own);
    blit(cv, &own, cx.round() as i32 - k, cy.round() as i32 - k);
}

/// Copy the solid pixels of `from` with its corner at (x, y).
pub fn blit(cv: &mut Canvas, from: &Canvas, x: i32, y: i32) {
    let (x0, x1) = (0.max(-x), from.w.min(cv.w - x));
    if x1 <= x0 {
        return;
    }
    for j in 0.max(-y)..from.h.min(cv.h - y) {
        let src = &from.px[(j * from.w + x0) as usize..(j * from.w + x1) as usize];
        let at = ((y + j) * cv.w + x + x0) as usize;
        for (d, c) in cv.px[at..at + src.len()].iter_mut().zip(src) {
            if *c != 0 {
                *d = *c;
            }
        }
    }
}

fn line(cv: &mut Canvas, a: (f64, f64), b: (f64, f64), c: u32, thick: f64) {
    let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) * 2.0).ceil().max(1.0) as i32;
    let t = (thick / 2.0).max(0.5);
    for i in 0..=n {
        let k = i as f64 / n as f64;
        let (x, y) = (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
        cv.rect((x - t).round() as i32, (y - t).round() as i32, (x + t).round() as i32, (y + t).round() as i32, c);
    }
}

const TRIM: u32 = 0x2b2d29;
const STEEL: [u32; 3] = [0xc6cbc6, 0x8d938f, 0x5b615e];
const LAMP: u32 = 0xfff2b8;

fn jeep() -> Look {
    let (mut b, mut f) = (Layer::new(), Layer::new());
    let (light, mid, dark) = (0xffd257, 0xe0a22c, 0xa86f1c);
    // the spare wheel and a can on the back, the bar over the pet's head, the steering wheel
    b.disc(-22.0, 3.5, 5.2, 0x33332f);
    b.disc(-22.0, 3.5, 2.2, STEEL[1]);
    b.block(-20.0, 5.0, -16.0, 10.5, 0xc94a35);
    b.block(-20.0, 9.5, -16.0, 10.5, 0xe8705a);
    b.tube(&[(-14.5, 4.0), (-14.5, 16.0), (-12.5, 17.5), (-8.0, 17.5)], 1.7, TRIM);
    b.block(-20.0, -2.0, 18.0, 4.0, 0x4a3a20);
    b.tube(&[(3.5, 4.0), (5.5, 9.0)], 1.2, TRIM);
    // the side
    let side = [(-21.0, -3.2), (-21.0, 5.6), (-12.5, 5.6), (-11.0, 3.6), (4.5, 3.6), (6.5, 6.6), (18.0, 5.8), (21.0, 4.2), (21.0, -3.2)];
    f.shape(&side, mid);
    f.shape_where(&side, dark, |_, y| y < -0.8);
    f.shape_where(&side, light, |x, y| y > if x < -12.0 { 4.4 } else if x < 5.5 { 2.5 } else { 5.6 - (x - 6.5) * 0.09 });
    f.block(-10.4, -2.4, -9.6, 3.6, dark);
    f.block(4.2, -2.4, 5.0, 3.6, dark);
    f.block(-7.0, 0.8, -4.0, 1.7, TRIM);
    f.block(-21.0, -4.6, 21.0, -3.0, TRIM);
    // arches, bumpers, lamp, windscreen
    f.disc(-13.0, -3.2, 7.6, TRIM);
    f.disc(13.5, -3.2, 7.6, TRIM);
    f.block(20.5, -4.0, 23.5, -1.0, STEEL[1]);
    f.block(20.5, -1.8, 23.5, -1.0, STEEL[0]);
    f.block(-23.5, -4.0, -21.0, -1.5, STEEL[1]);
    f.disc(20.0, 2.0, 1.7, LAMP);
    f.block(-22.0, 2.0, -20.6, 4.4, 0xe2473a);
    f.tube(&[(8.0, 6.0), (6.4, 15.5)], 1.5, TRIM);
    f.tube(&[(8.8, 7.0), (7.4, 14.6)], 0.7, 0xbfe6ea);
    Look { behind: b, front: f, bars: &[], hub: [STEEL[0], STEEL[2]] }
}

fn buggy() -> Look {
    let (mut b, mut f) = (Layer::new(), Layer::new());
    let (light, mid, dark) = (0xff8a5c, 0xe5482f, 0xa32c22);
    // the engine behind the seat, its two pipes
    b.block(-18.5, -1.0, -11.5, 5.0, STEEL[2]);
    for i in 0..4 {
        b.block(-18.5, 0.0 + 1.3 * i as f64, -11.5, 0.6 + 1.3 * i as f64, STEEL[1]);
    }
    b.tube(&[(-14.0, 4.0), (-17.0, 7.5), (-21.0, 8.5)], 2.0, STEEL[0]);
    b.tube(&[(-13.0, 1.0), (-10.0, 15.5), (3.0, 15.5), (11.0, 2.0)], 1.5, 0x3a3c40);
    b.tube(&[(-10.0, 15.5), (-7.0, 0.0)], 1.2, 0x3a3c40);
    b.block(-9.0, -3.0, 6.0, 1.0, 0x3b2420);
    b.tube(&[(4.0, 2.0), (6.0, 6.5)], 1.1, 0x3a3c40);
    let tub = [(-13.0, -4.4), (-14.0, 1.6), (-8.0, 1.2), (4.0, 0.8), (9.0, 3.4), (18.0, 0.8), (21.5, -2.0), (18.0, -4.4)];
    f.shape(&tub, mid);
    f.shape_where(&tub, dark, |_, y| y < -2.4);
    f.shape_where(&tub, light, |x, y| y > if x < 5.0 { 0.1 } else if x < 9.0 { 0.4 + (x - 5.0) * 0.5 } else { 2.4 - (x - 9.0) * 0.29 });
    f.disc(1.0, -1.6, 2.7, 0xfff6e2);
    f.block(0.5, -3.2, 1.6, 0.0, TRIM);
    f.tube(&[(3.0, 15.5), (11.0, 2.0)], 1.3, 0x4c4f54);
    f.disc(5.0, 16.4, 1.6, LAMP);
    f.disc(1.0, 16.8, 1.6, LAMP);
    f.tube(&[(16.0, -3.0), (22.5, -2.0)], 1.4, STEEL[1]);
    Look { behind: b, front: f, bars: &[(0, -6.0, -2.5, 0x4c4f54, 2.0), (1, 9.0, -2.0, 0x4c4f54, 1.6), (0, -13.0, 3.0, 0xffd257, 1.4), (1, 12.0, 2.0, 0xffd257, 1.4)], hub: [0xffd257, 0x8a5f16] }
}

fn monster() -> Look {
    let (mut b, mut f) = (Layer::new(), Layer::new());
    let (light, mid, dark) = (0x6fe0cf, 0x24a49a, 0x14696c);
    b.tube(&[(-11.0, 7.0), (-11.0, 20.0), (-7.0, 20.0)], 1.8, TRIM);
    b.disc(-10.0, 21.4, 1.6, LAMP);
    b.disc(-6.4, 21.4, 1.6, LAMP);
    b.tube(&[(-13.5, 5.0), (-13.5, 15.0)], 1.6, STEEL[0]);
    b.block(-13.0, 2.0, 9.0, 7.0, 0x173b3c);
    b.tube(&[(5.0, 7.0), (7.0, 11.0)], 1.2, TRIM);
    let side = [(-22.5, 1.0), (-23.0, 8.6), (-11.5, 8.6), (-10.0, 6.6), (6.5, 6.6), (8.5, 9.8), (20.0, 8.8), (22.5, 6.8), (22.5, 1.0)];
    f.shape(&side, mid);
    f.shape_where(&side, dark, |_, y| y < 2.6);
    f.shape_where(&side, light, |x, y| y > if x < -11.0 { 7.4 } else if x < 7.5 { 5.5 } else { 8.8 - (x - 8.5) * 0.09 });
    // a zigzag down its side
    f.tube(&[(-21.0, 4.0), (-14.0, 5.6), (-9.0, 3.6), (-2.0, 5.0), (3.0, 3.4), (10.0, 5.4), (20.0, 4.2)], 1.1, 0xffd257);
    f.block(-9.4, 2.0, -8.6, 6.6, dark);
    f.block(6.0, 2.0, 6.8, 6.6, dark);
    f.block(-19.0, -1.4, 19.0, 1.2, TRIM);
    f.block(-12.0, -3.4, 12.0, -1.2, STEEL[2]);
    f.block(22.0, 1.2, 25.0, 4.4, STEEL[0]);
    f.block(22.0, 1.2, 25.0, 2.2, STEEL[2]);
    f.block(-25.0, 1.4, -22.5, 4.0, STEEL[1]);
    f.disc(21.2, 6.2, 1.7, LAMP);
    f.block(-23.6, 5.0, -22.0, 7.6, 0xe2473a);
    f.tube(&[(9.5, 9.6), (7.8, 18.6)], 1.6, TRIM);
    f.tube(&[(10.4, 10.8), (9.0, 17.6)], 0.7, 0xbfe6ea);
    Look {
        behind: b,
        front: f,
        bars: &[(0, -6.0, -2.0, STEEL[1], 2.2), (1, 6.0, -2.0, STEEL[1], 2.2), (0, -15.0, 1.5, 0xffd257, 2.0), (1, 15.5, 1.5, 0xffd257, 2.0)],
        hub: [0xe8ece6, 0x35706f],
    }
}

fn bike() -> Look {
    let (mut b, mut f) = (Layer::new(), Layer::new());
    let (light, mid, dark) = (0xff6f7d, 0xd32f4a, 0x8c1d38);
    b.tube(&[(7.5, 7.0), (4.0, 11.5)], 1.3, TRIM);
    b.tube(&[(-4.0, 2.0), (2.0, -5.0), (8.0, 5.0), (-4.0, 2.0)], 1.5, 0x3a3c40);
    // the engine and its long pipe
    f.disc(1.0, -2.8, 4.2, STEEL[2]);
    for i in 0..3 {
        f.block(-2.4, -3.8 + 1.8 * i as f64, 4.6, -3.0 + 1.8 * i as f64, STEEL[1]);
    }
    f.disc(0.6, -4.2, 2.2, STEEL[0]);
    f.tube(&[(3.0, -5.4), (-3.0, -6.0), (-17.5, -1.6)], 2.0, STEEL[0]);
    f.tube(&[(-10.0, -4.6), (-17.5, -2.3)], 0.8, STEEL[2]);
    // the seat, the tail, the tank
    f.shape(&[(-13.0, 3.0), (-13.5, 5.4), (0.0, 4.4), (1.0, 2.0)], TRIM);
    f.shape(&[(-19.0, 6.6), (-18.0, 7.6), (-11.0, 5.4), (-10.0, 2.6)], mid);
    f.shape_where(&[(-19.0, 6.6), (-18.0, 7.6), (-11.0, 5.4), (-10.0, 2.6)], light, |x, y| y > 5.9 - (x + 14.0) * 0.32);
    let tank = [(-1.0, 1.4), (0.5, 5.6), (6.5, 7.0), (9.0, 4.4), (5.0, 0.8)];
    f.shape(&tank, mid);
    f.shape_where(&tank, light, |_, y| y > 5.0);
    f.shape_where(&tank, dark, |_, y| y < 2.3);
    f.disc(3.6, 3.6, 1.3, 0xfff6e2);
    // the front: a lamp, a plate, the mudguard
    f.shape(&[(8.0, 5.0), (8.6, 9.4), (11.4, 8.0), (11.0, 4.0)], 0xfff6e2);
    f.disc(11.2, 6.2, 1.5, LAMP);
    f.tube(&[(6.5, 3.6), (12.5, 2.8), (17.5, 1.0)], 1.5, mid);
    f.tube(&[(7.5, 7.6), (4.4, 11.6), (2.4, 11.8)], 1.3, TRIM);
    Look { behind: b, front: f, bars: &[(0, -1.0, -3.0, STEEL[1], 1.8), (1, 8.6, 5.0, STEEL[0], 1.8), (0, -7.0, 2.6, 0xffd257, 1.4)], hub: [STEEL[0], STEEL[2]] }
}

/// (the lists have to match)
#[cfg(test)]
mod tests {
    use super::super::cars::TYRES;
    use super::*;

    #[test]
    fn there_is_a_picture_of_everything() {
        let g = Garage::new();
        assert_eq!(g.looks.len(), CARS.len());
        for (i, l) in g.looks.iter().enumerate() {
            assert!(l.front.px.iter().any(|p| *p != 0), "{}", CARS[i].name);
        }
        for t in 0..TYRES.len() {
            assert!(wheel(t, [1, 2], 6.0, 0.8, 0.3, 0.0).is_some() && wheel(t, [1, 2], 6.0, 0.05, 0.3, 0.0).is_some());
        }
    }
}
