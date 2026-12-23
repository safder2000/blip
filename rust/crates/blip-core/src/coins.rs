//! Coins, the shop's items and the finds shelf (see `docs/coins.md`). Kept small and calm on
//! purpose: a handful of items, slow earning, nothing that asks for attention.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// pickaxe tier 1..=4 (a better one replaces the old one)
    Pick(u8),
    Head,
    Face,
    /// used up when used
    Pill,
    /// a little game, downloaded only by people who get it
    Game,
    /// something for the taskbar (the basket)
    Thing,
}

#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    pub price: u64,
    pub about: &'static str,
}

/// An id that has been released never changes and never goes: people own it. New items go at the end
/// (`knows` counts on that).
pub const ITEMS: [Item; 22] = [
    Item { id: "pick1", name: "Wooden pickaxe", kind: Kind::Pick(1), price: 15, about: "Digs up 2 coins now and then." },
    Item { id: "pick2", name: "Stone pickaxe", kind: Kind::Pick(2), price: 150, about: "Digs up 3 coins a time." },
    Item { id: "pick3", name: "Gold pickaxe", kind: Kind::Pick(3), price: 450, about: "Digs up 5 coins a time." },
    Item { id: "pick4", name: "Diamond pickaxe", kind: Kind::Pick(4), price: 1200, about: "Digs up 8 coins a time." },
    Item { id: "shades", name: "Sunglasses", kind: Kind::Face, price: 30, about: "Too cool." },
    Item { id: "specs", name: "Round glasses", kind: Kind::Face, price: 50, about: "Very studious." },
    Item { id: "party", name: "Party hat", kind: Kind::Head, price: 40, about: "Every day is a party." },
    Item { id: "flower", name: "Flower", kind: Kind::Head, price: 80, about: "A little flower to wear." },
    Item { id: "hardhat", name: "Hard hat", kind: Kind::Head, price: 120, about: "Safety first while digging." },
    Item { id: "crown", name: "Crown", kind: Kind::Head, price: 1500, about: "For the very dedicated." },
    Item { id: "energy", name: "Energy pill", kind: Kind::Pill, price: 20, about: "+40 Energy right away." },
    Item { id: "dream", name: "Sleep pill", kind: Kind::Pill, price: 15, about: "Use while it sleeps: this nap recovers 3x faster." },
    Item { id: "hoops", name: "Hoops", kind: Kind::Game, price: 4, about: "Sling your pet at a hoop." },
    Item { id: "plasma", name: "Plasma", kind: Kind::Game, price: 10, about: "Charge up. Fire your pet into the portal." },
    Item { id: "jungle", name: "Jungle drive", kind: Kind::Game, price: 15, about: "A jeep, a jungle, and no end to it." },
    Item { id: "basket", name: "Basket", kind: Kind::Thing, price: 50, about: "A cosy basket to put your pet away in." },
    Item { id: "beanie", name: "Woolly hat", kind: Kind::Head, price: 35, about: "Knitted, with a bobble." },
    Item { id: "hearts", name: "Heart glasses", kind: Kind::Face, price: 45, about: "Sees the best in everyone." },
    Item { id: "phones", name: "Headphones", kind: Kind::Head, price: 90, about: "Hums along to something." },
    Item { id: "monocle", name: "Monocle", kind: Kind::Face, price: 140, about: "Very distinguished." },
    Item { id: "wizard", name: "Wizard hat", kind: Kind::Head, price: 260, about: "Stars and all." },
    Item { id: "propeller", name: "Propeller cap", kind: Kind::Head, price: 600, about: "It really spins." },
];

/// Coins the games can give in an hour at most, all of them together (what a shot pays: games.rs).
pub const GAME_COINS_PER_HOUR: u64 = 40;

/// Curios that sometimes turn up while digging: (id, name). The gem is also worth GEM_COINS.
pub const FINDS: [(&str, &str); 5] = [("cap", "Bottle cap"), ("key", "Old key"), ("shell", "Snail shell"), ("fossil", "Fossil"), ("gem", "Gem")];
pub const GEM_COINS: u64 = 25;

pub const PICK_NAMES: [&str; 5] = ["No pickaxe", "Wooden", "Stone", "Gold", "Diamond"];

/// Coins a dig gives with pickaxe `tier`.
pub fn dig_yield(tier: u8) -> u64 {
    match tier {
        1 => 2,
        2 => 3,
        3 => 5,
        4 => 8,
        _ => 0,
    }
}

// how often, in seconds of awake, cared-for, someone-is-there time
pub const FIND_EVERY: (f64, f64) = (25.0 * 60.0, 35.0 * 60.0);
pub const DIG_EVERY: (f64, f64) = (20.0 * 60.0, 30.0 * 60.0);
pub const FIND_CHANCE: f64 = 0.03;
/// stats needed for coins to come
pub const CARED: f64 = 35.0;

pub fn item(id: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|i| i.id == id)
}

pub fn find_name(id: &str) -> &'static str {
    FINDS.iter().find(|f| f.0 == id).map(|f| f.1).unwrap_or("Something")
}

/// Can this item be swapped with a buddy? Only wearables: pickaxes, pills and finds show effort.
pub fn tradeable(id: &str) -> bool {
    matches!(item(id).map(|i| i.kind), Some(Kind::Head | Kind::Face))
}

/// How many wearables a Blip from before it said so knows: the first six.
pub const KNOWN_BEFORE: usize = 6;

/// How many wearables this Blip knows. It tells its buddies.
pub fn known() -> usize {
    ITEMS.iter().filter(|i| tradeable(i.id)).count()
}

/// Does a Blip that knows `n` wearables know this one? Offering it something it doesn't know would
/// only be turned down.
pub fn knows(n: usize, id: &str) -> bool {
    ITEMS.iter().filter(|i| tradeable(i.id)).take(n).any(|i| i.id == id)
}

/// A buddy's list of things as it came over the network: only what this Blip knows, each once.
pub fn from_buddy(ids: Option<&serde_json::Value>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for id in ids.and_then(serde_json::Value::as_array).into_iter().flatten().take(200).filter_map(serde_json::Value::as_str) {
        if item(id).is_some() && !out.iter().any(|o| o == id) {
            out.push(id.to_string());
        }
    }
    out
}
