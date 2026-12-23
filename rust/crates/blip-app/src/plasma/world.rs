//! Plasma's world: a chamber with walls, a slingshot and a portal, and the bolt that flies through
//! it in dead straight lines. Lengths are cells (the chamber is [`W`] x [`H`] of them), y down.
//!
//! The bolt never steps: it's moved to the exact point where it next touches something, so it
//! can't pass through a wall at any speed. The flight, the aim tracer and the check that a level
//! can be done all use the same [`Bolt::fly`], so they can't disagree.

pub const W: i32 = 320;
pub const H: i32 = 180;
/// inside of the chamber's frame (the score sits above it)
pub const LEFT: f64 = 5.0;
pub const RIGHT: f64 = 315.0;
pub const TOP: f64 = 19.0;
pub const FLOOR: f64 = 175.0;
/// the bolt's radius
pub const R: f64 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// bounces the bolt
    Wall,
    /// swallows it
    Void,
}

/// A solid, convex shape; its corners go round so that the outside is on the left of each edge.
#[derive(Clone, Debug)]
pub struct Block {
    pub kind: Kind,
    pub pts: Vec<(f64, f64)>,
}

impl Block {
    pub fn new(kind: Kind, pts: &[(f64, f64)]) -> Block {
        let mut pts = pts.to_vec();
        let area: f64 = (0..pts.len()).map(|i| pts[i].0 * pts[(i + 1) % pts.len()].1 - pts[(i + 1) % pts.len()].0 * pts[i].1).sum();
        if area < 0.0 {
            pts.reverse();
        }
        Block { kind, pts }
    }

    /// Distance from a point to the shape (0 inside).
    pub fn distance(&self, x: f64, y: f64) -> f64 {
        let (mut inside, mut best) = (true, f64::MAX);
        for (a, b) in self.edges() {
            let (ex, ey) = (b.0 - a.0, b.1 - a.1);
            let k = (((x - a.0) * ex + (y - a.1) * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
            best = best.min((x - a.0 - ex * k).hypot(y - a.1 - ey * k));
            if (x - a.0) * ey - (y - a.1) * ex > 0.0 {
                inside = false;
            }
        }
        if inside { 0.0 } else { best }
    }

    pub fn edges(&self) -> impl Iterator<Item = ((f64, f64), (f64, f64))> + '_ {
        (0..self.pts.len()).map(|i| (self.pts[i], self.pts[(i + 1) % self.pts.len()]))
    }
}

#[derive(Clone, Debug)]
pub struct Level {
    /// where the bolt leaves the slingshot
    pub sling: (f64, f64),
    pub portal: (f64, f64),
    /// how close its middle must get to be swallowed
    pub portal_r: f64,
    pub blocks: Vec<Block>,
    /// bounces a fully charged bolt has energy for
    pub energy: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ev {
    /// bounced here, off a surface facing this way
    Bounce { at: (f64, f64), n: (f64, f64) },
    /// into the portal
    In,
    /// out of energy at this wall, or swallowed by a void
    Fizzle { at: (f64, f64), n: (f64, f64), void: bool },
}

#[derive(Clone, Copy, Debug)]
pub struct Bolt {
    pub x: f64,
    pub y: f64,
    /// which way it's going (a unit vector)
    pub dx: f64,
    pub dy: f64,
    /// bounces it still has energy for, and how many it has made
    pub energy: u32,
    pub bounces: u32,
    pub done: bool,
}

/// How far a bolt may fly in all: a guard, not something a player meets.
pub const FAR: f64 = 4000.0;

impl Bolt {
    /// Shot from the slingshot at an angle (radians, up is positive).
    pub fn new(l: &Level, angle: f64, energy: u32) -> Bolt {
        Bolt { x: l.sling.0, y: l.sling.1, dx: angle.cos(), dy: -angle.sin(), energy, bounces: 0, done: false }
    }

    /// The next thing in its way: how far, the surface's direction, and what it is.
    fn next_hit(&self, l: &Level) -> (f64, (f64, f64), Kind) {
        let mut hit = (f64::MAX, (0.0, 0.0), Kind::Wall);
        let mut take = |t: f64, n: (f64, f64), k: Kind| {
            // (touching already counts as right here)
            if t > -1e-6 && t < hit.0 {
                hit = (t.max(0.0), n, k);
            }
        };
        // the frame
        if self.dx < 0.0 {
            take((LEFT + R - self.x) / self.dx, (1.0, 0.0), Kind::Wall);
        } else if self.dx > 0.0 {
            take((RIGHT - R - self.x) / self.dx, (-1.0, 0.0), Kind::Wall);
        }
        if self.dy < 0.0 {
            take((TOP + R - self.y) / self.dy, (0.0, 1.0), Kind::Wall);
        } else if self.dy > 0.0 {
            take((FLOOR - R - self.y) / self.dy, (0.0, -1.0), Kind::Wall);
        }
        for b in &l.blocks {
            for (p, q) in b.edges() {
                // a side of it, moved out by the bolt's radius
                let (ex, ey) = (q.0 - p.0, q.1 - p.1);
                let len = ex.hypot(ey);
                let n = (ey / len, -ex / len);
                let into = self.dx * n.0 + self.dy * n.1;
                if into < 0.0 {
                    let t = (R - ((self.x - p.0) * n.0 + (self.y - p.1) * n.1)) / into;
                    let (cx, cy) = (self.x + self.dx * t, self.y + self.dy * t);
                    let along = ((cx - p.0) * ex + (cy - p.1) * ey) / (len * len);
                    if (0.0..=1.0).contains(&along) {
                        take(t, n, b.kind);
                    }
                }
                // and the corner it starts at
                let (ox, oy) = (self.x - p.0, self.y - p.1);
                let bq = ox * self.dx + oy * self.dy;
                if bq < 0.0 {
                    let disc = bq * bq - (ox * ox + oy * oy - R * R);
                    if disc >= 0.0 {
                        let t = -bq - disc.sqrt();
                        let (cx, cy) = (ox + self.dx * t, oy + self.dy * t);
                        take(t, (cx / R, cy / R), b.kind);
                    }
                }
            }
        }
        hit
    }

    /// Fly up to `far` cells, stopping where something happens. How far it got, and what happened.
    pub fn fly(&mut self, l: &Level, far: f64) -> (f64, Option<Ev>) {
        if self.done || far <= 0.0 {
            return (0.0, None);
        }
        let (t, n, kind) = self.next_hit(l);
        // the portal, if it comes before the next wall
        let (ox, oy) = (self.x - l.portal.0, self.y - l.portal.1);
        let b = ox * self.dx + oy * self.dy;
        let disc = b * b - (ox * ox + oy * oy - l.portal_r * l.portal_r);
        if b < 0.0 && disc >= 0.0 {
            let to = (-b - disc.sqrt()).max(0.0);
            if to <= t && to <= far {
                self.go(to);
                self.done = true;
                return (to, Some(Ev::In));
            }
        }
        if t > far {
            self.go(far);
            return (far, None);
        }
        self.go(t);
        let at = (self.x - n.0 * R, self.y - n.1 * R);
        if kind == Kind::Void || self.energy == 0 {
            self.done = true;
            return (t, Some(Ev::Fizzle { at, n, void: kind == Kind::Void }));
        }
        self.energy -= 1;
        self.bounces += 1;
        let into = self.dx * n.0 + self.dy * n.1;
        self.dx -= 2.0 * into * n.0;
        self.dy -= 2.0 * into * n.1;
        // (kept a unit vector, however many bounces)
        let len = self.dx.hypot(self.dy);
        self.dx /= len;
        self.dy /= len;
        (t, Some(Ev::Bounce { at, n }))
    }

    fn go(&mut self, d: f64) {
        self.x += self.dx * d;
        self.y += self.dy * d;
    }
}

/// A whole shot: every point where it turned, start and end included, and whether it went in.
#[derive(Clone, Debug)]
pub struct Path {
    pub pts: Vec<(f64, f64)>,
    pub length: f64,
    pub bounces: u32,
    pub went_in: bool,
}

pub fn trace(l: &Level, angle: f64, energy: u32) -> Path {
    let mut b = Bolt::new(l, angle, energy);
    let mut p = Path { pts: vec![(b.x, b.y)], length: 0.0, bounces: 0, went_in: false };
    while !b.done && p.length < FAR {
        let (d, e) = b.fly(l, FAR - p.length);
        p.length += d;
        p.pts.push((b.x, b.y));
        p.went_in = e == Some(Ev::In);
    }
    p.bounces = b.bounces;
    p
}

/// A way to do a level: aim here, with this much room for error.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    /// degrees, up is positive
    pub angle: f64,
    /// how wide the run of angles around it that also work is, in degrees
    pub room: f64,
    pub bounces: u32,
}

/// Every way to get into the portal with a fully charged shot, by trying angles `step` degrees
/// apart all the way round.
pub fn solve(l: &Level, step: f64) -> Vec<Way> {
    let n = (360.0 / step).round() as usize;
    let hit: Vec<Option<u32>> = (0..n)
        .map(|i| {
            let mut b = Bolt::new(l, (i as f64 * step).to_radians(), l.energy);
            loop {
                match b.fly(l, FAR) {
                    (_, Some(Ev::Bounce { .. })) => {}
                    (_, e) => return (e == Some(Ev::In)).then_some(b.bounces),
                }
            }
        })
        .collect();
    let Some(start) = (0..n).find(|i| hit[*i].is_none()) else {
        return vec![Way { angle: 0.0, room: 360.0, bounces: 0 }];
    };
    let mut ways: Vec<Way> = vec![];
    let mut run = 0;
    for k in 1..=n {
        let i = (start + k) % n;
        let before = hit[(i + n - 1) % n];
        if hit[i] == before && hit[i].is_some() {
            run += 1;
            continue;
        }
        if let Some(bounces) = before {
            let mid = (start + k - 1) as f64 - (run as f64 - 1.0) / 2.0;
            ways.push(Way { angle: (mid * step) % 360.0, room: run as f64 * step, bounces });
        }
        run = hit[i].is_some() as usize;
    }
    ways
}

/// Bounces a shot has energy for: a full charge has all of the level's, a part of one fewer.
pub fn charged(charge: f64, energy: u32) -> u32 {
    (charge.clamp(0.0, 1.0) * energy as f64 + 1e-6) as u32
}

#[cfg(test)]
mod tests {
    use super::super::levels::level;
    use super::*;
    use blip_core::Rng;

    fn empty(sling: (f64, f64), portal: (f64, f64)) -> Level {
        Level { sling, portal, portal_r: 10.0, blocks: vec![], energy: 5 }
    }

    fn wall(x0: f64, y0: f64, x1: f64, y1: f64) -> Block {
        Block::new(Kind::Wall, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    }

    #[test]
    fn it_bounces_like_light_off_a_mirror() {
        let l = empty((100.0, 100.0), (300.0, 30.0));
        // off the ceiling: sideways goes on, up becomes down
        let mut b = Bolt::new(&l, 60f64.to_radians(), 3);
        let (dx, dy) = (b.dx, b.dy);
        let (_, e) = b.fly(&l, FAR);
        assert!(matches!(e, Some(Ev::Bounce { n: (_, ny), .. }) if ny == 1.0), "{e:?}");
        assert!((b.dx - dx).abs() < 1e-12 && (b.dy + dy).abs() < 1e-12);
        assert!((b.y - (TOP + R)).abs() < 1e-9, "its edge touches the ceiling, not its middle");
        // off a slope of 45 degrees: from going right to going up
        let mut l = l;
        l.blocks.push(Block::new(Kind::Wall, &[(260.0, FLOOR), (260.0 + 60.0, FLOOR), (260.0 + 60.0, FLOOR - 60.0)]));
        l.sling = (100.0, 150.0);
        let mut b = Bolt::new(&l, 0.0, 3);
        b.fly(&l, FAR);
        assert!(b.dx.abs() < 1e-9 && (b.dy + 1.0).abs() < 1e-9, "{b:?}");
    }

    /// The one that matters: at no speed does it get into or through anything.
    #[test]
    fn it_never_gets_inside_a_wall() {
        let mut rng = Rng::seeded(11);
        for n in 1..=30 {
            let l = level(n);
            for _ in 0..60 {
                let a = rng.range(0.0, std::f64::consts::TAU);
                let mut b = Bolt::new(&l, a, 12);
                while !b.done {
                    let from = (b.x, b.y);
                    // (a step like a very slow computer's: right across the chamber)
                    let (d, _) = b.fly(&l, 500.0);
                    let steps = (d / 0.5).ceil().max(1.0);
                    for i in 0..=steps as i32 {
                        let k = i as f64 / steps;
                        let (x, y) = (from.0 + (b.x - from.0) * k, from.1 + (b.y - from.1) * k);
                        assert!(x >= LEFT + R - 1e-6 && x <= RIGHT - R + 1e-6 && y >= TOP + R - 1e-6 && y <= FLOOR - R + 1e-6, "level {n}, angle {a}: out at {x},{y}");
                        for block in &l.blocks {
                            assert!(block.distance(x, y) >= R - 1e-6, "level {n}, angle {a}: {:.4} from a wall at {x},{y}", block.distance(x, y));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_wall_as_thin_as_paper_stops_it_at_any_speed() {
        let mut l = empty((50.0, 100.0), (250.0, 100.0));
        l.blocks.push(wall(150.0, TOP, 150.01, FLOOR));
        let mut b = Bolt::new(&l, 0.0, 1);
        let (_, e) = b.fly(&l, 1e12);
        assert!(matches!(e, Some(Ev::Bounce { .. })) && b.x < 150.0 && b.dx < 0.0, "{e:?} {b:?}");
    }

    /// However many pictures a second: same bounces, same end, and what the aim tracer said.
    #[test]
    fn slow_and_fast_computers_play_the_same_shot() {
        let mut rng = Rng::seeded(5);
        for n in [1, 5, 7, 10, 14, 19, 25] {
            let l = level(n);
            for _ in 0..25 {
                let a = rng.range(0.0, std::f64::consts::TAU);
                let said = trace(&l, a, l.energy);
                let mut b = Bolt::new(&l, a, l.energy);
                let (mut turns, mut went_in) = (vec![(b.x, b.y)], false);
                while !b.done {
                    let (_, e) = b.fly(&l, rng.range(0.05, 9.0));
                    if let Some(e) = e {
                        turns.push((b.x, b.y));
                        went_in |= e == Ev::In;
                    }
                }
                assert_eq!((turns.len(), b.bounces, went_in), (said.pts.len(), said.bounces, said.went_in), "level {n}, angle {a}");
                for (p, q) in turns.iter().zip(&said.pts) {
                    assert!((p.0 - q.0).hypot(p.1 - q.1) < 1e-5, "level {n}, angle {a}: {p:?} and {q:?}");
                }
            }
        }
    }

    #[test]
    fn a_corner_sends_it_back_the_way_it_was_hit() {
        let mut l = empty((50.0, 100.0), (300.0, 160.0));
        // a diamond's point, dead on
        l.blocks.push(Block::new(Kind::Wall, &[(150.0, 100.0), (170.0, 80.0), (190.0, 100.0), (170.0, 120.0)]));
        let mut b = Bolt::new(&l, 0.0, 1);
        b.fly(&l, FAR);
        assert!((b.x - (150.0 - R)).abs() < 1e-9 && (b.dx + 1.0).abs() < 1e-9 && b.dy.abs() < 1e-9, "{b:?}");
        // a little high: up and away
        l.sling.1 = 97.0;
        let mut b = Bolt::new(&l, 0.0, 1);
        b.fly(&l, FAR);
        assert!(b.dy < -0.5, "{b:?}");
    }

    #[test]
    fn voids_swallow_it_and_energy_runs_out() {
        let mut l = empty((50.0, 100.0), (250.0, 40.0));
        l.blocks.push(Block { kind: Kind::Void, ..wall(RIGHT - 7.0, 60.0, RIGHT, 140.0) });
        let mut b = Bolt::new(&l, 0.0, 9);
        assert!(matches!(b.fly(&l, FAR).1, Some(Ev::Fizzle { void: true, .. })));
        assert!(b.done && b.fly(&l, FAR) == (0.0, None), "and that's that");
        // straight up and down: as many bounces as it has energy for, then it's out
        let t = trace(&l, std::f64::consts::FRAC_PI_2, 3);
        assert_eq!((t.bounces, t.went_in, t.pts.len()), (3, false, 5));
    }

    #[test]
    fn the_portal_takes_it_only_when_nothing_is_in_the_way() {
        let mut l = empty((50.0, 100.0), (250.0, 100.0));
        let t = trace(&l, 0.0, 0);
        assert!(t.went_in && (t.length - 190.0).abs() < 1e-9, "{t:?}");
        l.blocks.push(wall(150.0, 60.0, 160.0, 140.0));
        assert!(!trace(&l, 0.0, 0).went_in);
    }

    #[test]
    fn a_shot_let_go_early_has_fewer_bounces_in_it() {
        assert_eq!([0.0, 0.32, 0.34, 0.67, 0.99, 1.0, 7.0].map(|c| charged(c, 3)), [0, 0, 1, 2, 2, 3, 3]);
        assert!((1..9).all(|e| charged(1.0, e) == e && charged(0.999, e) == e - 1));
    }

    #[test]
    fn the_solver_finds_the_ways_in_and_how_much_room_they_leave() {
        // straight ahead, 200 cells off, 10 across: asin(10/200) to each side
        let l = Level { energy: 0, ..empty((50.0, 100.0), (250.0, 100.0)) };
        let w = solve(&l, 0.1);
        assert_eq!(w.len(), 1, "{w:?}");
        let a = if w[0].angle > 180.0 { w[0].angle - 360.0 } else { w[0].angle };
        assert!(a.abs() < 0.06 && (w[0].room - 5.73).abs() < 0.15 && w[0].bounces == 0, "{w:?}");
    }
}
