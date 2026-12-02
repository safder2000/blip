//! Team codes: Blip makes them, people don't pick them (a picked name is a guessable key).
//!
//! 4 words from 256 + 6 digits = about 52 bits, e.g. `otter-maple-river-cloud-482913`.
//! With Argon2id at ~0.3 s per guess, trying them all is out of reach; online guessing at the
//! rendezvous is far slower still.

const WORDS: [&str; 256] = [
    "acorn", "alpine", "amber", "anchor", "apple", "april", "arrow", "aspen", "atlas", "autumn", "badge", "bamboo", "banjo", "basil", "beach", "beacon",
    "berry", "birch", "bison", "blaze", "bloom", "bonsai", "breeze", "brook", "bubble", "cactus", "camel", "candle", "canoe", "canyon", "cargo", "cedar",
    "cello", "chalk", "cherry", "chess", "cider", "cinder", "citrus", "clover", "cobalt", "cocoa", "comet", "coral", "cosmos", "cotton", "coyote", "crane",
    "crater", "cricket", "crystal", "cumin", "daisy", "delta", "denim", "desert", "dingo", "dolphin", "domino", "dragon", "drift", "dune", "eagle", "echo",
    "ember", "emerald", "falcon", "fennel", "fern", "fiddle", "fig", "fjord", "flame", "flint", "forest", "fossil", "fox", "frost", "galaxy", "garden",
    "garnet", "gecko", "geyser", "ginger", "glacier", "globe", "gnome", "goose", "granite", "grape", "gravel", "harbor", "hazel", "heron", "hickory", "honey",
    "horizon", "husky", "iceberg", "igloo", "indigo", "iris", "island", "ivory", "jade", "jaguar", "jasmine", "jelly", "jungle", "juniper", "kayak", "kelp",
    "kettle", "kiwi", "koala", "lagoon", "lantern", "lark", "lava", "lemon", "lilac", "lily", "lime", "linen", "lizard", "llama", "lotus", "lunar",
    "lynx", "magnet", "mango", "maple", "marble", "meadow", "melon", "meteor", "mint", "mocha", "moose", "mosaic", "moss", "mural", "nectar", "needle",
    "nickel", "nimbus", "noodle", "nutmeg", "oasis", "ocean", "olive", "onyx", "opal", "orbit", "orchid", "otter", "owl", "oyster", "paddle", "panda",
    "papaya", "parrot", "peach", "pebble", "pepper", "petal", "pine", "pixel", "planet", "plum", "polar", "pollen", "poppy", "prairie", "prism", "puffin",
    "pumpkin", "quartz", "quill", "rabbit", "radar", "raven", "reef", "ribbon", "river", "robin", "rocket", "rose", "ruby", "saffron", "sage", "salmon",
    "sand", "sapphire", "satin", "sequoia", "shadow", "shell", "sierra", "silver", "sketch", "sloth", "snow", "sonar", "sparrow", "spice", "spruce", "squid",
    "star", "stone", "storm", "summit", "sunset", "swan", "tango", "teal", "thistle", "thunder", "tiger", "timber", "toffee", "topaz", "tulip", "tundra",
    "turtle", "twig", "umber", "valley", "vanilla", "velvet", "violet", "volcano", "waffle", "walnut", "walrus", "willow", "winter", "wolf", "yarrow", "zebra",
    "zephyr", "zinc", "cloud", "harvest", "lichen", "marsh", "nova", "pecan", "quail", "rain", "sable", "tide", "violin", "wren", "yak", "yeti",
];

fn rand_u32() -> u32 {
    let mut b = [0u8; 4];
    getrandom::getrandom(&mut b).expect("system randomness");
    u32::from_le_bytes(b)
}

/// A fresh team code.
pub fn generate() -> String {
    let mut parts: Vec<String> = (0..4).map(|_| WORDS[(rand_u32() & 0xff) as usize].to_string()).collect();
    // rejection sampling keeps the digits uniform
    let n = loop {
        let v = rand_u32();
        if v < u32::MAX - u32::MAX % 1_000_000 {
            break v % 1_000_000;
        }
    };
    parts.push(format!("{n:06}"));
    parts.join("-")
}

/// Is this code strong enough to protect a team? Generated codes always are; a code typed by
/// hand needs at least 20 letters/digits.
pub fn strong(code: &str) -> bool {
    let norm = crate::crypto::normalize(code);
    let parts: Vec<&str> = code.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    let generated = parts.len() == 5 && parts[..4].iter().all(|w| WORDS.contains(&w.to_lowercase().as_str())) && parts[4].len() == 6 && parts[4].chars().all(|c| c.is_ascii_digit());
    generated || norm.len() >= 20
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_distinct_and_simple() {
        let mut v: Vec<&str> = WORDS.to_vec();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), WORDS.len(), "duplicate words");
        assert!(WORDS.iter().all(|w| w.len() <= 8 && w.chars().all(|c| c.is_ascii_lowercase())));
    }

    #[test]
    fn generated_codes_are_strong_short_ones_are_not() {
        let c = generate();
        assert!(strong(&c), "{c}");
        assert!(strong(&c.to_uppercase().replace('-', " ")));
        assert!(!strong("emilda"));
        assert!(!strong("otter-maple-1234"));
    }
}
