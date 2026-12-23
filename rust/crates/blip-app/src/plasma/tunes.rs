//! What Plasma sounds like. A shot is a little tune: every bounce is the next note of one scale, and
//! the portal is the chord it was going to. Everything here is heard hundreds of times, so it's
//! short, round and quiet, and what isn't worth hearing makes no sound: walls coming in, the pet
//! popping up again, the menu.

use super::games::sound::{Drone, Note, Shape, Sound};

/// C major without the notes that could clash (C D E G A), from the G below: any of them sounds
/// right before the C at the end.
const SCALE: [f32; 9] = [392.0, 440.0, 523.25, 587.33, 659.26, 783.99, 880.0, 1046.5, 1174.66];

/// The note of the `n`th bounce (from 1).
fn step(n: u32) -> f32 {
    SCALE[(n.max(1) as usize - 1).min(SCALE.len() - 1)]
}

/// The slot of the charge's hum.
const HUM: usize = 0;

/// Charging: a soft hum that rises with it. Once it's full there's nothing new to tell, so it dies
/// down, however long somebody takes to aim (`full`: seconds since then).
pub fn hum(s: &mut Sound, charge: f64, full: f64) {
    let (c, full) = (charge as f32, full.max(0.0) as f32);
    let level = (0.05 + 0.15 * c) * (-full * 2.2).exp();
    s.run(HUM, (level > 0.004).then(|| Drone { shape: Shape::Soft(1.6), hz: 98.0 * 2f32.powf(1.58 * c), level, cut: 500.0 + 700.0 * c }));
}

pub fn hum_stops(s: &mut Sound) {
    s.run(HUM, None);
}

/// One more bounce in it: the note it'll have, far away.
pub fn loaded(n: u32) -> [Note; 1] {
    [Note::new(Shape::Sine, step(n) * 2.0, 0.05, 0.1).fall(4.0)]
}

/// Let go: a zap, over before it could get in the way of the first bounce.
pub fn zap(charge: f64) -> [Note; 2] {
    let c = charge as f32;
    [
        Note::new(Shape::Soft(2.5), 700.0 + 600.0 * c, 0.08 + 0.05 * c, 0.17 + 0.08 * c).to(150.0).cut(2600.0).fall(2.2),
        Note::new(Shape::Noise, 3800.0, 0.07 + 0.03 * c, 0.18 + 0.14 * c).to(500.0).fall(3.0),
    ]
}

/// The `n`th bounce: a small bell with a crisp start. Each is a step higher and a touch fuller.
pub fn bounce(n: u32) -> [Note; 3] {
    let (hz, k) = (step(n), (n.max(1) - 1).min(5) as f32 / 5.0);
    [
        Note::new(Shape::Soft(1.8), hz, 0.17 + 0.04 * k, 0.34 + 0.03 * k).attack(0.002).fall(4.2).cut(4200.0),
        Note::new(Shape::Sine, hz * 2.0, 0.11 + 0.05 * k, 0.13 + 0.05 * k).attack(0.001).fall(4.5),
        // (the knock on the wall)
        Note::new(Shape::Triangle, hz * 0.75, 0.028, 0.28).to(hz * 0.4).attack(0.001).fall(3.0),
    ]
}

/// Into the portal: swallowed.
pub fn swallow() -> [Note; 2] {
    [Note::new(Shape::Triangle, 620.0, 0.17, 0.34).to(110.0).attack(0.006).fall(1.2), Note::new(Shape::Noise, 1800.0, 0.16, 0.22).to(200.0).attack(0.02).fall(1.5)]
}

/// And there it is: C major, spread upwards. Worth x3 or more, it goes on a note or two higher.
pub fn chord(times: u64) -> Vec<Note> {
    let up: &[f32] = match times {
        0..=2 => &[523.25, 659.26, 783.99],
        3..=4 => &[523.25, 659.26, 783.99, 1046.5],
        _ => &[523.25, 659.26, 783.99, 1046.5, 1318.5],
    };
    let long = 0.42 + 0.06 * up.len() as f32;
    let mut v: Vec<Note> = up.iter().enumerate().map(|(i, hz)| Note::new(Shape::Soft(1.5), *hz, long, 0.29 - 0.02 * i as f32).after(0.042 * i as f32).fall(3.4).cut(3800.0)).collect();
    // something to stand on, and a little shine on the last one
    v.push(Note::new(Shape::Triangle, 261.63, long, 0.26).attack(0.005).fall(3.0));
    v.push(Note::new(Shape::Sine, up[up.len() - 1] * 2.0, 0.22, 0.07).after(0.042 * (up.len() - 1) as f32).fall(4.0));
    v
}

/// A coin at the counter.
pub fn coin() -> [Note; 1] {
    [Note::new(Shape::Sine, 2093.0, 0.045, 0.055).attack(0.001).fall(4.0)]
}

/// Out of energy at a wall, or into a void (deeper): it just goes out.
pub fn fizzle(void: bool) -> [Note; 2] {
    let (hz, secs) = if void { (150.0, 0.3) } else { (210.0, 0.2) };
    [Note::new(Shape::Noise, if void { 700.0 } else { 1100.0 }, secs, 0.42).to(160.0).attack(0.004).fall(2.4), Note::new(Shape::Triangle, hz, secs, 0.2).to(hz * 0.6).fall(2.4)]
}

#[cfg(test)]
mod tests {
    use super::super::games::sound::tests::heard;
    use super::*;

    fn loudest(pcm: &[f32]) -> f32 {
        // (over a twentieth of a second, about how long an ear takes)
        pcm.windows(2400).step_by(240).map(|w| (w.iter().map(|x| x * x).sum::<f32>() / 2400.0).sqrt()).fold(0.0, f32::max)
    }

    #[test]
    fn a_chain_goes_up_and_never_down() {
        let tops: Vec<f32> = (1..=12).map(|n| bounce(n)[0].from).collect();
        assert!(tops[..9].windows(2).all(|w| w[1] > w[0]) && tops[8..].windows(2).all(|w| w[1] == w[0]), "{tops:?}");
        assert!((1..9).all(|n| loaded(n)[0].from == 2.0 * bounce(n)[0].from), "the charge ticks with the notes that come");
    }

    /// Blip's own "ding" is two square waves as loud as `amplitude`: everything here is quieter.
    #[test]
    fn everything_is_quieter_than_blips_own_ding() {
        let ding = blip_core::volume::amplitude(60.0);
        let all: Vec<(&str, Vec<Note>)> = vec![
            ("tick", loaded(5).to_vec()),
            ("zap", zap(1.0).to_vec()),
            ("bounce", bounce(1).to_vec()),
            ("bounce 6", bounce(6).to_vec()),
            ("swallow", swallow().to_vec()),
            ("chord", chord(2)),
            ("rich chord", chord(6)),
            ("coin", coin().to_vec()),
            ("fizzle", fizzle(false).to_vec()),
            ("void", fizzle(true).to_vec()),
        ];
        let loud: Vec<(&str, f32)> = all.iter().map(|(n, s)| (*n, 20.0 * (loudest(&heard(s)) / ding).log10())).collect();
        println!("dB against the ding: {loud:.1?}");
        assert!(loud.iter().all(|l| l.1 < -5.0), "{loud:?}");
        // the portal is the biggest moment, a coin and a tick hardly there
        let of = |n: &str| loud.iter().find(|l| l.0 == n).unwrap().1;
        assert!(of("rich chord") >= of("chord") && of("chord") >= of("bounce 6") && of("bounce 6") >= of("bounce"));
        assert!(of("coin") < of("bounce") - 6.0 && of("tick") < of("bounce") - 6.0);
    }

    #[test]
    fn nothing_clicks() {
        for (name, s) in [("bounce", bounce(6).to_vec()), ("zap", zap(1.0).to_vec()), ("chord", chord(6)), ("fizzle", fizzle(true).to_vec()), ("swallow", swallow().to_vec())] {
            let pcm = heard(&s);
            // it starts and ends at nothing, and no step is bigger than the waves in it make anyway
            let step = pcm.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(pcm[..400].iter().all(|x| x.abs() < 1e-4) && pcm[pcm.len() - 200..].iter().all(|x| x.abs() < 1e-3), "{name}");
            assert!(step < 0.045, "{name}: {step}");
        }
    }
}
