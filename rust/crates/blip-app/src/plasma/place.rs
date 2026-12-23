//! From the screens in front of you to the court a game is played on: which of them take part,
//! where a bolt can fly from one to the next, and how screen pixels turn into cells.

use blip_pet::body::Rect;

use super::platform::Screen;
use super::world::{Court, Room};

pub struct Place {
    pub court: Court,
    /// the slingshot's screen
    pub home: Screen,
    /// screen pixels a cell, and where on the screen cell (0, 0) is
    pub p: i32,
    pub at: (i32, i32),
}

/// The screen nearest to a point.
pub fn nearest(screens: &[Screen], x: f64, y: f64) -> usize {
    let away = |r: &Rect| (r.left - x).max(x - r.right).max(0.0) + (r.top - y).max(y - r.bottom).max(0.0);
    (0..screens.len()).min_by(|a, b| away(&screens[*a].full).total_cmp(&away(&screens[*b].full))).unwrap_or(0)
}

/// A way from one screen to another: they have to touch, along an edge long enough for a bolt.
/// It comes with the strip between them if a taskbar or dock is in the way (it's flown over).
fn way(a: &Screen, b: &Screen, p: f64) -> Option<Option<Rect>> {
    let wide = 24.0 * p;
    let touch = |x: f64, y: f64| (x - y).abs() <= 2.0;
    let (top, bottom) = (a.work.top.max(b.work.top), a.work.bottom.min(b.work.bottom));
    let (left, right) = (a.work.left.max(b.work.left), a.work.right.min(b.work.right));
    let strip = |r: Rect| (r.right - r.left > 0.5 && r.bottom - r.top > 0.5).then_some(r);
    if bottom - top >= wide {
        if touch(a.full.right, b.full.left) {
            return Some(strip(Rect { left: a.work.right, right: b.work.left, top, bottom }));
        }
        if touch(b.full.right, a.full.left) {
            return Some(strip(Rect { left: b.work.right, right: a.work.left, top, bottom }));
        }
    }
    if right - left >= wide {
        if touch(a.full.bottom, b.full.top) {
            return Some(strip(Rect { left, right, top: a.work.bottom, bottom: b.work.top }));
        }
        if touch(b.full.bottom, a.full.top) {
            return Some(strip(Rect { left, right, top: b.work.bottom, bottom: a.work.top }));
        }
    }
    None
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    a.right.min(b.right) - a.left.max(b.left) > 2.0 && a.bottom.min(b.bottom) - a.top.max(b.top) > 2.0
}

/// Which screens a game on `home` can use: all it can fly to, one after the other. Two that show
/// the same (or that the system says overlap) count once.
fn reach(screens: &[Screen], home: usize, p: f64) -> (Vec<Screen>, Vec<Rect>) {
    let mut used = vec![screens[home]];
    let mut ways = vec![];
    let mut i = 0;
    while i < used.len() {
        for s in screens {
            if used.iter().any(|u| overlap(&u.full, &s.full)) {
                continue;
            }
            if way(&used[i], s, p).is_some() {
                used.push(*s);
            }
        }
        i += 1;
    }
    for i in 0..used.len() {
        for j in 0..i {
            ways.extend(way(&used[i], &used[j], p).flatten());
        }
    }
    (used, ways)
}

/// How many screens a game here could be played on.
pub fn reachable(screens: &[Screen], home: usize, p: i32) -> usize {
    reach(screens, home, p as f64).0.len()
}

/// Lay out the court: the slingshot on screen `home`, on the right side of it if `flip`; with
/// `many`, every screen that can be flown to is part of it.
pub fn place(screens: &[Screen], home: usize, p: i32, flip: bool, many: bool) -> Place {
    let pf = p as f64;
    let (used, ways) = if many { reach(screens, home, pf) } else { (vec![screens[home]], vec![]) };
    let h = used[0].work;
    let least = |f: fn(&Rect) -> f64, from: f64| used.iter().map(|s| f(&s.work)).chain(ways.iter().map(f)).fold(from, f64::min);
    // the ground under the slingshot and its screen's left side are on whole cells; everything
    // is right of and below cell (0, 0)
    let at = (h.left - ((h.left - least(|r| r.left, h.left)) / pf).ceil() * pf, h.bottom - ((h.bottom - least(|r| r.top, h.top)) / pf).ceil() * pf);
    let cells = |r: &Rect| Room { left: (r.left - at.0) / pf, top: (r.top - at.1) / pf, right: (r.right - at.0) / pf, floor: (r.bottom - at.1) / pf };
    let rooms: Vec<Room> = used.iter().map(|s| cells(&s.work)).collect();
    let strips: Vec<Room> = ways.iter().map(cells).collect();
    Place { court: Court::screens(&rooms, &strips, flip), home: used[0], p, at: (at.0 as i32, at.1 as i32) }
}

/// Made-up screens, "x,y,w,h,scale,taskbar" and ";" between them (for `--screens`): the taskbar's
/// height at the bottom, or its width at the left if it's negative.
pub fn made_up(what: &str) -> Vec<Screen> {
    what.split(';')
        .filter_map(|s| {
            let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            let [x, y, w, h, scale, bar] = v[..] else { return None };
            let full = Rect { left: x, top: y, right: x + w, bottom: y + h };
            let work = Rect { left: x + (-bar).max(0.0), bottom: y + h - bar.max(0.0), ..full };
            Some(Screen { full, work, scale })
        })
        .collect()
}

/// Screens people have: name, screens, whether all of them are used. Cells are the pet's pixels.
#[cfg(test)]
pub fn screens_for_tests() -> Vec<(String, Court)> {
    let one = [
        "0,0,1920,1200,1.25,60",
        "0,0,1366,768,1,48",
        "0,0,1920,1080,1,48",
        "0,0,1920,1080,1.25,-90",
        "0,0,2560,1440,1,48",
        "0,0,2560,1600,1.5,72",
        "0,0,3840,2160,1.5,72",
        "0,0,3440,1440,1,48",
        "0,0,5120,1440,1,48",
        "0,0,1080,1920,1,48",
        "0,0,1280,720,1.5,60",
        "0,0,2880,1800,2,140",
    ];
    let many = [
        // side by side: the same; a laptop and a bigger one; one that starts lower; three
        "0,0,1920,1080,1,48;1920,0,1920,1080,1,48",
        "0,0,1920,1200,1.25,60;1920,-240,2560,1440,1,48",
        "0,0,1920,1080,1,48;-1280,500,1280,1024,1,40",
        "0,0,1920,1080,1,48;1920,0,1920,1080,1,48;-1920,0,1920,1080,1,48",
        // one above the other, and one on its side
        "0,0,1920,1080,1,48;0,-1080,1920,1080,1,48",
        "0,0,1920,1200,1.25,60;300,-1440,2560,1440,1,48",
        "0,0,2560,1440,1,48;2560,-300,1080,1920,1,48",
        // with a taskbar in between
        "0,0,1920,1080,1,48;1920,0,1920,1080,1,-80",
    ];
    let p = |s: &[Screen]| (4.0 * s[0].scale).round() as i32;
    let mut all = vec![];
    for what in one {
        let s = made_up(what);
        all.push((what.to_string(), place(&s, 0, p(&s), false, false).court));
    }
    for (i, what) in many.iter().enumerate() {
        let s = made_up(what);
        all.push((what.to_string(), place(&s, 0, p(&s), i % 2 == 1, true).court));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(p: &Place, r: &Room) -> [i32; 4] {
        let px = |v: f64, o: i32| (v * p.p as f64).round() as i32 + o;
        [px(r.left, p.at.0), px(r.top, p.at.1), px(r.right, p.at.0), px(r.floor, p.at.1)]
    }

    #[test]
    fn one_screen_is_all_of_it_but_the_taskbar() {
        let s = made_up("0,0,1920,1080,1,48;1920,0,1920,1080,1,48");
        // the one on the right, in both directions
        for flip in [false, true] {
            let p = place(&s, 1, 4, flip, false);
            assert_eq!((p.court.screens, p.court.rooms.len(), p.court.gaps.len()), (1, 1, 0));
            assert_eq!(at(&p, &p.court.rooms[0]), [1920, 0, 3840, 1032]);
            assert!(p.court.all.left == 0.0 && p.court.all.top >= 0.0 && p.court.all.floor.fract() == 0.0);
            assert_eq!(p.court.sling.0 > p.court.all.right / 2.0, flip);
        }
    }

    #[test]
    fn screens_that_touch_are_played_together() {
        let n = |what: &str| {
            let s = made_up(what);
            let p = place(&s, 0, 4, false, true);
            (p.court.screens, p.court.rooms.len() - p.court.screens)
        };
        assert_eq!(n("0,0,1920,1080,1,48;1920,0,1920,1080,1,48"), (2, 0));
        // one after another, whatever order the system lists them in
        assert_eq!(n("0,0,1920,1080,1,48;3840,0,1920,1080,1,48;1920,0,1920,1080,1,48"), (3, 0));
        // over the taskbar of the upper one
        assert_eq!(n("0,0,1920,1080,1,48;0,-1080,1920,1080,1,48"), (2, 1));
        // a taskbar standing between them
        assert_eq!(n("0,0,1920,1080,1,48;1920,0,1920,1080,1,-80"), (2, 1));
        // corner to corner, too small a door, not touching at all, showing the same
        assert_eq!(n("0,0,1920,1080,1,48;1920,1080,1920,1080,1,48"), (1, 0));
        assert_eq!(n("0,0,1920,1080,1,48;1920,1000,1920,1080,1,48"), (1, 0));
        assert_eq!(n("0,0,1920,1080,1,48;2500,0,1920,1080,1,48"), (1, 0));
        assert_eq!(n("0,0,1920,1080,1,48;0,0,1920,1080,1,48"), (1, 0));
    }

    #[test]
    fn every_screen_lands_where_it_is() {
        let s = made_up("0,0,1920,1200,1.25,60;-2560,-240,2560,1440,1,48;1920,300,1080,1920,1,48");
        let p = place(&s, 0, 5, false, true);
        assert_eq!(p.court.screens, 3);
        for (r, s) in p.court.rooms.iter().zip([0, 1, 2]) {
            let w = made_up("0,0,1920,1200,1.25,60;-2560,-240,2560,1440,1,48;1920,300,1080,1920,1,48")[s].work;
            assert_eq!(at(&p, r), [w.left as i32, w.top as i32, w.right as i32, w.bottom as i32]);
        }
        assert!(p.court.all.left >= 0.0 && p.court.all.top >= 0.0);
        assert_eq!(nearest(&s, -100.0, 50.0), 1);
        assert_eq!(nearest(&s, 9000.0, 50.0), 2);
    }
}
