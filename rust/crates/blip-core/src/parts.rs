//! Things to buy for a game: vehicles, tyres, paint and other parts (see `docs/coins.md`). They're
//! bought in the shop like everything else and land in the same `owned` list, but they aren't in
//! `coins::ITEMS`: they can't be worn or swapped, and buddies don't get to see them.
//!
//! Blip starts the game with `--have` and the ids of what's owned; what's chosen of it, the game
//! remembers itself. What a part really does and looks like is the game's business: for Jungle
//! drive that's `jungle/cars.rs` (numbers) and `jungle/garage.rs` (pictures, for the shop too).
//!
//! An id that has been released never changes and never goes: people own it. New parts go at the end.

/// What it's for. A game has one of each on at a time, the last two just on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Car,
    Tyre,
    Paint,
    Engine,
    Springs,
}

#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub id: &'static str,
    /// the game it's for (its id in the shop)
    pub game: &'static str,
    pub name: &'static str,
    pub slot: Slot,
    /// which one it is in the game's own list of these. 0 is what the game comes with
    pub n: u8,
    pub price: u64,
    /// what it changes
    pub about: &'static str,
}

const fn jungle(id: &'static str, name: &'static str, slot: Slot, n: u8, price: u64, about: &'static str) -> Part {
    Part { id, game: "jungle", name, slot, n, price, about }
}

pub const PARTS: [Part; 14] = [
    jungle("jungle-green", "Leaf green", Slot::Paint, 1, 10, "Fits right in."),
    jungle("jungle-blue", "Sky blue", Slot::Paint, 2, 10, "Like the river on a good day."),
    jungle("jungle-zebra", "Zebra", Slot::Paint, 3, 30, "Stripes for every vehicle."),
    jungle("jungle-ladybird", "Ladybird", Slot::Paint, 4, 40, "Red, with dots."),
    jungle("jungle-tiger", "Tiger", Slot::Paint, 5, 60, "Looks faster. Isn't."),
    jungle("jungle-macaw", "Macaw", Slot::Paint, 6, 100, "As loud as the bird."),
    jungle("jungle-mud", "Mud tyres", Slot::Tyre, 1, 30, "Hold in mud and wet banks."),
    jungle("jungle-smooth", "Smooth tyres", Slot::Tyre, 2, 45, "Fastest on wood and stone."),
    jungle("jungle-balloon", "Balloon tyres", Slot::Tyre, 3, 60, "Land softly, good in water."),
    jungle("jungle-buggy", "Buggy", Slot::Car, 1, 80, "Light and quick, flies far."),
    jungle("jungle-bike", "Motorbike", Slot::Car, 3, 160, "The one for backflips."),
    jungle("jungle-truck", "Monster truck", Slot::Car, 2, 300, "Slow, steady, climbs anything."),
    jungle("jungle-springs", "Long springs", Slot::Springs, 1, 50, "Bounces less, tips over less."),
    jungle("jungle-engine", "Big engine", Slot::Engine, 1, 120, "Pulls harder, goes faster."),
];

pub fn part(id: &str) -> Option<&'static Part> {
    PARTS.iter().find(|p| p.id == id)
}

/// Everything there is for a game.
pub fn of(game: &str) -> impl Iterator<Item = &'static Part> + '_ {
    PARTS.iter().filter(move |p| p.game == game)
}
