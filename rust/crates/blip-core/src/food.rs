//! What the pet eats (docs/care.md). Food is a real thing on the taskbar: it's dropped, thrown,
//! caught, kicked away. This is only the list and what each does; the app moves it around.

#[derive(Clone, Copy, Debug)]
pub struct Food {
    pub id: &'static str,
    pub name: &'static str,
    /// treats are mostly fun, and too many in a row give it a tummy ache
    pub treat: bool,
}

/// "meal" and "snack" keep their old names (the berry bowl and the cookie).
pub const FOODS: [Food; 10] = [
    Food { id: "meal", name: "Berries", treat: false },
    Food { id: "soup", name: "Soup", treat: false },
    Food { id: "fish", name: "Fish", treat: false },
    Food { id: "carrot", name: "Carrot", treat: false },
    Food { id: "pizza", name: "Pizza", treat: false },
    Food { id: "snack", name: "Cookie", treat: true },
    Food { id: "donut", name: "Donut", treat: true },
    Food { id: "melon", name: "Melon", treat: true },
    Food { id: "lolly", name: "Lolly", treat: true },
    Food { id: "cheese", name: "Cheese", treat: true },
];

pub fn food(id: &str) -> Option<&'static Food> {
    FOODS.iter().find(|f| f.id == id)
}

/// How this pet feels about a food. Every pet has one it loves and one it can't stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taste {
    Love,
    Fine,
    Yuck,
}

/// What its kind tends to love (about half of them do).
pub fn natural(species: &str) -> &'static str {
    match species {
        "kitty" => "fish",
        "bunny" => "carrot",
        "bear" => "meal",
        "pup" => "cheese",
        "chick" => "melon",
        "bot" => "donut",
        _ => "pizza",
    }
}

/// Food that can lie around at once.
pub const MAX_OUT: usize = 3;
/// This many treats in a short while (they wear off one an hour) is too many.
pub const TREATS_OK: f64 = 4.0;
