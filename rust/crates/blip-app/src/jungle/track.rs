//! The track. It's made up as it's driven, in stretches of 150 metres: each comes from the track's own
//! number and the stretch's, so it can be made again, and is joined to the next at a flat bit where
//! a vehicle can stand. A stretch is a handful of pieces drawn at random (never the same one twice
//! in a row), and every one is driven by the simulated driver before anybody else gets to
//! (`driver::stretch`).
//!
//! A unit is a pixel of the game, y goes up from the bottom of the strip.

use blip_core::Rng;

/// from one height to the next
pub const DX: f64 = 2.0;
/// nothing ever gets above this
pub const TOP: f64 = 112.0;
pub const METRE: f64 = 12.0;
/// a stretch
pub const LEG: f64 = 150.0 * METRE;
/// flat at both ends of it
const REST: f64 = 66.0;
/// the road stays between these
pub const LOW: f64 = 14.0;
pub const HIGH: f64 = 54.0;
/// the jungle changes after this many stretches
pub const REGION: u32 = 5;

/// What the wheels are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Dirt,
    Mud,
    Wood,
    Stone,
    Stream,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Biome {
    River,
    Deep,
    Ruins,
    Rain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Hills,
    /// little waves
    Whoops,
    /// a kicker of logs
    Ramp,
    /// a rope bridge over a gorge
    Bridge,
    Mud,
    /// stepping stones
    Stones,
    /// fallen trunks across the way
    Trunks,
    Stream,
    /// the steps of a ruin
    Steps,
    /// a run-up and a river to jump over
    Leap,
}

pub const KINDS: [Kind; 10] = [Kind::Hills, Kind::Whoops, Kind::Ramp, Kind::Bridge, Kind::Mud, Kind::Stones, Kind::Trunks, Kind::Stream, Kind::Steps, Kind::Leap];

#[derive(Clone, Debug)]
pub struct Piece {
    pub kind: Kind,
    pub x0: f64,
    pub x1: f64,
    /// what's drawn there: trunks (middle, how thick), stones (left, right), the bridge or the ramp
    /// (left, right)
    pub parts: Vec<(f64, f64)>,
}

#[derive(Clone, Copy, Debug)]
pub struct Water {
    pub x0: f64,
    pub x1: f64,
    pub level: f64,
}

/// A stretch: 150 metres of track.
#[derive(Clone)]
pub struct Leg {
    pub n: u32,
    pub biome: Biome,
    pub x0: f64,
    /// how high the way is and what it's made of, every `DX`
    h: Vec<f32>,
    g: Vec<Ground>,
    /// how high the earth under it is (under a bridge or a ramp it's lower)
    soil: Vec<f32>,
    pub pieces: Vec<Piece>,
    pub waters: Vec<Water>,
    /// bananas to pick up
    pub fruit: Vec<(f64, f64)>,
}

pub struct Track {
    pub seed: u64,
    pub legs: Vec<Leg>,
}

pub fn smooth(k: f64) -> f64 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

fn mixed(seed: u64, n: u64) -> Rng {
    let mut z = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(n.wrapping_mul(0xbf58_476d_1ce4_e5b9));
    z = (z ^ (z >> 30)).wrapping_mul(0x94d0_49bb_1331_11eb);
    let mut r = Rng::seeded(z ^ (z >> 31));
    for _ in 0..4 {
        r.f();
    }
    r
}

/// Which jungle a stretch is in. It starts at the river, and the next one is always another.
pub fn biome(seed: u64, n: u32) -> Biome {
    const ALL: [Biome; 4] = [Biome::River, Biome::Deep, Biome::Ruins, Biome::Rain];
    let mut now = 0;
    for i in 1..=(n / REGION) as u64 {
        now = (now + 1 + (mixed(seed ^ 0x6a75, i).f() * 3.0) as usize) % 4;
    }
    ALL[now]
}

/// How hard a stretch is, 0..1: more and more, ever slower, with an easier one now and then.
pub fn hard(n: u32) -> f64 {
    let n = n as f64;
    let d = 1.0 - (-n / 26.0).exp();
    d * (0.82 + 0.18 * (n * 1.9).sin())
}

/// How high the way is where stretch `n` begins.
fn joint(seed: u64, n: u32) -> f64 {
    if n == 0 { 20.0 } else { mixed(seed ^ 0x51, n as u64).range(16.0, 30.0) }
}

/// Lays track, from left to right.
struct Pen {
    x0: f64,
    y: f64,
    h: Vec<f32>,
    g: Vec<Ground>,
    soil: Vec<f32>,
    pieces: Vec<Piece>,
    waters: Vec<Water>,
    fruit: Vec<(f64, f64)>,
}

impl Pen {
    fn x(&self) -> f64 {
        self.x0 + (self.h.len() as f64 - 1.0) * DX
    }

    /// `len` further: `f` says how high at each point (0..len).
    fn go(&mut self, len: f64, g: Ground, f: impl Fn(f64) -> f64) {
        self.over(len, g, &f, &f);
    }

    /// The same with other earth under it.
    fn over(&mut self, len: f64, g: Ground, f: impl Fn(f64) -> f64, soil: impl Fn(f64) -> f64) {
        let n = (len / DX).round().max(1.0) as usize;
        for i in 1..=n {
            let u = i as f64 * DX;
            self.y = f(u);
            self.h.push(self.y as f32);
            self.g.push(g);
            self.soil.push(soil(u) as f32);
        }
    }

    fn ease(&mut self, dy: f64, len: f64, g: Ground) {
        let y = self.y;
        self.go(len, g, |u| y + dy * smooth(u / len));
    }

    /// Up or down by `dy`, `steep` at its steepest.
    fn slope(&mut self, dy: f64, steep: f64, g: Ground) {
        if dy.abs() > 0.4 {
            self.ease(dy, (1.5 * dy.abs() / steep).max(8.0), g);
        }
    }

    /// Up or down to `y`.
    fn to(&mut self, y: f64, steep: f64, g: Ground) {
        self.slope(y - self.y, steep, g);
    }

    fn flat(&mut self, len: f64, g: Ground) {
        let y = self.y;
        self.go(len, g, |_| y);
    }

    fn water(&mut self, x0: f64, x1: f64, level: f64) {
        self.waters.push(Water { x0, x1, level });
    }

    /// One piece, `d` hard. Where it's too high or too low for it, it goes there first.
    fn piece(&mut self, kind: Kind, d: f64, r: &mut Rng) {
        let from = self.x();
        let mut parts = vec![];
        let steep = 0.36 + 0.34 * d;
        match kind {
            Kind::Hills => {
                for _ in 0..1 + (r.f() * (1.6 + d)) as usize {
                    let up = r.range(9.0, 15.0 + 20.0 * d).min(HIGH - self.y);
                    if up > 5.0 {
                        self.slope(up, steep * r.range(0.8, 1.1), Ground::Dirt);
                    }
                    let down = (r.range(0.6, 1.3) * up.max(12.0)).min(self.y - LOW);
                    self.slope(-down, steep * r.range(0.8, 1.15), Ground::Dirt);
                }
            }
            Kind::Whoops => {
                self.to(self.y.clamp(LOW, HIGH - 8.0), steep, Ground::Dirt);
                let (n, high) = (3 + (r.f() * (2.0 + 2.0 * d)) as usize, r.range(3.0, 3.8 + 2.6 * d));
                let long = high * r.range(7.0, 9.5 - 2.0 * d);
                let y = self.y;
                self.go(n as f64 * long, Ground::Dirt, |u| y + high * 0.5 * (1.0 - (u / long * std::f64::consts::TAU).cos()));
            }
            Kind::Ramp => {
                // further on, now and then a great one: downhill to it first, and a long way to fly
                let great = d > 0.1 && r.f() < 0.45;
                if great {
                    self.to(r.range(40.0, 48.0), steep, Ground::Dirt);
                    self.flat(8.0, Ground::Dirt);
                    self.to(r.range(19.0, 22.0), 0.42, Ground::Dirt);
                } else {
                    self.to(self.y.min(r.range(17.0, 25.0)), steep, Ground::Dirt);
                }
                self.flat(14.0, Ground::Dirt);
                let (y, x) = (self.y, self.x());
                let rise = if great { r.range(20.0, 24.0) } else { r.range(12.0, 15.0 + 6.0 * d) };
                let long = rise * r.range(2.15, 2.6);
                let after = (y - r.range(0.0, 6.0)).max(LOW);
                self.over(long, Ground::Wood, |u| y + rise * (u / long).powf(1.6), |_| y);
                parts.push((x, self.x()));
                self.catch(x, self.x(), r);
                // down behind it: not so far that a slow one falls on its nose
                let (top, shelf) = (self.y, y + rise * 0.42);
                self.over(4.0, Ground::Dirt, |u| if u < 3.0 { (top + shelf) * 0.5 } else { shelf }, |_| shelf);
                self.slope(after - shelf, 0.3 + 0.1 * d, Ground::Dirt);
            }
            Kind::Bridge => {
                self.to(self.y.clamp(24.0, 40.0), steep, Ground::Dirt);
                self.flat(10.0, Ground::Dirt);
                let span = ((r.range(84.0, 120.0) + 90.0 * d) / 6.0).round() * 6.0;
                let (y, x) = (self.y, self.x());
                let (sag, dy) = (4.0 + 0.035 * span, r.range(-5.0, 5.0));
                let bed = r.range(4.0, 7.0);
                self.over(span, Ground::Wood, |u| y + dy * u / span - sag * 4.0 * (u / span) * (1.0 - u / span), |u| {
                    // a gorge, steep on both sides
                    let side = (u.min(span - u) / 16.0).min(1.0);
                    bed + (y + dy * u / span - bed) * (1.0 - side).powi(2) + (u * 0.21).sin() * 0.8 * side
                });
                parts.push((x, self.x()));
                self.water(x + 6.0, self.x() - 6.0, bed + 3.5);
                self.flat(10.0, Ground::Dirt);
            }
            Kind::Mud => {
                self.to(self.y.clamp(LOW + 5.0, HIGH), steep, Ground::Dirt);
                let deep = r.range(3.0, 5.0);
                self.ease(-deep, 20.0, Ground::Dirt);
                let (y, long) = (self.y, r.range(50.0, 80.0) + 90.0 * d);
                let (a, b) = (r.range(0.0, 6.0), r.range(16.0, 23.0));
                self.go(long, Ground::Mud, |u| y + (u / b + a).sin() * 0.9 - a.sin() * 0.9 * (1.0 - u / long) - (long / b + a).sin() * 0.9 * u / long);
                self.ease(deep, 24.0, Ground::Mud);
            }
            Kind::Stones => {
                self.to(self.y.clamp(20.0, 36.0), steep, Ground::Dirt);
                self.flat(6.0, Ground::Dirt);
                let (y, x) = (self.y, self.x());
                let bed = y - r.range(8.0, 11.0);
                let mut top = y;
                for _ in 0..3 + (r.f() * (2.0 + 4.0 * d)) as usize {
                    let gap = if r.f() < 0.5 { 6.0 } else { 8.0 };
                    self.go(gap, Ground::Stream, |_| bed);
                    top = (top + r.range(-1.4, 1.4) * (1.0 + 1.2 * d)).clamp(y - 3.5, y + 5.0);
                    let (a, w) = (self.x() + DX, (r.range(10.0, 15.0)).round() * DX);
                    let lean = r.range(-0.03, 0.03);
                    self.over(w, Ground::Stone, |u| top + lean * (u - w / 2.0), |_| bed);
                    parts.push((a, self.x()));
                }
                self.go(6.0, Ground::Stream, |_| bed);
                self.water(x + 1.0, self.x() + 1.0, y - 4.5);
                self.go(8.0, Ground::Dirt, |_| y);
            }
            Kind::Trunks => {
                self.to(self.y.clamp(LOW, HIGH - 6.0), steep, Ground::Dirt);
                self.flat(12.0, Ground::Dirt);
                for i in 0..1 + (r.f() * (1.8 + 1.2 * d)) as usize {
                    if i > 0 {
                        self.flat(r.range(22.0, 46.0), Ground::Dirt);
                    }
                    let (thick, out) = (r.range(5.0, 6.5), r.range(3.4, 4.0 + 1.0 * d));
                    let half = ((thick * thick - (thick - out) * (thick - out)).sqrt() / DX).ceil() * DX;
                    let (y, x) = (self.y, self.x() + half);
                    self.over(half * 2.0, Ground::Wood, |u| y + ((thick * thick - (u - half) * (u - half)).max(0.0).sqrt() - thick + out).max(0.0), |_| y);
                    self.y = y;
                    parts.push((x, thick));
                }
                self.flat(12.0, Ground::Dirt);
            }
            Kind::Stream => {
                self.to(self.y.clamp(22.0, 40.0), steep, Ground::Dirt);
                self.ease(2.5, 18.0, Ground::Dirt);
                let y = self.y;
                let deep = r.range(10.0, 13.0).min(y - 7.0);
                let x = self.x();
                self.slope(-deep, 0.5 + 0.2 * d, Ground::Dirt);
                let a = r.range(0.0, 6.0);
                let (bed, long) = (self.y, r.range(40.0, 70.0) + 60.0 * d);
                self.go(long, Ground::Stream, |u| bed + ((u / 9.0 + a).sin() - a.sin()) * 0.6);
                self.slope(y - 3.0 - self.y, 0.46, Ground::Dirt);
                self.water(x, self.x(), bed + 5.0);
            }
            Kind::Steps => {
                self.to(self.y.min(28.0), steep, Ground::Dirt);
                self.flat(8.0, Ground::Dirt);
                let n = 2 + (r.f() * (2.0 + 3.0 * d)) as usize;
                let step = r.range(2.2, 2.7 + 0.5 * d);
                let x = self.x();
                let up = |p: &mut Pen, by: f64, r: &mut Rng| {
                    let y = p.y;
                    p.go(2.0, Ground::Stone, |_| y + by);
                    p.flat((r.range(8.0, 11.0)).round() * DX, Ground::Stone);
                };
                for _ in 0..n {
                    up(self, step, r);
                }
                self.flat(r.range(16.0, 40.0), Ground::Stone);
                for _ in 0..n {
                    up(self, -step, r);
                }
                parts.push((x, self.x()));
            }
            Kind::Leap => {
                // up a little, down to gather speed, and off
                self.to(r.range(34.0, 42.0), steep, Ground::Dirt);
                self.flat(10.0, Ground::Dirt);
                self.slope(-r.range(13.0, 17.0), 0.42 + 0.12 * d, Ground::Dirt);
                let y = self.y;
                let (rise, long) = (r.range(11.0, 14.0 + 3.0 * d), r.range(34.0, 40.0));
                let x = self.x();
                self.go(long, Ground::Dirt, |u| y + rise * (u / long).powf(1.7));
                self.catch(x, self.x(), r);
                let lip = self.x();
                let bed = (y - r.range(6.0, 9.0)).max(5.0);
                // the bank's no cliff: who's too slow rolls down it
                self.slope(bed - self.y, 1.0, Ground::Dirt);
                self.go(r.range(8.0, 15.0) + 12.0 * d, Ground::Stream, |u| bed + (u / 8.0).sin() * 0.5);
                self.slope((y + rise - r.range(3.0, 7.0) - self.y).min(HIGH - self.y), 0.62, Ground::Dirt);
                self.water(lip, self.x(), bed + 5.0);
                self.flat(8.0, Ground::Dirt);
                let down = r.range(4.0, 9.0).min(self.y - LOW);
                self.slope(-down, 0.26, Ground::Dirt);
            }
        }
        self.pieces.push(Piece { kind, x0: from, x1: self.x(), parts });
    }

    /// Bananas along the way a jump from this ramp goes.
    fn catch(&mut self, x0: f64, x1: f64, r: &mut Rng) {
        let i = self.h.len();
        let steep = (self.h[i - 1] - self.h[i - 4]) as f64 / (3.0 * DX);
        let v = r.range(125.0, 150.0);
        let (vx, vy) = (v / (1.0 + steep * steep).sqrt(), v * steep / (1.0 + steep * steep).sqrt());
        let y = self.h[i - 1] as f64 + 12.0;
        for k in 0..4 {
            let t = 0.16 + 0.13 * k as f64;
            let at = (x1 + vx * t, y + vy * t - 0.5 * super::sim::GRAVITY * t * t);
            if at.1 < TOP - 26.0 && x1 > x0 {
                self.fruit.push(at);
            }
        }
    }
}

/// Which pieces this kind of jungle likes, and how much. `d` brings in the hard ones.
fn likes(b: Biome, k: Kind, d: f64) -> f64 {
    let w = match (b, k) {
        (_, Kind::Hills) => 1.6,
        (Biome::River, Kind::Stream) => 1.6,
        (Biome::River, Kind::Stones | Kind::Bridge) => 1.2,
        (Biome::River, Kind::Leap | Kind::Ramp | Kind::Trunks) => 0.8,
        (Biome::Deep, Kind::Trunks | Kind::Ramp) => 1.4,
        (Biome::Deep, Kind::Bridge | Kind::Mud | Kind::Whoops) => 0.9,
        (Biome::Ruins, Kind::Steps) => 2.0,
        (Biome::Ruins, Kind::Bridge | Kind::Stones | Kind::Leap) => 1.0,
        (Biome::Ruins, Kind::Ramp) => 0.5,
        (Biome::Rain, Kind::Mud) => 2.0,
        (Biome::Rain, Kind::Stream | Kind::Whoops | Kind::Leap) => 1.0,
        (Biome::Rain, Kind::Ramp | Kind::Trunks) => 0.6,
        _ => 0.0,
    };
    // the first stretches: nothing with a river to jump over yet
    if d < 0.05 && matches!(k, Kind::Leap | Kind::Stones | Kind::Steps) { 0.0 } else { w }
}

impl Leg {
    /// Stretch `n`. If the simulated driver doesn't get through it, there's another try.
    pub fn make(seed: u64, n: u32, attempt: u32) -> Leg {
        let (b, d) = (biome(seed, n), hard(n));
        Leg::of(seed, n, attempt, b, d, None)
    }

    /// Nothing but level ground (for tests).
    #[cfg(test)]
    pub fn level(n: u32) -> Leg {
        let mut l = Leg::make(1, 0, 0);
        l.h.fill(24.0);
        l.soil.fill(24.0);
        l.g.fill(Ground::Dirt);
        Leg { n, x0: n as f64 * LEG, pieces: vec![], waters: vec![], fruit: vec![], ..l }
    }

    /// The same with only one kind of piece in it (for tests), as hard as you like.
    pub fn of(seed: u64, n: u32, attempt: u32, b: Biome, d: f64, only: Option<Kind>) -> Leg {
        let mut r = mixed(seed, ((n as u64) << 12) + attempt as u64);
        let (y0, y1) = (joint(seed, n), joint(seed, n + 1));
        let x0 = n as f64 * LEG;
        let mut p = Pen { x0, y: y0, h: vec![y0 as f32], g: vec![Ground::Dirt], soil: vec![y0 as f32], pieces: vec![], waters: vec![], fruit: vec![] };
        p.flat(REST, Ground::Dirt);
        let mut last = None;
        // (the first one ever starts gently)
        if n == 0 && only.is_none() {
            p.piece(Kind::Hills, 0.0, &mut r);
            last = Some(Kind::Hills);
        }
        loop {
            let kind = match only {
                Some(k) => k,
                None => {
                    let w: Vec<f64> = KINDS.iter().map(|k| if Some(*k) == last { 0.0 } else { likes(b, *k, d) }).collect();
                    let mut at = r.f() * w.iter().sum::<f64>();
                    let i = w.iter().position(|w| {
                        at -= w;
                        at < 0.0
                    });
                    KINDS[i.unwrap_or(0)]
                }
            };
            let before = (p.h.len(), p.waters.len(), p.fruit.len(), p.y);
            p.piece(kind, d, &mut r);
            // room for the way down to the end of the stretch?
            let left = x0 + LEG - REST - p.x();
            let need = 1.5 * (p.y - y1).abs() / 0.34;
            if left < need.max(8.0) {
                // no: take it out again
                p.h.truncate(before.0);
                p.g.truncate(before.0);
                p.soil.truncate(before.0);
                p.waters.truncate(before.1);
                p.fruit.truncate(before.2);
                p.pieces.pop();
                p.y = before.3;
                break;
            }
            last = Some(kind);
            if only.is_some() && left < 500.0 {
                break;
            }
        }
        // gentle waves to the end of it
        let left = x0 + LEG - REST - p.x();
        let (y, waves) = (p.y, (left / 130.0).round().max(0.0));
        let high = r.range(3.0, 6.0) * if waves > 0.0 { 1.0 } else { 0.0 };
        p.go(left, Ground::Dirt, |u| y + (y1 - y) * smooth(u / left) + high * (1.0 - (u / left * waves * std::f64::consts::TAU).cos()) * 0.5);
        p.flat(REST, Ground::Dirt);
        let mut l = Leg { n, biome: b, x0, h: p.h, g: p.g, soil: p.soil, pieces: p.pieces, waters: p.waters, fruit: p.fruit };
        l.lay_fruit(&mut r);
        l
    }

    /// Some more bananas, in threes over the hills and the bridges.
    fn lay_fruit(&mut self, r: &mut Rng) {
        let mut x = self.x0 + REST + r.range(60.0, 160.0);
        while x < self.x0 + LEG - REST - 60.0 {
            let free = self.fruit.iter().all(|f| (f.0 - x - 16.0).abs() > 90.0);
            if free && self.waters.iter().all(|w| x + 40.0 < w.x0 || x > w.x1 || self.pieces.iter().any(|p| p.kind == Kind::Bridge && p.x0 <= x && p.x1 >= x + 34.0)) {
                for i in 0..3 {
                    let x = x + 17.0 * i as f64;
                    self.fruit.push((x, self.height(x) + 21.0));
                }
            }
            x += r.range(260.0, 480.0);
        }
        self.fruit.sort_by(|a, b| a.0.total_cmp(&b.0));
    }

    fn find(&self, x: f64) -> (usize, f64) {
        let k = ((x - self.x0) / DX).clamp(0.0, (self.h.len() - 1) as f64);
        let i = (k as usize).min(self.h.len() - 2);
        (i, k - i as f64)
    }
    pub fn height(&self, x: f64) -> f64 {
        let (i, k) = self.find(x);
        self.h[i] as f64 + (self.h[i + 1] - self.h[i]) as f64 * k
    }
    fn soil(&self, x: f64) -> f64 {
        let (i, k) = self.find(x);
        self.soil[i] as f64 + (self.soil[i + 1] - self.soil[i]) as f64 * k
    }
}

impl Track {
    pub fn new(seed: u64, legs: Vec<Leg>) -> Track {
        Track { seed, legs }
    }

    /// The stretch at `x`. Before the first and after the last one it's as flat as their ends are.
    pub fn leg(&self, x: f64) -> &Leg {
        let n = (x / LEG).floor() as i64 - self.legs[0].n as i64;
        &self.legs[n.clamp(0, self.legs.len() as i64 - 1) as usize]
    }

    pub fn start(&self) -> f64 {
        self.legs[0].x0
    }
    pub fn end(&self) -> f64 {
        self.legs.last().map_or(0.0, |l| l.x0 + LEG)
    }

    pub fn height(&self, x: f64) -> f64 {
        self.leg(x).height(x)
    }
    /// The earth under the way.
    pub fn soil(&self, x: f64) -> f64 {
        self.leg(x).soil(x)
    }
    pub fn ground(&self, x: f64) -> Ground {
        let l = self.leg(x);
        let (i, k) = l.find(x);
        l.g[if k > 0.5 { i + 1 } else { i }]
    }
    /// How high the water is at `x` (far below everything: there's none).
    pub fn water(&self, x: f64) -> f64 {
        self.leg(x).waters.iter().find(|w| x > w.x0 && x < w.x1).map_or(-1e9, |w| w.level)
    }
    /// The bridges between here and there.
    pub fn bridges(&self, x0: f64, x1: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.legs.iter().filter(move |l| l.x0 < x1 && l.x0 + LEG > x0).flat_map(|l| &l.pieces).filter(move |p| p.kind == Kind::Bridge && p.x0 < x1 && p.x1 > x0).map(|p| p.parts[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_join_and_stay_in_the_strip() {
        for seed in 0..40 {
            for n in 0..40 {
                let (a, b) = (Leg::make(seed, n, 0), Leg::make(seed, n + 1, 0));
                assert_eq!(a.h.len() as f64, LEG / DX + 1.0, "seed {seed}, stretch {n}");
                assert!((a.h[a.h.len() - 1] - b.h[0]).abs() < 0.01);
                assert_eq!((a.h.len(), a.h.len()), (a.g.len(), a.soil.len()));
                for h in &a.h {
                    assert!((3.0..=HIGH as f32 + 12.0).contains(h), "seed {seed}, stretch {n}: {h}");
                }
                assert!(a.fruit.iter().all(|f| f.1 < TOP - 20.0 && f.0 > a.x0 && f.0 < a.x0 + LEG));
                assert!(a.pieces.windows(2).all(|p| p[0].kind != p[1].kind), "the same twice in a row");
                assert!(!a.pieces.is_empty());
            }
        }
    }

    #[test]
    fn the_same_number_makes_the_same_stretch() {
        let (a, b, c) = (Leg::make(7, 12, 0), Leg::make(7, 12, 0), Leg::make(7, 12, 1));
        assert_eq!(a.h, b.h);
        assert_ne!(a.h, c.h);
        assert_ne!(a.h, Leg::make(8, 12, 0).h);
    }

    #[test]
    fn the_jungle_changes_and_everything_turns_up() {
        let mut seen = std::collections::HashSet::new();
        for seed in 0..12 {
            for n in 0..60 {
                seen.extend(Leg::make(seed, n, 0).pieces.iter().map(|p| p.kind));
                if n >= REGION {
                    assert!(n % REGION != 0 || biome(seed, n) != biome(seed, n - 1), "it changes");
                }
            }
        }
        assert_eq!(seen.len(), KINDS.len());
        assert!((1..200).all(|n| hard(n) > 0.0 && hard(n) < 1.0) && hard(150) > hard(20) && hard(20) > hard(3));
    }
}
