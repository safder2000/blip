//! Where the strip is on a screen: along the bottom, over the taskbar or dock, from one side to the
//! other, between a quarter and a third of what's free of the screen high. Never higher.

use blip_pet::body::Rect;

use super::platform::Screen;
use super::track::TOP;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    /// screen pixels a pixel of the game
    pub f: i32,
    /// how big it is in those, and how much of its height is more earth at the bottom (or less)
    pub w: i32,
    pub h: i32,
    pub lift: i32,
    /// its corner on the screen
    pub at: (i32, i32),
}

/// So much earth at the bottom can go when that makes everything a size bigger.
const SPARE: f64 = 6.0;

pub fn strip(s: &Screen) -> Strip {
    let (wide, high) = (s.work.right - s.work.left, s.work.bottom - s.work.top);
    // as big as fits in a third; on a narrow screen smaller, or you'd see nothing coming
    let f = (high / 3.0 / (TOP - SPARE)).floor().min((wide / 330.0).floor()).max(1.0);
    let h = TOP.min((high / 3.0 / f).floor().max(TOP - SPARE)).max((high * 0.25 / f).ceil()) as i32;
    let w = (wide / f).floor() as i32;
    let left = s.work.left as i32 + (wide as i32 - w * f as i32) / 2;
    Strip { f: f as i32, w, h, lift: h - TOP as i32, at: (left, s.work.bottom as i32 - h * f as i32) }
}

/// The screen nearest to a point.
pub fn nearest(screens: &[Screen], x: f64, y: f64) -> usize {
    let away = |r: &Rect| (r.left - x).max(x - r.right).max(0.0) + (r.top - y).max(y - r.bottom).max(0.0);
    (0..screens.len()).min_by(|a, b| away(&screens[*a].full).total_cmp(&away(&screens[*b].full))).unwrap_or(0)
}

/// Made-up screens for `--screens`, "x,y,w,h,scale,taskbar" and ";" between them: the taskbar's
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn between_a_quarter_and_a_third_on_every_screen() {
        for what in [
            "0,0,1920,1200,1.25,60",
            "0,0,1366,768,1,48",
            "0,0,1280,720,1,48",
            "0,0,1920,1080,1,48",
            "0,0,1920,1080,1.25,-90",
            "0,0,1920,1080,1,0",
            "0,0,2560,1440,1,48",
            "0,0,2560,1600,1.5,72",
            "-3840,-300,3840,2160,1.5,72",
            "0,0,3440,1440,1,48",
            "0,0,5120,1440,1,48",
            "0,0,1080,1920,1,48",
            "0,0,2880,1800,2,140",
            "0,0,1024,768,1,40",
            "0,0,1280,720,1.5,60",
            "0,0,1920,1080,1.75,84",
        ] {
            let s = made_up(what)[0];
            let t = strip(&s);
            let (high, tall) = (s.work.bottom - s.work.top, (t.h * t.f) as f64);
            assert!(tall >= high * 0.249 && tall <= high / 3.0 + 0.01, "{what}: {tall} of {high}");
            // from side to side, down to the taskbar, nothing on another screen
            assert_eq!(t.at.1 + t.h * t.f, s.work.bottom as i32, "{what}");
            assert!(t.at.0 >= s.work.left as i32 && t.at.0 + t.w * t.f <= s.work.right as i32, "{what}");
            assert!((t.w * t.f) as f64 > s.work.right - s.work.left - t.f as f64, "{what}");
            assert!(t.f as f64 > tall / 175.0, "{what}: everything's tiny");
            assert!(t.w >= 330 || t.f == 1, "{what}: only {} across", t.w);
        }
    }
}
