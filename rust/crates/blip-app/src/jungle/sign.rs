//! The wooden sign in the corner: how far, bananas on the way to a coin, coins, what else there is
//! to drive, and an x. Small pictures, no words to read.

use blip_core::parts::Slot;
use blip_pet::pixfont::{glyph, text_width};
use blip_ui::Canvas;

use super::art::EDGE;
use super::draw::Scene;
use super::games::fx::{coin, mix};

/// What it says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Says {
    pub metres: u32,
    pub bananas: u32,
    pub coins: u64,
    /// minutes until there are coins again
    pub more: Option<u64>,
    /// the counter hops
    pub bump: bool,
    /// what there's more than one of, or that's there to switch (is it on?)
    pub parts: Vec<(Slot, bool)>,
    /// the sound switch: off?
    pub mute: Option<bool>,
}

/// What a press on it means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Close,
    Sound,
    Part(Slot),
}

#[derive(Default)]
pub struct Sign {
    pub cv: Option<Canvas>,
    said: Option<(Says, Option<Button>)>,
    pub buttons: Vec<(Button, i32, i32)>,
    /// where coins fly to, on the sign
    pub counter: (i32, i32),
}

pub const TALL: i32 = 19;
/// between the sign and the board next to it
const GAP: i32 = 3;
const WOOD: [u32; 3] = [0xd9a866, 0xb98247, 0x8a5b30];
const INK: u32 = 0x3a2112;

fn letters(cv: &mut Canvas, x: i32, y: i32, s: &str, c: u32) {
    for (i, ch) in s.chars().enumerate() {
        for (r, bits) in glyph(ch).iter().enumerate() {
            for col in (0..5).filter(|c| bits & (0x10 >> c) != 0) {
                let (gx, gy) = (x + i as i32 * 6 + col, y + r as i32);
                cv.rect(gx, gy, gx + 1, gy + 1, c);
            }
        }
    }
}

fn picture(cv: &mut Canvas, x: i32, y: i32, rows: &[&str], c: u32) {
    for (j, row) in rows.iter().enumerate() {
        for (i, _) in row.bytes().enumerate().filter(|b| b.1 == b'#') {
            cv.rect(x + i as i32, y + j as i32, x + i as i32 + 1, y + j as i32 + 1, c);
        }
    }
}

const CAR: [&str; 7] = ["...####....", "..#...##...", ".#########.", "###########", "###########", ".##.....##.", ".##.....##."];
const BRUSH: [&str; 7] = [".......##", "......###", ".....###.", "..#.###..", ".####....", "#####....", "###......"];
const MOTOR: [&str; 7] = ["..#####..", "....#....", ".#######.", "##.#.#.##", "##.#.#.##", ".#######.", ".#.....#."];
const SPRING: [&str; 7] = ["#######", ".##....", "...###.", ".##....", "...###.", ".##....", "#######"];
const TYRE: [&str; 7] = [".#####.", "#######", "##...##", "##.#.##", "##...##", "#######", ".#####."];
const LOUD: [&str; 7] = ["...#..#.", "..##...#", "####.#.#", "####.#.#", "####.#.#", "..##...#", "...#..#."];
const MUTE: [&str; 7] = ["...#....", "..##....", "####.#.#", "####..#.", "####.#.#", "..##....", "...#...."];

/// Two posts and two boards nailed to them, `wide` from `x0` on.
fn board(cv: &mut Canvas, x0: i32, wide: i32) {
    let mut rect = |a: i32, b: i32, c: i32, d: i32, ink: u32| cv.rect(x0 + a, b, x0 + c, d, ink);
    let posts = if wide > 30 { vec![7, wide - 11] } else { vec![wide / 2 - 2] };
    for x in posts {
        rect(x - 1, 2, x + 5, TALL, EDGE);
        rect(x, 3, x + 4, TALL, WOOD[2]);
        rect(x, 3, x + 1, TALL, WOOD[1]);
    }
    rect(1, 0, wide - 1, 14, EDGE);
    rect(0, 1, wide, 13, EDGE);
    rect(1, 1, wide - 1, 13, WOOD[1]);
    rect(1, 1, wide - 1, 2, mix(WOOD[0], 0xffffff, 0.2));
    rect(1, 2, wide - 1, 7, WOOD[0]);
    rect(1, 12, wide - 1, 13, WOOD[2]);
    for x in (9..wide - 14).step_by(23) {
        rect(x, 5, x + 7, 6, mix(WOOD[0], WOOD[1], 0.6));
        rect(x + 9, 10, x + 15, 11, mix(WOOD[1], WOOD[2], 0.4));
    }
}

fn icon(slot: Slot) -> &'static [&'static str; 7] {
    match slot {
        Slot::Car => &CAR,
        Slot::Tyre => &TYRE,
        Slot::Paint => &BRUSH,
        Slot::Engine => &MOTOR,
        Slot::Springs => &SPRING,
    }
}

impl Sign {
    /// Paint it if it says something new. `over`: the button the mouse is on.
    pub fn paint(&mut self, says: &Says, over: Option<Button>, scene: &Scene) {
        let now = Some((says.clone(), over));
        if self.said == now {
            return;
        }
        self.said = now;
        self.buttons.clear();
        let far = format!("{} M", says.metres);
        let more = says.more.map(|m| format!("MORE IN {m} MIN"));
        // how wide?
        let mut wide = 6 + text_width(&far, 1) + 5;
        wide += match &more {
            Some(m) => 7 + text_width(m, 1) + 5,
            None => 12 + 13 + 6,
        };
        if says.coins > 0 {
            wide += 8 + text_width(&says.coins.to_string(), 1) + 6;
        }
        wide += if says.mute.is_some() { 13 } else { 0 } + 11;
        // (what there is to change has a board of its own next to it)
        let more_wide = if says.parts.is_empty() { 0 } else { 6 + says.parts.iter().map(|p| icon(p.0)[0].len() as i32 + 5).sum::<i32>() };
        let mut cv = Canvas::new(wide + if more_wide > 0 { GAP + more_wide } else { 0 }, TALL);
        board(&mut cv, 0, wide);
        if more_wide > 0 {
            board(&mut cv, wide + GAP, more_wide);
        }
        let y = 4;
        let mut x = 6;
        letters(&mut cv, x, y, &far, INK);
        x += text_width(&far, 1) + 5;
        match &more {
            Some(m) => {
                coin(&mut cv, x + 2, y + 3, 1, 0.0);
                letters(&mut cv, x + 7, y, m, mix(INK, WOOD[1], 0.25));
                x += 7 + text_width(m, 1) + 5;
            }
            None => {
                // a banana, and how many of the bunch
                super::draw::banana(&mut cv, scene, x, 1);
                for i in 0..super::BUNCH as i32 {
                    let (px, py) = (x + 13 + (i % 5) * 3, y + 1 + (i / 5) * 3);
                    cv.rect(px, py, px + 2, py + 2, if (i as u32) < says.bananas { 0xffe15a } else { mix(WOOD[2], INK, 0.35) });
                }
                x += 12 + 13 + 6;
            }
        }
        self.counter = (x - 3, y + 3);
        if says.coins > 0 {
            coin(&mut cv, x + 2, y + 3 - says.bump as i32, 1, 0.0);
            self.counter = (x + 2, y + 3);
            letters(&mut cv, x + 8, y, &says.coins.to_string(), if says.bump { 0xffffff } else { INK });
            x += 8 + text_width(&says.coins.to_string(), 1) + 6;
        }
        let ink = |b: Button| if over == Some(b) { 0xffffff } else { mix(INK, WOOD[1], 0.12) };
        if let Some(mute) = says.mute {
            picture(&mut cv, x, y, if mute { &MUTE } else { &LOUD }, ink(Button::Sound));
            self.buttons.push((Button::Sound, x - 2, x + 10));
            x += 13;
        }
        letters(&mut cv, x, y, "x", ink(Button::Close));
        self.buttons.push((Button::Close, x - 3, wide));
        x = wide + GAP + 6;
        for &(slot, on) in &says.parts {
            let (rows, b) = (icon(slot), Button::Part(slot));
            let w = rows[0].len() as i32;
            // (switched off: only faintly there)
            picture(&mut cv, x, y, rows, if on || over == Some(b) { ink(b) } else { mix(INK, WOOD[1], 0.72) });
            self.buttons.push((b, x - 2, x + w + 2));
            x += w + 5;
        }
        self.cv = Some(cv);
    }

    /// The button at (x, y) of the sign.
    pub fn button(&self, x: i32, y: i32) -> Option<Button> {
        self.buttons.iter().find(|b| x >= b.1 && x < b.2 && (0..14).contains(&y)).map(|b| b.0)
    }

    pub fn has(&self, x: i32, y: i32) -> bool {
        self.cv.as_ref().is_some_and(|c| x >= 0 && y >= 0 && x < c.w && y < c.h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Even with everything on it and the longest words, it fits on the narrowest strip there is.
    #[test]
    fn it_always_fits() {
        let parts = [Slot::Car, Slot::Tyre, Slot::Paint, Slot::Engine, Slot::Springs].map(|s| (s, true)).to_vec();
        let mut s = Sign::default();
        let says = Says { metres: 9_999_999, coins: 40, more: Some(60), parts, mute: Some(false), ..Says::default() };
        s.paint(&says, None, &Scene::new());
        let wide = s.cv.as_ref().unwrap().w;
        assert!(wide + 5 <= 330, "{wide}");
        // every button is where its picture is, one next to the other
        assert_eq!(s.buttons.len(), 7);
        assert!(s.buttons.windows(2).all(|b| b[0].2 <= b[1].1) && s.buttons.iter().all(|b| b.1 >= 0 && b.2 <= wide));
        let at = |slot: Slot| s.buttons.iter().find(|b| b.0 == Button::Part(slot)).map(|b| (b.1 + b.2) / 2).unwrap();
        assert_eq!(s.button(at(Slot::Paint), 6), Some(Button::Part(Slot::Paint)));
    }
}
