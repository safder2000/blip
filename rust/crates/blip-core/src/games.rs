//! What the games (add-ons, see `docs/coins.md`) pay, and how they tell Blip. Shared by Blip and
//! every game, so they all follow the same rules and the same hourly limit.
//!
//! A game is its own program. It prints one line, [`COIN_LINE`], for *every single coin*: a shot
//! worth 5 prints it five times. That's on purpose: Blips from before trick shots pay one coin a
//! line whatever it says, so an old Blip with a new game (or the other way round) still pays
//! exactly the coins the game showed, never fewer and never twice.

use serde_json::Value;

/// A game Blip can start, besides what the shop says about it (its item in `coins::ITEMS` has the
/// same id). Adding a game: an item there, a line here, its program `blip-<id>` in `blip-app`
/// and its name in `release.yml`; Blip itself needs nothing else.
#[derive(Clone, Copy, Debug)]
pub struct Game {
    pub id: &'static str,
    /// its icon (`pixfont::icon`) and that icon's colour in the shop
    pub icon: &'static str,
    pub color: u32,
    /// what its score is called: "best 14", "level 7"
    pub score: &'static str,
}

pub const GAMES: [Game; 3] = [
    Game { id: "hoops", icon: "hoop", color: 0xff7a1a, score: "best" },
    Game { id: "plasma", icon: "bolt", color: 0x7d5cff, score: "level" },
    Game { id: "jungle", icon: "jeep", color: 0x4fa53d, score: "km" },
];

pub fn game(id: &str) -> Option<&'static Game> {
    GAMES.iter().find(|g| g.id == id)
}

/// Something that made a shot special, and how many times a plain one it's worth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trick {
    pub name: &'static str,
    /// how it's called next to another one ("BANK + BOUNCE")
    pub short: &'static str,
    pub times: u64,
}

/// Two or more tricks in one shot: the best one counts, plus this. Small, so the best single
/// trick stays the special one.
pub const COMBO_EXTRA: u64 = 1;

/// What a shot is worth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reward {
    /// coins, and the multiplier shown (a plain shot is 1)
    pub times: u64,
    /// the tricks in it, best first
    pub tricks: Vec<Trick>,
}

impl Reward {
    pub fn of(tricks: &[Trick]) -> Reward {
        let mut tricks: Vec<Trick> = tricks.iter().copied().filter(|t| t.times > 1).collect();
        tricks.sort_by(|a, b| b.times.cmp(&a.times)); // (stable: equal ones keep their order)
        let best = tricks.first().map_or(1, |t| t.times);
        Reward { times: best + if tricks.len() > 1 { COMBO_EXTRA } else { 0 }, tricks }
    }

    pub fn special(&self) -> bool {
        self.times > 1
    }

    /// "BANK SHOT", or "BANK + BOUNCE" (the best two) for a combo.
    pub fn name(&self) -> String {
        match self.tricks.as_slice() {
            [] => String::new(),
            [one] => one.name.to_string(),
            [a, b, ..] => format!("{} + {}", a.short, b.short),
        }
    }
}

// ------------------------------------------------ telling Blip
/// One coin, as every game has always said it.
pub const COIN_LINE: &str = "{\"coin\":1}";

/// What a game prints when a shot pays `n` coins.
pub fn coin_lines(n: u64) -> String {
    vec![COIN_LINE; n as usize].join("\n")
}

/// Coins in a line a game printed: one, whatever is in it. (Something that says "coin" is one
/// coin to every Blip there's ever been; see the top of this file.)
pub fn coins_in(line: &Value) -> u64 {
    line.get("coin").is_some() as u64
}

// ------------------------------------------------ how loud a game may be
/// The volume a game gets (0: silent): Blip's own, while its sound is on and nothing wants quiet
/// (`quiet`: Do-not-disturb, something ringing, a call). It starts with `--sound N`, and hears
/// [`sound_line`] on its stdin when that changes. Older games know neither, and make no sound.
pub fn volume(on: bool, volume: f64, quiet: bool) -> u32 {
    if on && !quiet { volume.clamp(0.0, 100.0).round() as u32 } else { 0 }
}

/// What Blip tells a running game.
pub fn sound_line(volume: u32) -> String {
    format!("{{\"sound\":{volume}}}")
}

/// Tells a running game its new volumes, a line each, on a thread: a game that doesn't listen (an
/// older one) or has just ended can't hold Blip up.
pub fn tell(mut to: impl std::io::Write + Send + 'static) -> std::sync::mpsc::Sender<u32> {
    let (tx, rx) = std::sync::mpsc::channel::<u32>();
    std::thread::spawn(move || {
        for v in rx {
            if writeln!(to, "{}", sound_line(v)).and_then(|_| to.flush()).is_err() {
                break;
            }
        }
    });
    tx
}

/// The volume in a line from Blip (None: it's about something else).
pub fn sound_in(line: &str) -> Option<f64> {
    serde_json::from_str::<Value>(line).ok()?.get("sound")?.as_f64()
}

// ------------------------------------------------ the hourly limit
/// The hour a moment belongs to, for the hourly limit.
pub fn hour(now: f64) -> u64 {
    (now / 3600.0) as u64
}

/// A game's own count of what Blip will still pay this hour, so it never shows a coin that
/// doesn't arrive. Blip keeps the real count (it's shared by all games).
#[derive(Clone, Debug)]
pub struct Purse {
    left: u64,
    /// the limit for a new hour, if Blip told us (older ones don't: then what's left is all)
    per_hour: Option<u64>,
    hour: u64,
    /// when coins were last paid, and how many just then
    last: (f64, u64),
}

/// Coins paid this close to the end of an hour might reach Blip in the next one.
const LATE: f64 = 3.0;

impl Purse {
    pub fn new(left: u64, per_hour: Option<u64>, now: f64) -> Purse {
        Purse { left, per_hour, hour: hour(now), last: (f64::MIN, 0) }
    }

    fn roll(&mut self, now: f64) {
        let h = hour(now);
        if h == self.hour {
            return;
        }
        if let Some(n) = self.per_hour {
            let late = if h as f64 * 3600.0 - self.last.0 < LATE { self.last.1 } else { 0 };
            self.left = n.saturating_sub(late);
        }
        self.hour = h;
    }

    pub fn left(&mut self, now: f64) -> u64 {
        self.roll(now);
        self.left
    }

    /// Take up to `want` coins: how many this shot really pays.
    pub fn take(&mut self, want: u64, now: f64) -> u64 {
        self.roll(now);
        let n = want.min(self.left);
        self.left -= n;
        self.last = if now - self.last.0 < LATE { (now, self.last.1 + n) } else { (now, n) };
        n
    }

    /// Minutes until there's more, when it's empty (None: there's some, or no telling).
    pub fn more_in(&mut self, now: f64) -> Option<u32> {
        if self.left(now) > 0 || self.per_hour.is_none() {
            return None;
        }
        Some((((self.hour + 1) as f64 * 3600.0 - now) / 60.0).ceil().max(1.0) as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BANK: Trick = Trick { name: "BANK SHOT", short: "BANK", times: 3 };
    const BOUNCE: Trick = Trick { name: "BOUNCE SHOT", short: "BOUNCE", times: 2 };
    const BELOW: Trick = Trick { name: "FROM BELOW", short: "BELOW", times: 5 };

    #[test]
    fn a_plain_shot_is_one_coin_and_says_nothing() {
        let r = Reward::of(&[]);
        assert_eq!((r.times, r.special(), r.name().as_str()), (1, false, ""));
    }

    #[test]
    fn two_at_once_is_the_best_one_and_a_little_extra() {
        assert_eq!(Reward::of(&[BANK]).times, 3);
        let two = Reward::of(&[BOUNCE, BANK]);
        assert_eq!((two.times, two.name().as_str()), (4, "BANK + BOUNCE"));
        // however many come together, they never catch up with the best one
        assert!(Reward::of(&[BOUNCE, BANK, BOUNCE, BANK]).times < BELOW.times);
        assert_eq!(Reward::of(&[BELOW, BOUNCE, BANK]).times, 6);
    }

    /// What Blip paid before trick shots (v0.14 and older): one coin for a line with "coin" in it.
    fn old_blip(out: &str) -> u64 {
        out.lines().filter(|l| serde_json::from_str::<Value>(l).unwrap().get("coin").is_some()).count() as u64
    }

    fn new_blip(out: &str) -> u64 {
        out.lines().map(|l| coins_in(&serde_json::from_str(l).unwrap())).sum()
    }

    #[test]
    fn old_and_new_versions_pay_the_same() {
        for n in 0..=6 {
            let new_game = coin_lines(n);
            assert_eq!(old_blip(&new_game), n, "new game, old Blip");
            assert_eq!(new_blip(&new_game), n, "new game, new Blip");
        }
        // an old game: always one line a basket
        assert_eq!(new_blip("{\"coin\":1}\n{\"coin\":1}"), 2);
        assert_eq!(new_blip("{\"score\":3,\"shots\":4}"), 0);
    }

    #[test]
    fn a_game_is_as_loud_as_blip_and_silent_when_blip_should_be() {
        assert_eq!(volume(true, 65.0, false), 65);
        assert_eq!(volume(false, 65.0, false), 0, "Blip's sound is off");
        assert_eq!(volume(true, 65.0, true), 0, "a call, or Do-not-disturb");
        assert_eq!((volume(true, 0.0, false), volume(true, 400.0, false), volume(true, f64::NAN, false)), (0, 100, 0));
        for v in [0, 1, 65, 100] {
            assert_eq!(sound_in(&sound_line(v)), Some(v as f64));
        }
        assert_eq!((sound_in("{\"coin\":1}"), sound_in("{\"sound\":\"x\"}"), sound_in("")), (None, None, None));
    }

    /// A game that never reads what it's told, and one that's gone.
    #[test]
    fn telling_a_game_never_waits_for_it() {
        struct Deaf;
        impl std::io::Write for Deaf {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                std::thread::sleep(std::time::Duration::from_secs(60));
                Ok(0)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        struct Gone(std::sync::mpsc::Sender<Vec<u8>>);
        impl std::io::Write for Gone {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.send(b.to_vec()).map(|_| b.len()).map_err(|_| std::io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let t = std::time::Instant::now();
        let deaf = tell(Deaf);
        (0..100).for_each(|v| deaf.send(v).unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        let ends = tell(Gone(tx));
        ends.send(65).unwrap();
        let mut said = vec![];
        while !said.ends_with(b"\n") {
            said.extend(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap());
        }
        assert_eq!(sound_in(std::str::from_utf8(&said).unwrap()), Some(65.0));
        drop(rx);
        for v in 0..100 {
            let _ = ends.send(v);
        }
        assert!(t.elapsed().as_secs_f64() < 5.0);
    }

    #[test]
    fn a_purse_never_promises_more_than_the_hour_allows() {
        let t = 3600.0 * 100.0 + 60.0;
        let mut p = Purse::new(4, Some(40), t);
        assert_eq!(p.take(3, t), 3);
        assert_eq!(p.take(5, t + 10.0), 1, "a x5 with one coin left pays one");
        assert_eq!(p.take(5, t + 20.0), 0);
        assert_eq!(p.more_in(t + 20.0), Some(59));
        // the next hour it fills up again
        assert_eq!(p.left(t + 3600.0), 40);
        assert_eq!(p.more_in(t + 3600.0), None);
    }

    #[test]
    fn coins_on_the_stroke_of_the_hour_count_for_both() {
        let end = 3600.0 * 101.0;
        let mut p = Purse::new(10, Some(40), end - 100.0);
        assert_eq!(p.take(5, end - 0.01), 5);
        assert_eq!(p.left(end + 0.01), 35, "Blip may have counted those five in the new hour");
    }

    #[test]
    fn an_older_blip_that_says_nothing_about_hours_pays_what_it_said() {
        let t = 3600.0 * 100.0;
        let mut p = Purse::new(2, None, t);
        assert_eq!(p.take(5, t), 2);
        assert_eq!(p.take(5, t + 7200.0), 0);
        assert_eq!(p.more_in(t), None);
    }
}
