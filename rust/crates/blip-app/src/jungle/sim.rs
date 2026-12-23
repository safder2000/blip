//! How a vehicle drives: a body on two sprung wheels, tyres that slip, an engine behind a clutch and
//! a gearbox. The same steps of a fixed length whoever drives, so the simulated driver (`driver`)
//! meets exactly the track people do.
//!
//! One pedal. Held: gas, and in the air the nose comes up. Let go: it rolls, and the nose drops.
//! x goes right, y up, an angle up is positive.

use super::cars::{fitted, Car, Setup, Tyre, TYRES};
use super::garage::Stance;
use super::track::{Ground, Track};

/// seconds a step
pub const STEP: f64 = 1.0 / 960.0;
pub const GRAVITY: f64 = 195.0;
/// a wheel weighs this much of the whole vehicle
const WHEEL: f64 = 0.07;

#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel {
    /// how far it hangs down from its bolt, and how fast that changes
    pub hang: f64,
    pub sink: f64,
    /// how fast it turns (radians a second, forwards) and how far it has turned
    pub spin: f64,
    pub turn: f64,
    /// touching what, and how hard
    pub on: Option<Ground>,
    pub load: f64,
    /// how much faster its rim goes than the ground under it
    pub slip: f64,
    /// where it is
    pub at: (f64, f64),
}

#[derive(Clone, Copy, Debug)]
pub struct Engine {
    /// turns a minute
    pub rpm: f64,
    /// 0 is first
    pub gear: usize,
    /// seconds left of changing gear, and since the last change
    pub shifting: f64,
    since: f64,
    /// how far the throttle is open, 0..1
    pub gas: f64,
}

/// What happened in a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hits {
    /// a wheel came down hard: how fast
    pub thud: f64,
    /// a wheel drove into water: how fast
    pub splash: f64,
}

#[derive(Clone)]
pub struct Sim {
    pub on: Setup,
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub a: f64,
    pub w: f64,
    pub wheels: [Wheel; 2],
    pub engine: Engine,
    /// seconds in the air, and how far it has turned over up there
    pub air: f64,
    pub flip: f64,
    /// how long it has been lying there
    lying: f64,
    /// the wheels spin and it gets nowhere: they dig themselves down to firm ground
    dug: f64,
    /// the pet hit its head: it's out
    pub tipped: bool,
    /// bridges give way under the wheels
    pub decks: Decks,
    pub hits: Hits,
}

/// The planks of the rope bridges near the vehicle: how far each is pushed down, and how fast.
#[derive(Clone, Default)]
pub struct Decks(Vec<Deck>);

#[derive(Clone)]
struct Deck {
    x0: f64,
    x1: f64,
    y: Vec<f64>,
    v: Vec<f64>,
}

/// one plank to the next
pub const PLANK: f64 = 6.0;

impl Decks {
    /// How far the deck is down at `x` (0: no bridge there).
    pub fn at(&self, x: f64) -> f64 {
        for d in &self.0 {
            if x > d.x0 && x < d.x1 {
                let k = (x - d.x0) / PLANK;
                let i = (k as usize).min(d.y.len() - 2);
                return d.y[i] + (d.y[i + 1] - d.y[i]) * (k - i as f64).min(1.0);
            }
        }
        0.0
    }

    fn press(&mut self, x: f64, load: f64) {
        for d in &mut self.0 {
            if x > d.x0 && x < d.x1 {
                let k = (x - d.x0) / PLANK;
                let i = (k as usize).min(d.y.len() - 2);
                let t = (k - i as f64).min(1.0);
                d.v[i] -= load * (1.0 - t) * STEP * 1.6;
                d.v[i + 1] -= load * t * STEP * 1.6;
            }
        }
    }

    fn step(&mut self) {
        for d in &mut self.0 {
            let n = d.y.len();
            for i in 1..n - 1 {
                // the ropes pull each plank back between its neighbours
                let pull = 5200.0 * (d.y[i - 1] + d.y[i + 1] - 2.0 * d.y[i]) - 26.0 * d.y[i] - 5.0 * d.v[i];
                d.v[i] += pull * STEP;
            }
            for i in 1..n - 1 {
                d.y[i] = (d.y[i] + d.v[i] * STEP).clamp(-9.0, 4.0);
            }
        }
    }

    fn near(&mut self, x: f64, t: &Track) {
        self.0.retain(|d| d.x1 > x - 900.0 && d.x0 < x + 400.0);
        for (x0, x1) in t.bridges(x - 60.0, x + 120.0) {
            if !self.0.iter().any(|d| d.x0 == x0) {
                let n = ((x1 - x0) / PLANK).ceil() as usize + 1;
                self.0.push(Deck { x0, x1, y: vec![0.0; n], v: vec![0.0; n] });
            }
        }
    }
}

impl Sim {
    /// Standing still at `x`.
    pub fn new(on: impl Into<Setup>, x: f64, t: &Track) -> Sim {
        let on = on.into();
        let c = fitted(on);
        let slope = ((t.height(x + 14.0) - t.height(x - 14.0)) / 28.0).atan();
        let wheel = Wheel { hang: c.travel - c.sag, ..Wheel::default() };
        let engine = Engine { rpm: c.idle, gear: 0, shifting: 0.0, since: 9.0, gas: 0.0 };
        let mut s = Sim {
            on,
            x,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            a: slope,
            w: 0.0,
            wheels: [wheel; 2],
            engine,
            air: 0.0,
            flip: 0.0,
            lying: 0.0,
            dug: 0.0,
            tipped: false,
            decks: Decks::default(),
            hits: Hits::default(),
        };
        // down until something touches
        s.y = t.height(x) + c.height() + 14.0;
        s.decks.near(x, t);
        while s.y > 0.0 && (0..2).all(|i| s.touch(t, s.hub(i), s.radius(i)).is_none()) {
            s.y -= 0.25;
        }
        s.y += 0.2;
        s
    }

    /// Another vehicle, or something else on it, in the same place and just as fast.
    pub fn swap(&self, on: Setup, t: &Track) -> Sim {
        let mut n = Sim::new(on, self.x, t);
        let up = (self.y - t.height(self.x) - self.spec().height()).max(0.0);
        (n.y, n.vx, n.vy, n.a, n.w) = (n.y + up + 5.0, self.vx, self.vy.max(0.0), if self.grounded() { n.a } else { self.a }, 0.0);
        n.decks = self.decks.clone();
        for i in 0..2 {
            n.wheels[i].spin = self.vx / n.radius(i);
        }
        n
    }

    pub fn spec(&self) -> &'static Car {
        fitted(self.on)
    }
    pub fn tyres(&self) -> &'static Tyre {
        &TYRES[self.on.tyre]
    }
    pub fn radius(&self, i: usize) -> f64 {
        self.spec().r[i] * self.tyres().size
    }
    pub fn speed(&self) -> f64 {
        self.vx.hypot(self.vy)
    }

    /// A point of the vehicle, where it is now.
    pub fn at(&self, p: (f64, f64)) -> (f64, f64) {
        let (s, c) = self.a.sin_cos();
        (self.x + p.0 * c - p.1 * s, self.y + p.0 * s + p.1 * c)
    }

    /// The middle of a wheel.
    pub fn hub(&self, i: usize) -> (f64, f64) {
        let (x, y) = self.spec().axles[i];
        // (bigger tyres lift it, they don't dig in)
        self.at((x, y - self.wheels[i].hang))
    }

    /// All its picture needs to know.
    pub fn stance(&self) -> Stance {
        let hub = |i: usize| (self.hub(i).0 - self.x, self.hub(i).1 - self.y);
        Stance { on: self.on, a: self.a, hubs: [hub(0), hub(1)], turns: [self.wheels[0].turn, self.wheels[1].turn] }
    }

    pub fn grounded(&self) -> bool {
        self.wheels.iter().any(|w| w.on.is_some())
    }

    /// What a circle touches: how deep it's in, which way is out, and where.
    fn touch(&self, t: &Track, (x, y): (f64, f64), r: f64) -> Option<(f64, (f64, f64), f64)> {
        let decks = &self.decks;
        let h = |x: f64| t.height(x) + decks.at(x);
        if y - h(x) > r + 24.0 {
            return None;
        }
        let mut best: Option<(f64, (f64, f64), f64)> = None;
        let first = ((x - r) / super::track::DX).floor() as i64;
        let last = ((x + r) / super::track::DX).ceil() as i64;
        let mut a = (first as f64 * super::track::DX, 0.0);
        a.1 = h(a.0);
        let under = y < h(x);
        for i in first..last {
            let bx = (i + 1) as f64 * super::track::DX;
            let b = (bx, h(bx));
            let (ex, ey) = (b.0 - a.0, b.1 - a.1);
            let k = (((x - a.0) * ex + (y - a.1) * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
            let (px, py) = (a.0 + ex * k, a.1 + ey * k);
            let (dx, dy) = (x - px, y - py);
            let d = dx.hypot(dy);
            let (deep, n) = if under {
                // (the middle's below the ground: straight out of it)
                let l = ex.hypot(ey);
                (r + d, (-ey / l, ex / l))
            } else if d > 1e-6 {
                (r - d, (dx / d, dy / d))
            } else {
                (r, (0.0, 1.0))
            };
            let better = match best {
                None => deep > 0.0,
                Some(b) => if under { deep < b.0 } else { deep > b.0 },
            };
            if better {
                best = Some((deep, n, px));
            }
            a = b;
        }
        best
    }

    /// One step of `STEP` seconds.
    pub fn step(&mut self, t: &Track, gas: bool) {
        const H: f64 = STEP;
        let (car, tyre) = (self.spec(), self.tyres());
        self.hits = Hits::default();
        self.decks.near(self.x, t);
        let (sn, cs) = self.a.sin_cos();
        let (fwd, up) = ((cs, sn), (-sn, cs));
        let (mut fx, mut fy, mut tq) = (0.0, -GRAVITY, 0.0);
        let speed = self.speed();

        let push = self.drive(gas);
        let was_air = !self.grounded();
        self.dug = if gas && !was_air && speed < 26.0 { (self.dug + H).min(4.0) } else { (self.dug - 1.5 * H).max(0.0) };
        let firm = 1.0 + 0.45 * (self.dug - 0.8).max(0.0);
        let still = !gas && speed < 9.0;
        let mut touching = false;
        for i in 0..2 {
            let (bx, by) = car.axles[i];
            let mut wh = self.wheels[i];
            let r = car.r[i] * tyre.size;
            let hub = self.hub(i);
            let arm = (bx, by - wh.hang);
            // how fast the hub goes: with the body, round with it, and along its spring
            let v = (
                self.vx - self.w * (hub.1 - self.y) - wh.sink * up.0,
                self.vy + self.w * (hub.0 - self.x) - wh.sink * up.1,
            );
            let inertia = WHEEL * tyre.weight * r * r * 0.7;
            let mut turn = push * car.drive[i];
            let (mut on_up, mut on_fwd) = (0.0, 0.0);
            let was_on = wh.on.is_some();
            wh.on = None;
            wh.load = 0.0;
            wh.slip = 0.0;
            wh.at = hub;
            if let Some((deep, n, px)) = self.touch(t, hub, r) {
                touching = true;
                let ground = t.ground(px);
                let vn = v.0 * n.0 + v.1 * n.1;
                let stiff = 420.0 / tyre.soft;
                let load = (stiff * deep - 5.5 / tyre.soft.sqrt() * vn).clamp(0.0, 4200.0);
                let along = (n.1, -n.0);
                let vt = v.0 * along.0 + v.1 * along.1;
                let slip = wh.spin * r - vt;
                // it grips up to a point, and a little less once it's spinning
                let k = slip / 9.0;
                let hold = k / (1.0 + k.abs()) * if k.abs() > 4.0 { 0.9 } else { 1.0 };
                let mut grip = (tyre.on(ground) * firm).min(tyre.on(ground).max(1.25)) * load * hold * 1.12;
                // (never so much that it would slip the other way)
                let most = slip.abs() / ((r * r / inertia + 1.6) * H);
                grip = grip.clamp(-most, most);
                turn -= grip * r;
                // rolling, and mud and water holding it back
                let wet = match ground {
                    Ground::Mud => 0.85 * tyre.drag,
                    Ground::Stream => 0.5 * tyre.drag,
                    _ => 0.0,
                };
                let back = -vt * wet - (vt / (1.0 + vt.abs())) * load * tyre.roll;
                let f = (n.0 * load + along.0 * (grip + back), n.1 * load + along.1 * (grip + back));
                on_up = f.0 * up.0 + f.1 * up.1;
                on_fwd = f.0 * fwd.0 + f.1 * fwd.1;
                wh.on = Some(ground);
                wh.load = load;
                wh.slip = slip;
                if !was_on {
                    self.hits.thud = self.hits.thud.max(-vn);
                    if ground == Ground::Stream {
                        self.hits.splash = self.hits.splash.max(speed);
                    }
                }
                self.decks.press(px, load);
            }
            // water over the wheels holds it back too
            let deep = (t.water(hub.0) - (hub.1 - r)).clamp(0.0, 2.0 * r) / (2.0 * r);
            if deep > 0.0 {
                let k = 1.5 * deep * tyre.drag;
                fx -= v.0 * k * 0.5;
                fy -= v.1 * k * 0.5 - 40.0 * deep * (tyre.size - 0.95).max(0.0) * 6.0;
            }
            // the spring: pushes the wheel down and the body up
            let stiff = GRAVITY * 0.5 / car.sag;
            let rub = 2.0 * car.damp * (stiff * 0.5).sqrt();
            let mut push = stiff * (car.travel - wh.hang) - rub * wh.sink * if wh.sink < 0.0 { 0.8 } else { 1.5 };
            if wh.hang < 0.0 {
                // right down on its stop
                push += 1500.0 * -wh.hang - 14.0 * wh.sink.min(0.0);
            }
            push = push.max(0.0);
            wh.sink += (push - on_up) / WHEEL * H - GRAVITY * cs.max(0.0) * H * 0.2;
            wh.hang += wh.sink * H;
            if wh.hang > car.travel {
                wh.hang = car.travel;
                wh.sink = wh.sink.min(0.0);
            }
            if wh.hang < -2.5 {
                wh.hang = -2.5;
                wh.sink = wh.sink.max(0.0);
            }
            fx += up.0 * push + fwd.0 * on_fwd;
            fy += up.1 * push + fwd.1 * on_fwd;
            tq += bx * push - arm.1 * on_fwd;
            // standing still it stays where it is
            if still {
                let stop = (wh.spin.abs() * inertia / H).min(260.0 * r * 0.5);
                turn -= stop * wh.spin.signum();
            }
            wh.spin += turn / inertia * H;
            wh.spin *= 1.0 - 0.12 * H;
            wh.turn += wh.spin * H;
            self.wheels[i] = wh;
        }
        // (the reaction to the engine's push on the wheels)
        tq += push * 0.55;

        // parts that scrape along
        let mut scraping = false;
        let head = car.head();
        for (i, p) in car.hull.iter().chain(std::iter::once(&head)).enumerate() {
            let at = self.at(*p);
            let ground = t.height(at.0) + self.decks.at(at.0);
            let deep = ground - at.1;
            if deep <= 0.0 {
                continue;
            }
            scraping = true;
            let slope = (t.height(at.0 + 2.0) - t.height(at.0 - 2.0)) / 4.0;
            let l = (1.0 + slope * slope).sqrt();
            let n = (-slope / l, 1.0 / l);
            let r = (at.0 - self.x, at.1 - self.y);
            let v = (self.vx - self.w * r.1, self.vy + self.w * r.0);
            let vn = v.0 * n.0 + v.1 * n.1;
            let load = (900.0 * deep.min(6.0) / l - 16.0 * vn).max(0.0);
            let vt = v.0 * n.1 - v.1 * n.0;
            let rub = -(vt / (4.0 + vt.abs())) * load * 0.45;
            let f = (n.0 * load + n.1 * rub, n.1 * load - n.0 * rub);
            fx += f.0;
            fy += f.1;
            tq += r.0 * f.1 - r.1 * f.0;
            if i == car.hull.len() && cs < 0.75 {
                self.tipped = true;
            }
        }

        // near the top of the strip the leaves hold it down: nothing goes above that
        let top = self.at(head).1.max(self.y);
        let room = super::track::TOP - 6.0 - top;
        if room < 16.0 && self.vy > 0.0 {
            fy -= (16.0 - room) * self.vy * 0.55;
        }
        fx -= car.air * self.vx * speed;
        fy -= car.air * self.vy * speed;

        if !touching && !scraping {
            self.air += H;
            self.flip += self.w * H;
            // the pedal turns it, gently at first: a little hop shouldn't throw it over
            let ease = ((self.air - 0.05) / 0.35).clamp(0.0, 1.0);
            // (held on in a long jump, the pet tucks in and it comes round faster: short hops stay
            // easy to steer, and there's time for a whole turn in a big one)
            let want = if gas { car.up * tuck(self.air) } else { car.down };
            // (let go in the middle of a fast turn, and it's caught quickly)
            let catch = if !gas && self.w > 3.0 { CATCH } else { 1.0 };
            self.w += (want - self.w) * car.turn * catch * ease * H;
        } else {
            if touching && was_air {
                self.hits.thud = self.hits.thud.max(1.0);
            }
            self.air = 0.0;
            self.flip = 0.0;
        }
        self.vx += fx * H;
        self.vy += fy * H;
        self.w += tq / car.inertia * H;
        if touching {
            self.w *= 1.0 - 1.4 * H;
        }
        self.w = self.w.clamp(-11.0, 11.0);
        self.x += self.vx * H;
        self.y += self.vy * H;
        self.a += self.w * H;
        if self.a.abs() > std::f64::consts::PI && (touching || scraping) {
            self.a -= std::f64::consts::TAU * self.a.signum();
        }
        self.decks.step();
        // on its side or its back, and not getting up
        self.lying = if scraping && cs < 0.35 { self.lying + if cs < 0.0 { 3.0 * H } else { H } } else { 0.0 };
        if self.lying > 0.36 {
            self.tipped = true;
        }
        // the start of the world
        if self.x < t.start() + 30.0 {
            self.x = t.start() + 30.0;
            self.vx = self.vx.max(0.0);
        }
    }

    /// What there is to hear of the engine: its revs a minute, and how hard it works (0..1). The
    /// top gear is a long one, so it can stay in it for minutes without screaming.
    pub fn heard(&self) -> (f64, f64) {
        let (e, car) = (&self.engine, self.spec());
        let rpm = if e.gear + 1 == car.gears.len() { (e.rpm * 0.78).max(car.idle) } else { e.rpm };
        let work = e.gas * (0.3 + 0.7 * strength(e.rpm / car.red));
        (rpm, if e.shifting > 0.0 { work * 0.25 } else { work })
    }

    /// The engine, clutch and gearbox for a step. How hard the wheels are turned.
    fn drive(&mut self, gas: bool) -> f64 {
        const H: f64 = STEP;
        const RAD: f64 = std::f64::consts::TAU / 60.0;
        let (car, tyre) = (self.spec(), self.tyres());
        let r = (0..2).map(|i| car.drive[i] * car.r[i] * tyre.size).sum::<f64>();
        let turning: f64 = (0..2).map(|i| car.drive[i] * self.wheels[i].spin).sum();
        let inertia: f64 = 1.0 / (0..2).map(|i| car.drive[i] * car.drive[i] / (WHEEL * tyre.weight * (car.r[i] * tyre.size).powi(2) * 0.7)).sum::<f64>();
        let (idle, red) = (car.idle * RAD, car.red * RAD);
        let ratio = |g: usize| red / (car.gears[g] / r);
        let most = car.pull * r / ratio(0);
        let slip = self.wheels.iter().zip(car.drive).filter(|w| w.1 > 0.0 && w.0.on.is_some()).map(|w| w.0.slip.abs()).fold(0.0, f64::max);
        let grounded = self.grounded();
        let going = self.speed();
        // (what it takes to keep going up here)
        let uphill = GRAVITY * self.a.sin().max(0.0) * 1.12 + 12.0;
        let e = &mut self.engine;
        e.gas += (gas as u8 as f64 - e.gas) * (1.0 - (-H * 16.0).exp());
        let mut rev = e.rpm * RAD;
        // which gear
        e.since += H;
        if e.shifting > 0.0 {
            e.shifting -= H;
        } else if grounded && e.since > 0.3 {
            let v = turning * r;
            // up: at the top of this one, if the next one still pulls it up the hill
            let next = |g: usize| {
                let k = v / car.gears[g];
                car.pull * car.gears[0] / car.gears[g] * strength(k)
            };
            if gas && e.gear + 1 < car.gears.len() && rev > 0.93 * red && slip < 30.0 && going > 0.8 * car.gears[e.gear] && next(e.gear + 1) > uphill {
                e.gear += 1;
                (e.shifting, e.since) = (car.shift, 0.0);
            } else if e.gear > 0 && v < car.gears[e.gear - 1] * if gas { 0.66 } else { 0.5 } {
                e.gear -= 1;
                (e.shifting, e.since) = (car.shift * 0.7, 0.0);
            }
        }
        let shifting = e.shifting > 0.0;
        let gas = if shifting { e.gas * 0.12 } else { e.gas };
        // what the engine gives: most in the middle, nothing past the red
        let k = rev / red;
        let mut torque = most * (gas * strength(k) - 0.16 * (1.0 - gas) * k);
        // (idling keeps it running)
        torque += most * 0.9 * (1.0 - rev / idle).clamp(0.0, 0.5);
        let flywheel = most * 0.42 / red;
        rev += torque / flywheel * H;
        // the clutch: bites as the revs come up, and lets go while a gear is changed
        if shifting {
            // (and the engine comes down, or up, to what the next one needs)
            rev += ((turning * ratio(e.gear)).clamp(idle, red) - rev) * (1.0 - (-3.2 * H / car.shift).exp());
        }
        let bite = if shifting { 0.0 } else { ((rev - idle * 0.95) / (idle * 0.7)).clamp(0.0, 1.0) };
        let g = ratio(e.gear);
        let apart = rev - turning * g;
        let give = 1.0 / flywheel + g * g / inertia;
        let hold = 1.7 * most * bite;
        let through = (apart * (1.0 - (-90.0 * H).exp()) / give / H).clamp(-hold * 0.5, hold);
        rev = (rev - through / flywheel * H).clamp(idle * 0.55, red * 1.04);
        e.rpm = rev / RAD;
        through * g
    }
}

/// how much quicker a fast turn stops than it starts
pub const CATCH: f64 = 1.8;

/// In a jump with the gas held: so many times as fast it comes round after this long in the air.
pub fn tuck(air: f64) -> f64 {
    1.0 + 2.6 * (air - 0.32).clamp(0.0, 0.8)
}

/// How strong an engine is at `k` of its top speed: most in the middle, nothing past the red.
fn strength(k: f64) -> f64 {
    ((1.0 - ((k - 0.62) / 0.95).powi(2)) * (1.0 - ((k - 0.99) / 0.03).clamp(0.0, 1.0))).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::super::cars::CARS;
    use super::super::driver;
    use super::super::track::Leg;
    use super::*;

    /// What's sold as a bigger engine is one, in every vehicle; and long springs bounce less.
    #[test]
    fn what_you_buy_makes_a_difference() {
        let t = Track::new(1, (0..3).map(Leg::level).collect());
        for (car, spec) in CARS.iter().enumerate() {
            let far = |engine: bool| {
                let mut s = Sim::new(Setup { engine, ..(car, 0).into() }, 60.0, &t);
                let mut early = 0.0;
                for i in 0..960 * 14 {
                    s.step(&t, true);
                    if i == 960 * 5 {
                        early = s.x;
                    }
                }
                (early, s.vx)
            };
            let (plain, big) = (far(false), far(true));
            assert!(big.0 > plain.0 * 1.02 && big.1 > plain.1 * 1.05, "{}: {plain:?} and {big:?}", spec.name);
            let bounce = |springs: bool| {
                let mut s = Sim::new(Setup { springs, ..(car, 0).into() }, 400.0, &t);
                s.y += 45.0;
                (0..960 * 2).fold(0.0f64, |m, _| {
                    s.step(&t, false);
                    m.max(s.vy)
                })
            };
            let (short, long) = (bounce(false), bounce(true));
            assert!(long < 0.85 * short, "{}: up again with {short}, and with {long}", spec.name);
        }
        // and with the pedal down all the time they keep it on its wheels more often
        let legs: Vec<Leg> = std::thread::scope(|s| {
            let all: Vec<_> = (0..16u64).map(|i| s.spawn(move || driver::stretch(300 + i, 3 + 7 * (i as u32 % 5)))).collect();
            all.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let tips = |springs: bool| -> u32 {
            let legs = &legs;
            let one = move |car: usize| legs.iter().map(|l| driver::drive(&Track::new(0, vec![l.clone()]), Setup { springs, ..(car, 0).into() }, driver::Style::Flat, 60.0, 9).tipped).sum::<u32>();
            std::thread::scope(|s| {
                let all: Vec<_> = (0..CARS.len()).map(|c| s.spawn(move || one(c))).collect();
                all.into_iter().map(|h| h.join().unwrap()).sum()
            })
        };
        let (short, long) = (tips(false), tips(true));
        println!("tips over {short} times, with long springs {long}");
        assert!(long * 10 < short * 9, "{short} and {long}");
    }
}
