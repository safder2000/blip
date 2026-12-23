//! How a game celebrates a good shot: a flash, its name and multiplier, and the coins bursting out
//! and flying to the counter. All of it grows with the multiplier. Drawn on any [`Canvas`] with
//! `p` canvas pixels a pixel, everything a function of time, so it looks the same at any speed.

use blip_pet::pixfont;
use blip_pet::sprites;
use blip_ui::Canvas;

pub const OUT: u32 = 0x2b2340;

/// `c` over what's there, `a` 0..=255 (the canvas may be see-through).
pub fn fill(cv: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, c: u32, a: u32) {
    if a == 0 {
        return;
    }
    let part = |s: u32| (((c >> s) & 255) * a / 255) << s;
    let src = (a << 24) | part(16) | part(8) | part(0);
    let keep = 255 - a;
    for y in y0.max(0)..y1.min(cv.h) {
        let row = (y * cv.w) as usize;
        for x in x0.max(0)..x1.min(cv.w) {
            let d = &mut cv.px[row + x as usize];
            *d = if keep == 0 {
                src
            } else {
                // two channels at a time
                let (rb, ag) = (*d & 0x00ff_00ff, (*d >> 8) & 0x00ff_00ff);
                src + (((rb * keep) >> 8) & 0x00ff_00ff) + (((ag * keep) >> 8) & 0x00ff_00ff) * 256
            };
        }
    }
}

pub fn mix(a: u32, b: u32, t: f64) -> u32 {
    let ch = |s: u32| (((a >> s) & 255) as f64 * (1.0 - t) + ((b >> s) & 255) as f64 * t).round() as u32;
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// Each multiplier has its colour, hotter as it rises.
pub fn color(times: u64) -> u32 {
    match times {
        0..=1 => 0xffffff,
        2 => 0x5ee0ff,
        3 => 0xffd23f,
        4 => 0xff9a2e,
        5 => 0xff4fa3,
        _ => 0xc86bff,
    }
}

/// Pixel text with a dark edge, readable over anything.
pub fn text(cv: &mut Canvas, x: i32, y: i32, s: &str, p: i32, c: u32, a: u32) {
    let o = (p / 2).max(1);
    for (edge, c) in [(true, OUT), (false, c)] {
        for (i, ch) in s.chars().enumerate() {
            for (r, bits) in pixfont::glyph(ch).iter().enumerate() {
                for col in (0..5).filter(|c| bits & (0x10 >> c) != 0) {
                    let (gx, gy) = (x + (i as i32 * 6 + col) * p, y + r as i32 * p);
                    let e = if edge { o } else { 0 };
                    fill(cv, gx - e, gy - e, gx + p + e, gy + p + e, c, a);
                }
            }
        }
    }
}

/// The coin's little picture, squeezed sideways as it spins (`turn` in radians).
pub fn coin(cv: &mut Canvas, cx: i32, cy: i32, p: i32, turn: f64) {
    let w = (6.0 * turn.cos().abs()).round().max(1.0) as i32;
    for (row, line) in sprites::COIN.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            let Some(c) = sprites::coin_color(ch) else { continue };
            let x = ((col as f64 + 0.5 - 3.0) * w as f64 / 6.0).floor() as i32;
            cv.rect(cx + x * p, cy + (row as i32 - 3) * p, cx + x * p + p, cy + (row as i32 - 2) * p, c);
        }
    }
}

/// A pet vanishing, or popping up: how long its puff of magic lasts.
pub const POOF: f64 = 0.42;

/// The puff, `t` seconds after it went (or came): a blink of light, a ring and a handful of stars
/// flying out and twinkling away. (cx, cy): the pet's middle on the canvas.
pub fn poof(cv: &mut Canvas, cx: f64, cy: f64, p: i32, t: f64) {
    if !(0.0..POOF).contains(&t) {
        return;
    }
    let (k, pf) = (t / POOF, p as f64);
    let out = 1.0 - (1.0 - k).powi(3);
    let dot = |cv: &mut Canvas, x: f64, y: f64, c: u32, a: f64| {
        let (x, y) = ((cx + x * pf) as i32 - p / 2, (cy + y * pf) as i32 - p / 2);
        fill(cv, x, y, x + p, y + p, c, (a.clamp(0.0, 1.0) * 255.0) as u32);
    };
    // where the pet was: light, closing up
    if t < 0.1 {
        let r = (7.5 * (1.0 - t / 0.1)).ceil() as i32;
        for y in -r..=r {
            let w = ((r * r - y * y) as f64).sqrt() as i32;
            let (x, y) = (cx as i32, cy as i32 + y * p);
            fill(cv, x - w * p, y - p / 2, x + w * p, y - p / 2 + p, 0xffffff, 235);
        }
    }
    let ring = 4.0 + 9.5 * out;
    for i in 0..26 {
        let a = i as f64 / 26.0 * std::f64::consts::TAU;
        dot(cv, a.cos() * ring, a.sin() * ring, mix(0xffffff, 0xc86bff, (k * 2.0).min(1.0)), 1.0 - k * 1.2);
    }
    for i in 0..9 {
        let a = i as f64 / 9.0 * std::f64::consts::TAU + 0.5;
        let far = 5.0 + if i % 2 == 0 { 9.5 } else { 6.0 } * out;
        let (x, y) = (a.cos() * far, a.sin() * far - 1.5 * k);
        let c = [0xffe27a, 0xc86bff, 0x5ee0ff][i % 3];
        dot(cv, x, y, 0xffffff, 1.3 - k);
        // a star: its four points come and go
        if (t * 22.0 + i as f64 * 1.7).sin() > -0.3 {
            for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                dot(cv, x + dx, y + dy, c, 1.15 - k);
            }
        }
    }
}

/// A shot worth more than one: from the moment it goes in until the last coin is counted.
pub struct Show {
    pub t0: f64,
    /// where it went in
    pub at: (f64, f64),
    /// the coin counter
    pub counter: (f64, f64),
    pub times: u64,
    pub name: String,
    /// coins really paid (fewer than `times` when the hour's coins run out)
    pub coins: u64,
    /// screen scale for distances
    pub s: f64,
}

/// coins hang in the air this long before the first one sets off, then one after another
const HANG: f64 = 0.62;
const APART: f64 = 0.085;
const HOME: f64 = 0.4;
const BANNER: f64 = 1.7;

impl Show {
    pub fn over(&self, now: f64) -> bool {
        now - self.t0 > BANNER.max(self.lands(self.coins.saturating_sub(1)) + 0.15)
    }

    /// When coin `i` gets to the counter, after the start.
    fn lands(&self, i: u64) -> f64 {
        HANG + APART * i as f64 + HOME
    }

    pub fn arrived(&self, now: f64) -> u64 {
        (0..self.coins).filter(|i| now - self.t0 >= self.lands(*i)).count() as u64
    }

    /// A coin landed just now: the counter gives a little hop.
    pub fn bump(&self, now: f64) -> bool {
        (0..self.coins).any(|i| (0.0..0.07).contains(&(now - self.t0 - self.lands(i))))
    }

    /// Where coin `i` is, `t` seconds after the start.
    fn coin_at(&self, i: u64, t: f64) -> Option<(f64, f64)> {
        let go = HANG + APART * i as f64;
        if t < 0.0 || t >= go + HOME {
            return None;
        }
        // thrown out in a fan, up and away
        let n = self.coins as f64;
        let lean = if n > 1.0 { (i as f64 / (n - 1.0) - 0.5) * 2.0 } else { 0.0 };
        let a = lean * (0.35 + 0.12 * n).min(1.15);
        let v = (300.0 + 40.0 * ((i * 7) % 3) as f64) * self.s;
        let fly = |t: f64| (self.at.0 + a.sin() * v * t, self.at.1 - a.cos() * v * t + 0.5 * 760.0 * self.s * t * t);
        if t < go {
            return Some(fly(t));
        }
        // then straight for the counter, faster and faster
        let k = (t - go) / HOME;
        let e = k * k * (2.2 - 1.2 * k);
        let (x, y) = fly(go);
        Some((x + (self.counter.0 - x) * e, y + (self.counter.1 - y) * e))
    }

    /// The flash where it went in: a ring of light and rays, further out and longer for a higher
    /// multiplier. `p`: canvas pixels a pixel. (ox, oy): the canvas' corner in the show's space.
    pub fn draw_flash(&self, cv: &mut Canvas, ox: f64, oy: f64, p: i32, now: f64) {
        let t = now - self.t0;
        let big = self.times as f64;
        let c = color(self.times);
        let (cx, cy) = (self.at.0 - ox, self.at.1 - oy);
        let put = |cv: &mut Canvas, x: f64, y: f64, size: i32, c: u32, a: f64| {
            let (x, y) = (x as i32 - size / 2, y as i32 - size / 2);
            fill(cv, x, y, x + size, y + size, c, (a.clamp(0.0, 1.0) * 255.0) as u32);
        };
        // a white-hot core for the first blink
        if t < 0.09 {
            let r = ((14.0 + 7.0 * big) * self.s * (1.0 - t / 0.12)) as i32;
            for y in (-r..=r).step_by(p as usize) {
                let w = ((r * r - y * y) as f64).sqrt() as i32 / p * p;
                fill(cv, cx as i32 - w, cy as i32 + y, cx as i32 + w, cy as i32 + y + p, 0xffffff, 210);
            }
        }
        // rings, one more for the great ones
        for ring in 0..(1 + (self.times >= 3) as i32 + (self.times >= 5) as i32) {
            let life = 0.34 + 0.05 * big;
            let k = (t - 0.09 * ring as f64) / life;
            if !(0.0..1.0).contains(&k) {
                continue;
            }
            let r = (12.0 + (30.0 + 15.0 * big) * (1.0 - (1.0 - k) * (1.0 - k))) * self.s;
            let n = (r * 6.3 / (p as f64 * 1.6)).max(8.0) as i32;
            let size = if k < 0.4 && self.times >= 3 { p + p / 2 } else { p };
            for i in 0..n {
                let a = i as f64 / n as f64 * std::f64::consts::TAU;
                put(cv, cx + a.cos() * r, cy + a.sin() * r, size, mix(0xffffff, c, (k * 2.5).min(1.0)), 1.0 - k);
            }
        }
        // rays of sparks
        let rays = 6 + 2 * self.times as i32;
        let life = 0.45 + 0.07 * big;
        if t < life {
            let k = t / life;
            let out = (18.0 + (46.0 + 20.0 * big) * (1.0 - (1.0 - k).powi(3))) * self.s;
            for i in 0..rays {
                let a = i as f64 / rays as f64 * std::f64::consts::TAU + 0.26;
                let far = out * if i % 2 == 0 { 1.0 } else { 0.72 };
                for tail in 0..3 {
                    let d = far - tail as f64 * p as f64 * 1.5 * (1.0 - k);
                    let col = if tail == 0 { 0xffffff } else if i % 2 == 0 { c } else { 0xffd23f };
                    put(cv, cx + a.cos() * d, cy + a.sin() * d + 60.0 * self.s * k * k, p, col, (1.0 - k) * (1.0 - tail as f64 * 0.25));
                }
            }
        }
    }

    pub fn draw_coins(&self, cv: &mut Canvas, ox: f64, oy: f64, p: i32, now: f64) {
        let t = now - self.t0;
        for i in 0..self.coins {
            let Some((x, y)) = self.coin_at(i, t) else { continue };
            // a few glints behind it on its way home
            if t > HANG + APART * i as f64 {
                for back in 1..=3 {
                    if let Some((gx, gy)) = self.coin_at(i, t - back as f64 * 0.022) {
                        let (gx, gy) = ((gx - ox) as i32, (gy - oy) as i32);
                        fill(cv, gx - p / 2, gy - p / 2, gx + p - p / 2, gy + p - p / 2, 0xffe27a, 200 - 55 * back);
                    }
                }
            }
            coin(cv, (x - ox) as i32, (y - oy) as i32, p, t * 13.0 + i as f64);
        }
    }

    /// Its multiplier, big, over its name, centred on (cx, cy). `p`: the name's pixel size.
    /// Kept inside the canvas.
    pub fn draw_banner(&self, cv: &mut Canvas, cx: i32, cy: i32, p: i32, now: f64) {
        let t = now - self.t0;
        if t >= BANNER {
            return;
        }
        let a = (255.0 * ((BANNER - t) / 0.25).min(1.0)) as u32;
        let x = format!("x{}", self.times);
        // it slams in: big, then settling
        let rest = p * if self.times >= 5 { 4 } else { 3 };
        let bp = if t < 0.05 { rest * 2 } else if t < 0.1 { rest * 3 / 2 } else { rest };
        let shake = if (0.1..0.3).contains(&t) { ((t * 90.0).sin() * p as f64 * self.times as f64 * 0.35 * (0.3 - t) / 0.2) as i32 } else { 0 };
        let width = cv.w;
        let clamp = |v: i32, w: i32| v.min(width - w - p).max(p);
        let bw = pixfont::text_width(&x, bp);
        let nw = pixfont::text_width(&self.name, p);
        let top = cy - (rest * 7 + p * 9) / 2;
        let c = color(self.times);
        // the best ones shimmer
        let c = if self.times >= 5 { mix(c, 0xffffff, 0.5 + 0.5 * (t * 22.0).sin()) } else { mix(0xffffff, c, (t / 0.25).min(1.0)) };
        let bx = clamp(cx - bw / 2, bw);
        text(cv, bx, top + (rest - bp) * 7 / 2 + shake, &x, bp, c, a);
        if t > 0.06 {
            text(cv, clamp(cx - nw / 2, nw), top + rest * 7 + p * 2, &self.name, p, 0xffffff, a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(times: u64, coins: u64) -> Show {
        Show { t0: 10.0, at: (300.0, 300.0), counter: (500.0, 40.0), times, name: "BANK SHOT".into(), coins, s: 1.0 }
    }

    #[test]
    fn every_coin_reaches_the_counter_once() {
        for n in 0..=6 {
            let s = show(6, n);
            let (mut t, mut last) = (10.0, 0);
            while !s.over(t) {
                let a = s.arrived(t);
                assert!(a >= last && a <= n);
                last = a;
                t += 0.015;
            }
            assert_eq!(s.arrived(t), n);
            assert!((0..n).all(|i| s.coin_at(i, t - 10.0).is_none()), "none left in the air");
        }
    }

    #[test]
    fn a_poof_is_over_in_time() {
        let mut cv = Canvas::new(170, 170);
        poof(&mut cv, 85.0, 85.0, 5, 0.05);
        assert!(cv.px[85 * 170 + 85] >> 24 > 200, "a blink of light where it was");
        let mut cv = Canvas::new(170, 170);
        poof(&mut cv, 85.0, 85.0, 5, POOF);
        assert!(cv.px.iter().all(|p| *p == 0), "nothing left");
    }

    #[test]
    fn it_draws_inside_any_canvas() {
        // also when the hoop is in a corner and most of it falls outside
        let mut cv = Canvas::new(160, 90);
        for i in 0..140 {
            let s = show(5, 5);
            let now = 10.0 + i as f64 * 0.015;
            s.draw_flash(&mut cv, 250.0, 260.0, 4, now);
            s.draw_coins(&mut cv, 250.0, 260.0, 4, now);
            s.draw_banner(&mut cv, 5, 5, 3, now);
        }
        assert!(cv.px.iter().any(|p| *p != 0));
    }

    #[test]
    fn fill_blends_over_solid_and_see_through() {
        let mut cv = Canvas::new(2, 1);
        cv.px[0] = 0xff00_0000;
        fill(&mut cv, 0, 0, 2, 1, 0xffffff, 128);
        let (over, alone) = (cv.px[0], cv.px[1]);
        assert!((over >> 24) >= 0xfe && (over & 255).abs_diff(128) <= 1, "{over:08x}");
        assert_eq!(alone, 0x8080_8080);
    }
}
