//! What Blip keeps for the game between two times it's played: how far you've got, on the desktop
//! and in the box, and how you like to play. A short line only the game itself reads.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kept {
    /// the level, and shots already taken at it
    pub desk: (u32, u32),
    pub boxed: (u32, u32),
    pub in_box: bool,
    pub all_screens: bool,
    /// no sound from this game, whatever Blip says
    pub mute: bool,
}

impl Kept {
    /// "7.2 b3.1 box all mute": level 7 on the desktop after 2 tries, level 3 in the box after 1;
    /// playing in the box; on all screens when on the desktop; its own sound off.
    pub fn read(line: &str) -> Kept {
        let mut k = Kept { desk: (1, 0), boxed: (1, 0), in_box: false, all_screens: false, mute: false };
        let level = |s: &str| {
            let mut it = s.split('.').map(|x| x.parse::<u32>().unwrap_or(0).min(9999));
            (it.next().unwrap_or(1).max(1), it.next().unwrap_or(0))
        };
        for word in line.split_whitespace() {
            match word {
                "box" => k.in_box = true,
                "all" => k.all_screens = true,
                "mute" => k.mute = true,
                w if w.starts_with(|c: char| c.is_ascii_digit()) => k.desk = level(w),
                w if w.starts_with('b') => k.boxed = level(&w[1..]),
                _ => {}
            }
        }
        k
    }

    pub fn line(&self) -> String {
        let (d, b) = (self.desk, self.boxed);
        let word = |on: bool, w: &'static str| if on { w } else { "" };
        format!("{}.{} b{}.{}{}{}{}", d.0, d.1, b.0, b.1, word(self.in_box, " box"), word(self.all_screens, " all"), word(self.mute, " mute"))
    }

    /// Where it is the way it's played now.
    pub fn level(&mut self) -> &mut (u32, u32) {
        if self.in_box { &mut self.boxed } else { &mut self.desk }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_comes_back() {
        let mut k = Kept::read("");
        assert_eq!((k.desk, k.boxed, k.in_box, k.all_screens), ((1, 0), (1, 0), false, false));
        *k.level() = (7, 2);
        k.in_box = true;
        *k.level() = (3, 1);
        k.all_screens = true;
        assert_eq!(k.line(), "7.2 b3.1 box all");
        assert_eq!(Kept::read(&k.line()), k);
        assert!(!k.mute, "a line from before there was sound");
        k.mute = true;
        assert_eq!(k.line(), "7.2 b3.1 box all mute");
        assert_eq!(Kept::read(&k.line()), k);
        // nonsense, or from a version yet to come
        assert_eq!(Kept::read("0.4 bx 99999999999 what new=3"), Kept { desk: (1, 0), boxed: (1, 0), in_box: false, all_screens: false, mute: false });
        // (Blip keeps up to 64 characters)
        let most = Kept { desk: (9999, 9999), boxed: (9999, 9999), in_box: true, all_screens: true, mute: true };
        assert!(most.line().len() <= 64);
    }
}
