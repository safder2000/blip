//! The simulated driver. It drives every stretch of track before anybody else does, with every
//! vehicle: one it can't get through is thrown away and made again another way. It looks where it's
//! going to come down, lets go when the nose gets too high, and that's about it: no better than
//! somebody who has played for five minutes.

use super::cars::{Setup, CARS};
use super::sim::{tuck, Sim, CATCH, GRAVITY, STEP};
use super::track::{Leg, Track, LEG};

/// How somebody drives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    /// with some sense
    Careful,
    /// the pedal's always down
    Flat,
    /// after flips and wheelies
    Tricks,
}

/// Gas now?
pub fn gas(s: &Sim, t: &Track, style: Style) -> bool {
    match style {
        Style::Flat => return true,
        Style::Tricks => return show_off(s, t),
        Style::Careful => {}
    }
    if s.grounded() {
        // up on its back wheel, or about to go over
        let slope = ((t.height(s.x + 12.0) - t.height(s.x - 12.0)) / 24.0).atan();
        let nose = s.a + s.w * 0.12 - slope;
        if nose > 0.5 || s.a > 1.05 {
            return false;
        }
        // don't fly off everything flat out
        let far = s.vx * 0.35;
        let brow = t.height(s.x + 10.0) - t.height(s.x + 10.0 + far);
        return !(s.vx > 150.0 && brow > 9.0);
    }
    // where does it come down, and how steep is it there?
    let (mut x, mut y, mut vy, mut n) = (s.x, s.y, s.vy, 0);
    let low = s.spec().height();
    while y > t.height(x) + low && n < 90 {
        x += s.vx * 0.02;
        y += vy * 0.02;
        vy -= GRAVITY * 0.02;
        n += 1;
    }
    let slope = ((t.height(x + 12.0) - t.height(x - 12.0)) / 24.0).atan();
    let left = n as f64 * 0.02;
    s.a + s.w * left.min(0.45) < slope + 0.06
}

/// Somebody who's after tricks: turns right over when there's time for it, keeps the front wheel
/// up when it's up.
fn show_off(s: &Sim, t: &Track) -> bool {
    let slope = |x: f64| ((t.height(x + 12.0) - t.height(x - 12.0)) / 24.0).atan();
    if s.grounded() {
        return s.a - slope(s.x) + 0.2 * s.w < 0.72;
    }
    // until it comes down, and how far round it gets by then with gas
    let (mut x, mut y, mut vy, mut a, mut w, mut air) = (s.x, s.y, s.vy, s.a, s.w, s.air);
    while y > t.height(x) + s.spec().height() && air < 3.0 {
        (x, y, vy, air) = (x + s.vx * 0.02, y + vy * 0.02, vy - GRAVITY * 0.02, air + 0.02);
        w += (s.spec().up * tuck(air) - w) * s.spec().turn * ((air - 0.05) / 0.35).clamp(0.0, 1.0) * 0.02;
        a += w * 0.02;
    }
    let round = std::f64::consts::TAU;
    let goal = slope(x) + if a > round - 0.6 { round * ((a + 0.6) / round).floor() } else { 0.0 };
    // let go once that brings it round by the time it's down
    let (left, stops) = (air - s.air, s.spec().turn * if s.w > 3.0 { CATCH } else { 1.0 });
    let down = s.spec().down;
    s.a + down * left + (s.w - down) / stops * (1.0 - (-stops * left).exp()) < goal
}

#[derive(Clone, Copy, Debug)]
pub struct Drive {
    /// how far it got, seconds it took, how often it tipped over
    pub x: f64,
    pub time: f64,
    pub tipped: u32,
    /// the highest anything got, the fastest, the longest in the air
    pub top: f64,
    pub fastest: f64,
    pub air: f64,
    pub done: bool,
}

/// Drive a track from its start to its end. After tipping over it goes on from a bit back, like
/// everybody; `lives` is how often that may happen.
pub fn drive(t: &Track, on: impl Into<Setup>, style: Style, limit: f64, lives: u32) -> Drive {
    let on = on.into();
    let mut s = Sim::new(on, t.start() + 34.0, t);
    let mut d = Drive { x: s.x, time: 0.0, tipped: 0, top: 0.0, fastest: 0.0, air: 0.0, done: false };
    let mut pedal = false;
    let mut n = 0u32;
    while d.time < limit {
        // (it thinks 30 times a second)
        if n % 32 == 0 {
            pedal = gas(&s, t, style);
        }
        n += 1;
        s.step(t, pedal);
        d.time += STEP;
        d.top = d.top.max(s.at(s.spec().head()).1);
        d.fastest = d.fastest.max(s.vx);
        d.air = d.air.max(s.air);
        d.x = d.x.max(s.x);
        if s.tipped {
            d.tipped += 1;
            if d.tipped > lives {
                return d;
            }
            s = Sim::new(on, back(t, s.x), t);
        }
        if s.x > t.end() - 30.0 {
            d.done = true;
            return d;
        }
    }
    d
}

/// Flat and dry enough for a vehicle to stand?
fn stands(t: &Track, x: f64) -> bool {
    (t.height(x + 14.0) - t.height(x - 14.0)).abs() < 8.0 && (-14..=14).step_by(4).all(|d| t.water(x + d as f64) < t.height(x + d as f64) + 1.0) && t.bridges(x - 14.0, x + 14.0).next().is_none()
}

/// Where a vehicle that tipped over at `x` stands up again: there, or a bit back where it can stand.
pub fn back(t: &Track, x: f64) -> f64 {
    let from = x - 14.0;
    (0..60).map(|i| from - 6.0 * i as f64).find(|x| *x < t.start() + 34.0 || stands(t, *x)).unwrap_or(from).max(t.start() + 34.0)
}

/// Past whatever is in the way at `x`: for who has had enough of it.
pub fn past(t: &Track, x: f64) -> f64 {
    let from = t.leg(x).pieces.iter().find(|p| p.x1 > x + 4.0).map_or(x + 60.0, |p| p.x1.max(x + 60.0) + 10.0);
    (0..100).map(|i| from + 6.0 * i as f64).find(|x| stands(t, *x)).unwrap_or(from)
}

/// Can everybody get through this stretch, with the plain tyres?
pub fn passable(l: &Leg) -> bool {
    let t = Track::new(0, vec![l.clone()]);
    (0..CARS.len()).all(|c| {
        let d = drive(&t, (c, 0), Style::Careful, 45.0, 0);
        d.done && d.top <= super::track::TOP
    })
}

/// Stretch `n` of the track with this number: the first try that everybody gets through.
pub fn stretch(seed: u64, n: u32) -> Leg {
    let mut a = 0;
    loop {
        let l = Leg::make(seed, n, a);
        if a >= 40 || passable(&l) {
            return l;
        }
        a += 1;
    }
}

/// Seconds a stretch takes at a good pace.
#[allow(dead_code)]
pub const PACE: f64 = LEG / 130.0;

#[cfg(test)]
mod tests {
    use super::super::cars::TYRES;
    use super::super::track::{biome, hard, Biome, Kind, KINDS};
    use super::*;

    /// `cargo test --release -p blip-app --bin blip-jungle pieces -- --ignored --nocapture`: every
    /// kind of piece with every vehicle, at three difficulties: seconds, crashes, top speed, air.
    #[test]
    #[ignore]
    fn pieces() {
        for style in [Style::Careful, Style::Flat] {
            println!("\n{style:?}");
            let lines = all(&KINDS.iter().flat_map(|k| [0.0, 0.5, 1.0].map(|d| (*k, d))).collect::<Vec<_>>(), |(kind, d)| {
                let mut line = format!("{:8} {d:.1} ", format!("{kind:?}"));
                for c in 0..CARS.len() {
                    let (mut done, mut tipped, mut time, mut fast, mut air, mut top) = (0, 0, 0.0, 0.0f64, 0.0f64, 0.0f64);
                    for seed in 0..8 {
                        let l = Leg::of(seed, 3, 0, Biome::River, *d, Some(*kind));
                        let r = drive(&Track::new(0, vec![l]), (c, 0), style, 60.0, 9);
                        done += r.done as u32;
                        tipped += r.tipped;
                        time += r.time / 8.0;
                        fast = fast.max(r.fastest);
                        air = air.max(r.air);
                        top = top.max(r.top);
                    }
                    line += &format!("| {done:2} ok {tipped:2}x {time:4.1}s {fast:3.0} {air:.2} {top:3.0} ");
                }
                line
            });
            lines.iter().for_each(|l| println!("{l}"));
        }
    }

    /// Do them all, a few at a time.
    fn all<A: Sync, B: Send>(jobs: &[A], f: impl Fn(&A) -> B + Sync) -> Vec<B> {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let mut out: Vec<(usize, B)> = std::thread::scope(|s| {
            let work = || {
                let mut mine = vec![];
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(a) = jobs.get(i) else { return mine };
                    mine.push((i, f(a)));
                }
            };
            let hands: Vec<_> = (0..8).map(|_| s.spawn(work)).collect();
            hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        out.sort_by_key(|o| o.0);
        out.into_iter().map(|o| o.1).collect()
    }

    /// The same for whole stretches as they come, with every tyre.
    #[test]
    #[ignore]
    fn stretches() {
        for style in [Style::Careful, Style::Flat] {
            let lines = all(&(0..16).map(|i| (i / 4, i % 4)).collect::<Vec<(usize, usize)>>(), |&(c, i)| {
                let mut line = format!("{style:?} {:13} {:9} ", CARS[c].name, TYRES[i].name);
                for from in [0, 10, 40, 150] {
                    let (mut done, mut tipped, mut time, mut top) = (0, 0, 0.0, 0.0f64);
                    for k in 0..16u32 {
                        let r = drive(&Track::new(0, vec![stretch(k as u64 / 4, from + k % 4)]), (c, i), style, 60.0, 9);
                        done += r.done as u32;
                        tipped += r.tipped;
                        time += r.time / 16.0;
                        top = top.max(r.top);
                    }
                    line += &format!("| {done:2} ok {tipped:3}x {time:4.1}s {top:3.0} ");
                }
                line
            });
            lines.iter().for_each(|l| println!("{l}"));
        }
    }

    #[test]
    fn every_vehicle_gets_through_every_stretch() {
        // (many more are driven by `hundreds`)
        let jobs: Vec<(u64, u32)> = (0..6).flat_map(|s| [0, 1, 2, 7, 13, 24, 60, 300].map(|n| (s, n))).collect();
        all(&jobs, |&(seed, n)| {
            let l = stretch(seed, n);
            assert!(passable(&l), "track {seed}, stretch {n}: {:?}", l.pieces.iter().map(|p| p.kind).collect::<Vec<Kind>>());
        });
    }

    /// Hundreds of stretches, near the start and very far on, with every vehicle on every kind of tyres,
    /// and with the big engine and the long springs.
    /// (`BLIP_MANY=n` drives n tracks)
    #[test]
    #[ignore]
    fn hundreds() {
        let many = std::env::var("BLIP_MANY").ok().and_then(|n| n.parse().ok()).unwrap_or(20u64);
        let jobs: Vec<(u64, u32)> = (100..100 + many).flat_map(|s| [0, 1, 2, 3, 4, 5, 6, 8, 11, 14, 19, 23, 31, 47, 77, 500].map(|n| (s, n))).collect();
        let all = all(&jobs, |&(seed, n)| {
            let l = stretch(seed, n);
            let t = Track::new(0, vec![l.clone()]);
            let mut lost = vec![];
            let mut top = 0.0f64;
            for car in 0..CARS.len() {
                let on = |tyre: usize, engine: bool, springs: bool| Setup { car, tyre, paint: 0, engine, springs };
                let mix = 1 + (seed as usize + n as usize) % 3;
                let ways = (0..TYRES.len()).map(|y| on(y, false, false)).chain([on(0, true, false), on(0, false, true), on(0, true, true), on(mix, true, true)]);
                for on in ways {
                    // (people tip over now and then, and try again)
                    let d = drive(&t, on, Style::Careful, 60.0, 6);
                    top = top.max(d.top);
                    if !d.done {
                        lost.push((on, ((d.x - l.x0) / LEG * 150.0) as i32));
                    }
                }
            }
            (passable(&l), lost, top)
        });
        let mut stuck = 0;
        for (j, (ok, lost, top)) in jobs.iter().zip(&all) {
            assert!(*ok, "track {}, stretch {}: somebody doesn't get through on plain tyres", j.0, j.1);
            assert!(*top <= crate::track::TOP, "track {}, stretch {}: up to {top}", j.0, j.1);
            assert!(lost.iter().all(|l| l.0.tyre != 0 || l.0.engine || l.0.springs));
            if !lost.is_empty() {
                stuck += lost.len();
                for (o, at) in lost {
                    println!("track {}, stretch {}: {} t{}{}{} at {at} m", j.0, j.1, CARS[o.car].name, o.tyre, if o.engine { " engine" } else { "" }, if o.springs { " springs" } else { "" });
                }
            }
        }
        println!("{} stretches, {} drives, {stuck} got stuck with something from the shop", jobs.len(), jobs.len() * 32);
        assert!(stuck * 200 < jobs.len() * 32, "too often");
    }

    #[test]
    fn it_gets_harder_slowly() {
        assert!(hard(0) == 0.0 && hard(1) < 0.06 && hard(7) < 0.35 && hard(80) > 0.6);
        assert_eq!(biome(3, 0), Biome::River);
    }
}
