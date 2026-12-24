//! Things to buy for a game: vehicles, tyres, paint and other parts (see `docs/coins.md`). They're
//! bought in the shop like everything else and land in the same `owned` list, but they aren't in
//! `coins::ITEMS`: they can't be worn or swapped, and buddies don't get to see them.
//!
//! Blip starts the game with `--have` and the ids of what's owned; what's chosen of it is in the
//! game's own `--keep` line, which its menu and the shop both change. What a part really does and looks like is the game's business: for Jungle
//! drive that's `jungle/cars.rs` (numbers) and `jungle/garage.rs` (pictures, for the shop too), for
//! Plasma `plasma/looks.rs`. Plasma's are only looks: they never change how it plays or pays.
//!
//! An id that has been released never changes and never goes: people own it. New parts go at the end.

/// What it's for. A game has one of each on at a time; an engine and springs are just on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Car,
    Tyre,
    Paint,
    Engine,
    Springs,
    /// Plasma: the colour of the bolt, its trail and its sparks
    Glow,
    Portal,
    Sling,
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

const fn plasma(id: &'static str, name: &'static str, slot: Slot, n: u8, price: u64, about: &'static str) -> Part {
    Part { id, game: "plasma", name, slot, n, price, about }
}

pub const PARTS: [Part; 24] = [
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
    plasma("plasma-lime", "Lime", Slot::Glow, 1, 10, "Green as a glow-worm."),
    plasma("plasma-rose", "Rose", Slot::Glow, 2, 10, "Soft pink, just as fast."),
    plasma("plasma-ember", "Ember", Slot::Glow, 3, 25, "Straight from the fire."),
    plasma("plasma-gold", "Gold", Slot::Glow, 4, 40, "Sparks like a sparkler."),
    plasma("plasma-aurora", "Aurora", Slot::Glow, 5, 90, "Every colour of the northern lights."),
    plasma("plasma-donut", "Doughnut", Slot::Portal, 1, 45, "Pink icing, and straight through the middle."),
    plasma("plasma-stone", "Stone ring", Slot::Portal, 2, 70, "Very old. The signs light up."),
    plasma("plasma-hole", "Black hole", Slot::Portal, 3, 150, "Nothing gets out. It's fine."),
    plasma("plasma-wood", "Wooden fork", Slot::Sling, 1, 30, "A stick and a rubber band."),
    plasma("plasma-crystal", "Crystal", Slot::Sling, 2, 100, "Grown, not built."),
];

pub fn part(id: &str) -> Option<&'static Part> {
    PARTS.iter().find(|p| p.id == id)
}

/// Everything there is for a game.
pub fn of(game: &str) -> impl Iterator<Item = &'static Part> + '_ {
    PARTS.iter().filter(move |p| p.game == game)
}
