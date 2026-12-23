//! What pays: a great jump, a turn right over, a river cleared, a long wheelie. It counts once the
//! vehicle has landed and stays on its wheels.

use blip_core::games::Trick;

use super::sim::Sim;
use super::track::{Kind, Track};

/// so long in the air is a big jump
pub const BIG: f64 = 0.8;
/// it has to stay up this long after landing
const SURE: f64 = 0.22;
const WHEELIE: f64 = 1.5;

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
        let turns = (self.flip.abs() / std::f64::consts::TAU + 0.2) as u32;
        match (turns, self.flip > 0.0) {
            (0, _) => {}
            (1, true) => all.push(Trick { name: "BACKFLIP", short: "FLIP", times: 3 }),
            (1, false) => all.push(Trick { name: "FRONT FLIP", short: "FLIP", times: 4 }),
            _ => all.push(Trick { name: "DOUBLE FLIP", short: "DOUBLE", times: 5 }),
        }
        if self.air >= BIG {
            all.push(Trick { name: "BIG AIR", short: "AIR", times: 2 });
        }
        let leg = t.leg(s.x);
        let over = leg.pieces.iter().filter(|p| p.kind == Kind::Leap && p.x0 < self.from && p.x1 > s.x - 40.0).any(|p| leg.waters.iter().any(|w| w.x0 >= p.x0 && w.x1 <= p.x1 && self.from < w.x0 + 8.0 && s.x > w.x1 - 6.0));
        if over {
            all.push(Trick { name: "RIVER JUMP", short: "RIVER", times: 2 });
        }
        all
    }
}
