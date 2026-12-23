//! The pet's life: needs that drop over time, care, getting sick, sleeping, growing up and (if
//! nobody cares for it) floating off to the pet planet. Ported from the simulation and care parts
//! of `blip/app.py`; stored in `state.json` with the same fields.
//!
//! Nothing here draws or moves anything: methods return [`Ev`]ents (chirp, signboard, sparkles,
//! sound, a new poop...) and [`BodyCmd`]s (eat, play, sleep) for the app to show.

use std::path::PathBuf;

use serde_json::{json, Map, Value};

use crate::store::{read_json, write_json};
use crate::coins::{self, Kind};
use crate::food::{self, Taste};
use crate::{games, parts};
use crate::Rng;

pub const HOUR: f64 = 3600.0;
pub const EGG_TIME: f64 = 90.0;
pub const BABY_END: f64 = 12.0 * HOUR;
pub const CHILD_END: f64 = 48.0 * HOUR;
pub const SPECIES: [&str; 7] = ["blip", "kitty", "bunny", "bear", "pup", "chick", "bot"];
pub const COLORS: [&str; 10] = ["auto", "mint", "sky", "gold", "plum", "peach", "pink", "snow", "cocoa", "lime"];

#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Chirp { mood: &'static str, icon: Option<&'static str>, secs: f64 },
    Board(String, f64),
    Spawn(&'static str, u32),
    Sound(&'static str),
    /// a new poop should appear next to the pet
    Poop,
    /// all poops were cleaned
    PoopsGone,
    Happy(f64),
    Hatched,
    Grew,
    /// the pet left (health ran out)
    Left,
    /// it fell asleep / woke up on its own
    Asleep(bool),
    /// it found a coin: drop one on the taskbar next to it
    CoinFound,
    /// time to dig: swing the pickaxe, then these go to the wallet
    Dig { coins: u64, find: Option<&'static str> },
}

/// What `nag` did: nothing, asked for something it needs, or just hummed to itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nag {
    Quiet,
    Need,
    Hum,
}

// how long each ailment lasts if nothing is done about it, seconds
const COLD: f64 = 90.0 * 60.0;
const TUMMY: f64 = 40.0 * 60.0;
const ITCHY: f64 = 120.0 * 60.0;
/// clean enough for the itching to stop
const WASHED: f64 = 75.0;
/// below this it starts to look dirty
const MUDDY: f64 = 65.0;

#[derive(Clone, Debug, PartialEq)]
pub enum BodyCmd {
    Eat { food: &'static str, secs: f64 },
    Play { secs: f64 },
    Sleep,
    Wake,
    Idle(f64),
}

pub struct Pet {
    pub path: PathBuf,
    pub st: Map<String, Value>,
    pub rng: Rng,
    pub events: Vec<Ev>,
    last_pat: f64,
    last_toss: f64,
    /// seconds of earning time until the next find / dig
    find_in: f64,
    dig_in: f64,
    /// set by the app each tick: coins are on, someone is at the PC, nothing fullscreen, no call
    pub earn_ok: bool,
    /// why coins aren't coming right now ("" when they are), for the shop's header
    pub paused_why: &'static str,
    /// set by the app: nobody has touched the PC for a while. Needs drop slowly, never to zero,
    /// and nothing bad happens, so a PC left on over a weekend doesn't cost anyone their pet.
    pub away: bool,
}

pub fn fresh_state(gen: i64, name: &str, now: f64) -> Map<String, Value> {
    json!({"name": name, "gen": gen, "stage": "egg", "palette": "baby", "age": 0.0,
           "stats": {"full": 80.0, "happy": 80.0, "energy": 90.0, "hygiene": 100.0, "health": 100.0},
           "sick": false, "asleep": false, "poops": [], "next_poop": null, "snacks": 0.0,
           "care_good": 0.0, "care_total": 0.0, "gone": false, "x": null,
           "wander": true, "wall": now, "bc_seen": {}, "bc_summary_day": "",
           "species": "blip", "color": "auto"})
    .as_object()
    .cloned()
    .unwrap_or_default()
}

impl Pet {
    pub fn load(path: PathBuf, now: f64) -> Pet {
        let mut st = fresh_state(1, "Blip", now);
        if let Some(Value::Object(saved)) = read_json(&path) {
            let mut stats = st["stats"].as_object().cloned().unwrap_or_default();
            if let Some(Value::Object(s)) = saved.get("stats") {
                stats.extend(s.clone());
            }
            st.extend(saved);
            st.insert("stats".into(), Value::Object(stats));
        }
        let mut rng = Rng::new();
        let find_in = coins::FIND_EVERY.0 + rng.f() * (coins::FIND_EVERY.1 - coins::FIND_EVERY.0);
        let dig_in = coins::DIG_EVERY.0 + rng.f() * (coins::DIG_EVERY.1 - coins::DIG_EVERY.0);
        Pet { path, st, rng, events: vec![], last_pat: 0.0, last_toss: 0.0, find_in, dig_in, earn_ok: false, paused_why: "", away: false }
    }

    pub fn save(&self) {
        let _ = write_json(&self.path, &Value::Object(self.st.clone()));
    }

    // ------------------------------------------------ fields
    pub fn s(&self, k: &str) -> &str {
        self.st.get(k).and_then(Value::as_str).unwrap_or("")
    }
    pub fn b(&self, k: &str) -> bool {
        self.st.get(k).and_then(Value::as_bool).unwrap_or(false)
    }
    pub fn f(&self, k: &str) -> f64 {
        self.st.get(k).and_then(Value::as_f64).unwrap_or(0.0)
    }
    pub fn set(&mut self, k: &str, v: Value) {
        self.st.insert(k.into(), v);
    }
    pub fn stat(&self, k: &str) -> f64 {
        self.st.get("stats").and_then(|s| s.get(k)).and_then(Value::as_f64).unwrap_or(0.0)
    }
    pub fn set_stat(&mut self, k: &str, v: f64) {
        if let Some(Value::Object(s)) = self.st.get_mut("stats") {
            s.insert(k.into(), json!(v.clamp(0.0, 100.0)));
        }
    }
    fn add_stat(&mut self, k: &str, d: f64) {
        let v = self.stat(k) + d;
        self.set_stat(k, v);
    }
    pub fn poops(&self) -> Vec<f64> {
        self.st.get("poops").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()
    }
    pub fn set_poops(&mut self, p: &[f64]) {
        self.set("poops", json!(p));
    }

    pub fn stage(&self) -> &str {
        self.s("stage")
    }
    pub fn gone(&self) -> bool {
        self.b("gone")
    }
    pub fn asleep(&self) -> bool {
        self.b("asleep")
    }
    pub fn hatched(&self) -> bool {
        !self.gone() && self.stage() != "egg"
    }
    pub fn species(&self) -> &str {
        let s = self.s("species");
        if SPECIES.contains(&s) {
            s
        } else {
            "blip"
        }
    }

    /// The colour set to draw with (`palette()` in app.py).
    pub fn palette(&self) -> String {
        if self.gone() {
            return "ghost".into();
        }
        if self.ill() == "tummy" {
            return "sick".into(); // green around the gills; other ailments show in other ways
        }
        let c = self.s("color");
        if c != "auto" && COLORS.contains(&c) {
            return c.into();
        }
        match self.stage() {
            "baby" | "egg" => "baby".into(),
            "child" => "child".into(),
            _ => self.s("palette").into(),
        }
    }

    pub fn stage_name(&self) -> &'static str {
        match self.stage() {
            "egg" => "Egg",
            "baby" => "Baby",
            "child" => "Kid",
            _ => "Grown-up",
        }
    }

    pub fn mood_word(&self) -> &'static str {
        if self.gone() {
            return "on the pet planet";
        }
        if self.stage() == "egg" {
            return "still an egg";
        }
        if self.asleep() {
            return "sleeping";
        }
        match self.ill() {
            "cold" => return "has a cold",
            "tummy" => return "tummy ache",
            "itchy" => return "itchy",
            _ => {}
        }
        let low = [("hungry", self.stat("full")), ("bored", self.stat("happy")), ("tired", self.stat("energy")), ("messy", self.stat("hygiene"))]
            .into_iter()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        if low.1 < 25.0 {
            return low.0;
        }
        if self.stat("happy") > 60.0 {
            "happy"
        } else {
            "okay"
        }
    }

    /// The face to draw when nothing special is going on (the app adds held/eat/alert...).
    pub fn mood(&self) -> &'static str {
        if self.gone() {
            return "normal";
        }
        if self.asleep() {
            return "sleep";
        }
        match self.ill() {
            "tummy" => return "sick",
            "" => {}
            _ => return "sad",
        }
        if self.stat("full").min(self.stat("happy")).min(self.stat("hygiene")) < 20.0 || self.stat("energy") < 10.0 {
            return "sad";
        }
        "normal"
    }

    fn chirp(&mut self, mood: &'static str, icon: Option<&'static str>, secs: f64) {
        self.events.push(Ev::Chirp { mood, icon, secs });
    }

    // ------------------------------------------------ time passing
    /// `dt` seconds while Blip runs. `idle` = the pet is idling or walking (it may doze off).
    pub fn step(&mut self, dt: f64, idle: bool) -> Option<BodyCmd> {
        if self.gone() {
            return None;
        }
        self.set("age", json!(self.f("age") + dt));
        if self.stage() == "egg" {
            if self.f("age") >= EGG_TIME {
                return Some(self.hatch());
            }
            return None;
        }
        let h = dt / HOUR;
        if self.away {
            self.drift(h);
        } else {
            self.needs(h);
        }
        self.set("snacks", json!((self.f("snacks") - h).max(0.0)));
        self.ailment(dt, h);
        self.due_poop();
        let mut cmd = None;
        if !self.asleep() && self.stat("energy") < 8.0 && idle {
            self.set("asleep", json!(true));
            self.chirp("sleepy", Some("moon"), 3.0);
            self.events.push(Ev::Asleep(true));
            cmd = Some(BodyCmd::Sleep);
        }
        if self.asleep() && self.stat("energy") >= 100.0 {
            self.set("asleep", json!(false));
            self.chirp("happy", None, 3.0);
            self.events.push(Ev::Asleep(false));
            cmd = Some(BodyCmd::Wake);
        }
        if matches!(self.stage(), "baby" | "child") {
            self.set("care_total", json!(self.f("care_total") + dt));
            if self.stat("full").min(self.stat("happy")).min(self.stat("hygiene")) > 35.0 && !self.b("sick") {
                self.set("care_good", json!(self.f("care_good") + dt));
            }
        }
        if !self.asleep() && self.b("dream") {
            self.set("dream", json!(false));
        }
        self.coin_step(dt, idle);
        self.check_growth();
        if self.stat("health") <= 0.0 {
            self.leave();
        }
        cmd
    }

    /// Needs over `h` hours with someone at the PC.
    fn needs(&mut self, h: f64) {
        let poops = self.poops().len() as f64;
        if self.asleep() {
            self.add_stat("full", -4.0 * h);
            self.add_stat("happy", -1.0 * h);
            // a sleep pill makes this nap recover 3x faster
            self.add_stat("energy", if self.b("dream") { 90.0 } else { 30.0 } * h);
            self.add_stat("hygiene", -1.0 * h);
        } else {
            self.add_stat("full", -10.0 * h);
            self.add_stat("happy", -8.0 * h);
            self.add_stat("energy", -7.0 * h);
            self.add_stat("hygiene", -(2.0 + 6.0 * poops) * h);
        }
        let sick = self.b("sick");
        if sick {
            self.add_stat("happy", -2.0 * h);
        }
        if self.stat("full") <= 0.0 {
            self.add_stat("health", -15.0 * h);
        }
        if self.stat("hygiene") < 15.0 {
            self.add_stat("health", -6.0 * h);
        }
        if self.stat("happy") <= 0.0 {
            self.add_stat("health", -4.0 * h);
        }
        if !sick && self.stat("full") > 40.0 && self.stat("happy") > 30.0 && self.stat("hygiene") > 40.0 {
            self.add_stat("health", 6.0 * h);
        }
    }

    /// Needs over `h` hours with nobody there (or Blip closed): about a third as fast, and never
    /// below a floor.
    fn drift(&mut self, h: f64) {
        const FLOOR: f64 = 15.0;
        let rates: &[(&str, f64)] = if self.asleep() {
            self.add_stat("energy", 30.0 * h);
            &[("full", 1.5), ("happy", 0.5), ("hygiene", 0.5)]
        } else {
            &[("full", 3.3), ("happy", 2.7), ("energy", 2.3), ("hygiene", 1.0)]
        };
        for (k, rate) in rates {
            let v = self.stat(k);
            self.set_stat(k, v.min(FLOOR).max(v - rate * h));
        }
    }

    /// Time that passed while Blip was closed: gentler, never fatal.
    pub fn catch_up(&mut self, gap: f64) -> Option<BodyCmd> {
        if self.gone() {
            return None;
        }
        self.set("age", json!(self.f("age") + gap));
        if self.stage() == "egg" {
            if self.f("age") >= EGG_TIME {
                return Some(self.hatch());
            }
            return None;
        }
        self.drift(gap.min(24.0 * HOUR) / HOUR);
        self.set("snacks", json!((self.f("snacks") - gap / HOUR).max(0.0)));
        if self.b("sick") {
            self.heal(gap); // it sleeps it off quietly
        }
        self.due_poop();
        if self.asleep() && self.stat("energy") >= 100.0 {
            self.set("asleep", json!(false));
        }
        if matches!(self.stage(), "baby" | "child") {
            self.set("care_total", json!(self.f("care_total") + gap));
            self.set("care_good", json!(self.f("care_good") + gap * 0.5));
        }
        self.check_growth();
        if gap > 600.0 {
            self.chirp("love", Some("heart"), 5.0);
            self.events.push(Ev::Happy(3.0));
        }
        None
    }

    fn due_poop(&mut self) {
        if let Some(np) = self.st.get("next_poop").and_then(Value::as_f64) {
            if self.f("age") >= np {
                self.set("next_poop", Value::Null);
                self.add_poop();
            }
        }
    }

    fn add_poop(&mut self) {
        if self.poops().len() >= 6 {
            self.add_stat("hygiene", -10.0);
            return;
        }
        self.add_stat("hygiene", -5.0);
        self.events.push(Ev::Poop); // the app picks the spot and calls `place_poop`
        self.chirp("oops", None, 3.0);
    }

    pub fn place_poop(&mut self, x: f64) {
        let mut p = self.poops();
        p.push(x);
        self.set_poops(&p);
    }

    fn check_growth(&mut self) {
        if self.gone() {
            return;
        }
        if self.stage() == "baby" && self.f("age") >= BABY_END {
            self.set("stage", json!("child"));
            self.grew();
        }
        if self.stage() == "child" && self.f("age") >= CHILD_END {
            let ratio = self.f("care_good") / self.f("care_total").max(1.0);
            let pal = if ratio > 0.75 { "gold" } else if ratio > 0.45 { "sky" } else { "plum" };
            self.set("palette", json!(pal));
            self.set("stage", json!("adult"));
            self.grew();
        }
    }

    fn grew(&mut self) {
        self.events.extend([Ev::Spawn("spark", 8), Ev::Board("Grew up!".into(), 5.0), Ev::Sound("done"), Ev::Happy(3.0), Ev::Grew]);
        self.chirp("wow", None, 3.0);
        self.save();
    }

    fn hatch(&mut self) -> BodyCmd {
        self.set("stage", json!("baby"));
        self.set("age", json!(self.f("age").max(EGG_TIME)));
        self.events.extend([Ev::Spawn("spark", 8), Ev::Sound("done"), Ev::Happy(4.0), Ev::Hatched]);
        self.chirp("wow", Some("heart"), 5.0);
        self.save();
        BodyCmd::Idle(2.0)
    }

    fn leave(&mut self) {
        self.set("gone", json!(true));
        self.set("asleep", json!(false));
        self.set("sick", json!(false));
        self.set_poops(&[]);
        self.events.extend([Ev::PoopsGone, Ev::Sound("sad"), Ev::Left]);
        self.save();
    }

    pub fn new_egg(&mut self, now: f64) {
        let gen = self.f("gen") as i64 + 1;
        let name = self.s("name").to_string();
        let (x, wander) = (self.st.get("x").cloned().unwrap_or(Value::Null), self.st.get("wander").cloned().unwrap_or(json!(true)));
        let bag = self.st.get("bag").cloned();
        self.st = fresh_state(gen, &name, now);
        if let Some(bag) = bag {
            // the wallet, wardrobe and finds belong to the person, not the pet
            self.st.insert("bag".into(), bag);
        }
        self.surprise_look();
        self.set("x", x);
        self.set("wander", wander);
        self.events.extend([Ev::PoopsGone, Ev::Board("A new egg!".into(), 5.0)]);
        self.save();
    }

    /// New pets get a random look, so every desk's pet is different from day one.
    pub fn surprise_look(&mut self) {
        if self.b("look_chosen") {
            return;
        }
        if (self.s("species") == "blip" || self.s("species").is_empty()) && matches!(self.s("color"), "auto" | "") {
            let sp = *self.rng.pick(&SPECIES);
            let c = *self.rng.pick(&COLORS[1..]);
            self.set("species", json!(sp));
            self.set("color", json!(c));
        }
        self.set("look_chosen", json!(true));
    }

    // ------------------------------------------------ care
    /// Why care can't happen right now (and the little reaction), or None if it can.
    /// `busy` = the pet is eating, being held or ringing.
    fn unable(&mut self, what: &str, busy: bool) -> bool {
        if self.gone() {
            self.chirp("happy", None, 3.0);
            return true;
        }
        if self.stage() == "egg" {
            self.events.push(Ev::Board("Still an egg".into(), 3.5));
            return true;
        }
        if self.asleep() && what != "wake" {
            self.chirp("sleepy", None, 3.0);
            return true;
        }
        busy
    }

    /// Ask for food for it (the Feed menu). False = not now, with the little reaction why.
    pub fn may_feed(&mut self) -> bool {
        // asleep is fine: the food waits for it
        if self.gone() || self.stage() == "egg" {
            return !self.unable("feed", false);
        }
        true
    }

    /// Decide what this pet loves and can't stand, once.
    fn tastes(&mut self) {
        if food::food(self.s("fav")).is_some() && food::food(self.s("yuck")).is_some() {
            return;
        }
        let natural = food::natural(self.species());
        let fav = if self.rng.f() < 0.5 { natural } else { self.rng.pick(&food::FOODS).id };
        let yuck = loop {
            let id = self.rng.pick(&food::FOODS).id;
            if id != fav && id != natural {
                break id;
            }
        };
        self.set("fav", json!(fav));
        self.set("yuck", json!(yuck));
    }

    pub fn taste(&mut self, id: &str) -> Taste {
        self.tastes();
        if self.s("fav") == id {
            Taste::Love
        } else if self.s("yuck") == id {
            Taste::Yuck
        } else {
            Taste::Fine
        }
    }

    /// What we've found out about its tastes so far (only foods it has had).
    pub fn known_taste(&self, id: &str) -> Option<Taste> {
        let had = self.st.get("tasted").and_then(Value::as_array).map_or(false, |a| a.iter().any(|v| v == id));
        if !had {
            None
        } else if self.s("fav") == id {
            Some(Taste::Love)
        } else if self.s("yuck") == id {
            Some(Taste::Yuck)
        } else {
            Some(Taste::Fine)
        }
    }

    fn tasted(&mut self, id: &str) {
        let mut a = self.st.get("tasted").and_then(Value::as_array).cloned().unwrap_or_default();
        if !a.iter().any(|v| v == id) {
            a.push(json!(id));
            self.set("tasted", Value::Array(a));
        }
    }

    /// Would it go for this food? `lying` = it's just lying there (a full pet leaves a meal for
    /// later); otherwise it's in the air or in your hand, which is far more interesting.
    pub fn wants(&self, id: &str, lying: bool) -> bool {
        let Some(f) = food::food(id) else { return false };
        if !self.hatched() || self.asleep() || self.ill() == "tummy" {
            return false;
        }
        f.treat || self.stat("full") < if lying { 75.0 } else { 92.0 }
    }

    /// It has reached a food it can't stand and isn't hungry enough to care: it won't eat it.
    pub fn refuses(&mut self, id: &str) -> bool {
        if self.taste(id) != Taste::Yuck || self.stat("full") < 35.0 {
            return false;
        }
        self.tasted(id);
        self.chirp("no", None, 2.5);
        true
    }

    /// It eats a food. `caught` = snatched out of the air.
    pub fn eat(&mut self, id: &'static str, caught: bool) -> Option<BodyCmd> {
        let f = food::food(id)?;
        if !self.hatched() || self.asleep() {
            return None;
        }
        let taste = self.taste(id);
        self.tasted(id);
        let again = self.s("last_food") == id && taste != Taste::Love;
        self.set("last_food", json!(id));
        let (full, mut happy) = if f.treat { (10.0, 15.0) } else { (35.0, 3.0) };
        match taste {
            Taste::Love => happy += 15.0,
            Taste::Yuck => happy = -4.0,
            Taste::Fine if again => happy *= 0.5, // the same again? fine, but less of a treat
            Taste::Fine => {}
        }
        if caught {
            happy += 6.0;
            self.events.push(Ev::Spawn("spark", 3));
        }
        self.add_stat("full", full);
        self.add_stat("happy", happy);
        if f.treat {
            self.set("snacks", json!(self.f("snacks") + 1.0));
        }
        if self.st.get("next_poop").map_or(true, Value::is_null) && (!f.treat || self.rng.f() < 0.3) {
            let t = self.f("age") + self.rng.range(25.0, 70.0) * 60.0;
            self.set("next_poop", json!(t));
        }
        if id == "soup" && self.ill() == "cold" {
            self.heal(COLD * 0.5); // warm soup: half a cold gone
        }
        Some(BodyCmd::Eat { food: id, secs: 2.5 })
    }

    /// The pet finished eating what `eat`/`medicine` gave it.
    pub fn finished_eating(&mut self, id: &str) {
        if id == "pill" {
            self.chirp("happy", Some("heart"), 3.0);
            return;
        }
        if self.f("snacks") > food::TREATS_OK && !self.b("sick") && food::food(id).map_or(false, |f| f.treat) {
            self.fall_ill("tummy"); // one treat too many
            return;
        }
        match self.taste(id) {
            Taste::Love => {
                self.chirp("love", Some("heart"), 3.5);
                self.events.extend([Ev::Happy(4.0), Ev::Spawn("heart", 3)]);
            }
            Taste::Yuck => self.chirp("angry", None, 3.0),
            Taste::Fine => {
                self.chirp("happy", None, 3.0);
                self.events.extend([Ev::Happy(2.0), Ev::Spawn("heart", 1)]);
            }
        }
    }

    // ------------------------------------------------ ailments
    /// "" when well, else "cold" (sneezes), "tummy" (too many treats) or "itchy" (dirty).
    pub fn ill(&self) -> &str {
        if !self.b("sick") {
            return "";
        }
        match self.s("ill") {
            k @ ("tummy" | "itchy") => k,
            _ => "cold", // also a pet that fell sick before there were kinds
        }
    }

    pub fn fall_ill(&mut self, kind: &'static str) {
        self.set("sick", json!(true));
        self.set("ill", json!(kind));
        self.set("ill_left", json!(match kind {
            "tummy" => TUMMY,
            "itchy" => ITCHY,
            _ => COLD,
        }));
        self.chirp("sad", None, 4.0);
    }

    fn get_well(&mut self) {
        self.set("sick", json!(false));
        self.set("ill", json!(""));
        if self.f("snacks") > 2.0 {
            self.set("snacks", json!(2.0));
        }
        self.events.extend([Ev::Spawn("spark", 5), Ev::Happy(3.0)]);
        if !self.asleep() {
            self.chirp("happy", Some("heart"), 3.0);
        }
    }

    /// `secs` of getting better (time, a nap, soup, a tummy rub).
    fn heal(&mut self, secs: f64) {
        let left = self.st.get("ill_left").and_then(Value::as_f64).unwrap_or(COLD) - secs;
        self.set("ill_left", json!(left));
        if left <= 0.0 {
            self.get_well();
        }
    }

    /// Ailments over time: they pass by themselves, a cold much sooner with a nap; and a dirty or
    /// starving pet can catch something.
    fn ailment(&mut self, dt: f64, h: f64) {
        if self.b("sick") {
            let nap = self.asleep() && self.ill() == "cold";
            self.heal(dt * if nap { 6.0 } else { 1.0 });
        } else if !self.away {
            if self.stat("hygiene") < 25.0 && self.rng.f() < 1.2 * h {
                self.fall_ill("itchy");
            } else if (self.stat("full") < 15.0 || self.stat("energy") < 10.0) && self.rng.f() < 0.6 * h {
                self.fall_ill("cold");
            }
        }
    }

    /// Shaken in your hand: dirt flies off. Returns what flew ("mud", "drop") or None if it's
    /// clean already.
    pub fn shaken(&mut self) -> Option<&'static str> {
        let was = self.stat("hygiene");
        if !self.hatched() || was >= 99.0 {
            return None;
        }
        self.add_stat("hygiene", 6.0);
        if self.ill() == "itchy" && self.stat("hygiene") >= WASHED {
            self.get_well();
        } else if was < 94.0 && self.stat("hygiene") >= 94.0 {
            self.events.push(Ev::Spawn("spark", 4));
        }
        Some(if was < MUDDY { "mud" } else { "drop" })
    }

    /// Mud spots to draw on it, 0 (clean) to 8.
    pub fn mud(&self) -> u8 {
        if !self.hatched() {
            return 0;
        }
        ((MUDDY - self.stat("hygiene")) / 8.0).ceil().clamp(0.0, 8.0) as u8
    }

    pub fn play(&mut self, busy: bool) -> Option<BodyCmd> {
        if self.unable("play", busy) {
            return None;
        }
        if self.b("sick") {
            self.chirp("no", None, 3.0);
            return None;
        }
        if self.stat("energy") < 15.0 {
            self.chirp("no", Some("moon"), 3.0);
            return None;
        }
        if self.stat("full") < 10.0 {
            self.chirp("no", Some("meal"), 3.0);
            return None;
        }
        self.add_stat("happy", 20.0);
        self.add_stat("energy", -10.0);
        self.add_stat("full", -5.0);
        self.add_stat("hygiene", -3.0);
        self.events.extend([Ev::Spawn("heart", 2), Ev::Sound("pop")]);
        self.chirp("wow", None, 3.0);
        Some(BodyCmd::Play { secs: 3.5 })
    }

    pub fn clean(&mut self) {
        if self.gone() {
            return;
        }
        let n = self.poops().len();
        self.set_poops(&[]);
        let was = self.stat("hygiene");
        self.set_stat("hygiene", 100.0);
        self.events.extend([Ev::PoopsGone, Ev::Spawn("spark", 6), Ev::Spawn("suds", 5)]);
        if self.ill() == "itchy" {
            self.get_well();
        }
        self.chirp(if n > 0 || was < 70.0 { "happy" } else { "ask" }, None, 3.0);
    }

    /// One poop clicked away.
    pub fn clean_one(&mut self, x: f64) {
        let mut p = self.poops();
        if let Some(i) = p.iter().position(|v| (v - x).abs() < 0.5) {
            p.remove(i);
        }
        self.set_poops(&p);
        self.add_stat("hygiene", 8.0);
        self.events.push(Ev::Spawn("spark", 2));
    }

    pub fn medicine(&mut self, busy: bool) -> Option<BodyCmd> {
        if self.unable("medicine", busy) {
            return None;
        }
        if !self.b("sick") {
            self.chirp("no", Some("pill"), 3.0);
            self.add_stat("happy", -5.0);
            return None;
        }
        self.set("sick", json!(false));
        self.set("ill", json!(""));
        self.set("snacks", json!(0.0));
        self.add_stat("health", 25.0);
        Some(BodyCmd::Eat { food: "pill", secs: 2.0 })
    }

    pub fn toggle_sleep(&mut self, busy: bool) -> Option<BodyCmd> {
        if self.unable("wake", busy) {
            return None;
        }
        if self.asleep() {
            self.set("asleep", json!(false));
            self.chirp(if self.stat("energy") < 40.0 { "sleepy" } else { "happy" }, None, 3.0);
            Some(BodyCmd::Wake)
        } else {
            if self.stat("energy") > 85.0 {
                self.chirp("no", Some("moon"), 3.0);
                return None;
            }
            self.set("asleep", json!(true));
            self.chirp("sleepy", Some("moon"), 3.0);
            Some(BodyCmd::Sleep)
        }
    }

    /// A tap on the pet.
    pub fn pat(&mut self, now: f64) {
        if self.gone() {
            self.chirp("happy", None, 3.0);
            return;
        }
        if self.stage() == "egg" {
            return;
        }
        if self.asleep() {
            self.chirp("sleepy", None, 3.0);
            return;
        }
        let fresh = now - self.last_pat > 2.0;
        if self.ill() == "tummy" {
            // a tummy rub: something comes up, and it feels a little better
            self.last_pat = now;
            self.events.push(Ev::Spawn("burp", 1));
            self.heal(TUMMY / 6.0);
            return;
        }
        self.events.extend([Ev::Happy(1.5), Ev::Spawn("heart", 1)]);
        if fresh {
            self.add_stat("happy", 4.0);
        }
        self.last_pat = now;
        if self.rng.f() < 0.35 {
            self.chirp("love", None, 2.0);
        }
    }

    /// Thrown (or flung into a ball): that's playing too. A few seconds apart count, so
    /// throwing it around a bit fills the Fun bar, spamming doesn't max it out.
    pub fn tossed(&mut self, ball: bool, now: f64) {
        if !self.hatched() || self.gone() || self.asleep() {
            return;
        }
        if now - self.last_toss > 3.0 {
            self.add_stat("happy", if ball { 8.0 } else { 5.0 });
            self.add_stat("energy", -1.0);
            if self.rng.f() < 0.3 {
                self.chirp("wow", None, 2.0);
            }
        }
        self.last_toss = now;
    }

    /// Being picked up wakes it, and it's not pleased.
    pub fn woken_by_drag(&mut self) {
        if self.asleep() && !self.gone() {
            self.set("asleep", json!(false));
            self.add_stat("happy", -5.0);
            self.chirp("angry", None, 3.0);
        }
    }

    /// Something it wants, said now and then (`nag` in app.py, minus Basecamp). When it's ill you
    /// can see (and hear) that already, so it doesn't ask for anything then.
    pub fn nag(&mut self) -> Nag {
        if self.gone() || self.asleep() || self.stage() == "egg" || self.b("sick") {
            return Nag::Quiet;
        }
        if self.poops().len() >= 3 {
            self.chirp("no", Some("clean"), 3.0);
            return Nag::Need;
        }
        let needs = [(self.stat("full"), "ask", "meal"), (self.stat("happy"), "ask", "play"), (self.stat("energy"), "sleepy", "moon"), (self.stat("hygiene"), "sad", "clean")];
        let (val, mood, icon) = needs.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        if val < 25.0 {
            self.chirp(mood, Some(icon), 3.0);
            Nag::Need
        } else if self.rng.f() < 0.06 {
            self.chirp("music", None, 3.0);
            Nag::Hum
        } else {
            Nag::Quiet
        }
    }

    /// Is there anything it needs badly right now? (Its asking backs off while the same goes on.)
    pub fn needy(&self) -> bool {
        self.hatched() && (self.poops().len() >= 3 || ["full", "happy", "energy", "hygiene"].iter().any(|k| self.stat(k) < 25.0))
    }
}

// ------------------------------------------------ coins, the shop, finds (docs/coins.md)
/// An offer to swap can be taken for this long, in seconds. (The question on the other side goes away after 300.)
const OFFER_FOR: f64 = 330.0;

impl Pet {
    /// Something in the wallet / wardrobe.
    fn bag(&self, k: &str) -> Option<&Value> {
        self.st.get("bag").and_then(|b| b.get(k))
    }
    fn set_bag(&mut self, k: &str, v: Value) {
        if let Some(Value::Object(b)) = self.st.get_mut("bag") {
            b.insert(k.into(), v);
        } else {
            self.st.insert("bag".into(), json!({ k: v }));
        }
    }
    fn bag_u64(&self, k: &str) -> u64 {
        // (a whole number, even if something else wrote it as 12.0)
        self.bag(k).and_then(|v| v.as_u64().or_else(|| v.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64))).unwrap_or(0)
    }
    pub fn coins(&self) -> u64 {
        self.bag_u64("coins")
    }
    /// Add to the wallet.
    pub fn add_coins(&mut self, n: u64) {
        self.set_bag("coins", json!(self.coins() + n));
        self.save();
    }
    /// Pickaxe tier, 0 = none.
    pub fn pick(&self) -> u8 {
        self.bag_u64("pick").min(4) as u8
    }
    /// Everything bought to keep (ids): wearables, games, the basket, and parts for games.
    pub fn owned(&self) -> Vec<String> {
        self.bag("owned").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
    }
    pub fn owns(&self, id: &str) -> bool {
        self.bag("owned").and_then(Value::as_array).map_or(false, |a| a.iter().any(|o| o == id))
    }
    /// What buddies get to see of that: not the parts for games, they can't be swapped, and what can
    /// be swapped first. (Up to v0.14 a Blip reads only 16 ids of a buddy's list: like this, hats
    /// can't drop off its end.)
    pub fn owned_shown(&self) -> Vec<String> {
        let mut v: Vec<String> = self.owned().into_iter().filter(|i| parts::part(i).is_none()).collect();
        v.sort_by_key(|i| !coins::tradeable(i));
        v
    }
    /// The parts it has for a game (ids), as the game is told with `--have`.
    pub fn parts(&self, game: &str) -> Vec<&'static str> {
        parts::of(game).map(|p| p.id).filter(|i| self.owns(i)).collect()
    }
    fn set_owned(&mut self, v: Vec<String>) {
        self.set_bag("owned", json!(v));
    }
    /// What it wears in a slot ("head" / "face").
    pub fn worn(&self, slot: &str) -> Option<String> {
        self.bag(slot).and_then(Value::as_str).map(str::to_string).filter(|s| self.owns(s))
    }
    /// Everything it wears (head first).
    pub fn wearing(&self) -> Vec<String> {
        ["head", "face"].iter().filter_map(|s| self.worn(s)).collect()
    }
    pub fn pills(&self, id: &str) -> u64 {
        self.bag("pills").and_then(|p| p.get(id)).and_then(Value::as_u64).unwrap_or(0)
    }
    fn set_pills(&mut self, id: &str, n: u64) {
        let mut p = self.bag("pills").and_then(Value::as_object).cloned().unwrap_or_default();
        p.insert(id.into(), json!(n));
        self.set_bag("pills", Value::Object(p));
    }
    /// Finds on the shelf: id -> how many.
    pub fn finds(&self) -> Map<String, Value> {
        self.bag("finds").and_then(Value::as_object).cloned().unwrap_or_default()
    }
    pub fn add_find(&mut self, id: &str) {
        let mut f = self.finds();
        let n = f.get(id).and_then(Value::as_u64).unwrap_or(0) + 1;
        f.insert(id.into(), json!(n));
        self.set_bag("finds", Value::Object(f));
        if id == "gem" {
            self.set_bag("coins", json!(self.coins() + coins::GEM_COINS));
        }
        self.save();
    }

    /// Buy an item. Err = why not (shown in the shop).
    pub fn buy(&mut self, id: &str) -> Result<(), String> {
        if let Some(p) = parts::part(id) {
            return self.buy_part(p);
        }
        let item = coins::item(id).ok_or("No such thing")?;
        if self.coins() < item.price {
            return Err("Not enough coins yet".into());
        }
        match item.kind {
            Kind::Pick(t) => {
                if self.pick() >= t {
                    return Err("Already has a pickaxe as good".into());
                }
                self.set_bag("pick", json!(t));
            }
            Kind::Head | Kind::Face => {
                if self.owns(id) {
                    return Err("Already yours".into());
                }
                if self.promised(id, crate::now()) {
                    return Err("You've asked a buddy to swap for it".into());
                }
                let mut o = self.owned();
                o.push(id.into());
                self.set_owned(o);
            }
            Kind::Pill => self.set_pills(id, self.pills(id) + 1),
            Kind::Game | Kind::Thing => {
                if self.owns(id) {
                    return Err("Already yours".into());
                }
                let mut o = self.owned();
                o.push(id.into());
                self.set_owned(o);
            }
        }
        self.set_bag("coins", json!(self.coins() - item.price));
        if matches!(item.kind, Kind::Head | Kind::Face) {
            self.wear(id);
        }
        self.events.push(Ev::Sound("pop"));
        self.save();
        Ok(())
    }

    fn buy_part(&mut self, p: &parts::Part) -> Result<(), String> {
        if !self.owns(p.game) {
            return Err(format!("Get {} first", coins::item(p.game).map_or("the game", |i| i.name)));
        }
        if self.owns(p.id) {
            return Err("Already yours".into());
        }
        if self.coins() < p.price {
            return Err("Not enough coins yet".into());
        }
        let mut o = self.owned();
        o.push(p.id.into());
        self.set_owned(o);
        self.set_bag("coins", json!(self.coins() - p.price));
        self.events.push(Ev::Sound("pop"));
        self.save();
        Ok(())
    }

    /// Put on something it owns (replacing what's in that slot).
    pub fn wear(&mut self, id: &str) {
        let Some(item) = coins::item(id) else { return };
        let slot = match item.kind {
            Kind::Head => "head",
            Kind::Face => "face",
            _ => return,
        };
        if !self.owns(id) {
            return;
        }
        let mut ever: Vec<String> = self.bag("ever_worn").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
        self.set_bag(slot, json!(id));
        if !ever.iter().any(|w| w == id) {
            // the first time it wears something new: one happy chirp, nothing more
            ever.push(id.into());
            self.set_bag("ever_worn", json!(ever));
            if self.hatched() && !self.asleep() {
                self.chirp("love", Some("heart"), 3.0);
            }
        }
        self.save();
    }

    pub fn take_off(&mut self, slot: &str) {
        self.set_bag(slot, Value::Null);
        self.save();
    }

    /// Swap a wearable away for another (a trade both sides agreed to).
    pub fn swap_item(&mut self, give: &str, get: &str) -> bool {
        if !self.owns(give) || self.owns(get) || !coins::tradeable(give) || !coins::tradeable(get) {
            return false;
        }
        for slot in ["head", "face"] {
            if self.worn(slot).as_deref() == Some(give) {
                self.set_bag(slot, Value::Null);
            }
        }
        let mut o: Vec<String> = self.owned().into_iter().filter(|x| x != give).collect();
        o.push(get.into());
        self.set_owned(o);
        self.wear(get);
        self.save();
        true
    }

    // Swaps. Both sides change their own list when they hear the other agreed, so until then nothing
    // else may happen to the two things. What's been offered is in the save: an answer still counts
    // after a restart. (An older Blip leaves that alone, and plays by the same messages.)

    /// Our offers that haven't been answered: (id, buddy, what we give, what we get, when).
    fn offers(&self) -> Vec<(String, String, String, String, f64)> {
        let text = |v: &Value, k: usize| v.get(k).and_then(Value::as_str).map(str::to_string);
        let one = |v: &Value| Some((text(v, 0)?, text(v, 1)?, text(v, 2)?, text(v, 3)?, v.get(4)?.as_f64()?));
        self.bag("offers").and_then(Value::as_array).map(|a| a.iter().filter_map(one).collect()).unwrap_or_default()
    }
    fn set_offers(&mut self, v: Vec<(String, String, String, String, f64)>) {
        self.set_bag("offers", json!(v));
        self.save();
    }
    /// Is this thing part of an offer that may still be taken?
    pub fn promised(&self, id: &str, now: f64) -> bool {
        self.offers().iter().any(|o| (o.2 == id || o.3 == id) && (0.0..OFFER_FOR).contains(&(now - o.4)))
    }
    /// Offer a buddy whose Blip knows `knows` wearables one of ours for one of theirs. False: can't.
    pub fn offer(&mut self, id: &str, buddy: &str, knows: usize, give: &str, get: &str, now: f64) -> bool {
        let known = coins::knows(knows, give) && coins::knows(knows, get);
        if !known || !self.owns(give) || self.owns(get) || self.promised(give, now) || self.promised(get, now) {
            return false;
        }
        // (one nobody ever answered is forgotten after a day)
        let mut v: Vec<_> = self.offers().into_iter().filter(|o| (0.0..86400.0).contains(&(now - o.4))).collect();
        v.push((id.into(), buddy.into(), give.into(), get.into(), now));
        self.set_offers(v);
        true
    }
    /// The buddy's answer to an offer. What was swapped (given, got), or what they kept; None if
    /// there's no such offer (any more).
    pub fn offer_answered(&mut self, id: &str, buddy: &str, yes: bool) -> Option<Result<(String, String), String>> {
        let mut v = self.offers();
        let i = v.iter().position(|o| o.0 == id && o.1 == buddy)?;
        let (_, _, give, get, _) = v.remove(i);
        self.set_offers(v);
        if !yes {
            return Some(Err(get));
        }
        self.swap_item(&give, &get).then_some(Ok((give, get)))
    }
    /// Could we take a buddy's offer: their `give` for our `want`?
    pub fn can_take(&self, give: &str, want: &str, now: f64) -> bool {
        coins::tradeable(give) && coins::tradeable(want) && self.owns(want) && !self.owns(give) && !self.promised(give, now) && !self.promised(want, now)
    }

    /// Use a pill. Err = why not.
    pub fn use_pill(&mut self, id: &str) -> Result<(), String> {
        if self.pills(id) == 0 {
            return Err("None left".into());
        }
        if !self.hatched() {
            return Err("Not now".into());
        }
        match id {
            "energy" => {
                if self.stat("energy") > 90.0 {
                    return Err("It isn't tired".into());
                }
                self.add_stat("energy", 40.0);
                self.events.extend([Ev::Spawn("spark", 3), Ev::Happy(2.0)]);
            }
            "dream" => {
                if !self.asleep() {
                    return Err("Use it while it sleeps".into());
                }
                if self.b("dream") {
                    return Err("Already sleeping deeply".into());
                }
                self.set("dream", json!(true));
                self.events.push(Ev::Spawn("z", 2));
            }
            _ => return Err("Can't use that".into()),
        }
        self.set_pills(id, self.pills(id) - 1);
        self.save();
        Ok(())
    }

    /// Why coins aren't coming, or "" when they are.
    fn coin_pause(&self, idle: bool) -> &'static str {
        if !self.hatched() {
            "not hatched yet"
        } else if !self.earn_ok {
            "you're away or busy"
        } else if self.asleep() {
            "asleep"
        } else if self.b("sick") {
            "under the weather"
        } else if self.stat("full") < coins::CARED {
            "hungry"
        } else if self.stat("happy") < coins::CARED {
            "bored"
        } else if self.stat("hygiene") < coins::CARED {
            "needs a clean"
        } else if !idle {
            "busy"
        } else {
            ""
        }
    }

    fn coin_step(&mut self, dt: f64, idle: bool) {
        self.paused_why = self.coin_pause(idle);
        if !self.paused_why.is_empty() || dt <= 0.0 || dt > 120.0 {
            return;
        }
        self.find_in -= dt;
        if self.find_in <= 0.0 {
            self.find_in = coins::FIND_EVERY.0 + self.rng.f() * (coins::FIND_EVERY.1 - coins::FIND_EVERY.0);
            self.events.push(Ev::CoinFound);
        }
        if self.pick() > 0 {
            self.dig_in -= dt;
            if self.dig_in <= 0.0 {
                self.dig_in = coins::DIG_EVERY.0 + self.rng.f() * (coins::DIG_EVERY.1 - coins::DIG_EVERY.0);
                let find = (self.rng.f() < coins::FIND_CHANCE).then(|| coins::FINDS[(self.rng.f() * coins::FINDS.len() as f64) as usize % coins::FINDS.len()].0);
                self.events.push(Ev::Dig { coins: coins::dig_yield(self.pick()), find });
            }
        }
    }

    /// Best score so far in a game, by its shop id (Hoops: baskets in one go).
    pub fn best(&self, game: &str) -> u64 {
        self.bag_u64(&format!("{game}_best"))
    }

    /// Coins the games can still give this hour, all of them together.
    pub fn game_coins_left(&self, now: f64) -> u64 {
        coins::GAME_COINS_PER_HOUR.saturating_sub(self.game_coins_got(now))
    }

    fn game_coins_got(&self, now: f64) -> u64 {
        if self.bag_u64("game_hour") == games::hour(now) { self.bag_u64("game_hour_coins") } else { 0 }
    }

    /// A shot in a game paid `n` coins: into the wallet they go, as far as this hour's limit
    /// allows. Returns how many that was.
    pub fn game_coins(&mut self, n: u64, now: f64) -> u64 {
        let n = n.min(self.game_coins_left(now));
        if n > 0 {
            let got = self.game_coins_got(now);
            self.set_bag("game_hour", json!(games::hour(now)));
            self.set_bag("game_hour_coins", json!(got + n));
            self.set_bag("coins", json!(self.coins() + n));
            self.save();
        }
        n
    }

    /// How far a game had got, in its own words: Blip only keeps it, for the next time.
    pub fn game_kept(&self, game: &str) -> String {
        self.bag(&format!("{game}_keep")).and_then(|v| v.as_str()).unwrap_or("").to_string()
    }

    pub fn game_keep(&mut self, game: &str, what: &str) {
        if what.len() <= 64 && what != self.game_kept(game) {
            self.set_bag(&format!("{game}_keep"), json!(what));
            self.save();
        }
    }

    /// A game ended with this score. True if that's a new best.
    pub fn game_best(&mut self, game: &str, score: u64) -> bool {
        let best = score > self.best(game);
        if best {
            self.set_bag(&format!("{game}_best"), json!(score));
            self.save();
        }
        best
    }

    /// Test hook: make the next find / dig due now.
    pub fn coins_due_now(&mut self) {
        self.find_in = 0.0;
        self.dig_in = 0.0;
    }
}
