//! What Blip's games share: reading their command line, talking to Blip, the pet that plays, how a
//! good shot is celebrated (`fx`) and small retro sounds (`sound`). Each game is its own small program (`hoops/`,
//! `plasma/`), started by Blip, that includes this with `#[path = "../games/mod.rs"]`.
//!
//! Every game takes `--species --palette --stage --wear --size` (the pet), `--at X,Y` (its feet),
//! `--best N`, `--coins-left N` (what Blip still pays this hour) and `--coins-hour N` (the limit
//! once the hour is over), `--sound N` (how loud it may be, 0: silent), and ends with a line of JSON saying its score and where the pet is.
//! Coins: see `blip_core::games`.

pub mod film;
pub mod fx;
pub mod sound;

use std::collections::HashMap;
use std::io::Write;

use blip_core::games::{coin_lines, Purse};
use blip_pet::sprites::{self, build_species_ball, PetLook, Sprite, Stage};

/// A line in Blip's event log (BLIP_LOG).
pub fn log(game: &str, msg: &str) {
    if let Some(path) = std::env::var_os("BLIP_LOG") {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{:.1} {game}: {msg}", blip_core::now());
        }
    }
}

/// Tell Blip something (a line on stdout).
pub fn say(line: &str) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{line}");
    let _ = o.flush();
}

/// Pay for a shot worth `times`: as many coins as this hour still allows, told to Blip right away.
/// Returns how many.
pub fn pay(purse: &mut Purse, times: u64) -> u64 {
    let n = purse.take(times, blip_core::now());
    if n > 0 {
        say(&coin_lines(n));
    }
    n
}

/// The command line: `--name value` pairs, and switches (`--auto`). Ones a game doesn't know are
/// ignored, so any Blip can start any game.
pub struct Flags(HashMap<String, String>);

impl Flags {
    pub fn read() -> Flags {
        Flags::of(std::env::args().skip(1))
    }

    pub fn of(args: impl Iterator<Item = String>) -> Flags {
        let mut m = HashMap::new();
        let mut name: Option<String> = None;
        for a in args {
            if let Some(n) = a.strip_prefix("--") {
                m.insert(n.to_string(), String::new());
                name = Some(n.to_string());
            } else if let Some(n) = name.take() {
                m.insert(n, a);
            }
        }
        Flags(m)
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }
    pub fn text(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str).filter(|s| !s.is_empty())
    }
    pub fn num(&self, name: &str) -> Option<f64> {
        self.text(name)?.parse().ok()
    }
    pub fn count(&self, name: &str) -> Option<u64> {
        self.text(name)?.parse().ok()
    }
    pub fn point(&self, name: &str) -> Option<(f64, f64)> {
        let mut it = self.text(name)?.split(',').filter_map(|x| x.trim().parse::<f64>().ok());
        Some((it.next()?, it.next()?))
    }
    pub fn list(&self, name: &str) -> Vec<String> {
        self.text(name).unwrap_or("").split(',').filter(|s| !s.is_empty()).map(str::to_string).collect()
    }

    /// What Blip will still pay.
    pub fn purse(&self) -> Purse {
        Purse::new(self.count("coins-left").unwrap_or(0), self.count("coins-hour"), blip_core::now())
    }

    /// Blip's size setting: a game grows or shrinks with the pet.
    pub fn size(&self) -> f64 {
        self.num("size").unwrap_or(1.0).clamp(0.5, 2.0)
    }
}

/// Blip's own pet, as it looks right now: it's the one playing.
pub struct Pet {
    species: String,
    palette: String,
    stage: Stage,
    wear: Vec<String>,
}

impl Pet {
    pub fn from(f: &Flags) -> Pet {
        Pet {
            species: f.text("species").unwrap_or("blip").into(),
            palette: f.text("palette").unwrap_or("gold").into(),
            stage: Stage::from_name(f.text("stage").unwrap_or("adult")),
            wear: f.list("wear"),
        }
    }

    /// Curled up. Its middle is at cell (16, GH - 8), 7.5 cells to the edge.
    pub fn ball(&self, spin: f64, squash: f64) -> Sprite {
        build_species_ball(&self.species, sprites::palette(&self.palette), spin, true, squash)
    }

    /// On its feet.
    pub fn stand(&self, mood: &str, facing: i32, frame: u32, squash: bool, blink: bool) -> Sprite {
        let look = PetLook { stage: self.stage, palette: &self.palette, mood, frame, facing, squash, blink: blink && mood == "normal", species: &self.species };
        let mut g = sprites::build_pet(&look);
        sprites::add_wear(&mut g, &look, &self.wear);
        g
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_take_values_switches_and_strangers() {
        let f = Flags::of("--species bunny --auto --at -120,840 --wear  --from-the-future 3 --coins-left 7 --shots 2".split(' ').map(str::to_string));
        assert_eq!(f.text("species"), Some("bunny"));
        assert!(f.has("auto") && !f.has("carry"));
        assert_eq!(f.point("at"), Some((-120.0, 840.0)));
        assert!(f.list("wear").is_empty());
        assert_eq!((f.count("coins-left"), f.count("shots"), f.count("coins-hour")), (Some(7), Some(2), None));
    }
}
