//! The engine, made up sample by sample; nothing is recorded. It's built the way a real one makes
//! its noise: every cylinder that fires pushes a puff of gas into the exhaust. The puff is sharper
//! the harder the engine works. The pipe throws part of it back (that's its tone), the silencer
//! takes the edge off, and the body hums along. The revs and the gas come from the simulation, so
//! the note climbs and drops with the gears by itself.
//!
//! Which cylinder fires when is what makes a vehicle recognisable: a jeep's four come evenly, a
//! buggy's two bang one after the other, a truck's eight burble, a motorbike's single one thumps.

use std::f32::consts::{PI, TAU};

use super::cars::{fitted, Car, Setup, CARS};
use super::games::sound::{How, Machine};

/// What the game says: which vehicle, its revs a minute, the gas (0..1), how loud (0..1).
pub fn how(on: Setup, rpm: f64, gas: f64, level: f64) -> How {
    [(on.car + if on.engine { CARS.len() } else { 0 }) as f32, rpm as f32, gas as f32, level as f32]
}

/// The numbers of a vehicle, by what the sound calls it: the second lot has the big engine.
fn numbers(car: usize) -> &'static Car {
    fitted(Setup { engine: car >= CARS.len(), ..(car % CARS.len(), 0).into() })
}

struct Make {
    /// when each cylinder fires, in parts of two turns, and how hard
    fires: &'static [(f32, f32)],
    /// how long a push takes to the end of the pipe and back (seconds), and how much comes back
    pipe: f32,
    back: f32,
    /// the same for the short bit right behind the engine
    header: f32,
    /// what gets through the silencer, idling and flat out (Hz)
    bright: (f32, f32),
    /// what hums along: Hz, how sharply, how much
    body: [(f32, f32, f32); 3],
    /// air rushing in
    intake: f32,
    level: f32,
}

const MAKES: [Make; CARS.len()] = [
    // jeep: four, nearly even, a long pipe
    Make {
        fires: &[(0.0, 1.0), (0.253, 0.86), (0.5, 0.95), (0.748, 0.82)],
        pipe: 0.0093,
        back: 0.52,
        header: 0.0021,
        bright: (420.0, 1700.0),
        body: [(118.0, 2.5, 0.5), (285.0, 3.0, 0.45), (640.0, 3.0, 0.22)],
        intake: 0.10,
        level: 1.0,
    },
    // buggy: two at the back, one after the other, hardly a silencer
    Make {
        fires: &[(0.0, 1.0), (0.46, 0.9)],
        pipe: 0.0047,
        back: 0.6,
        header: 0.0013,
        bright: (650.0, 2600.0),
        body: [(165.0, 3.0, 0.4), (430.0, 3.5, 0.45), (980.0, 3.0, 0.25)],
        intake: 0.14,
        level: 1.0,
    },
    // monster truck: eight, two pipes that don't take turns
    Make {
        fires: &[(0.0, 1.0), (0.125, 0.55), (0.25, 0.95), (0.375, 0.9), (0.5, 0.5), (0.625, 1.0), (0.75, 0.6), (0.875, 0.55)],
        pipe: 0.0118,
        back: 0.56,
        header: 0.0026,
        bright: (380.0, 1500.0),
        body: [(82.0, 2.5, 0.7), (205.0, 3.0, 0.5), (510.0, 3.0, 0.25)],
        intake: 0.09,
        level: 1.0,
    },
    // motorbike: a single big one
    Make {
        fires: &[(0.0, 1.0)],
        pipe: 0.0052,
        back: 0.66,
        header: 0.0011,
        bright: (700.0, 2500.0),
        body: [(190.0, 3.0, 0.5), (520.0, 3.5, 0.5), (1150.0, 3.5, 0.22)],
        intake: 0.12,
        level: 1.0,
    },
];

/// A pipe: what goes in comes back a moment later, duller and upside down.
struct Pipe {
    line: Vec<f32>,
    at: usize,
    dull: f32,
}

impl Pipe {
    fn new(rate: f32) -> Pipe {
        Pipe { line: vec![0.0; (rate * 0.02) as usize + 4], at: 0, dull: 0.0 }
    }
    fn next(&mut self, x: f32, long: f32, back: f32, k: f32) -> f32 {
        let n = self.line.len();
        let d = long.min(n as f32 - 3.0);
        let (i, f) = (d as usize, d.fract());
        let get = |j: usize| self.line[(self.at + n - j) % n];
        let came = get(i) * (1.0 - f) + get(i + 1) * f;
        self.dull += (came - self.dull) * k;
        let y = x - self.dull * back;
        self.at = (self.at + 1) % n;
        self.line[self.at] = y;
        y
    }
}

/// Something that hums along at its own pitch.
#[derive(Clone, Copy, Default)]
struct Hum {
    low: f32,
    band: f32,
}

impl Hum {
    fn next(&mut self, x: f32, hz: f32, sharp: f32, rate: f32) -> f32 {
        let f = 2.0 * (PI * hz / rate).sin();
        self.low += f * self.band;
        let high = x - self.low - self.band / sharp;
        self.band += f * high;
        self.band / sharp
    }
}

pub struct Engine {
    rate: f32,
    car: usize,
    want: How,
    /// it's going away
    off: bool,
    rpm: f32,
    gas: f32,
    /// how loud it is by now
    level: f32,
    /// it was only just started: it roars up once and settles
    fresh: f32,
    /// where in its two turns it is
    turn: f32,
    /// the push that's coming out of a cylinder now
    push: (f32, f32),
    /// how much this one differs from the last, and a slow unevenness when idling
    uneven: f32,
    header: Pipe,
    pipe: Pipe,
    silencer: (f32, f32),
    /// what's left of a standing push (nothing below what can be heard)
    rest: (f32, f32),
    body: [Hum; 3],
    intake: Hum,
    noise: u32,
    /// lifting off at high revs: it crackles a little for a moment
    crackle: f32,
}

/// (loud enough next to the small sounds, never in front of them)
const LOUD: f32 = 0.30;

impl Engine {
    pub fn start() -> Box<dyn Machine> {
        Box::new(Engine::new(48000.0))
    }

    fn new(rate: f32) -> Engine {
        Engine {
            rate,
            car: usize::MAX,
            want: [0.0; 4],
            off: false,
            rpm: 0.0,
            gas: 0.0,
            level: 0.0,
            fresh: 1.0,
            turn: 0.0,
            push: (0.0, 0.0),
            uneven: 0.0,
            header: Pipe::new(rate),
            pipe: Pipe::new(rate),
            silencer: (0.0, 0.0),
            rest: (0.0, 0.0),
            body: [Hum::default(); 3],
            intake: Hum::default(),
            noise: 0x9e37_79b9,
            crackle: 0.0,
        }
    }

    /// -1..1
    fn dice(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

impl Machine for Engine {
    fn set(&mut self, how: Option<How>) {
        self.off = how.is_none();
        if let Some(h) = how {
            if h[2] < 0.3 && self.want[2] >= 0.3 && self.rpm > 0.55 * numbers(self.car).red as f32 {
                self.crackle = 1.0;
            }
            self.want = h;
        }
    }

    fn over(&self) -> bool {
        self.off && self.level < 0.0005
    }

    fn next(&mut self, rate: f32) -> f32 {
        if rate != self.rate {
            // (other speakers)
            *self = Engine { want: self.want, off: self.off, ..Engine::new(rate) };
        }
        let near = |secs: f32| 1.0 - (-1.0 / (secs * rate)).exp();
        let car = (self.want[0] as usize).min(2 * CARS.len() - 1);
        // another vehicle: this one goes quiet first, then the new one starts
        let other = car != self.car;
        if other && self.level < 0.002 {
            let new = Engine::new(rate);
            *self = Engine { car, want: self.want, off: self.off, noise: self.noise, rpm: numbers(car).idle as f32 * 0.5, ..new };
        }
        let goal = if other || self.off { 0.0 } else { self.want[3] };
        self.level += (goal - self.level) * near(if other { 0.02 } else if self.off { 0.07 } else { 0.05 });
        if self.car >= 2 * CARS.len() {
            return 0.0;
        }
        let (m, c) = (&MAKES[self.car % CARS.len()], numbers(self.car));
        // (the big engine: a longer, wider pipe, more air)
        let (deep, wide) = if self.car >= CARS.len() { (1.17, 1.1) } else { (1.0, 1.0) };
        let (idle, red) = (c.idle as f32, c.red as f32);
        self.fresh = (self.fresh - 1.0 / (0.55 * rate)).max(0.0);
        let flare = (self.fresh * PI).sin().max(0.0) * 0.9;
        self.rpm += (self.want[1].clamp(idle * 0.4, red * 1.1).max(idle * (1.0 + flare)) - self.rpm) * near(0.03);
        self.gas += (self.want[2].clamp(0.0, 1.0).max(flare * 0.5) - self.gas) * near(0.02);
        self.crackle = (self.crackle - 1.0 / (0.7 * rate)).max(0.0);
        let revs = ((self.rpm - idle) / (red - idle)).clamp(0.0, 1.1);
        let work = self.gas;

        // ---- the cylinders
        let step = self.rpm * (1.0 + 0.012 * self.uneven * (1.0 - revs)) / 120.0 / rate;
        let was = self.turn;
        self.turn += step;
        let every = 1.0 / (step * rate * m.fires.len() as f32);
        let (slow, fast) = ((-1.0 / (rate * (every * 0.16).clamp(0.0005, 0.0032))).exp(), near(0.00032 - 0.00018 * work));
        self.push.0 *= slow;
        for &(at, hard) in m.fires {
            let at = if at < was { at + 1.0 } else { at };
            if at < was || at >= self.turn {
                continue;
            }
            let (a, b) = (self.dice(), self.dice());
            self.uneven = 0.7 * self.uneven + 0.6 * a;
            let mut p = hard * (0.46 + 0.54 * work) * (1.0 + (0.14 - 0.08 * revs) * b);
            if self.crackle > 0.0 && a > 0.55 {
                p *= 1.0 + 1.5 * self.crackle;
            }
            // (it fired somewhere between two samples)
            self.push.0 += p * slow.powf((self.turn - at) / step);
        }
        self.turn = self.turn.fract();
        self.push.1 += (self.push.0 - self.push.1) * fast;
        let hiss = self.dice();
        let gas = self.push.1 * (1.0 + hiss * (0.10 + 0.22 * work));

        // ---- out through the pipes
        let x = self.header.next(gas, m.header * deep * rate, 0.35, near(1.0 / (TAU * 5200.0)));
        let x = self.pipe.next(x, m.pipe * deep * rate, m.back, near(1.0 / (TAU * 2600.0)));
        // (nobody hears a standing push)
        self.rest.0 += (x - self.rest.0) * near(1.0 / (TAU * 38.0));
        let x = x - self.rest.0;
        self.rest.1 += (x - self.rest.1) * near(1.0 / (TAU * 38.0));
        let x = x - self.rest.1;
        let cut = m.bright.0 + (m.bright.1 - m.bright.0) * (0.62 * work + 0.38 * revs);
        let k = near(1.0 / (TAU * cut));
        self.silencer.0 += (x - self.silencer.0) * k;
        self.silencer.1 += (self.silencer.0 - self.silencer.1) * k;
        let mut y = self.silencer.1;
        for (hum, (hz, sharp, much)) in self.body.iter_mut().zip(m.body) {
            y += hum.next(x, hz / deep, sharp, rate) * much;
        }
        // ---- and in
        let air = self.intake.next(hiss * (0.3 + 0.7 * self.push.1.min(1.0)), 420.0 + 900.0 * revs, 1.6, rate);
        y += air * m.intake * wide * wide * (0.15 + work) * (0.3 + revs);

        let loud = 0.6 + 0.4 * (0.7 * work + 0.3 * revs);
        (y * m.level * wide * loud * 1.3).tanh() * LOUD * self.level
    }
}

#[cfg(test)]
mod tests {
    use super::super::sim::{Sim, STEP};
    use super::super::track::{Leg, Track};
    use super::super::{driver, games::sound::tests::machine};
    use super::*;

    const RATE: usize = 48000;

    /// The vehicles, and then all of them with the big engine.
    fn on(car: usize) -> Setup {
        Setup { engine: car >= CARS.len(), ..(car % CARS.len(), 0).into() }
    }

    /// A drive, as it's heard: the vehicle stands, sets off, goes through its gears, rolls out.
    fn drive(on: impl Into<Setup>, secs: f64, flat: bool) -> (Vec<f32>, Vec<(f64, f64, usize)>) {
        let t = if flat { Track::new(1, vec![Leg::level(0), Leg::level(1), Leg::level(2)]) } else { Track::new(5, (0..4).map(|n| driver::stretch(5, n)).collect()) };
        let mut s = Sim::new(on, 60.0, &t);
        let mut e = Engine::new(RATE as f32);
        let (mut pcm, mut log) = (vec![], vec![]);
        let mut owed = 0.0;
        for i in 0..(secs * 60.0) as usize {
            let now = i as f64 / 60.0;
            let gas = if flat { (1.5..secs - 3.0).contains(&now) } else { now > 1.0 && driver::gas(&s, &t, driver::Style::Careful) };
            owed += 1.0 / 60.0;
            while owed >= STEP {
                owed -= STEP;
                s.step(&t, gas);
            }
            let (rpm, work) = s.heard();
            e.set(Some(how(s.on, rpm, work, 1.0)));
            log.push((now, rpm, s.engine.gear));
            pcm.extend((0..RATE / 60).map(|_| e.next(RATE as f32)));
        }
        (pcm, log)
    }

    fn loud(pcm: &[f32]) -> f32 {
        (pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len() as f32).sqrt()
    }

    #[test]
    fn it_never_clicks_or_gets_too_loud() {
        for car in 0..2 * CARS.len() {
            let (pcm, log) = drive(on(car), 12.0, true);
            let name = format!("{} {car}", CARS[car % CARS.len()].name);
            assert!(log.iter().any(|l| l.2 >= 2), "{name} never gets to third");
            assert!(pcm.iter().all(|x| x.is_finite() && x.abs() < 0.32), "{name}");
            // it starts from nothing, and no sample is far from the one before
            assert!(pcm[..20].iter().all(|x| x.abs() < 0.01), "{name}");
            let jump = pcm.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(jump < 0.08, "{name} jumps {jump}");
            // working hard is louder than standing there, and that can still be heard
            let (idle, hard) = (loud(&pcm[RATE..RATE * 3 / 2]), loud(&pcm[4 * RATE..8 * RATE]));
            assert!(idle > 0.008 && hard > 1.8 * idle && hard < 0.16, "{name}: {idle} standing, {hard} driving");
            assert!((pcm.iter().sum::<f32>() / pcm.len() as f32).abs() < 0.002, "{name} leans to one side");
        }
    }

    /// The note is the revs: up to the end of a gear, and lower in the next one.
    #[test]
    fn it_drops_with_every_gear() {
        for car in 0..2 * CARS.len() {
            let (_, log) = drive(on(car), 12.0, true);
            let up: Vec<usize> = (1..log.len()).filter(|i| log[*i].2 > log[i - 1].2).collect();
            assert_eq!(up.len(), CARS[car % CARS.len()].gears.len() - 1, "{} changes back and forth", CARS[car % CARS.len()].name);
            for (n, i) in up.iter().enumerate() {
                let end = up.get(n + 1).map_or((i + 40).min(log.len()), |j| (*j).min(i + 40));
                let low = log[*i..end].iter().map(|l| l.1).fold(f64::MAX, f64::min);
                assert!(low < 0.86 * log[i - 1].1, "{}: {} to {low} in gear {}", CARS[car % CARS.len()].name, log[i - 1].1, log[*i].2);
            }
        }
    }

    #[test]
    fn it_stops_softly_and_changes_vehicle_softly() {
        let mut e = Engine::new(RATE as f32);
        let mut pcm = vec![];
        let mut run = |e: &mut Engine, h: Option<How>, secs: f64| {
            e.set(h);
            pcm.extend((0..(secs * RATE as f64) as usize).map(|_| e.next(RATE as f32)));
            pcm.len()
        };
        run(&mut e, Some(how(on(0), 3000.0, 1.0, 1.0)), 1.5);
        run(&mut e, Some(how(on(2), 2000.0, 1.0, 1.0)), 1.5);
        assert_eq!(e.car, 2);
        run(&mut e, None, 1.0);
        assert!(e.over());
        assert!(pcm.windows(2).all(|w| (w[1] - w[0]).abs() < 0.08));
        assert!(pcm[pcm.len() - 1000..].iter().all(|x| x.abs() < 0.001));
    }

    /// Through the same mixer as everything else, at Blip's volume.
    #[test]
    fn it_runs_in_the_mixer() {
        let pcm = machine(Engine::start, &[(0.0, Some(how(on(0), 2500.0, 1.0, 1.0))), (1.0, None)], 2.0);
        assert!(loud(&pcm[RATE / 2..RATE]) > 0.002 && pcm[RATE * 3 / 2..].iter().all(|x| x.abs() < 0.0005));
    }

    /// `BLIP_SHOT=folder cargo test ... engine_wav -- --ignored --nocapture`: a drive in each to
    /// listen to and look at, with its revs next to it.
    #[test]
    #[ignore]
    fn engine_wav() {
        let Some(dir) = std::env::var_os("BLIP_SHOT").map(std::path::PathBuf::from) else { return };
        std::thread::scope(|s| {
            for (car, flat) in (0..2 * CARS.len()).flat_map(|c| [(c, true), (c, false)]) {
                let dir = &dir;
                s.spawn(move || {
                    let t0 = std::time::Instant::now();
                    let (pcm, log) = drive(on(car), if flat { 14.0 } else { 20.0 }, flat);
                    let took = t0.elapsed().as_secs_f64() / (pcm.len() as f64 / RATE as f64);
                    let name = format!("engine-{}{}-{}", CARS[car % CARS.len()].name.replace(' ', "-"), if car >= CARS.len() { "-big" } else { "" }, if flat { "flat" } else { "track" });
                    let _ = std::fs::write(dir.join(format!("{name}.wav")), super::super::games::sound::wav(&pcm));
                    let _ = std::fs::write(dir.join(format!("{name}.txt")), log.iter().map(|l| format!("{:.3} {:.0} {}\n", l.0, l.1, l.2)).collect::<String>());
                    println!("{name}: takes {:.2}% of a processor", took * 100.0);
                });
            }
        });
    }
}
