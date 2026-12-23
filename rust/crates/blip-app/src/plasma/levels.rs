//! Plasma's levels: the first ones made by hand, one idea at a time, then made up as you go, each
//! from its own number (level 23 is always the same one) and harder as they rise.
//!
//! On the desktop a level is laid out for the screen it's played on: the ones made by hand are
//! stretched to fit and nudged until they work there, the others are made up for it. The box has
//! its own. Every one, by hand or made up, is checked here with the solver before it's played.

use blip_core::games::Trick;
use blip_core::Rng;

use super::world::{solve, Block, Court, Kind, Level, Room, Way, FLOOR, LEFT, RIGHT, TOP};

fn wall(x0: f64, y0: f64, x1: f64, y1: f64) -> Block {
    Block::new(Kind::Wall, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

fn void(x0: f64, y0: f64, x1: f64, y1: f64) -> Block {
    Block { kind: Kind::Void, ..wall(x0, y0, x1, y1) }
}

fn shape(pts: &[(f64, f64)]) -> Block {
    Block::new(Kind::Wall, pts)
}

/// Levels made by hand. After these they're made up.
pub const BY_HAND: u32 = 10;
/// From here on a level counts as hard, and then as very hard.
pub const HARD: u32 = 11;
pub const EXPERT: u32 = 21;

fn by_hand(n: u32) -> Level {
    let c = Court::chamber();
    let l = |sling, portal, portal_r, energy, blocks| Level { room: c.all, r: c.r(), sling, portal, portal_r, energy, blocks };
    let (f, t) = (FLOOR, TOP);
    match n {
        // one bounce: over the wall, off the ceiling
        1 => l((45.0, 115.0), (255.0, 115.0), 15.0, 2, vec![wall(148.0, 65.0, 162.0, f)]),
        // one bounce: under the wall, up off the floor
        2 => l((45.0, 115.0), (250.0, 60.0), 14.0, 2, vec![wall(175.0, t, 187.0, 92.0), wall(212.0, 113.0, 260.0, 125.0)]),
        // a slanted corner turns it up to the portal
        3 => l((45.0, 130.0), (285.0, 45.0), 14.0, 2, vec![shape(&[(RIGHT, 125.0), (RIGHT, f), (265.0, f)]), wall(150.0, t, 165.0, 105.0), wall(165.0, 75.0, 255.0, 87.0)]),
        // two bounces: over one wall, under the next
        4 => l((45.0, 55.0), (265.0, 145.0), 13.0, 3, vec![wall(105.0, 77.0, 120.0, f), wall(210.0, t, 225.0, 122.0)]),
        // a pillar right in the way, and a shield
        5 => l((45.0, 85.0), (275.0, 90.0), 13.0, 3, vec![wall(142.0, 55.0, 198.0, 160.0), wall(245.0, 70.0, 255.0, 105.0)]),
        // the first void: over it, not into it
        6 => l((45.0, 120.0), (290.0, 145.0), 13.0, 3, vec![wall(130.0, 70.0, 145.0, f), void(145.0, 165.0, 222.0, f), wall(220.0, t, 232.0, 100.0)]),
        // round a diamond
        7 => l((45.0, 140.0), (280.0, 65.0), 12.0, 3, vec![shape(&[(157.0, 50.0), (197.0, 92.0), (157.0, 134.0), (115.0, 92.0)]), wall(235.0, t, 245.0, 60.0)]),
        // down the well
        8 => l((45.0, 55.0), (150.0, 150.0), 12.0, 3, vec![wall(105.0, 87.0, 117.0, f), wall(178.0, 100.0, 190.0, f), wall(110.0, t, 122.0, 45.0)]),
        // two rooms and a doorway
        9 => l((45.0, 135.0), (275.0, 40.0), 12.0, 4, vec![wall(135.0, t, 147.0, 100.0), wall(155.0, 127.0, 167.0, f), void(220.0, 75.0, 290.0, 83.0)]),
        // everything at once
        _ => l((45.0, 130.0), (290.0, 105.0), 12.0, 4, vec![
            wall(120.0, 100.0, 132.0, f),
            wall(175.0, t, 187.0, 97.0),
            wall(235.0, 62.0, 247.0, 122.0),
            shape(&[(LEFT, t), (35.0, t), (LEFT, 59.0)]),
            void(187.0, t, 242.0, 27.0),
        ]),
    }
}

/// What a level has to be, by its number.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// fewest bounces that get it in
    pub bounces: u32,
    /// the easiest way must have this much room (degrees)
    pub room: f64,
    /// and all the ways together at most this much: a shot in the dark shouldn't do it
    pub luck: f64,
}

pub fn plan(n: u32) -> Plan {
    let p = |bounces, room, luck| Plan { bounces, room, luck };
    match n {
        // (the ones made by hand)
        0..=3 => p(1, 4.0, 45.0),
        4..=5 => p(2, 3.0, 40.0),
        6..=8 => p(2, 2.4, 36.0),
        9 => p(2, 2.0, 32.0),
        10 => p(3, 1.8, 32.0),
        // (and the made-up ones)
        11..=15 => p(2, 2.0, 32.0),
        16..=20 => p(2 + n % 2, 1.7, 28.0),
        _ => p(2 + (n % 3 != 0) as u32, 1.4, 24.0),
    }
}

/// The ways worth showing: narrower ones are flukes nobody could aim for.
const FLUKE: f64 = 0.35;

/// Is this level right for its number? The easiest way in, if so.
pub fn check(l: &Level, p: &Plan, step: f64) -> Option<Way> {
    let ways = solve(l, step);
    if ways.iter().any(|w| w.bounces == 0) {
        return None; // never straight in, not even through a crack
    }
    let real = || ways.iter().filter(|w| w.room >= FLUKE.max(step * 1.5));
    if real().map(|w| w.bounces).min()? < p.bounces || ways.iter().map(|w| w.room).sum::<f64>() > p.luck {
        return None;
    }
    let best = real().filter(|w| w.bounces == p.bounces).max_by(|a, b| a.room.total_cmp(&b.room))?;
    (best.room >= p.room).then_some(*best)
}

/// Make up a level. Tries ideas until one passes [`check`].
fn made_up(n: u32, c: &Court) -> Level {
    let mut rng = Rng::seeded(0x51ed_270b_u64.wrapping_mul(n as u64 + 77) ^ 0x9e37_79b9_7f4a_7c15);
    for _ in 0..20 {
        rng.f(); // (so neighbouring numbers don't start alike)
    }
    let mut p = plan(n);
    for tries in 1..4000 {
        if tries % 400 == 0 {
            // hardly ever: ask for a little less
            p.room *= 0.85;
            p.luck *= 1.15;
        }
        let l = if c.boxed { idea(n, &mut rng, p.bounces, c) } else {
            // with several screens the portal's on another one, three levels out of four
            idea_on(n, &mut rng, p.bounces, c, n % 4 != 0 && tries < 2000)
        };
        if check(&l, &p, 0.5).is_some() && check(&l, &p, 0.1).is_some() {
            return l;
        }
    }
    if c.boxed {
        return by_hand(BY_HAND);
    }
    // (a screen nobody has: nothing in the way, so there is one)
    let home = c.rooms[0];
    Level { room: c.all, r: c.r(), sling: c.sling, portal: (home.right - 40.0, home.top + 40.0), portal_r: 15.0, energy: 3, blocks: c.gaps.clone() }
}

/// Some shapes thrown together: slabs from the floor or ceiling, shelves, slanted corners,
/// diamonds and voids, never too tight to get past and never on top of the slingshot or portal.
fn idea(n: u32, rng: &mut Rng, bounces: u32, c: &Court) -> Level {
    let snap = |v: f64| (v / 5.0).round() * 5.0;
    let portal_r = (13.0 - (n as f64 - 10.0) * 0.15).clamp(10.0, 13.0);
    let sling = (snap(rng.range(38.0, 60.0)), snap(rng.range(60.0, 142.0)));
    let portal = (snap(rng.range(150.0, RIGHT - 25.0)), snap(rng.range(TOP + 20.0, FLOOR - 20.0)));
    let mut l = Level { room: c.all, r: c.r(), sling, portal, portal_r, energy: bounces + 1 + (n >= 16) as u32, blocks: vec![] };
    let want = 3 + (rng.f() * 3.0) as usize + (n >= 16) as usize;
    let mut voids = 0;
    for _ in 0..60 {
        if l.blocks.len() >= want {
            break;
        }
        let x = snap(rng.range(95.0, RIGHT - 30.0));
        let y = snap(rng.range(TOP + 25.0, FLOOR - 25.0));
        let b = match (rng.f() * 9.0) as u32 {
            0 | 1 => wall(x, FLOOR - snap(rng.range(45.0, 105.0)), x + 12.0, FLOOR),
            2 | 3 => wall(x, TOP, x + 12.0, TOP + snap(rng.range(45.0, 105.0))),
            4 => wall(x, y, x + snap(rng.range(35.0, 70.0)), y + 10.0),
            5 => {
                let s = snap(rng.range(18.0, 28.0));
                shape(&[(x, y - s), (x + s, y), (x, y + s), (x - s, y)])
            }
            6 => {
                let (s, up) = (snap(rng.range(30.0, 55.0)), rng.f() < 0.5);
                let (cx, side) = if rng.f() < 0.75 { (RIGHT, -1.0) } else { (LEFT, 1.0) };
                let (cy, v) = if up { (TOP, 1.0) } else { (FLOOR, -1.0) };
                shape(&[(cx, cy), (cx + side * s, cy), (cx, cy + v * s)])
            }
            7 => {
                // a ramp on the floor or the ceiling
                let (s, h) = (snap(rng.range(20.0, 35.0)), snap(rng.range(15.0, 35.0)));
                let (cy, v) = if rng.f() < 0.5 { (TOP, 1.0) } else { (FLOOR, -1.0) };
                shape(&[(x - s, cy), (x + s, cy), (x, cy + v * h)])
            }
            _ => {
                if voids > (n >= 16) as u32 {
                    continue;
                }
                voids += 1;
                let len = snap(rng.range(35.0, 70.0));
                match (rng.f() * 3.0) as u32 {
                    0 => void(x, FLOOR - 7.0, (x + len).min(RIGHT), FLOOR),
                    1 => void(x, TOP, (x + len).min(RIGHT), TOP + 7.0),
                    _ => void(RIGHT - 7.0, y - len / 2.0, RIGHT, y + len / 2.0),
                }
            }
        };
        if fits(&l, &b, 7.0) {
            l.blocks.push(b);
        }
    }
    l
}

/// Room to pull the slingshot, room around the portal, and gaps a bolt can get through (or none).
fn fits(l: &Level, b: &Block, more: f64) -> bool {
    let (gap, r) = (2.0 * l.r + more, &l.room);
    // (a void lies flat against the frame: nothing has to fit behind it)
    let frame = |v: f64, edge: f64| b.kind == Kind::Void || (v - edge).abs() < 0.5 || (v - edge).abs() >= gap;
    b.pts.iter().all(|p| r.has(p.0, p.1) && frame(p.0, r.left) && frame(p.0, r.right) && frame(p.1, r.top) && frame(p.1, r.floor)) && apart(l, b, gap)
}

fn apart(l: &Level, b: &Block, gap: f64) -> bool {
    b.distance(l.sling.0, l.sling.1) >= 34.0
        && b.distance(l.portal.0, l.portal.1) >= l.portal_r + 7.0
        && l.blocks.iter().filter(|o| o.kind != Kind::Edge).all(|o| {
            b.pts.iter().all(|p| o.distance(p.0, p.1) >= gap) && o.pts.iter().all(|p| b.distance(p.0, p.1) >= gap) && !cross(o, b)
        })
}

/// Two shapes going right through each other.
fn cross(a: &Block, b: &Block) -> bool {
    let side = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    a.edges().any(|(p, q)| b.edges().any(|(r, s)| side(p, q, r) * side(p, q, s) < 0.0 && side(r, s, p) * side(r, s, q) < 0.0))
}

// ---------------------------------------------------------------- on the desktop
/// The size the levels below are drawn for (a full HD screen with a pet of the usual size), and
/// the slingshot's place on it.
const WIDE: f64 = 384.0;
const HIGH: f64 = 228.0;
const FROM: f64 = 37.0;
/// nothing stands on the ground nearer to the slingshot than this: the score is there
const NEAR: f64 = 74.0;

/// (portal, its radius, energy, blocks)
type Drawn = ((f64, f64), f64, u32, Vec<Block>);

fn drawn(n: u32) -> Drawn {
    let (f, w) = (HIGH, WIDE);
    match n {
        // one bounce: over the wall, off the top of the screen
        1 => ((322.0, 165.0), 18.0, 2, vec![wall(178.0, 78.0, 192.0, f)]),
        // one bounce: under the wall, back up off the side
        2 => ((240.0, 52.0), 17.0, 2, vec![wall(120.0, 0.0, 133.0, 138.0)]),
        // a slanted corner turns it up to the portal
        3 => ((338.0, 45.0), 17.0, 2, vec![shape(&[(w, 158.0), (w, f), (314.0, f)]), wall(166.0, 0.0, 181.0, 130.0), wall(181.0, 92.0, 300.0, 104.0)]),
        // two bounces: over one wall, under the next
        4 => ((332.0, 146.0), 15.0, 3, vec![wall(125.0, 96.0, 139.0, f), wall(257.0, 0.0, 271.0, 140.0)]),
        // a pillar right in the way, and a shield
        5 => ((325.0, 105.0), 15.0, 3, vec![wall(165.0, 58.0, 228.0, 178.0), wall(286.0, 78.0, 297.0, 134.0)]),
        // the first void: over it, not into it
        6 => ((345.0, 186.0), 15.0, 3, vec![wall(130.0, 104.0, 145.0, f), void(145.0, 220.0, 262.0, f), wall(266.0, 0.0, 279.0, 132.0)]),
        // round a diamond
        7 => ((338.0, 66.0), 14.0, 3, vec![shape(&[(200.0, 60.0), (252.0, 112.0), (200.0, 164.0), (148.0, 112.0)]), wall(290.0, 0.0, 302.0, 62.0)]),
        // down the well
        8 => ((214.0, 194.0), 14.0, 3, vec![wall(163.0, 118.0, 176.0, f), wall(252.0, 122.0, 265.0, f), wall(172.0, 0.0, 185.0, 52.0)]),
        // two rooms and a doorway
        9 => ((338.0, 48.0), 14.0, 4, vec![wall(166.0, 0.0, 180.0, 122.0), wall(192.0, 160.0, 206.0, f), void(270.0, 98.0, 352.0, 107.0)]),
        // everything at once
        _ => ((350.0, 128.0), 14.0, 4, vec![
            wall(128.0, 122.0, 142.0, f),
            wall(212.0, 0.0, 226.0, 120.0),
            wall(286.0, 76.0, 300.0, 156.0),
            shape(&[(0.0, 0.0), (44.0, 0.0), (0.0, 58.0)]),
            void(226.0, 0.0, 300.0, 9.0),
        ]),
    }
}

/// A level made by hand, stretched over this screen and nudged a little until it works there.
fn fitted(n: u32, c: &Court) -> Option<Level> {
    let (portal, portal_r, energy, blocks) = drawn(n);
    let (r, u) = (c.rooms[0], c.unit);
    let across = |x: f64| if x == 0.0 { r.left } else { c.sling.0 + (x - FROM) * (r.right - c.sling.0) / (WIDE - FROM) };
    let down = |y: f64| r.top + y * r.h() / HIGH;
    let mut rng = Rng::seeded(n as u64 * 7919 + 13);
    let p = plan(n);
    for tries in 0..600 {
        // the first one is as drawn
        let most = 0.16 * (tries as f64 / 300.0).min(1.0);
        let mut nudge = |k: f64| if tries == 0 { 0.0 } else { rng.range(-most, most) * k };
        let at = (across(portal.0) + nudge(r.w() * 0.6), down(portal.1) + nudge(r.h()));
        let mut l = Level { room: c.all, r: c.r(), sling: c.sling, portal: at, portal_r: portal_r * u, energy, blocks: vec![] };
        let edge = 1.4 * l.portal_r;
        if at.0 > r.right - edge || at.1 < r.top + edge || at.1 > r.floor - edge {
            continue;
        }
        let ok = blocks.iter().all(|b| {
            let b = stretch(b, &r, u, &across, &down, (nudge(r.w()), nudge(r.h())));
            let fine = b.pts.iter().all(|p| r.has(p.0, p.1))
                && (b.pts.iter().all(|p| p.1 < r.floor - 14.0) || b.distance(c.sling.0, r.floor) >= NEAR)
                && b.distance(at.0, at.1) >= l.portal_r + 6.0
                && b.distance(c.sling.0, c.sling.1) >= 34.0
                && l.blocks.iter().all(|o| !cross(o, &b));
            l.blocks.push(b);
            fine
        });
        if ok && check(&l, &p, 0.5).is_some() && check(&l, &p, 0.1).is_some() {
            return Some(l);
        }
    }
    None
}

/// A drawn block at its place on a screen: what's against an edge stays there; it's as thick as
/// on any other screen, and as long as this one asks for.
fn stretch(b: &Block, r: &Room, u: f64, across: &impl Fn(f64) -> f64, down: &impl Fn(f64) -> f64, nudge: (f64, f64)) -> Block {
    let span = |f: fn(&(f64, f64)) -> f64| b.pts.iter().map(f).fold((f64::MAX, f64::MIN), |s, v| (s.0.min(v), s.1.max(v)));
    let ((x0, x1), (y0, y1)) = (span(|p| p.0), span(|p| p.1));
    let slanted = b.pts.len() != 4 || b.pts.iter().any(|p| p.0 != x0 && p.0 != x1);
    let end = |v: f64, most: f64| if v == 0.0 { Some(0.0) } else if v == most { Some(1.0) } else { None };
    let fit = |a: f64, b: f64, most: f64, edges: (f64, f64), at: &dyn Fn(f64) -> f64, nudge: f64| -> (f64, f64) {
        let keep = slanted || b - a <= 16.0;
        let long = if keep { (b - a) * u } else { at(b) - at(a) };
        match (end(a, most), end(b, most)) {
            (Some(_), Some(_)) => edges,
            (Some(_), None) => (edges.0, edges.0 + if keep { long } else { at(b) - edges.0 + nudge }),
            (None, Some(_)) => (if keep { edges.1 - long } else { at(a) + nudge }, edges.1),
            _ => {
                let mid = at((a + b) / 2.0) + nudge;
                (mid - long / 2.0, mid + long / 2.0)
            }
        }
    };
    let (nx0, nx1) = fit(x0, x1, WIDE, (r.left, r.right), across, nudge.0);
    let (ny0, ny1) = fit(y0, y1, HIGH, (r.top, r.floor), down, nudge.1);
    let put = |v: f64, a: f64, b: f64, na: f64, nb: f64| if v == a { na } else if v == b { nb } else { na + (v - a) / (b - a) * (nb - na) };
    Block::new(b.kind, &b.pts.iter().map(|p| (put(p.0, x0, x1, nx0, nx1), put(p.1, y0, y1, ny0, ny1))).collect::<Vec<_>>())
}

/// Shapes thrown together like in [`idea`], for a screen or several: every one belongs to one of
/// them, and what stands on the ground or hangs from the top does so where that's an edge.
fn idea_on(n: u32, rng: &mut Rng, bounces: u32, c: &Court, far: bool) -> Level {
    let u = c.unit;
    let screens = &c.rooms[..c.screens];
    let snap = |v: f64| (v / 5.0).round() * 5.0;
    let pick = |rng: &mut Rng, from: usize| screens[(from + (rng.f() * (screens.len() - from) as f64) as usize).min(screens.len() - 1)];
    let portal_r = (15.0 - (n as f64 - 10.0) * 0.12).clamp(12.0, 15.0) * u;
    let r = if screens.len() > 1 && far { pick(rng, 1) } else { screens[0] };
    let edge = (1.7 * portal_r).min(r.w() * 0.4).min(r.h() * 0.4);
    let mut portal = (0.0, 0.0);
    for _ in 0..20 {
        portal = (rng.range(r.left + edge, r.right - edge), rng.range(r.top + edge, r.floor - edge));
        if (portal.0 - c.sling.0).hypot(portal.1 - c.sling.1) > 150.0 * u {
            break;
        }
    }
    let mut l = Level { room: c.all, r: c.r(), sling: c.sling, portal, portal_r, energy: bounces + 1 + (n >= 16) as u32, blocks: c.gaps.clone() };
    let want = c.gaps.len() + 3 + (rng.f() * 3.0) as usize + (n >= 16) as usize + 2 * (screens.len() - 1);
    // is this the end of the screen, or does another one go on there?
    let shut = |x: f64, y: f64| c.room_at(x, y).is_none();
    let gap = 2.0 * l.r + 9.0;
    let mut voids = 0;
    for _ in 0..70 + 40 * screens.len() {
        if l.blocks.len() >= want {
            break;
        }
        let r = pick(rng, 0);
        let (w, h) = (r.w(), r.h());
        let x = r.left + snap(rng.range(20.0, w - 20.0));
        let y = r.top + snap(rng.range(0.14, 0.86) * h);
        let (top, floor, thick) = (r.top, r.floor, 13.0 * u);
        let b = match (rng.f() * 9.0) as u32 {
            0 | 1 => wall(x, floor - snap(rng.range(0.28, 0.66) * h), x + thick, floor),
            2 | 3 => wall(x, top, x + thick, top + snap(rng.range(0.28, 0.66) * h)),
            4 => wall(x, y, x + snap(rng.range(40.0, 85.0) * u), y + 11.0 * u),
            5 => {
                let s = snap(rng.range(20.0, 34.0) * u);
                shape(&[(x, y - s), (x + s, y), (x, y + s), (x - s, y)])
            }
            6 => {
                let s = snap(rng.range(34.0, 66.0) * u);
                let (cx, side) = if rng.f() < 0.75 { (r.right, -1.0) } else { (r.left, 1.0) };
                let (cy, v) = if rng.f() < 0.5 { (top, 1.0) } else { (floor, -1.0) };
                shape(&[(cx, cy), (cx + side * s, cy), (cx, cy + v * s)])
            }
            7 => {
                // a ramp on the floor or the ceiling
                let (s, h) = (snap(rng.range(24.0, 42.0) * u), snap(rng.range(18.0, 42.0) * u));
                let (cy, v) = if rng.f() < 0.5 { (top, 1.0) } else { (floor, -1.0) };
                shape(&[(x - s, cy), (x + s, cy), (x, cy + v * h)])
            }
            _ => {
                if voids > (n >= 16) as u32 {
                    continue;
                }
                let (len, flat) = (snap(rng.range(45.0, 90.0) * u), 8.0 * u);
                match (rng.f() * 3.0) as u32 {
                    0 => void(x, floor - flat, (x + len).min(r.right), floor),
                    1 => void(x, top, (x + len).min(r.right), top + flat),
                    _ => void(r.right - flat, y - len / 2.0, r.right, y + len / 2.0),
                }
            }
        };
        // whole on its screen, against its edges or well clear of them, and never against one
        // that's a way to the next screen
        let (void, clear) = (b.kind == Kind::Void, |v: f64, e: f64| (v - e).abs() >= gap);
        let fine = b.pts.iter().all(|p| {
            let side = |v: f64, e: f64, x: f64, y: f64| if (v - e).abs() < 0.5 { shut(x, y) } else { void || clear(v, e) };
            // (a hair to the inside, so a corner is asked about once for each of its edges)
            let (ix, iy) = (p.0.clamp(r.left + 1.0, r.right - 1.0), p.1.clamp(top + 1.0, floor - 1.0));
            r.has(p.0, p.1) && side(p.0, r.left, r.left - 1.0, iy) && side(p.0, r.right, r.right + 1.0, iy) && side(p.1, top, ix, top - 1.0) && side(p.1, floor, ix, floor + 1.0)
        });
        let near = b.pts.iter().any(|p| p.1 > floor - 14.0) && b.distance(c.sling.0, screens[0].floor) < NEAR;
        if fine && !near && apart(&l, &b, gap) {
            voids += void as u32;
            l.blocks.push(b);
        }
    }
    l
}

/// Level `n`, from 1, for the court it's played on.
pub fn level(n: u32, c: &Court) -> Level {
    let n = n.max(1);
    if c.flip {
        // (made for the slingshot on the left, seen in a mirror)
        let m = c.all.left + c.all.right;
        let l = level(n, &c.mirror());
        return Level { room: c.all, sling: c.sling, portal: (m - l.portal.0, l.portal.1), blocks: l.blocks.iter().map(|b| b.mirror(m)).collect(), ..l };
    }
    if n <= BY_HAND {
        if c.boxed {
            return by_hand(n);
        }
        if c.screens == 1 {
            if let Some(l) = fitted(n, c) {
                return l;
            }
        }
    }
    made_up(n, c)
}

// ---------------------------------------------------------------- what getting in is worth
const DOUBLE: Trick = Trick { name: "DOUBLE BANK", short: "DOUBLE", times: 2 };
const TRIPLE: Trick = Trick { name: "TRIPLE BANK", short: "TRIPLE", times: 3 };
const QUAD: Trick = Trick { name: "QUAD BANK", short: "QUAD", times: 4 };
const PINBALL: Trick = Trick { name: "PINBALL", short: "PINBALL", times: 5 };
const FIRST: Trick = Trick { name: "FIRST TRY", short: "FIRST TRY", times: 2 };
const HARD_ONE: Trick = Trick { name: "HARD LEVEL", short: "HARD", times: 2 };
const EXPERT_ONE: Trick = Trick { name: "EXPERT LEVEL", short: "EXPERT", times: 3 };

/// What was special about getting into level `n`'s portal with this many bounces, on this try.
pub fn tricks(n: u32, bounces: u32, tries: u32) -> Vec<Trick> {
    let mut t = vec![];
    match bounces {
        0 | 1 => {}
        2 => t.push(DOUBLE),
        3 => t.push(TRIPLE),
        4 => t.push(QUAD),
        _ => t.push(PINBALL),
    }
    if tries <= 1 {
        t.push(FIRST);
    }
    if n >= EXPERT {
        t.push(EXPERT_ONE);
    } else if n >= HARD {
        t.push(HARD_ONE);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::super::place::screens_for_tests;
    use super::super::world::trace;
    use super::*;
    use blip_core::games::Reward;

    /// Levels in parallel: making them up is most of the work.
    fn each(from: u32, to: u32, test: impl Fn(u32) + Sync) {
        std::thread::scope(|s| {
            for k in 0..8 {
                let test = &test;
                s.spawn(move || (from..=to).filter(|n| n % 8 == k).for_each(test));
            }
        });
    }

    fn can_be_done(n: u32, c: &Court, name: &str) {
        let l = level(n, c);
        let p = plan(n);
        // (hardly ever the plan had to give a little)
        let way = (0..6)
            .find_map(|i| check(&l, &Plan { room: p.room * 0.85f64.powi(i), luck: p.luck * 1.15f64.powi(i), ..p }, 0.1))
            .unwrap_or_else(|| panic!("{name}: level {n} isn't what it should be: {:?}", solve(&l, 0.1)));
        // the way in really is one, a little to either side too (a hair of it may clip a corner)
        let good = (-20..=20).filter(|i| {
            let t = trace(&l, (way.angle + *i as f64 / 20.0 * 0.4 * way.room).to_radians(), l.energy);
            t.went_in && t.bounces == way.bounces
        });
        assert!(good.count() >= 37, "{name}: level {n}: {way:?}");
        // room to pull back, and nothing overlaps the slingshot or the portal
        for b in l.blocks.iter().filter(|b| b.kind != Kind::Edge) {
            assert!(b.distance(l.sling.0, l.sling.1) >= 34.0 && b.distance(l.portal.0, l.portal.1) >= l.portal_r + 5.0, "{name}: level {n}: {b:?}");
        }
        if !c.boxed {
            // everything's on a screen: the portal whole, and every block on just one
            let on = |r: &Room, x: f64, y: f64| r.has(x, y);
            let screens = &c.rooms[..c.screens];
            let (x, y, r) = (l.portal.0, l.portal.1, l.portal_r);
            assert!(screens.iter().any(|s| on(s, x - r, y - r) && on(s, x + r, y + r)), "{name}: level {n}: portal at {x},{y}");
            for b in l.blocks.iter().filter(|b| b.kind != Kind::Edge) {
                assert!(screens.iter().any(|s| b.pts.iter().all(|p| on(s, p.0, p.1))), "{name}: level {n}: {b:?}");
                // and the score by the slingshot stays free (it's on the slingshot's own screen)
                let home = b.pts.iter().all(|p| on(&screens[0], p.0, p.1));
                assert!(!home || b.pts.iter().all(|p| p.1 < c.rooms[0].floor - 14.0) || b.distance(c.sling.0, c.rooms[0].floor) >= NEAR - 0.1, "{name}: level {n}: {b:?}");
            }
        }
    }

    #[test]
    fn every_level_can_be_done_but_never_straight() {
        let c = Court::chamber();
        each(1, 70, |n| can_be_done(n, &c, "the box"));
    }

    /// On every kind of screen, and on several together.
    #[test]
    fn every_level_can_be_done_on_every_screen() {
        for (name, c) in screens_for_tests() {
            each(1, 26, |n| can_be_done(n, &c, &name));
        }
    }

    #[test]
    #[ignore = "the same for hundreds more"]
    fn hundreds_of_levels_can_be_done() {
        let c = Court::chamber();
        each(71, 1200, |n| can_be_done(n, &c, "the box"));
        for (name, c) in screens_for_tests() {
            each(27, 160, |n| can_be_done(n, &c, &name));
        }
    }

    #[test]
    fn a_level_is_always_the_same_one() {
        for (_, c) in screens_for_tests().iter().step_by(6).chain([(String::new(), Court::chamber())].iter()) {
            for n in [1, 11, 24] {
                assert_eq!(format!("{:?}", level(n, c)), format!("{:?}", level(n, c)));
            }
            assert_ne!(format!("{:?}", level(24, c)), format!("{:?}", level(25, c)));
        }
    }

    /// The slingshot on the other side: the same level, seen in a mirror.
    #[test]
    fn it_works_the_other_way_round_too() {
        let (_, c) = &screens_for_tests()[0];
        let m = c.mirror();
        assert!(m.flip && !m.mirror().flip && (m.sling.0 + c.sling.0 - c.all.right).abs() < 1e-9);
        for n in [2, 7, 13] {
            let (a, b) = (solve(&level(n, c), 0.5), solve(&level(n, &m), 0.5));
            assert_eq!(a.len(), b.len(), "level {n}");
            can_be_done(n, &m, "mirrored");
        }
    }

    #[test]
    fn it_gets_harder() {
        let mut last = plan(1);
        for n in [4, 6, 10, 17, 22] {
            let p = plan(n);
            assert!(p.bounces >= last.bounces && p.room < last.room, "level {n}");
            last = p;
        }
    }

    #[test]
    fn harder_shots_pay_more() {
        let pays = |n, bounces, tries| {
            let r = Reward::of(&tricks(n, bounces, tries));
            (r.times, r.name())
        };
        let is = |times, name: &str| (times, name.to_string());
        // an easy level, after a few tries
        assert_eq!(pays(1, 1, 3), is(1, ""));
        // more bounces
        assert_eq!(pays(4, 2, 2), is(2, "DOUBLE BANK"));
        assert_eq!(pays(10, 3, 2), is(3, "TRIPLE BANK"));
        assert_eq!(pays(9, 4, 2), is(4, "QUAD BANK"));
        assert_eq!(pays(9, 5, 2), is(5, "PINBALL"));
        // the first try
        assert_eq!(pays(1, 1, 1), is(2, "FIRST TRY"));
        assert_eq!(pays(4, 2, 1), is(3, "DOUBLE + FIRST TRY"));
        assert_eq!(pays(10, 3, 1), is(4, "TRIPLE + FIRST TRY"));
        // harder levels
        assert_eq!(pays(11, 1, 5), is(2, "HARD LEVEL"));
        assert_eq!(pays(21, 1, 5), is(3, "EXPERT LEVEL"));
        assert_eq!(pays(22, 3, 5).0, 4);
        // the most there is
        assert_eq!(pays(40, 5, 1).0, 6);
    }

    #[test]
    #[ignore = "a picture of every level with its easiest way in, for making them: BLIP_SHOT=dir, COURT=N (none: the box)"]
    fn pictures() {
        use super::super::{draw, shot};
        let c = court();
        for n in 1..=36 {
            let l = level(n, &c);
            let mut st = draw::Stage::new(&c, &l, 0);
            let (w, h) = c.size();
            let mut cv = blip_ui::Canvas::new(w, h);
            st.pass(9.0);
            st.paint_back(&mut cv, 0.0, 0.0);
            draw::portal(&mut cv, &c, &l, 0, 0.0, 1.0, 0.0);
            let way = check(&l, &plan(n), 0.1).map_or(0.0, |w| w.angle.to_radians());
            draw::sling(&mut cv, 0, draw::CYAN, l.sling, (!c.boxed).then(|| c.rooms[0].floor), &draw::Held { ball: l.sling, dir: (way.cos(), -way.sin()), charge: 0.0, loaded: true }, 0.0);
            draw::dots(&mut cv, &trace(&l, way, l.energy).pts, 0.0, 1e9, 3.0, !c.boxed, |_| (0xffffff, 255));
            shot::canvas(&format!("level-{n:02}"), &cv);
        }
    }

    fn court() -> Court {
        std::env::var("COURT").ok().and_then(|i| i.parse::<usize>().ok()).map_or(Court::chamber(), |i| screens_for_tests()[i].1.clone())
    }

    #[test]
    #[ignore = "how long making them takes on every screen"]
    fn times() {
        for (name, c) in screens_for_tests() {
            let t: Vec<u128> = (1..=40)
                .map(|n| {
                    let t = std::time::Instant::now();
                    level(n, &c);
                    t.elapsed().as_millis()
                })
                .collect();
            let hand = if c.screens == 1 { (1..=BY_HAND).filter(|n| fitted(*n, &c).is_none()).map(|n| n.to_string()).collect::<Vec<_>>().join(" ") } else { "-".into() };
            println!("{name:<60} {:.2} most {:>5} ms, {:>4} on average; by hand but no good here: {hand}", c.unit, t.iter().max().unwrap(), t.iter().sum::<u128>() / 40);
        }
    }

    #[test]
    #[ignore = "prints how each level can be done, for making them"]
    fn ways() {
        let c = court();
        for n in 1..=40 {
            let t = std::time::Instant::now();
            let l = level(n, &c);
            let took = t.elapsed().as_millis();
            let mut w = solve(&l, 0.1);
            let all: f64 = w.iter().map(|w| w.room).sum();
            w.retain(|w| w.room >= FLUKE);
            w.sort_by(|a, b| b.room.total_cmp(&a.room));
            let p = plan(n);
            println!(
                "{n:>3} {} {took:>5} ms  want {}  energy {}  blocks {}  luck {:>4.0}%  {}",
                if check(&l, &p, 0.1).is_some() { "ok " } else { "BAD" },
                p.bounces,
                l.energy,
                l.blocks.len(),
                all / 3.6,
                w.iter().take(7).map(|w| format!("{}x@{:.0}({:.1})", w.bounces, w.angle, w.room)).collect::<Vec<_>>().join(" ")
            );
        }
    }
}
