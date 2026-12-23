//! The vehicles and the tyres: numbers only. How they drive is in `sim`, how they look in `garage`.
//! A unit is a pixel of the game (12 of them are a metre), measured from the vehicle's middle of
//! weight, y up.

use super::track::Ground;

pub struct Car {
    /// (for the log: the game itself never says it)
    pub name: &'static str,
    /// how hard it is to turn over: the square of how far from the middle its weight sits
    pub inertia: f64,
    /// where its springs are bolted on: the back wheel's, the front wheel's
    pub axles: [(f64, f64); 2],
    /// how big its wheels are
    pub r: [f64; 2],
    /// how far a wheel can move up and down, how far it sinks in standing still, how much it wallows
    pub travel: f64,
    pub sag: f64,
    pub damp: f64,
    /// which wheels are driven, and how much each gets
    pub drive: [f64; 2],
    /// how fast it gets in each gear, units a second
    pub gears: &'static [f64],
    /// how hard it pulls in first
    pub pull: f64,
    /// how long a gear change takes
    pub shift: f64,
    /// the engine: cylinders, idling and flat out (turns a minute)
    pub cylinders: u32,
    pub idle: f64,
    pub red: f64,
    /// air holding it back
    pub air: f64,
    /// in the air: how fast the nose comes up with gas, and drops without (radians a second), and
    /// how quickly it gets to that
    pub up: f64,
    pub down: f64,
    pub turn: f64,
    /// where the pet sits (the bottom of it)
    pub seat: (f64, f64),
    /// where the smoke comes out
    pub pipe: (f64, f64),
    /// parts that can scrape the ground
    pub hull: &'static [(f64, f64)],
}

impl Car {
    /// The top of the pet's head: when that hits the ground, it tumbles out.
    pub fn head(&self) -> (f64, f64) {
        (self.seat.0, self.seat.1 + 12.0)
    }
    /// From the ground to its middle, standing still.
    pub fn height(&self) -> f64 {
        let (x0, x1) = (self.axles[0].0, self.axles[1].0);
        let at = |i: usize| self.r[i] + self.travel - self.sag - self.axles[i].1;
        at(0) + (at(1) - at(0)) * (0.0 - x0) / (x1 - x0)
    }
}

pub const CARS: [Car; 4] = [
    Car {
        name: "jeep",
        inertia: 165.0,
        axles: [(-13.0, -1.0), (13.5, -1.0)],
        r: [6.0, 6.0],
        travel: 6.5,
        sag: 3.0,
        damp: 0.42,
        drive: [0.55, 0.45],
        gears: &[56.0, 92.0, 130.0, 168.0, 205.0],
        pull: 300.0,
        shift: 0.17,
        cylinders: 4,
        idle: 850.0,
        red: 5200.0,
        air: 0.00075,
        up: 4.6,
        down: -1.9,
        turn: 3.2,
        seat: (-4.0, 1.0),
        pipe: (-23.0, -4.0),
        hull: &[(-21.0, -2.0), (-20.0, 5.0), (21.0, -2.0), (20.0, 4.0), (0.0, -4.0), (7.0, 13.0)],
    },
    Car {
        name: "buggy",
        inertia: 108.0,
        axles: [(-11.5, -0.5), (14.5, -1.0)],
        r: [6.5, 5.0],
        travel: 8.5,
        sag: 3.8,
        damp: 0.36,
        drive: [1.0, 0.0],
        gears: &[66.0, 116.0, 172.0, 240.0],
        pull: 330.0,
        shift: 0.13,
        cylinders: 2,
        idle: 1000.0,
        red: 6800.0,
        air: 0.0005,
        up: 5.6,
        down: -2.0,
        turn: 4.4,
        seat: (-3.0, -1.5),
        pipe: (-21.5, 9.0),
        hull: &[(-17.0, 0.0), (20.0, -2.0), (2.0, -4.0), (-9.0, 12.0), (4.0, 12.0)],
    },
    Car {
        name: "monster truck",
        inertia: 300.0,
        axles: [(-15.0, -1.5), (15.5, -1.5)],
        r: [9.5, 9.5],
        travel: 8.5,
        sag: 4.0,
        damp: 0.5,
        drive: [0.5, 0.5],
        gears: &[52.0, 98.0, 158.0],
        pull: 380.0,
        shift: 0.28,
        cylinders: 8,
        idle: 650.0,
        red: 4200.0,
        air: 0.0012,
        up: 3.4,
        down: -1.7,
        turn: 2.4,
        seat: (-1.0, 3.0),
        pipe: (-13.5, 16.0),
        hull: &[(-22.0, 0.0), (-21.0, 8.0), (22.0, 0.0), (21.0, 7.0), (0.0, -3.0), (9.0, 16.0)],
    },
    Car {
        name: "motorbike",
        inertia: 92.0,
        axles: [(-11.5, -2.0), (12.5, -1.0)],
        r: [6.5, 6.5],
        travel: 7.5,
        sag: 3.4,
        damp: 0.4,
        drive: [1.0, 0.0],
        gears: &[62.0, 96.0, 132.0, 170.0, 208.0, 246.0],
        pull: 290.0,
        shift: 0.09,
        cylinders: 1,
        idle: 1300.0,
        red: 7600.0,
        air: 0.0007,
        up: 7.0,
        down: -2.3,
        turn: 5.5,
        seat: (-4.0, 2.5),
        pipe: (-18.5, -1.4),
        hull: &[(-15.0, 3.0), (0.0, -5.5), (11.0, 9.0)],
    },
];

pub struct Tyre {
    pub name: &'static str,
    /// how it holds on dry earth, mud, wood, stone and a stream's bed
    pub grip: [f64; 5],
    /// how much it's held back by rolling, and by mud and water
    pub roll: f64,
    pub drag: f64,
    /// how big it makes the wheels, how heavy it is to spin up, how soft it is
    pub size: f64,
    pub weight: f64,
    pub soft: f64,
}

impl Tyre {
    pub fn on(&self, g: Ground) -> f64 {
        self.grip[g as usize]
    }
}

pub const TYRES: [Tyre; 4] = [
    //                    earth  mud  wood stone stream
    Tyre { name: "all-round", grip: [1.15, 0.62, 1.05, 1.1, 0.85], roll: 0.018, drag: 1.0, size: 1.0, weight: 1.0, soft: 1.0 },
    Tyre { name: "mud", grip: [1.25, 1.1, 0.85, 0.85, 1.1], roll: 0.05, drag: 0.45, size: 1.08, weight: 1.35, soft: 1.1 },
    Tyre { name: "smooth", grip: [1.0, 0.4, 1.35, 1.4, 0.65], roll: 0.004, drag: 1.25, size: 1.0, weight: 0.75, soft: 0.9 },
    Tyre { name: "balloon", grip: [1.1, 0.8, 1.05, 1.0, 1.0], roll: 0.035, drag: 0.6, size: 1.2, weight: 1.7, soft: 2.4 },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_vehicle_stands_on_its_wheels() {
        for c in &CARS {
            assert!(c.gears.windows(2).all(|g| g[1] > g[0]), "{}", c.name);
            assert!((c.drive[0] + c.drive[1] - 1.0).abs() < 1e-9);
            // nothing scrapes while it's just standing there
            let h = c.height();
            assert!(c.hull.iter().all(|p| p.1 + h > 3.0), "{} drags its belly", c.name);
            assert!(c.height() + c.head().1 < 40.0, "{} is too tall", c.name);
        }
    }

    #[test]
    fn every_tyre_is_best_somewhere() {
        let best = |f: &dyn Fn(&Tyre) -> f64| (0..4).max_by(|a, b| f(&TYRES[*a]).total_cmp(&f(&TYRES[*b]))).unwrap();
        assert_eq!(best(&|t| t.on(Ground::Mud)), 1);
        assert_eq!(best(&|t| t.on(Ground::Wood)), 2);
        assert_eq!(best(&|t| t.on(Ground::Stone)), 2);
        assert_eq!(best(&|t| -t.roll), 2, "smooth ones are the fastest");
        assert_eq!(best(&|t| t.soft), 3, "balloons land the softest");
        // (all-round: never the worst)
        for i in 0..5 {
            assert!(TYRES.iter().any(|t| t.grip[i] < TYRES[0].grip[i]));
        }
    }
}
