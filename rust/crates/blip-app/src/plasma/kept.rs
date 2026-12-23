//! What Blip keeps for the game between two times it's played: how far you've got, on the desktop
//! and in the box, how you like to play, and what it looks like. A short line only the game itself
//! reads. What there is to choose from is what's been bought in the shop (`blip_core::parts`): Blip
//! says so with `--have`.

use blip_core::parts::{of, Slot};

use super::looks::Looks;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kept {
    /// the level, and shots already taken at it
    pub desk: (u32, u32),
    pub boxed: (u32, u32),
    pub in_box: bool,
    pub all_screens: bool,
    /// no sound from this game, whatever Blip says
    pub mute: bool,
    pub looks: Looks,
    /// what's been bought: a bit for each of the game's parts
    pub have: u32,
}

impl Kept {
    /// "7.2 b3.1 box all mute": level 7 on the desktop after 2 tries, level 3 in the box after 1;
    /// playing in the box; on all screens when on the desktop; its own sound off. " g2 p1 s1 h3f": the
    /// second colour, the first of the other portals and slingshots, and what had been bought by then.
    pub fn read(line: &str) -> Kept {
        let mut k = Kept { desk: (1, 0), boxed: (1, 0), in_box: false, all_screens: false, mute: false, looks: Looks::default(), have: 0 };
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
                w => {
                    let n = || w[1..].parse::<usize>().unwrap_or(0);
                    match w.chars().next() {
                        Some('g') => k.looks.glow = n(),
                        Some('p') => k.looks.portal = n(),
                        Some('s') => k.looks.sling = n(),
                        Some('h') => k.have = u32::from_str_radix(&w[1..], 16).unwrap_or(0),
                        _ => {}
                    }
                }
            }
        }
        k
    }

    /// What's been bought by now (ids, or "all" for tests). What's new is on right away, and
    /// what isn't there (any more) isn't on.
    pub fn bought(&mut self, ids: &str) {
        let had = self.have;
        self.have = 0;
        for (i, p) in of("plasma").enumerate() {
            if ids == "all" || ids.split(',').any(|id| id.trim() == p.id) {
                self.have |= 1 << i;
                if had >> i & 1 == 0 && ids != "all" {
                    *self.look(p.slot) = p.n as usize;
                }
            }
        }
        for slot in [Slot::Glow, Slot::Portal, Slot::Sling] {
            let on = *self.look(slot);
            if !self.choice(slot).contains(&on) {
                *self.look(slot) = 0;
            }
        }
    }

    /// Which one is on.
    pub fn look(&mut self, slot: Slot) -> &mut usize {
        match slot {
            Slot::Portal => &mut self.looks.portal,
            Slot::Sling => &mut self.looks.sling,
            _ => &mut self.looks.glow,
        }
    }

    /// The ones there are to choose from, the game's own first. Just that one: nothing to choose.
    pub fn choice(&self, slot: Slot) -> Vec<usize> {
        let mine = of("plasma").enumerate().filter(|(i, p)| self.have >> i & 1 == 1 && p.slot == slot);
        std::iter::once(0).chain(mine.map(|(_, p)| p.n as usize)).collect()
    }

    pub fn line(&self) -> String {
        let (d, b) = (self.desk, self.boxed);
        let word = |on: bool, w: &'static str| if on { w } else { "" };
        let mut s = format!("{}.{} b{}.{}{}{}{}", d.0, d.1, b.0, b.1, word(self.in_box, " box"), word(self.all_screens, " all"), word(self.mute, " mute"));
        for (c, n) in [('g', self.looks.glow), ('p', self.looks.portal), ('s', self.looks.sling)] {
            if n > 0 {
                s += &format!(" {c}{n}");
            }
        }
        if self.have > 0 {
            s += &format!(" h{:x}", self.have);
        }
        s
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
        assert_eq!(Kept::read("0.4 bx 99999999999 what new=3"), Kept { desk: (1, 0), boxed: (1, 0), in_box: false, all_screens: false, mute: false, looks: Looks::default(), have: 0 });
        // (Blip keeps up to 64 characters)
        let most = Kept { desk: (9999, 9999), boxed: (9999, 9999), in_box: true, all_screens: true, mute: true, looks: Looks { glow: 5, portal: 3, sling: 2 }, have: 0x3ff };
        assert!(most.line().len() <= 64);
    }

    #[test]
    fn looks_are_kept_and_new_ones_are_on() {
        let mut k = Kept::read("7.2 b3.1 mute");
        k.bought("");
        assert_eq!((k.looks, k.line()), (Looks::default(), "7.2 b3.1 mute".into()), "nothing bought, nothing new in the line");
        k.bought("plasma-rose,plasma-hole,something-else");
        assert_eq!(k.looks, Looks { glow: 2, portal: 3, sling: 0 });
        assert_eq!((k.choice(Slot::Glow), k.choice(Slot::Portal), k.choice(Slot::Sling)), (vec![0, 2], vec![0, 3], vec![0]));
        // back to the plain ones: the next time it stays like that, until there's something new
        k.looks = Looks::default();
        let mut k = Kept::read(&k.line());
        k.bought("plasma-rose,plasma-hole");
        assert_eq!(k.looks, Looks::default());
        k.bought("plasma-rose,plasma-hole,plasma-wood");
        assert_eq!(k.looks, Looks { glow: 0, portal: 0, sling: 1 });
        assert_eq!((k.desk, k.boxed, k.mute), ((7, 2), (3, 1), true));
        // something that isn't there isn't on, whatever the line says
        let mut k = Kept::read("1.0 b1.0 g4 p99 s2 hffffffff");
        k.bought("plasma-gold");
        assert_eq!(k.looks, Looks { glow: 4, portal: 0, sling: 0 });
        assert_eq!(Kept::read("g p s h").looks, Looks::default());
    }
}
