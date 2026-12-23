//! Plasma's world: the screen itself (or several, or a little chamber), with walls, a slingshot and a
//! portal, and the bolt that flies through it in dead straight lines. Lengths are cells, as big as
//! the pet's own pixels; y goes down.
//!
//! The bolt never steps: it's moved to the exact point where it next touches something, so it
//! can't pass through a wall at any speed. The flight, the aim tracer and the check that a level
//! can be done all use the same [`Bolt::fly`], so they can't disagree.

/// The box' picture, in cells.
pub const W: i32 = 320;
pub const H: i32 = 180;
/// inside of its frame (the score sits above it)
pub const LEFT: f64 = 5.0;
pub const RIGHT: f64 = 315.0;
pub const TOP: f64 = 19.0;
pub const FLOOR: f64 = 175.0;
/// the bolt's radius in the box, and on the screen (where it mustn't stick out over the edge)
const R_BOX: f64 = 6.0;
const R_SCREEN: f64 = 7.0;
/// the slingshot's place on a screen: this far from its side, and above the ground
const SIDE: f64 = 37.0;
pub const GROUND: f64 = 34.0;

/// Four sides that bounce.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub floor: f64,
}

impl Room {
    pub fn w(&self) -> f64 {
        self.right - self.left
    }
    pub fn h(&self) -> f64 {
        self.floor - self.top
    }
    pub fn has(&self, x: f64, y: f64) -> bool {
        x >= self.left - 0.01 && x <= self.right + 0.01 && y >= self.top - 0.01 && y <= self.floor + 0.01
    }
}

/// Where a game is played: one screen, several that touch, or the box.
#[derive(Clone, Debug, PartialEq)]
pub struct Court {
    pub boxed: bool,
    /// the slingshot stands on the right and shoots to the left
    pub flip: bool,
    /// everything together
    pub all: Room,
    /// the screens (and the ways between them); the slingshot's is the first
    pub rooms: Vec<Room>,
    /// how many of those are screens
    pub screens: usize,
    /// parts of `all` that no screen shows: solid
    pub gaps: Vec<Block>,
    /// the slingshot's place: how far from the side and from the ground there's room to pull back
    /// (in the box every level has its own)
    pub sling: (f64, f64),
    /// how big walls and portals are, so that they're the same part of any screen
    pub unit: f64,
}

impl Court {
    pub fn chamber() -> Court {
        let all = Room { left: LEFT, top: TOP, right: RIGHT, floor: FLOOR };
        Court { boxed: true, flip: false, all, rooms: vec![all], screens: 1, gaps: vec![], sling: (0.0, 0.0), unit: 1.0 }
    }

    /// Screens' usable areas in cells (the slingshot's first), and the strips a bolt can cross
    /// from one to the next.
    pub fn screens(screens: &[Room], ways: &[Room], flip: bool) -> Court {
        let rooms: Vec<Room> = screens.iter().chain(ways).copied().collect();
        let home = rooms[0];
        let all = rooms.iter().fold(home, |a, r| Room { left: a.left.min(r.left), top: a.top.min(r.top), right: a.right.max(r.right), floor: a.floor.max(r.floor) });
        let unit = (home.w() * home.h() / (384.0 * 228.0)).sqrt().clamp(0.6, 4.0);
        let sling = (if flip { home.right - SIDE } else { home.left + SIDE }, home.floor - GROUND);
        Court { boxed: false, flip, all, gaps: gaps(&rooms), screens: screens.len(), sling, unit, rooms }
    }

    /// The same, seen in a mirror.
    pub fn mirror(&self) -> Court {
        let m = self.all.left + self.all.right;
        let turn = |r: &Room| Room { left: m - r.right, right: m - r.left, ..*r };
        Court {
            flip: !self.flip,
            rooms: self.rooms.iter().map(turn).collect(),
            gaps: self.gaps.iter().map(|g| g.mirror(m)).collect(),
            sling: (m - self.sling.0, self.sling.1),
            ..self.clone()
        }
    }

    /// Its picture's size, in cells.
    pub fn size(&self) -> (i32, i32) {
        if self.boxed { (W, H) } else { ((self.all.right - 0.01).ceil() as i32, (self.all.floor - 0.01).ceil() as i32) }
    }

    pub fn r(&self) -> f64 {
        if self.boxed { R_BOX } else { R_SCREEN }
    }

    /// The screen a point is on.
    pub fn room_at(&self, x: f64, y: f64) -> Option<Room> {
        self.rooms.iter().copied().find(|r| r.has(x, y))
    }
}

/// What the rooms leave open of the rectangle around them all, as blocks.
fn gaps(rooms: &[Room]) -> Vec<Block> {
    let line = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        v
    };
    let xs = line(rooms.iter().flat_map(|r| [r.left, r.right]).collect());
    let ys = line(rooms.iter().flat_map(|r| [r.top, r.floor]).collect());
    let mut found: Vec<Room> = vec![];
    for y in ys.windows(2) {
        let mut run: Option<Room> = None;
        for x in xs.windows(2) {
            let (mx, my) = ((x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0);
            if rooms.iter().any(|r| r.has(mx, my)) {
                found.extend(run.take());
            } else {
                run.get_or_insert(Room { left: x[0], top: y[0], right: x[1], floor: y[1] }).right = x[1];
            }
        }
        found.extend(run);
    }
    // (rows that are the same width make one block)
    let mut out: Vec<Room> = vec![];
    for g in found {
        match out.iter_mut().find(|o| o.left == g.left && o.right == g.right && o.floor == g.top) {
            Some(o) => o.floor = g.floor,
            None => out.push(g),
        }
    }
    out.iter().map(|g| Block::new(Kind::Edge, &[(g.left, g.top), (g.right, g.top), (g.right, g.floor), (g.left, g.floor)])).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// bounces the bolt
    Wall,
    /// swallows it
    Void,
    /// the end of a screen where there's no other: bounces it, and there's nothing to see
    Edge,
}

/// A solid, convex shape; its corners go round so that the outside is on the left of each edge.
#[derive(Clone, Debug, PartialEq)]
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

    /// Mirrored: what was at `x` is at `m - x`.
    pub fn mirror(&self, m: f64) -> Block {
        Block::new(self.kind, &self.pts.iter().map(|p| (m - p.0, p.1)).collect::<Vec<_>>())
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
    pub room: Room,
    /// the bolt's radius
    pub r: f64,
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
    /// bounced here, off a surface facing this way, of this block (none: the edge of it all)
    Bounce { at: (f64, f64), n: (f64, f64), block: Option<usize> },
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
pub const FAR: f64 = 40_000.0;

impl Bolt {
    /// Shot from the slingshot at an angle (radians, up is positive).
    pub fn new(l: &Level, angle: f64, energy: u32) -> Bolt {
        Bolt { x: l.sling.0, y: l.sling.1, dx: angle.cos(), dy: -angle.sin(), energy, bounces: 0, done: false }
    }

    /// The next thing in its way: how far, the surface's direction, and what it is.
    fn next_hit(&self, l: &Level) -> (f64, (f64, f64), Option<usize>) {
        let (r, room) = (l.r, &l.room);
        let mut hit = (f64::MAX, (0.0, 0.0), None);
        let mut take = |t: f64, n: (f64, f64), k: Option<usize>| {
            // (touching already counts as right here)
            if t > -1e-6 && t < hit.0 {
                hit = (t.max(0.0), n, k);
            }
        };
        // the frame
        if self.dx < 0.0 {
            take((room.left + r - self.x) / self.dx, (1.0, 0.0), None);
        } else if self.dx > 0.0 {
            take((room.right - r - self.x) / self.dx, (-1.0, 0.0), None);
        }
        if self.dy < 0.0 {
            take((room.top + r - self.y) / self.dy, (0.0, 1.0), None);
        } else if self.dy > 0.0 {
            take((room.floor - r - self.y) / self.dy, (0.0, -1.0), None);
        }
        for (i, b) in l.blocks.iter().enumerate() {
            for (p, q) in b.edges() {
                // a side of it, moved out by the bolt's radius
                let (ex, ey) = (q.0 - p.0, q.1 - p.1);
                let len = ex.hypot(ey);
                let n = (ey / len, -ex / len);
                let into = self.dx * n.0 + self.dy * n.1;
                if into < 0.0 {
                    let t = (r - ((self.x - p.0) * n.0 + (self.y - p.1) * n.1)) / into;
                    let (cx, cy) = (self.x + self.dx * t, self.y + self.dy * t);
                    let along = ((cx - p.0) * ex + (cy - p.1) * ey) / (len * len);
                    if (0.0..=1.0).contains(&along) {
                        take(t, n, Some(i));
                    }
                }
                // and the corner it starts at
                let (ox, oy) = (self.x - p.0, self.y - p.1);
                let bq = ox * self.dx + oy * self.dy;
                if bq < 0.0 {
                    let disc = bq * bq - (ox * ox + oy * oy - r * r);
                    if disc >= 0.0 {
                        let t = -bq - disc.sqrt();
                        let (cx, cy) = (ox + self.dx * t, oy + self.dy * t);
                        take(t, (cx / r, cy / r), Some(i));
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
        let (t, n, block) = self.next_hit(l);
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
        let at = (self.x - n.0 * l.r, self.y - n.1 * l.r);
        let void = block.is_some_and(|i| l.blocks[i].kind == Kind::Void);
        if void || self.energy == 0 {
            self.done = true;
            return (t, Some(Ev::Fizzle { at, n, void }));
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
        (t, Some(Ev::Bounce { at, n, block }))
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
    use super::super::levels;
    use super::super::place::screens_for_tests;
    use super::*;
    use blip_core::Rng;

    const R: f64 = R_BOX;

    fn empty(sling: (f64, f64), portal: (f64, f64)) -> Level {
        Level { room: Court::chamber().all, r: R, sling, portal, portal_r: 10.0, blocks: vec![], energy: 5 }
    }

    /// Levels of the box, of a few screens, and of screens side by side.
    fn some_levels(ns: &[u32]) -> Vec<(String, Level)> {
        let mut courts = vec![("the box".to_string(), Court::chamber())];
        courts.extend(screens_for_tests());
        courts.iter().flat_map(|(name, c)| ns.iter().map(move |n| (format!("level {n} of {name}"), levels::level(*n, c)))).collect()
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
        for (name, l) in some_levels(&[1, 3, 6, 7, 10, 12, 17, 23]) {
            let (r, room) = (l.r, l.room);
            for _ in 0..30 {
                let a = rng.range(0.0, std::f64::consts::TAU);
                let mut b = Bolt::new(&l, a, 12);
                while !b.done {
                    let from = (b.x, b.y);
                    // (a step like a very slow computer's: right across the screen)
                    let (d, _) = b.fly(&l, 500.0);
                    let steps = (d / 0.5).ceil().max(1.0);
                    for i in 0..=steps as i32 {
                        let k = i as f64 / steps;
                        let (x, y) = (from.0 + (b.x - from.0) * k, from.1 + (b.y - from.1) * k);
                        assert!(x >= room.left + r - 1e-6 && x <= room.right - r + 1e-6 && y >= room.top + r - 1e-6 && y <= room.floor - r + 1e-6, "{name}, angle {a}: out at {x},{y}");
                        for block in &l.blocks {
                            assert!(block.distance(x, y) >= r - 1e-6, "{name}, angle {a}: {:.4} from a wall at {x},{y}", block.distance(x, y));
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
        for (n, l) in some_levels(&[1, 5, 7, 10, 14, 19, 25]) {
            for _ in 0..12 {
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
                assert_eq!((turns.len(), b.bounces, went_in), (said.pts.len(), said.bounces, said.went_in), "{n}, angle {a}");
                for (p, q) in turns.iter().zip(&said.pts) {
                    assert!((p.0 - q.0).hypot(p.1 - q.1) < 1e-5, "{n}, angle {a}: {p:?} and {q:?}");
                }
            }
        }
    }

    fn screen(left: f64, top: f64, right: f64, floor: f64) -> Room {
        Room { left, top, right, floor }
    }

    #[test]
    fn what_no_screen_shows_is_solid() {
        // one screen: nothing but its edges
        assert!(Court::screens(&[screen(0.0, 0.0, 384.0, 228.0)], &[], false).gaps.is_empty());
        // a smaller one next to it, lower down: solid above it and below it
        let c = Court::screens(&[screen(0.0, 0.0, 384.0, 228.0), screen(384.0, 60.0, 640.0, 200.0)], &[], false);
        assert_eq!((c.gaps.len(), c.all), (2, screen(0.0, 0.0, 640.0, 228.0)));
        let area: f64 = c.gaps.iter().map(|g| (g.pts[2].0 - g.pts[0].0).abs() * (g.pts[2].1 - g.pts[0].1).abs()).sum();
        assert!((area - 256.0 * (60.0 + 28.0)).abs() < 1e-6);
        let mut l = empty((100.0, 100.0), (600.0, 100.0));
        (l.room, l.r, l.blocks) = (c.all, c.r(), c.gaps.clone());
        // level with it: across to the other screen, into the portal
        assert!(trace(&l, 0.0, 0).went_in);
        // higher up: the first screen simply ends there
        l.sling = (100.0, 30.0);
        let mut b = Bolt::new(&l, 0.0, 1);
        assert!(matches!(b.fly(&l, FAR).1, Some(Ev::Bounce { block: Some(_), .. })) && (b.x - (384.0 - c.r())).abs() < 1e-9, "{b:?}");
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
