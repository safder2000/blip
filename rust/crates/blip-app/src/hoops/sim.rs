//! Hoops' physics: the pet, curled into a ball, flung from a slingshot at a basketball hoop.
//! Screen pixels, y pointing down, seconds.

use blip_core::games::Trick;

// What makes a basket special. How often each really happens is in `odds.rs` (simulated play):
// for someone aiming straight at the hoop, out of 100 baskets about 16 are clean, 14 come off the
// wall right behind the hoop, 1 off the ground, 1 up from below, and none off the far wall or from
// high above: those have to be gone for (and then work out 30 to 80% of the time).
pub const CLEAN: Trick = Trick { name: "CLEAN SHOT", short: "CLEAN", times: 2 };
pub const BOUNCE: Trick = Trick { name: "BOUNCE SHOT", short: "BOUNCE", times: 2 };
/// off the wall the hoop hangs on: often just luck, so less than a real bank shot
pub const BACK_WALL: Trick = Trick { name: "OFF THE WALL", short: "WALL", times: 2 };
pub const BANK: Trick = Trick { name: "BANK SHOT", short: "BANK", times: 3 };
/// a whole screen over the top and back down (there's no ceiling to bounce off)
pub const SKY: Trick = Trick { name: "SKY SHOT", short: "SKY", times: 3 };
pub const CORNER: Trick = Trick { name: "CORNER HOOP", short: "CORNER", times: 3 };
pub const BELOW: Trick = Trick { name: "FROM BELOW", short: "BELOW", times: 5 };

#[derive(Clone, Copy, Debug)]
pub struct Hoop {
    /// left end of the rim (the open side, facing the slingshot)
    pub x: f64,
    /// rim height
    pub y: f64,
    /// width of the opening
    pub w: f64,
    /// backboard height
    pub board_h: f64,
    /// the backboard is on the left (the hoop hangs on the screen's left edge)
    pub board_left: bool,
    /// right up in the corner of the screen, the hardest place
    pub corner: bool,
}

impl Hoop {
    pub fn rim_l(&self) -> (f64, f64) {
        (self.x, self.y)
    }
    pub fn rim_r(&self) -> (f64, f64) {
        (self.x + self.w, self.y)
    }
    pub fn board_x(&self) -> f64 {
        if self.board_left {
            self.x - self.w * 0.08
        } else {
            self.x + self.w + self.w * 0.08
        }
    }
    pub fn board_top(&self) -> f64 {
        self.y - self.board_h * 0.8
    }
    pub fn board_bottom(&self) -> f64 {
        self.y + self.board_h * 0.2
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ev {
    /// hit the ground this hard (px/s)
    Bounce(f64),
    Rim,
    Board,
    /// a side of the screen
    Wall,
    /// went over the top of the screen's (far away) ceiling
    Ceiling,
    /// in: from above, or all the way up through the hoop from below (`Sim::from_below`)
    Score,
    /// came to rest (or took too long): next ball
    Stop,
}

/// What a shot touched on its way, from leaving the slingshot until it went in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Touched {
    pub rim: bool,
    pub board: bool,
    pub ground: bool,
    /// the side of the screen behind the slingshot, or any wall away from the hoop
    pub far_wall: bool,
    /// the side of the screen the hoop hangs on
    pub hoop_wall: bool,
    pub ceiling: bool,
}

impl Touched {
    pub fn nothing(&self) -> bool {
        *self == Touched::default()
    }
}

#[derive(Clone, Debug)]
pub struct Sim {
    pub g: f64,
    pub r: f64,
    pub floor: f64,
    pub left: f64,
    pub right: f64,
    /// the ceiling (Hoops puts it far above the screen, so high shots come back down)
    pub top: f64,
    /// the top edge of the screen
    pub sky: f64,
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub spin: f64,
    pub hoop: Hoop,
    pub flying: bool,
    pub scored: bool,
    /// this basket went up through the hoop
    pub from_below: bool,
    /// what the ball touched before it scored
    pub touched: Touched,
    /// how far over the top of the screen it went before it scored
    pub apex: f64,
    /// its middle came up through the rim, but it isn't clear of the hoop yet
    rising: bool,
    still: f64,
    airtime: f64,
    /// it came down on the ground, this long ago (since it was shot, or since it went in)
    down: Option<f64>,
}

impl Sim {
    pub fn new(r: f64, floor: f64, left: f64, right: f64, top: f64, g: f64, hoop: Hoop) -> Sim {
        Sim { g, r, floor, left, right, top, sky: top, x: 0.0, y: 0.0, vx: 0.0, vy: 0.0, spin: 0.0, hoop, flying: false, scored: false, from_below: false, touched: Touched::default(), apex: f64::MAX, rising: false, still: 0.0, airtime: 0.0, down: None }
    }

    pub fn launch(&mut self, x: f64, y: f64, vx: f64, vy: f64) {
        (self.x, self.y, self.vx, self.vy) = (x, y, vx, vy);
        self.flying = true;
        self.scored = false;
        self.from_below = false;
        self.touched = Touched::default();
        self.apex = y;
        self.rising = false;
        self.still = 0.0;
        self.airtime = 0.0;
        self.down = None;
    }

    /// Down on the ground, without the speed for another bounce.
    pub fn rolling(&self) -> bool {
        self.y + self.r >= self.floor - 0.5 && self.vy == 0.0
    }

    /// Nothing more to see: it has landed, bounced for a moment, and can't go in any more.
    pub fn over(&self) -> bool {
        self.down.is_some_and(|t| t > 0.45) && !self.can_score()
    }

    /// Would it still go in, left alone? The rest of the way is played ahead, in slightly different
    /// steps, so a close call counts as a yes.
    fn can_score(&self) -> bool {
        !self.scored
            && [60.0, 70.0, 50.0].iter().any(|fps| {
                let mut s = self.clone();
                while s.flying && !s.scored {
                    s.step(1.0 / fps);
                }
                s.scored
            })
    }

    /// Bounce off a point (a rim end) if the ball overlaps it.
    fn hit_point(&mut self, px: f64, py: f64, rest: f64) -> bool {
        let (dx, dy) = (self.x - px, self.y - py);
        let d = dx.hypot(dy);
        if d >= self.r || d < 1e-6 {
            return false;
        }
        let (nx, ny) = (dx / d, dy / d);
        self.x = px + nx * self.r;
        self.y = py + ny * self.r;
        let vn = self.vx * nx + self.vy * ny;
        if vn < 0.0 {
            self.vx -= (1.0 + rest) * vn * nx;
            self.vy -= (1.0 + rest) * vn * ny;
            return vn < -40.0;
        }
        false
    }

    /// What was special about the basket it just made.
    pub fn tricks(&self) -> Vec<Trick> {
        let t = self.touched;
        let sky = self.apex + self.r < self.sky - (self.floor - self.sky);
        [(self.from_below, BELOW), (t.far_wall, BANK), (sky, SKY), (self.hoop.corner, CORNER), (t.ground, BOUNCE), (t.hoop_wall, BACK_WALL), (t.nothing(), CLEAN)]
            .into_iter()
            .filter_map(|(did, trick)| did.then_some(trick))
            .collect()
    }

    /// Remember what it touched, until it's in.
    fn touch(&mut self, f: impl FnOnce(&mut Touched)) {
        if !self.scored {
            f(&mut self.touched);
        }
    }

    /// Did the ball just go through the hoop? From above as soon as its middle is through the rim;
    /// from below only once the whole ball is out over the top, so poking it up into the net and
    /// falling back isn't a shot from below (that's an ordinary basket on its way down).
    fn through(&mut self, prev_y: f64) -> bool {
        let hy = self.hoop.y;
        let between = self.x > self.hoop.rim_l().0 && self.x < self.hoop.rim_r().0;
        if between && prev_y > hy && self.y <= hy {
            self.rising = true;
        }
        if self.rising && self.y <= hy - self.r {
            self.rising = false;
            self.from_below = true;
            return true;
        }
        if between && prev_y < hy && self.y >= hy && self.vy > 0.0 {
            if std::mem::take(&mut self.rising) {
                self.touched.rim = true; // it's been in the net already: not a clean one
            }
            return true;
        }
        false
    }

    pub fn step(&mut self, dt: f64) -> Vec<Ev> {
        let mut out = vec![];
        if !self.flying {
            return out;
        }
        let n = (dt / (1.0 / 240.0)).ceil().max(1.0) as usize;
        let h = dt / n as f64;
        for _ in 0..n {
            let prev_y = self.y;
            self.vy += self.g * h;
            self.x += self.vx * h;
            self.y += self.vy * h;
            self.spin += self.vx * h / self.r;
            self.airtime += h;
            if let Some(t) = &mut self.down {
                *t += h;
            }
            if !self.scored {
                self.apex = self.apex.min(self.y);
            }
            // the rim's two ends and the backboard
            let hp = self.hoop;
            let (l, r) = (hp.rim_l(), hp.rim_r());
            if self.hit_point(l.0, l.1, 0.55) || self.hit_point(r.0, r.1, 0.55) {
                self.touch(|t| t.rim = true);
                out.push(Ev::Rim);
            }
            let by = self.y.clamp(hp.board_top(), hp.board_bottom());
            if self.hit_point(hp.board_x(), by, 0.5) {
                self.touch(|t| t.board = true);
                out.push(Ev::Board);
            }
            if !self.scored && self.through(prev_y) {
                self.scored = true;
                self.down = None;
                out.push(Ev::Score);
            }
            // walls and ceiling
            if self.x - self.r < self.left {
                self.x = self.left + self.r;
                self.vx = self.vx.abs() * 0.7;
                self.touch(|t| if hp.board_left { t.hoop_wall = true } else { t.far_wall = true });
                out.push(Ev::Wall);
            } else if self.x + self.r > self.right {
                self.x = self.right - self.r;
                self.vx = -self.vx.abs() * 0.7;
                self.touch(|t| if hp.board_left { t.far_wall = true } else { t.hoop_wall = true });
                out.push(Ev::Wall);
            }
            if self.y - self.r < self.top {
                self.y = self.top + self.r;
                self.vy = self.vy.abs() * 0.6;
                self.touch(|t| t.ceiling = true);
                out.push(Ev::Ceiling);
            }
            // the ground (the taskbar line)
            // (only when coming down: a ball launched low, touching the ground, still flies up)
            if self.y + self.r >= self.floor && self.vy >= 0.0 {
                self.y = self.floor - self.r;
                self.touch(|t| t.ground = true);
                self.down.get_or_insert(0.0);
                if self.vy > 260.0 {
                    out.push(Ev::Bounce(self.vy));
                    self.vy = -self.vy * 0.58;
                    self.vx *= 0.86;
                } else {
                    self.vy = 0.0;
                    self.vx *= 1.0 - 3.5 * h; // rolling to a stop
                }
            }
        }
        let resting = self.y + self.r >= self.floor - 0.5 && self.vy == 0.0 && self.vx.abs() < 25.0;
        self.still = if resting { self.still + dt } else { 0.0 };
        if self.still > 0.3 || self.airtime > 7.0 {
            self.flying = false;
            out.push(Ev::Stop);
        }
        out
    }

    /// A launch velocity (from x, y, at most `vmax`) that scores, if there is one: tries angles
    /// and powers and simulates each. Used by the auto player in tests.
    pub fn solve(&self, x: f64, y: f64, vmax: f64) -> Option<(f64, f64)> {
        self.solve_step(x, y, vmax, 1)
    }

    /// `solve` trying every `step`-th angle and power (coarser = faster).
    pub fn solve_step(&self, x: f64, y: f64, vmax: f64, step: usize) -> Option<(f64, f64)> {
        let left = self.hoop.x + self.hoop.w / 2.0 < x;
        for a in (15..80).step_by(step) {
            for k in (20..=100).step_by(step) {
                let a = (if left { 180 - a } else { a } as f64).to_radians();
                let v = vmax * k as f64 / 100.0;
                let (vx, vy) = (v * a.cos(), -v * a.sin());
                // an ordinary shot: straight in from above, touching nothing
                if self.shoot(x, y, vx, vy, |t| !t.nothing()).is_some_and(|s| s.touched.nothing() && !s.from_below) {
                    return Some((vx, vy));
                }
            }
        }
        None
    }

    /// Simulate a shot: how it was when it went in, or None if it never did (or `give_up` said so).
    pub fn shoot(&self, x: f64, y: f64, vx: f64, vy: f64, give_up: impl Fn(&Touched) -> bool) -> Option<Sim> {
        let mut s = self.clone();
        s.launch(x, y, vx, vy);
        while s.flying {
            s.step(1.0 / 60.0);
            if s.scored {
                return Some(s);
            }
            if give_up(&s.touched) {
                break;
            }
        }
        None
    }
}

#[cfg(test)]
#[path = "odds.rs"]
mod odds;

#[cfg(test)]
mod tests {
    use super::*;

    fn court() -> Sim {
        let hoop = Hoop { x: 1300.0, y: 450.0, w: 95.0, board_h: 80.0, board_left: false, corner: false };
        Sim::new(30.0, 1040.0, 0.0, 1920.0, 0.0, 2000.0, hoop)
    }

    fn run(s: &mut Sim) -> Vec<Ev> {
        let mut all = vec![];
        for _ in 0..1200 {
            let e = s.step(1.0 / 60.0);
            let stop = e.contains(&Ev::Stop);
            all.extend(e);
            if stop {
                break;
            }
        }
        all
    }

    #[test]
    fn dropped_through_the_middle_scores() {
        let mut s = court();
        s.launch(1300.0 + 47.5, 200.0, 0.0, 0.0);
        let ev = run(&mut s);
        assert!(ev.contains(&Ev::Score), "{ev:?}");
        assert!(ev.contains(&Ev::Stop));
    }

    /// The pet is back in the slingshot long before the ball would lie still, and never a basket
    /// is lost by it: whatever would go in, however late, does.
    #[test]
    fn a_shot_ends_early_but_never_before_it_goes_in() {
        let (mut shots, mut late, mut saved, mut longest) = (0, 0, 0.0, 0.0f64);
        for (a, v, y) in (-30..150).step_by(3).flat_map(|a| (600..3600).step_by(75).flat_map(move |v| [450.0, 900.0].map(|y| (a, v, y)))) {
            let a = (a as f64).to_radians();
            let mut s = court();
            s.hoop.y = y;
            s.launch(150.0, 880.0, v as f64 * a.cos(), -v as f64 * a.sin());
            let mut all = s.clone();
            run(&mut all);
            while s.flying && !s.over() {
                s.step(1.0 / 60.0);
            }
            assert_eq!(s.scored, all.scored, "{a} {v}");
            assert!(!s.scored || s.tricks() == all.tricks(), "{a} {v}");
            shots += 1;
            late += (all.scored && all.touched.ground) as u32;
            saved += all.airtime - s.airtime;
            longest = longest.max(s.airtime);
        }
        println!("{shots} shots, {late} in after touching the ground; {:.1} s sooner on average, the longest took {longest:.1} s", saved / shots as f64);
        assert!(late > 20 && saved / shots as f64 > 1.0);
    }

    #[test]
    fn dropped_on_the_rim_bounces_off() {
        let mut s = court();
        s.launch(1300.0 - 5.0, 200.0, 0.0, 0.0);
        let ev = run(&mut s);
        assert!(ev.contains(&Ev::Rim), "{ev:?}");
    }

    #[test]
    fn a_slingshot_shot_can_score() {
        let s = court();
        let (vx, vy) = s.solve(150.0, 950.0, 1960.0).expect("some shot scores");
        let mut s2 = court();
        s2.launch(150.0, 950.0, vx, vy);
        assert!(run(&mut s2).contains(&Ev::Score));
    }

    #[test]
    fn a_hoop_on_the_left_edge_can_be_scored_from_the_right() {
        let hoop = Hoop { x: 40.0, y: 420.0, w: 95.0, board_h: 80.0, board_left: true, corner: false };
        let s = Sim::new(30.0, 1040.0, 0.0, 1920.0, 0.0, 1700.0, hoop);
        let (vx, vy) = s.solve(800.0, 950.0, 2185.0).expect("some shot scores");
        assert!(vx < 0.0, "shoots to the left");
        let mut s2 = s.clone();
        s2.launch(800.0, 950.0, vx, vy);
        assert!(run(&mut s2).contains(&Ev::Score));
    }

    #[test]
    fn a_low_launch_touching_the_ground_still_flies() {
        let mut s = court();
        // pulled down so far the ball touches the ground, shot up steeply
        s.launch(150.0, 1040.0 - 30.0 + 4.0, 700.0, -2000.0);
        s.step(1.0 / 60.0);
        assert!(s.vy < -1500.0, "kept its upward speed: {}", s.vy);
        let mut top = s.y;
        for _ in 0..120 {
            s.step(1.0 / 60.0);
            top = top.min(s.y);
        }
        assert!(top < 1040.0 - 900.0, "flew high: top {top}");
    }

    #[test]
    fn a_missed_ball_comes_to_rest() {
        let mut s = court();
        s.launch(150.0, 950.0, 600.0, -300.0);
        let ev = run(&mut s);
        assert!(ev.contains(&Ev::Stop) && !ev.contains(&Ev::Score));
        assert!((s.y + s.r - s.floor).abs() < 1.0);
    }

    fn names(s: &Sim) -> Vec<&'static str> {
        s.tricks().iter().map(|t| t.short).collect()
    }

    /// Run a shot to its end: how it was when it went in, and how often it counted.
    fn play(s: &Sim, x: f64, y: f64, vx: f64, vy: f64) -> (Option<Sim>, usize) {
        let mut b = s.clone();
        b.launch(x, y, vx, vy);
        let (mut went_in, mut n) = (None, 0);
        while b.flying {
            for e in b.step(1.0 / 60.0) {
                if e == Ev::Score {
                    n += 1;
                    went_in.get_or_insert_with(|| b.clone());
                }
            }
        }
        (went_in, n)
    }

    #[test]
    fn up_through_the_hoop_and_back_down_is_one_shot_from_below() {
        let s = court();
        // straight up through the middle, high over the rim, and down through it again
        let (b, n) = play(&s, 1347.5, 800.0, 0.0, -1500.0);
        let b = b.expect("counts");
        assert_eq!(n, 1, "one shot, one basket");
        assert!(b.from_below && b.y < s.hoop.y, "counted on its way up");
        assert_eq!(names(&b), ["BELOW", "CLEAN"]);
    }

    #[test]
    fn poking_up_into_the_net_is_not_a_shot_from_below() {
        let s = court();
        // its middle gets 15 px over the rim, half the ball, and it falls back
        let up = (2.0 * s.g * (800.0 - (s.hoop.y - 15.0))).sqrt();
        let (b, n) = play(&s, 1347.5, 800.0, 0.0, -up);
        assert_eq!(n, 1);
        assert!(names(&b.unwrap()).is_empty(), "just a basket, like always");
        // not even its middle gets there: nothing
        let up = (2.0 * s.g * (800.0 - (s.hoop.y + 10.0))).sqrt();
        assert_eq!(play(&s, 1347.5, 800.0, 0.0, -up).1, 0);
    }

    #[test]
    fn a_clean_shot_touches_nothing_and_the_rim_spoils_it() {
        let s = court();
        assert_eq!(names(&play(&s, 1347.5, 200.0, 0.0, 0.0).0.unwrap()), ["CLEAN"]);
        // brushing the rim on the way in
        let b = play(&s, 1300.0 + 27.0, 200.0, 0.0, 0.0).0.expect("rolls in off the rim");
        assert!(b.touched.rim && names(&b).is_empty());
        // off the backboard: a normal basket too
        let b = (0..400).find_map(|i| play(&s, 900.0, 380.0, 900.0 + i as f64, -500.0).0.filter(|b| b.touched.board)).expect("some shot goes in off the board");
        assert!(names(&b).is_empty(), "{:?}", b.touched);
    }

    #[test]
    fn ground_walls_and_sky_are_told_apart() {
        let mut s = court();
        s.hoop.x = 1920.0 - 14.0 - 95.0 * 1.08; // where Hoops hangs it
        s.top = -3.0 * 1040.0;
        let find = |want: &str| {
            for a in -60..175 {
                for k in 15..75 {
                    let (a, v) = ((a as f64).to_radians(), 50.0 * k as f64);
                    if let Some(b) = s.shoot(150.0, 900.0, v * a.cos(), -v * a.sin(), |_| false) {
                        if names(&b).contains(&want) {
                            return b;
                        }
                    }
                }
            }
            panic!("no {want} found");
        };
        assert!(find("BOUNCE").touched.ground);
        assert!(find("WALL").touched.hoop_wall);
        let bank = find("BANK");
        assert!(bank.touched.far_wall && !names(&bank).contains(&"CLEAN"));
        assert!(find("SKY").apex < -1040.0);
        s.hoop.corner = true;
        assert!(names(&play(&s, s.hoop.x + 47.5, 200.0, 0.0, 0.0).0.unwrap()).contains(&"CORNER"));
    }

    #[test]
    fn no_shot_ever_counts_twice() {
        let mut s = court();
        s.hoop.x = 1920.0 - 14.0 - 95.0 * 1.08;
        for y in [250.0, 520.0, 800.0] {
            s.hoop.y = y;
            for a in (-70..178).step_by(4) {
                for k in 5..18 {
                    let (a, v) = ((a as f64).to_radians(), 200.0 * k as f64);
                    let (b, n) = play(&s, 150.0, 900.0, v * a.cos(), -v * a.sin());
                    assert!(n <= 1 && b.is_some() == (n == 1));
                    if let Some(b) = b {
                        let r = blip_core::games::Reward::of(&b.tricks());
                        assert!((1..=6).contains(&r.times) && (r.times >= 5) == b.from_below, "{r:?}");
                    }
                }
            }
        }
    }
}
