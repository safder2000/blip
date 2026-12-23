//! What Blip keeps for the game between two drives: which jungle it is (everybody has their own),
//! how far you've got in it, what you drive, and bananas on the way to a coin. A short line only
//! the game itself reads. What there is to choose from is what's been bought in the shop
//! (`blip_core::parts`): Blip says so with `--have`.

use blip_core::parts::{Slot, PARTS};

use super::cars::Setup;

/// Bananas to a coin.
pub const BUNCH: u32 = 10;

/// What's been bought: a bit for every one of `PARTS`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Have(pub u32);

impl Have {
    /// "jungle-buggy,jungle-mud" (what isn't known is skipped), or "all" for tests.
    pub fn read(ids: &str) -> Have {
        let bit = |id: &str| PARTS.iter().position(|p| p.game == "jungle" && (p.id == id || id == "all"));
        if ids == "all" {
            return Have(PARTS.iter().enumerate().filter(|(_, p)| p.game == "jungle").fold(0, |m, (i, _)| m | 1 << i));
        }
        Have(ids.split(',').filter_map(|id| bit(id.trim())).fold(0, |m, i| m | 1 << i))
    }

    pub fn has(&self, slot: Slot, n: usize) -> bool {
        n == 0 || self.ns(slot).any(|k| k == n)
    }

    fn ns(self, slot: Slot) -> impl Iterator<Item = usize> {
        PARTS.iter().enumerate().filter(move |(i, p)| self.0 >> i & 1 == 1 && p.slot == slot).map(|(_, p)| p.n as usize)
    }

    /// The one after `now` in the shop's order, and after the last one the plain one again.
    pub fn next(self, slot: Slot, now: usize) -> usize {
        let all: Vec<usize> = std::iter::once(0).chain(self.ns(slot)).collect();
        let i = all.iter().position(|n| *n == now).unwrap_or(0);
        all[(i + 1) % all.len()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kept {
    /// the track's number
    pub seed: u64,
    /// metres
    pub far: u32,
    pub on: Setup,
    pub bananas: u32,
    /// the game's own sound switch is off
    pub mute: bool,
    pub have: Have,
    /// something's new since the last drive
    pub fresh: bool,
}

impl Kept {
    /// "4k2f9 1230 c1 t2 p3 b4 e s h1f mute": track 4k2f9, 1230 metres, the second vehicle on the
    /// third kind of tyres in the fourth paint, 4 bananas, the big engine and the long springs in, and
    /// what had been bought by then. Nothing yet: a new jungle, `seed`.
    pub fn read(line: &str, seed: u64, have: Have) -> Kept {
        let mut k = Kept { seed: seed & 0xffff_ffff, far: 0, on: Setup::default(), bananas: 0, mute: false, have, fresh: false };
        let mut had = Have(0);
        let mut words = line.split_whitespace();
        if let Some(s) = words.next().and_then(|w| u64::from_str_radix(w, 36).ok()) {
            k.seed = s & 0xffff_ffff;
        }
        for w in words {
            let n = |w: &str| w.parse::<u32>().ok();
            let rest = w.get(1..).unwrap_or("");
            match w {
                "mute" => k.mute = true,
                "e" => k.on.engine = true,
                "s" => k.on.springs = true,
                w if w.starts_with(|c: char| c.is_ascii_digit()) => k.far = n(w).unwrap_or(0).min(9_999_999),
                w if w.starts_with('c') => k.on.car = n(rest).unwrap_or(0) as usize,
                w if w.starts_with('t') => k.on.tyre = n(rest).unwrap_or(0) as usize,
                w if w.starts_with('p') => k.on.paint = n(rest).unwrap_or(0) as usize,
                w if w.starts_with('b') => k.bananas = n(rest).unwrap_or(0).min(BUNCH - 1),
                w if w.starts_with('h') => had = Have(u32::from_str_radix(rest, 16).unwrap_or(0)),
                _ => {}
            }
        }
        // only what's there
        for (slot, n) in [(Slot::Car, &mut k.on.car), (Slot::Tyre, &mut k.on.tyre), (Slot::Paint, &mut k.on.paint)] {
            if !have.has(slot, *n) {
                *n = 0;
            }
        }
        k.on.engine &= have.has(Slot::Engine, 1);
        k.on.springs &= have.has(Slot::Springs, 1);
        // bought since the last drive: it's on right away
        for (_, p) in PARTS.iter().enumerate().filter(|(i, _)| (have.0 & !had.0) >> i & 1 == 1) {
            k.on = with(k.on, p.slot, p.n as usize);
            k.fresh = true;
        }
        k
    }

    pub fn line(&self) -> String {
        let mut s = String::new();
        let mut n = self.seed;
        while n > 0 || s.is_empty() {
            s.insert(0, char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
            n /= 36;
        }
        let o = &self.on;
        let on = |yes: bool, w: &'static str| if yes { w } else { "" };
        format!("{s} {} c{} t{} p{} b{}{}{} h{:x}{}", self.far, o.car, o.tyre, o.paint, self.bananas, on(o.engine, " e"), on(o.springs, " s"), self.have.0, on(self.mute, " mute"))
    }

    /// The stretch it goes on from.
    pub fn stretch(&self) -> u32 {
        self.far / 150
    }

    /// With the next one of these on, of those there are.
    pub fn next(&self, slot: Slot) -> Setup {
        let o = &self.on;
        let now = match slot {
            Slot::Car => o.car,
            Slot::Tyre => o.tyre,
            Slot::Paint => o.paint,
            Slot::Engine => o.engine as usize,
            Slot::Springs => o.springs as usize,
            _ => 0,
        };
        with(*o, slot, self.have.next(slot, now))
    }

    /// Is there anything to change?
    pub fn choice(&self, slot: Slot) -> bool {
        self.next(slot) != self.on
    }
}

/// What's on, with number `n` in this slot.
pub fn with(mut on: Setup, slot: Slot, n: usize) -> Setup {
    match slot {
        Slot::Car => on.car = n,
        Slot::Tyre => on.tyre = n,
        Slot::Paint => on.paint = n,
        Slot::Engine => on.engine = n > 0,
        Slot::Springs => on.springs = n > 0,
        _ => {}
    }
    on
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_comes_back() {
        let none = Have(0);
        let k = Kept::read("", 77, none);
        assert_eq!(k, Kept { seed: 77, far: 0, on: Setup::default(), bananas: 0, mute: false, have: none, fresh: false });
        let k = Kept { seed: 0xffff_ffff, far: 9_999_999, on: Setup { car: 3, tyre: 3, paint: 6, engine: true, springs: true }, bananas: 4, mute: true, have: Have::read("all"), fresh: false };
        assert_eq!(Kept::read(&k.line(), 1, k.have), k);
        // (Blip keeps up to 64 characters)
        assert!(k.line().len() <= 64, "{}", k.line());
        // what isn't there (any more) isn't on
        let p = Kept::read(&k.line(), 1, none);
        assert_eq!((p.on, p.far, p.bananas), (Setup::default(), 9_999_999, 4));
        // nonsense, or from a version yet to come
        for line in ["zz 200 c9 t99 p77 b77 new=3 hxyz \u{e9}\u{e9}", "zz 200 c t p b h", "zz 200 c-1 t1.5 p1e9"] {
            let k = Kept::read(line, 1, none);
            assert_eq!((k.seed, k.far, k.on), (35 * 36 + 35, 200, Setup::default()), "{line}");
        }
        assert_eq!(Kept::read("??? hello", 5, none).seed, 5);
    }

    #[test]
    fn only_what_was_bought_can_be_chosen() {
        let k = Kept::read("1 60000", 1, Have::read(""));
        assert!([Slot::Car, Slot::Tyre, Slot::Paint, Slot::Engine, Slot::Springs].iter().all(|s| !k.choice(*s)), "a jeep, and that's it");
        let have = Have::read("jungle-buggy, jungle-truck,jungle-mud,party,jungle-engine,jungle-hovercraft");
        let mut k = Kept::read("1 60000 h3fff", 1, have);
        assert_eq!(k.on, Setup::default(), "it all had been there before: nothing changes by itself");
        let mut seen = vec![];
        for _ in 0..4 {
            k.on = k.next(Slot::Car);
            seen.push(k.on.car);
        }
        assert_eq!(seen, [1, 2, 0, 1], "round and round, never the motorbike");
        assert!(k.choice(Slot::Tyre) && k.choice(Slot::Engine) && !k.choice(Slot::Paint) && !k.choice(Slot::Springs));
        k.on = k.next(Slot::Engine);
        assert!(k.on.engine && !k.next(Slot::Engine).engine);
    }

    #[test]
    fn whats_new_is_on_at_the_next_drive() {
        // bought before the first drive
        let k = Kept::read("", 1, Have::read("jungle-green,jungle-mud"));
        assert_eq!((k.on.car, k.on.tyre, k.on.paint, k.fresh), (0, 1, 1, true));
        // chosen something else since, then bought a buggy
        let k = Kept { on: Setup::default(), ..k };
        let k = Kept::read(&k.line(), 1, Have::read("jungle-green,jungle-mud,jungle-buggy"));
        assert_eq!((k.on.car, k.on.tyre, k.on.paint, k.fresh), (1, 0, 0, true));
        assert!(!Kept::read(&k.line(), 1, k.have).fresh);
    }
}
