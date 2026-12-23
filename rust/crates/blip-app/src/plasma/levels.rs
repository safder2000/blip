//! Plasma's levels: the first ones made by hand, one idea at a time, then made up as you go, each
//! from its own number (level 23 is always the same one) and harder as they rise. Every one,
//! by hand or made up, is checked here with the solver before it's played.

use blip_core::games::Trick;
use blip_core::Rng;

use super::world::{solve, Block, Kind, Level, Way, FLOOR, LEFT, R, RIGHT, TOP};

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
    let l = |sling, portal, portal_r, energy, blocks| Level { sling, portal, portal_r, energy, blocks };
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
fn made_up(n: u32) -> Level {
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
        let l = idea(n, &mut rng, p.bounces);
        if check(&l, &p, 0.5).is_some() && check(&l, &p, 0.1).is_some() {
            return l;
        }
    }
    by_hand(BY_HAND)
}

/// Some shapes thrown together: slabs from the floor or ceiling, shelves, slanted corners,
/// diamonds and voids, never too tight to get past and never on top of the slingshot or portal.
fn idea(n: u32, rng: &mut Rng, bounces: u32) -> Level {
    let snap = |v: f64| (v / 5.0).round() * 5.0;
    let portal_r = (13.0 - (n as f64 - 10.0) * 0.15).clamp(10.0, 13.0);
    let sling = (snap(rng.range(38.0, 60.0)), snap(rng.range(60.0, 142.0)));
    let portal = (snap(rng.range(150.0, RIGHT - 25.0)), snap(rng.range(TOP + 20.0, FLOOR - 20.0)));
    let mut l = Level { sling, portal, portal_r, energy: bounces + 1 + (n >= 16) as u32, blocks: vec![] };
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
        if fits(&l, &b) {
            l.blocks.push(b);
        }
    }
    l
}

/// Room to pull the slingshot, room around the portal, and gaps a bolt can get through (or none).
fn fits(l: &Level, b: &Block) -> bool {
    let gap = 2.0 * R + 7.0;
    // (a void lies flat against the frame: nothing has to fit behind it)
    let frame = |v: f64, edge: f64| b.kind == Kind::Void || (v - edge).abs() < 0.5 || (v - edge).abs() >= gap;
    b.pts.iter().all(|p| p.0 >= LEFT && p.0 <= RIGHT && p.1 >= TOP && p.1 <= FLOOR && frame(p.0, LEFT) && frame(p.0, RIGHT) && frame(p.1, TOP) && frame(p.1, FLOOR))
        && b.distance(l.sling.0, l.sling.1) >= 34.0
        && b.distance(l.portal.0, l.portal.1) >= l.portal_r + 7.0
        && l.blocks.iter().all(|o| {
            b.pts.iter().all(|p| o.distance(p.0, p.1) >= gap) && o.pts.iter().all(|p| b.distance(p.0, p.1) >= gap) && !cross(o, b)
        })
}

/// Two shapes going right through each other.
fn cross(a: &Block, b: &Block) -> bool {
    let side = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    a.edges().any(|(p, q)| b.edges().any(|(r, s)| side(p, q, r) * side(p, q, s) < 0.0 && side(r, s, p) * side(r, s, q) < 0.0))
}

/// Level `n`, from 1.
pub fn level(n: u32) -> Level {
    if n <= BY_HAND { by_hand(n.max(1)) } else { made_up(n) }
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

    fn can_be_done(n: u32) {
        let l = level(n);
        let p = plan(n);
        let way = check(&l, &p, 0.1).unwrap_or_else(|| panic!("level {n} isn't what it should be: {:?}", solve(&l, 0.1)));
        // the way in really is one, a little to either side too (a hair of it may clip a corner)
        let good = (-20..=20).filter(|i| {
            let t = trace(&l, (way.angle + *i as f64 / 20.0 * 0.4 * way.room).to_radians(), l.energy);
            t.went_in && t.bounces == way.bounces
        });
        assert!(good.count() >= 37, "level {n}: {way:?}");
        // room to pull back, and nothing overlaps the slingshot or the portal
        for b in &l.blocks {
            assert!(b.distance(l.sling.0, l.sling.1) >= 34.0 && b.distance(l.portal.0, l.portal.1) >= l.portal_r + 5.0, "level {n}: {b:?}");
        }
    }

    #[test]
    fn every_level_can_be_done_but_never_straight() {
        each(1, 70, can_be_done);
    }

    #[test]
    #[ignore = "the same for hundreds more"]
    fn hundreds_of_levels_can_be_done() {
        each(71, 1200, can_be_done);
        each(9000, 9100, can_be_done);
    }

    #[test]
    fn a_level_is_always_the_same_one() {
        for n in [1, 11, 24] {
            assert_eq!(format!("{:?}", level(n)), format!("{:?}", level(n)));
        }
        assert_ne!(format!("{:?}", level(24)), format!("{:?}", level(25)));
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
    #[ignore = "a picture of every level with its easiest way in, for making them: BLIP_SHOT=dir"]
    fn pictures() {
        use super::super::{draw, shot};
        for n in 1..=36 {
            let l = level(n);
            let mut st = draw::Stage::new(&l);
            let mut cv = blip_ui::Canvas::new(super::super::world::W, super::super::world::H);
            st.paint_back(&mut cv, 0.0, 0.0);
            draw::portal(&mut cv, &l, 0.0, 1.0, 0.0);
            let way = check(&l, &plan(n), 0.1).map_or(0.0, |w| w.angle.to_radians());
            draw::sling(&mut cv, &l, &draw::Held { ball: l.sling, dir: (way.cos(), -way.sin()), charge: 0.0, loaded: true }, 0.0);
            draw::dots(&mut cv, &trace(&l, way, l.energy).pts, 0.0, 1e9, 3.0, |_| (0xffffff, 255));
            shot::canvas(&format!("level-{n:02}"), &cv);
        }
    }

    #[test]
    #[ignore = "prints how each level can be done, for making them"]
    fn ways() {
        for n in 1..=40 {
            let t = std::time::Instant::now();
            let l = level(n);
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
