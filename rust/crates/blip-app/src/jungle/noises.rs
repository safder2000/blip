//! The small sounds: wooden bars, like a marimba's, and what mud, water and leaves do. Everything is
//! heard many times over, so it's short and quiet. The engine is in `engine`.

use super::games::sound::{Note, Shape};

/// C major without the notes that could clash: ten bananas are ten steps up.
const SCALE: [f32; 10] = [523.25, 587.33, 659.26, 783.99, 880.0, 1046.5, 1174.66, 1318.5, 1567.98, 1760.0];

/// A wooden bar: its own note, the one two octaves up that dies at once, and the knock of the stick.
fn bar(hz: f32, level: f32, wait: f32) -> [Note; 3] {
    [
        Note::new(Shape::Sine, hz, 0.26, level).attack(0.002).fall(4.5).after(wait),
        Note::new(Shape::Sine, hz * 3.98, 0.06, level * 0.28).attack(0.001).fall(5.0).after(wait),
        Note::new(Shape::Noise, 1900.0, 0.014, level * 0.5).attack(0.001).fall(4.0).after(wait),
    ]
}

/// The `n`th banana of the bunch (from 1).
pub fn banana(n: u32) -> Vec<Note> {
    bar(SCALE[(n.max(1) as usize - 1).min(9)], 0.17, 0.0).to_vec()
}

/// A bunch is full, or a trick is worth this many times one: a little run up the bars.
pub fn paid(times: u64) -> Vec<Note> {
    let run: &[f32] = match times {
        0..=1 => &[1046.5, 1567.98],
        2..=3 => &[523.25, 783.99, 1046.5],
        4 => &[523.25, 659.26, 783.99, 1046.5],
        _ => &[523.25, 659.26, 783.99, 1046.5, 1318.5],
    };
    let mut v: Vec<Note> = run.iter().enumerate().flat_map(|(i, hz)| bar(*hz, 0.23, 0.07 * i as f32)).collect();
    if times > 1 {
        v.extend(bar(261.63, 0.2, 0.0));
    }
    v
}

/// Setting off with something new from the shop.
pub fn fresh() -> Vec<Note> {
    [(261.63, 0.0), (392.0, 0.1), (523.25, 0.2), (659.26, 0.3), (783.99, 0.4), (1046.5, 0.58), (523.25, 0.58)].iter().flat_map(|(hz, t)| bar(*hz, 0.24, *t)).collect()
}

/// Another vehicle, or other tyres: click, clack, there.
pub fn swap() -> Vec<Note> {
    let mut v = vec![Note::new(Shape::Noise, 2600.0, 0.022, 0.2).attack(0.001).fall(4.0), Note::new(Shape::Noise, 1500.0, 0.03, 0.24).attack(0.001).fall(4.0).after(0.075)];
    v.extend(bar(392.0, 0.18, 0.12));
    v.extend(bar(587.33, 0.18, 0.19));
    v
}

/// Down on its wheels again (`k`: 0..1, how hard).
pub fn thud(k: f32) -> Vec<Note> {
    vec![
        Note::new(Shape::Triangle, 105.0, 0.14, 0.2 + 0.25 * k).to(46.0).attack(0.002).fall(2.5).cut(420.0),
        Note::new(Shape::Noise, 520.0, 0.1, 0.16 + 0.26 * k).to(170.0).attack(0.002).fall(3.0),
    ]
}

pub fn splash(k: f32) -> Vec<Note> {
    vec![
        Note::new(Shape::Noise, 2400.0, 0.3, 0.08 + 0.13 * k).to(700.0).attack(0.012).fall(2.8),
        Note::new(Shape::Noise, 700.0, 0.22, 0.12 + 0.2 * k).to(260.0).attack(0.006).fall(2.6),
    ]
}

/// Out it tumbles, into the leaves: bonk, and a rustle.
pub fn tumble() -> Vec<Note> {
    let mut v: Vec<Note> = [(329.63, 0.0), (246.94, 0.13)].iter().flat_map(|(hz, t)| bar(*hz, 0.24, *t)).collect();
    v.extend([(3300.0, 0.04), (2600.0, 0.15), (3700.0, 0.27)].map(|(hz, t)| Note::new(Shape::Noise, hz, 0.12, 0.07).attack(0.03).fall(1.5).after(t)));
    v
}

/// A wheel over the next plank of a bridge.
pub fn plank(n: i64) -> Vec<Note> {
    let hz = [172.0, 205.0, 158.0, 188.0, 221.0][n.rem_euclid(5) as usize];
    vec![Note::new(Shape::Sine, hz, 0.06, 0.1).attack(0.002).fall(4.0), Note::new(Shape::Noise, 1100.0, 0.018, 0.05).attack(0.001).fall(3.0)]
}

#[cfg(test)]
mod tests {
    use super::super::games::sound::tests::heard;
    use super::*;

    #[test]
    fn they_are_short_and_never_loud() {
        let all = [("banana", banana(1)), ("tenth", banana(10)), ("bunch", paid(1)), ("trick", paid(3)), ("double", paid(6)), ("fresh", fresh()), ("swap", swap()), ("thud", thud(1.0)), ("splash", splash(1.0)), ("tumble", tumble()), ("plank", plank(3))];
        let full = heard(&[Note::new(Shape::Soft(6.0), 600.0, 0.5, 1.0).fall(0.0)]).iter().fold(0.0f32, |a, b| a.max(b.abs()));
        for (name, notes) in all {
            let pcm = heard(&notes);
            let peak = pcm.iter().fold(0.0f32, |a, b| a.max(b.abs()));
            assert!(peak > 0.03 * full && peak < 0.7 * full, "{name}: {}", peak / full);
            assert!(pcm.len() < 48000 && pcm[pcm.len() - 50..].iter().all(|x| x.abs() < 0.001), "{name}");
        }
    }

    #[test]
    fn a_bunch_climbs() {
        assert!((1..10).all(|n| banana(n + 1)[0].from > banana(n)[0].from));
    }
}
