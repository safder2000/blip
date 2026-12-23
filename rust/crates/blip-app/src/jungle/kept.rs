//! What Blip keeps for the game between two drives: which jungle it is (everybody has their own),
//! how far you've got in it, what you drive, and bananas on the way to a coin. A short line only
//! the game itself reads.

use super::cars::{CARS, TYRES};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kept {
    /// the track's number
    pub seed: u64,
    /// metres
    pub far: u32,
    pub car: usize,
    pub tyre: usize,
    pub bananas: u32,
    /// the game's own sound switch is off
    pub mute: bool,
}

/// What stands by the way, overgrown, for whoever gets that far: at the start of which stretch, and
/// what it is.
pub const FINDS: [(u32, Find); 6] = [
    (3, Find::Tyre(1)),
    (7, Find::Car(1)),
    (13, Find::Tyre(2)),
    (22, Find::Car(3)),
    (34, Find::Tyre(3)),
    (50, Find::Car(2)),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Find {
    Car(usize),
    Tyre(usize),
}

impl Kept {
    /// "4k2f9 1230 c1 t2 b4 mute": track 4k2f9, 1230 metres, the second vehicle on the third kind of
    /// tyres, 4 bananas. Nothing yet: a new jungle, `seed`.
    pub fn read(line: &str, seed: u64) -> Kept {
        let mut k = Kept { seed: seed & 0xffff_ffff, far: 0, car: 0, tyre: 0, bananas: 0, mute: false };
        let mut words = line.split_whitespace();
        if let Some(s) = words.next().and_then(|w| u64::from_str_radix(w, 36).ok()) {
            k.seed = s & 0xffff_ffff;
        }
        for w in words {
            let n = |w: &str| w.parse::<u32>().ok();
            match w {
                "mute" => k.mute = true,
                w if w.starts_with(|c: char| c.is_ascii_digit()) => k.far = n(w).unwrap_or(0).min(9_999_999),
                w if w.starts_with('c') => k.car = n(&w[1..]).unwrap_or(0) as usize,
                w if w.starts_with('t') => k.tyre = n(&w[1..]).unwrap_or(0) as usize,
                w if w.starts_with('b') => k.bananas = n(&w[1..]).unwrap_or(0).min(super::BUNCH - 1),
                _ => {}
            }
        }
        // (only what's been found)
        if !k.has(Find::Car(k.car)) {
            k.car = 0;
        }
        if !k.has(Find::Tyre(k.tyre)) {
            k.tyre = 0;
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
        format!("{s} {} c{} t{} b{}{}", self.far, self.car, self.tyre, self.bananas, if self.mute { " mute" } else { "" })
    }

    /// The stretch it goes on from.
    pub fn stretch(&self) -> u32 {
        self.far / 150
    }

    pub fn has(&self, f: Find) -> bool {
        matches!(f, Find::Car(0) | Find::Tyre(0)) || FINDS.iter().any(|(n, x)| *x == f && self.stretch() >= *n)
    }

    /// The next vehicle (or kind of tyres) you have.
    pub fn next_car(&self) -> usize {
        // (in the order they're found)
        let order = [0, 1, 3, 2];
        let i = order.iter().position(|c| *c == self.car).unwrap_or(0);
        (1..=CARS.len()).map(|k| order[(i + k) % CARS.len()]).find(|c| self.has(Find::Car(*c))).unwrap_or(0)
    }
    pub fn next_tyre(&self) -> usize {
        (1..=TYRES.len()).map(|k| (self.tyre + k) % TYRES.len()).find(|t| self.has(Find::Tyre(*t))).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_comes_back() {
        let k = Kept::read("", 77);
        assert_eq!(k, Kept { seed: 77, far: 0, car: 0, tyre: 0, bananas: 0, mute: false });
        let k = Kept { seed: 0xffff_ffff, far: 9_999_999, car: 3, tyre: 3, bananas: 4, mute: true };
        assert_eq!(Kept::read(&k.line(), 1), k);
        // (Blip keeps up to 64 characters)
        assert!(k.line().len() <= 64, "{}", k.line());
        // nonsense, or from a version yet to come
        let k = Kept::read("zz 200 c9 t3 b77 new=3", 1);
        assert_eq!((k.seed, k.far, k.car, k.tyre), (35 * 36 + 35, 200, 0, 0));
        assert_eq!(Kept::read("??? hello", 5).seed, 5);
    }

    #[test]
    fn everything_is_found_somewhere() {
        for c in 1..CARS.len() {
            assert!(FINDS.iter().any(|f| f.1 == Find::Car(c)));
        }
        for t in 1..TYRES.len() {
            assert!(FINDS.iter().any(|f| f.1 == Find::Tyre(t)));
        }
        assert!(FINDS.windows(2).all(|f| f[0].0 < f[1].0));
        // stepping through what's been found, and round again
        let mut k = Kept::read("1 60000", 1);
        let mut seen = vec![];
        for _ in 0..4 {
            k.car = k.next_car();
            seen.push(k.car);
        }
        assert_eq!(seen, [1, 3, 2, 0]);
        assert_eq!(Kept::read("1 700", 1).next_car(), 0);
        assert_eq!(Kept::read("1 700", 1).next_tyre(), 1);
    }
}
