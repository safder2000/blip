//! How often each trick shot really happens, by simulated play: used to set the multipliers.
//!
//!     cargo test --release -p blip-app --bin blip-hoops study -- --ignored --nocapture
//!
//! Every angle and power is shot at hoops of different heights on a few screens, then blurred with
//! a person's aim (about 1.2 degrees and 2% of power off). That gives, for each trick, the best
//! chance someone has when going for it, and what an ordinary player's baskets turn out to be.

use super::*;

/// The court Hoops sets up on a `w` x `h` screen at `s` scale (the same sums as Game::layout),
/// its slingshot, the fastest shot, and the highest and lowest hoop.
pub struct Court {
    pub sim: Sim,
    pub anchor: (f64, f64),
    pub pull: f64,
    pub vmax: f64,
    pub top: f64,
    pub bottom: f64,
}

pub fn court(w: f64, h: f64, s: f64) -> Court {
    let p = (4.0 * s).round().max(2.0);
    let (r, pull) = (7.5 * p, 115.0 * s);
    let hw = 2.0 * r * 1.6;
    let hoop = Hoop { x: w - 14.0 * s - hw * 1.08, y: 0.0, w: hw, board_h: 80.0 * s, board_left: false, corner: false };
    let mut sim = Sim::new(r, h, 0.0, w, -3.0 * h, 1500.0 * s, hoop);
    sim.sky = 0.0;
    let vk = 24.0 * (w / (1920.0 * s)).max(h / (1040.0 * s)).max(0.6).sqrt();
    let label = (p / 2.0).floor().max(2.0);
    Court { sim, anchor: (150.0 * s, h - pull - r - 8.0 * s), pull, vmax: pull * vk * 1.4, top: 16.0 * label + 64.0 * s + 8.0 * s, bottom: h - 11.0 * p - 2.0 * r - 30.0 * s }
}

const HEIGHTS: [f64; 10] = [0.0, 0.12, 0.25, 0.38, 0.5, 0.62, 0.75, 0.85, 0.92, 1.0];

const A0: f64 = -70.0;
const AN: usize = 500; // half degrees
const VN: usize = 90; // 11%..100% of the fastest shot

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Any,
    Plain,
    Clean,
    Bounce,
    FarWall,
    HoopWall,
    Below,
    /// all the way over the top of the screen, by half a screen, and by a whole one
    Sky,
    Sky50,
    Sky100,
    Ceiling,
}

const KINDS: [(Kind, &str); 11] = [
    (Kind::Any, "any"),
    (Kind::Plain, "plain"),
    (Kind::Clean, "clean"),
    (Kind::Bounce, "bounce"),
    (Kind::FarWall, "far wall"),
    (Kind::HoopWall, "hoop wall"),
    (Kind::Below, "below"),
    (Kind::Sky, "sky"),
    (Kind::Sky50, "sky 1/2"),
    (Kind::Sky100, "sky 1"),
    (Kind::Ceiling, "ceiling"),
];

fn is(s: &Sim, k: Kind) -> bool {
    if !s.scored {
        return false;
    }
    let t = s.touched;
    let over = |screens: f64| s.apex + s.r < s.sky - screens * (s.floor - s.sky);
    let n = [t.nothing(), t.ground, t.far_wall, t.hoop_wall, s.from_below].iter().filter(|b| **b).count();
    match k {
        Kind::Any => true,
        Kind::Plain => n == 0,
        Kind::Clean => t.nothing(),
        Kind::Bounce => t.ground,
        Kind::FarWall => t.far_wall,
        Kind::HoopWall => t.hoop_wall,
        Kind::Below => s.from_below,
        Kind::Sky => over(0.0),
        Kind::Sky50 => over(0.5),
        Kind::Sky100 => over(1.0),
        Kind::Ceiling => t.ceiling,
    }
}

/// Every shot, simulated: which kinds of basket it was, as bits.
fn shots(c: &Court) -> Vec<u16> {
    let mut out = vec![0u16; AN * VN];
    std::thread::scope(|sc| {
        let n = 16;
        for (i, part) in out.chunks_mut(AN * VN / n + 1).enumerate() {
            let at = i * (AN * VN / n + 1);
            sc.spawn(move || {
                for (j, o) in part.iter_mut().enumerate() {
                    let k = at + j;
                    let a = (A0 + (k / VN) as f64 * 0.5).to_radians();
                    let v = c.vmax * (11 + k % VN) as f64 / 100.0;
                    let mut s = c.sim.clone();
                    let pull = c.pull * 0.85;
                    s.launch(c.anchor.0 - a.cos() * pull, (c.anchor.1 + a.sin() * pull).min(s.floor - s.r - 2.0), v * a.cos(), -v * a.sin());
                    for _ in 0..420 {
                        let e = s.step(1.0 / 60.0);
                        if s.scored || e.contains(&Ev::Stop) {
                            break;
                        }
                    }
                    for (b, (kind, _)) in KINDS.iter().enumerate() {
                        *o |= (is(&s, *kind) as u16) << b;
                    }
                }
            });
        }
    });
    out
}

/// The chance of each kind, for someone aiming at each angle and power.
fn blurred(hits: &[u16], bit: usize) -> Vec<f32> {
    let g = |d: f64, s: f64| (-(d * d) / (2.0 * s * s)).exp() as f32;
    let mut mid = vec![0f32; AN * VN];
    for a in 0..AN {
        for v in 0..VN {
            let (mut sum, mut tot) = (0f32, 0f32);
            for da in -7i32..=7 {
                let w = g(da as f64 * 0.5, 1.2);
                tot += w;
                let x = a as i32 + da;
                if x >= 0 && (x as usize) < AN && hits[x as usize * VN + v] >> bit & 1 == 1 {
                    sum += w;
                }
            }
            mid[a * VN + v] = sum / tot;
        }
    }
    let mut out = vec![0f32; AN * VN];
    for a in 0..AN {
        for v in 0..VN {
            let sigma = 0.02 * (11 + v) as f64;
            let (mut sum, mut tot) = (0f32, 0f32);
            for dv in -6i32..=6 {
                let w = g(dv as f64, sigma);
                tot += w;
                let x = v as i32 + dv;
                if x >= 0 && (x as usize) < VN {
                    sum += w * mid[a * VN + x as usize];
                }
            }
            out[a * VN + v] = sum / tot;
        }
    }
    out
}

#[test]
#[ignore = "a study, not a check: takes about ten seconds and prints a table"]
fn study() {
    for (name, w, h, s) in [("1920x1200 at 125%", 1920.0, 1140.0, 1.25), ("1920x1080 at 100%", 1920.0, 1032.0, 1.0), ("2560x1440 at 100%", 2560.0, 1392.0, 1.0), ("1366x768 at 100%", 1366.0, 720.0, 1.0)] {
        println!("\n{name}\n  hoop height   | best chance going for it: {}", KINDS.map(|k| format!("{:>9}", k.1)).join(" "));
        let mut mix = [0f64; KINDS.len()];
        let mut c = court(w, h, s);
        for up in HEIGHTS {
            c.sim.hoop.y = c.bottom + (c.top - c.bottom) * up;
            let hits = shots(&c);
            let chance: Vec<Vec<f32>> = (0..KINDS.len()).map(|b| blurred(&hits, b)).collect();
            let best: Vec<f32> = chance.iter().map(|c| c.iter().cloned().fold(0.0, f32::max)).collect();
            // an ordinary player aims straight at the hoop: any aim at least half as good as the
            // best straight one, whatever the ball then does
            let straight: Vec<f32> = (0..AN * VN).map(|i| chance[1][i] + chance[2][i]).collect();
            let top = straight.iter().cloned().fold(0.0, f32::max);
            let mut here = [0f64; KINDS.len()];
            for i in 0..AN * VN {
                if straight[i] >= top * 0.5 {
                    for b in 0..KINDS.len() {
                        here[b] += chance[b][i] as f64;
                    }
                }
            }
            for b in 0..KINDS.len() {
                mix[b] += here[b] / here[0] / HEIGHTS.len() as f64;
            }
            if std::env::var_os("AIMS").is_some() {
                for (b, (_, name)) in KINDS.iter().enumerate() {
                    let i = (0..AN * VN).max_by(|a, z| chance[b][*a].total_cmp(&chance[b][*z])).unwrap();
                    let a = A0 + (i / VN) as f64 * 0.5;
                    let v = (11 + i % VN) as f64;
                    let mut s = c.sim.clone();
                    let (ar, pull) = (a.to_radians(), c.pull * 0.85);
                    s.launch(c.anchor.0 - ar.cos() * pull, (c.anchor.1 + ar.sin() * pull).min(s.floor - s.r - 2.0), c.vmax * v / 100.0 * ar.cos(), -c.vmax * v / 100.0 * ar.sin());
                    let mut log = vec![];
                    for f in 0..420 {
                        for e in s.step(1.0 / 60.0) {
                            log.push(format!("{e:?}@{:.1}", f as f64 / 60.0));
                        }
                        if s.scored { break; }
                    }
                    println!("      {name:>9} {:>3.0}%: {a:.0} deg, {v:.0}% power: {}", best[b] * 100.0, log.join(" "));
                }
            }
            println!("  {:>4.0}% up      |                           {}", up * 100.0, best.iter().map(|b| format!("{:>8.0}%", b * 100.0)).collect::<Vec<_>>().join(" "));
        }
        println!("  ordinary baskets are:                     {}", mix.map(|b| format!("{:>8.1}%", b * 100.0)).join(" "));
    }
}
