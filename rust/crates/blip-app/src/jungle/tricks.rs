//! What pays: a great jump, a turn right over, a river cleared, a long wheelie. It counts once the
//! vehicle has landed and stays on its wheels.

use blip_core::games::Trick;

use super::sim::Sim;
use super::track::{Kind, Track};

/// so long in the air is a big jump
pub const BIG: f64 = 0.9;
/// it has to stay up this long after landing
const SURE: f64 = 0.22;
const WHEELIE: f64 = 1.0;

#[derive(Default)]
pub struct Tricks {
    air: f64,
    flip: f64,
    /// where it took off
    from: f64,
    wheelie: f64,
    landed: Option<(Vec<Trick>, f64)>,
}

impl Tricks {
    /// After every bit of driving, `dt` long. Something to celebrate?
    pub fn look(&mut self, s: &Sim, t: &Track, dt: f64) -> Option<Vec<Trick>> {
        if s.tipped {
            *self = Tricks::default();
            return None;
        }
        if s.air > 0.0 {
            if self.air == 0.0 {
                self.from = s.x;
            }
            (self.air, self.flip) = (s.air, s.flip);
        } else if self.air > 0.0 {
            let done = self.done(s, t);
            if !done.is_empty() {
                // (a bounce on landing doesn't take it away again)
                let had = self.landed.take().map_or(vec![], |l| l.0);
                self.landed = Some((had.into_iter().chain(done).collect(), 0.0));
            }
            self.air = 0.0;
        }
        let [back, front] = &s.wheels;
        if back.on.is_some() && front.on.is_none() && s.vx > 30.0 {
            self.wheelie += dt;
        } else if front.on.is_some() {
            if self.wheelie > WHEELIE {
                self.landed.get_or_insert((vec![], 0.0)).0.push(Trick { name: "WHEELIE", short: "WHEELIE", times: 2 });
            }
            self.wheelie = 0.0;
        }
        if let Some(l) = &mut self.landed {
            // (on its wheels, not on its roof)
            l.1 += dt;
            if l.1 > SURE && s.grounded() && s.a.cos() > 0.5 {
                return self.landed.take().map(|l| l.0);
            }
        }
        None
    }

    fn done(&self, s: &Sim, t: &Track) -> Vec<Trick> {
        let mut all = vec![];
        // (a bit less than right round will do: it took off with its nose up)
        if self.flip > 0.8 * std::f64::consts::TAU {
            all.push(Trick { name: "BACKFLIP", short: "FLIP", times: 3 });
        }
        if self.air >= BIG {
            all.push(Trick { name: "BIG AIR", short: "AIR", times: 2 });
        }
        if over(t, self.from, s.x) {
            all.push(Trick { name: "RIVER JUMP", short: "RIVER", times: 2 });
        }
        all
    }
}

/// A jump from here to there went over a river that's there to be jumped, wheels and all, and came
/// down where it's dry.
fn over(t: &Track, from: f64, to: f64) -> bool {
    let leg = t.leg(to);
    leg.pieces.iter().filter(|p| p.kind == Kind::Leap && p.x0 < from && from < p.x1).any(|p| {
        leg.waters.iter().filter(|w| w.x0 >= p.x0 && w.x1 <= p.x1).any(|w| {
            let wet = |x: &f64| t.water(*x) > t.height(*x);
            let across = || (0..((w.x1 - w.x0) as i64)).map(|i| w.x0 + i as f64);
            match (across().find(wet), across().filter(wet).last()) {
                (Some(a), Some(b)) => from < a && to - 8.0 > b,
                _ => false,
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::cars::CARS;
    use super::super::driver::{back, gas as gas_for, past, stretch, Style};
    use super::super::sim::STEP;
    use super::super::track::{Leg, LEG};
    use super::*;

    /// Every one that pays really can be done, and by which vehicle.
    #[test]
    fn every_trick_can_be_done() {
        let mut seen: BTreeMap<&str, [u32; CARS.len()]> = BTreeMap::new();
        let jobs: Vec<(usize, u64)> = (0..CARS.len()).flat_map(|c| (0..8).map(move |s| (c, s))).collect();
        let all: Vec<(usize, Vec<&str>)> = std::thread::scope(|sc| {
            let hands: Vec<_> = jobs.chunks(4).map(|jobs| sc.spawn(move || jobs.iter().map(|&(c, seed)| {
                let mut names = vec![];
                for n in [12u32, 40] {
                    let mut t = Track::new(seed, (n..n + 3).map(|n| stretch(seed, n)).collect());
                    if n == 40 {
                        t.legs[0] = Leg::level(n);
                    }
                    let mut s = Sim::new(c, 0, n as f64 * LEG + 40.0, &t);
                    let (mut tricks, mut gas, mut tips) = (Tricks::default(), false, 0);
                    for i in 0..960 * 60 {
                        if i % 32 == 0 {
                            gas = gas_for(&s, &t, Style::Tricks);
                        }
                        s.step(&t, gas);
                        names.extend(tricks.look(&s, &t, STEP).unwrap_or_default().iter().map(|k| k.name));
                        if s.tipped {
                            tips += 1;
                            s = Sim::new(c, 0, if tips % 3 == 0 { past(&t, s.x) } else { back(&t, s.x) }, &t);
                        }
                        if s.x > t.end() - 260.0 {
                            break;
                        }
                    }
                }
                (c, names)
            }).collect::<Vec<_>>())).collect();
            hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        for (c, names) in all {
            names.iter().for_each(|n| seen.entry(n).or_default()[c] += 1);
        }
        println!("jeep, buggy, truck, motorbike: {seen:?}");
        for name in ["BACKFLIP", "BIG AIR", "RIVER JUMP", "WHEELIE"] {
            assert!(seen.contains_key(name), "nobody ever does a {name}: {seen:?}");
        }
        // (the vehicle you start with can clear a river, and the motorbike's the one for flips)
        assert!(seen["RIVER JUMP"][0] > 0 && seen["BACKFLIP"][3] > 4, "{seen:?}");
    }
}
