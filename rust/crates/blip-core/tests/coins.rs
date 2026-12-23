//! Coins, the shop and swaps (docs/coins.md).

use blip_core::pet::{Ev, Pet};
use serde_json::json;

fn grown_pet(name: &str) -> Pet {
    let dir = std::env::temp_dir().join(format!("blip-coins-{name}-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::remove_file(dir.join("state.json"));
    let mut p = Pet::load(dir.join("state.json"), 1000.0);
    p.set("stage", json!("adult"));
    p.set("age", json!(200000.0));
    for k in ["full", "happy", "energy", "hygiene", "health"] {
        p.set_stat(k, 80.0);
    }
    p
}

#[test]
fn buying_wearing_and_pills() {
    let mut p = grown_pet("buy");
    assert!(p.buy("pick1").is_err(), "no coins yet");
    p.add_coins(120);
    p.buy("pick1").unwrap();
    assert_eq!(p.pick(), 1);
    assert!(p.buy("pick1").is_err(), "already has it");
    p.buy("shades").unwrap();
    assert_eq!(p.wearing(), vec!["shades".to_string()], "a new thing is put on right away");
    p.buy("party").unwrap();
    assert_eq!(p.wearing(), vec!["party".to_string(), "shades".to_string()]);
    assert_eq!(p.coins(), 120 - 15 - 30 - 40);
    p.take_off("face");
    assert_eq!(p.wearing(), vec!["party".to_string()]);
    p.buy("energy").unwrap();
    p.set_stat("energy", 20.0);
    p.use_pill("energy").unwrap();
    assert_eq!(p.stat("energy"), 60.0);
    assert!(p.use_pill("energy").is_err(), "none left");
}

#[test]
fn swaps_are_one_for_one_wearables_only() {
    let mut p = grown_pet("swap");
    p.add_coins(500);
    p.buy("shades").unwrap();
    p.buy("pick2").unwrap_or(());
    assert!(!p.swap_item("pick1", "party"), "pickaxes can't be swapped");
    assert!(p.swap_item("shades", "party"));
    assert!(!p.owns("shades") && p.owns("party"));
    assert!(!p.swap_item("shades", "crown"), "can't give what it doesn't have");
}

#[test]
fn coins_come_only_while_cared_for_and_someone_is_there() {
    let mut p = grown_pet("earn");
    p.coins_due_now();
    p.earn_ok = false;
    p.step(1.0, true);
    assert!(!p.events.iter().any(|e| matches!(e, Ev::CoinFound)), "nobody at the PC: nothing");
    assert!(!p.paused_why.is_empty());
    p.earn_ok = true;
    p.set_stat("happy", 10.0);
    p.step(1.0, true);
    assert_eq!(p.paused_why, "bored");
    assert!(!p.events.iter().any(|e| matches!(e, Ev::CoinFound)));
    p.set_stat("happy", 80.0);
    p.step(1.0, true);
    assert_eq!(p.paused_why, "");
    assert!(p.events.iter().any(|e| matches!(e, Ev::CoinFound)), "cared for and someone there: a coin");
    assert!(!p.events.iter().any(|e| matches!(e, Ev::Dig { .. })), "no pickaxe, no digging");
}

#[test]
fn the_bag_survives_a_new_egg() {
    let mut p = grown_pet("egg");
    p.add_coins(50);
    p.buy("shades").unwrap();
    p.new_egg(2000.0);
    assert_eq!(p.coins(), 20);
    assert!(p.owns("shades"));
}

#[test]
fn game_coins_are_capped_each_hour() {
    use blip_core::coins::GAME_COINS_PER_HOUR as CAP;
    let mut p = grown_pet("game");
    let t = 7200.0 * 10.0;
    assert_eq!(p.game_coins_left(t), CAP);
    let mut paid = 0;
    for i in 0..60 {
        paid += p.game_coins(1 + i % 5, t); // baskets, bank shots, one from below...
    }
    assert_eq!(paid, CAP);
    assert_eq!(p.coins(), paid);
    assert_eq!(p.game_coins_left(t + 10.0), 0);
    assert_eq!(p.game_coins(5, t + 20.0), 0);
    assert_eq!(p.game_coins(5, t + 3600.0), 5, "a new hour pays again");
    assert_eq!(p.coins(), CAP + 5);
}

#[test]
fn the_hour_is_shared_by_all_games_and_the_last_coins_are_paid_in_part() {
    use blip_core::coins::GAME_COINS_PER_HOUR as CAP;
    let mut p = grown_pet("games");
    let t = 7200.0 * 10.0;
    p.game_coins(CAP - 2, t); // one game
    assert_eq!(p.game_coins(5, t + 60.0), 2, "another game, the same hour: only what's left");
}

#[test]
fn what_a_game_shows_is_what_blip_pays() {
    use blip_core::games::{coin_lines, coins_in, Purse};
    let mut p = grown_pet("purse");
    let mut t = 7200.0 * 10.0 + 1800.0;
    let mut purse = Purse::new(p.game_coins_left(t), Some(blip_core::coins::GAME_COINS_PER_HOUR), t);
    let mut shown = 0;
    for i in 0..400u64 {
        t += 17.3;
        let n = purse.take(1 + i % 6, t);
        shown += n;
        // the lines reach Blip a moment later, maybe in the next hour
        let paid: u64 = coin_lines(n).lines().map(|l| p.game_coins(coins_in(&serde_json::from_str(l).unwrap()), t + 0.4)).sum();
        assert_eq!(paid, n, "shot {i}");
    }
    assert_eq!(p.coins(), shown);
}

#[test]
fn every_game_has_its_own_best() {
    let mut p = grown_pet("best");
    assert!(p.game_best("hoops", 14) && !p.game_best("hoops", 9) && p.best("hoops") == 14);
    assert_eq!(p.best("plasma"), 0);
    assert!(p.game_best("plasma", 3) && p.best("plasma") == 3 && p.best("hoops") == 14);
}

#[test]
fn a_game_goes_on_where_it_was_left() {
    let mut p = grown_pet("keep");
    assert_eq!(p.game_kept("plasma"), "");
    p.game_keep("plasma", "7.2");
    p.game_keep("hoops", "x");
    assert_eq!(p.game_kept("plasma"), "7.2");
    // (nothing endless)
    p.game_keep("plasma", &"9".repeat(65));
    assert_eq!(p.game_kept("plasma"), "7.2");
}

/// A coin in Hoops, one in Plasma: the same hour, the same limit, never one more.
#[test]
fn games_in_turn_never_pay_more_than_the_hour_allows() {
    use blip_core::games::Purse;
    let mut p = grown_pet("turns");
    let (t, before) = (3600.0 * 1000.0 + 5.0, p.coins());
    let mut shown = 0;
    for round in 0..12 {
        let now = t + round as f64 * 60.0;

        // each time a game starts, Blip tells it what's left
        let mut purse = Purse::new(p.game_coins_left(now), Some(blip_core::coins::GAME_COINS_PER_HOUR), now);
        for shot in 0..3 {
            let n = purse.take(1 + (shot + round as u64) % 6, now);
            shown += n;
            assert_eq!(p.game_coins(n, now), n, "a coin it showed is a coin paid");
        }
    }
    assert_eq!((shown, p.coins() - before), (blip_core::coins::GAME_COINS_PER_HOUR, blip_core::coins::GAME_COINS_PER_HOUR));
}

// ------------------------------------------------ parts for games
use blip_core::{coins, parts};

fn saved(p: &Pet) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(&p.path).unwrap()).unwrap()
}

#[test]
fn parts_have_ids_of_their_own_and_fair_prices() {
    for (i, p) in parts::PARTS.iter().enumerate() {
        assert!(coins::item(p.id).is_none() && coins::FINDS.iter().all(|f| f.0 != p.id), "{} is something else already", p.id);
        assert!(parts::PARTS[..i].iter().all(|q| q.id != p.id && (q.game, q.slot, q.n) != (p.game, p.slot, p.n)), "{} is there twice", p.id);
        assert!(p.id.starts_with(p.game) && !p.id.contains([',', ' ']) && p.n > 0);
        assert!(blip_core::games::game(p.game).is_some() && !coins::tradeable(p.id));
        assert!((10..=400).contains(&p.price), "{}", p.id);
    }
}

/// These ids are in people's saves. Never change one, never take one away.
#[test]
fn released_ids_stay() {
    let ids: Vec<&str> = parts::PARTS.iter().map(|p| p.id).collect();
    let released = [
        "jungle-green", "jungle-blue", "jungle-zebra", "jungle-ladybird", "jungle-tiger", "jungle-macaw", "jungle-mud", "jungle-smooth",
        "jungle-balloon", "jungle-buggy", "jungle-bike", "jungle-truck", "jungle-springs", "jungle-engine",
    ];
    assert_eq!(ids[..released.len()], released);
}

#[test]
fn parts_are_bought_once_and_only_for_a_game_you_have() {
    let mut p = grown_pet("parts");
    p.add_coins(500);
    assert_eq!(p.buy("jungle-buggy"), Err("Get Jungle drive first".into()));
    assert_eq!((p.coins(), p.owned().len()), (500, 0), "and nothing was paid");
    p.buy("jungle").unwrap();
    p.buy("jungle-buggy").unwrap();
    p.buy("jungle-green").unwrap();
    assert_eq!(p.coins(), 500 - 15 - 80 - 10);
    assert!(p.buy("jungle-buggy").is_err() && p.buy("jungle-hovercraft").is_err());
    assert!(p.buy("jungle-truck").is_ok() && p.buy("jungle-engine").is_err(), "not enough left");
    assert_eq!(p.coins(), 95);
    assert_eq!(p.parts("jungle"), ["jungle-green", "jungle-buggy", "jungle-truck"]);
    assert!(p.parts("hoops").is_empty());
    assert!(!p.swap_item("jungle-buggy", "party"), "can't be swapped away");
}

/// A buddy's Blip reads 16 ids of what's owned. With every part bought, the hats still get there.
#[test]
fn buddies_see_hats_not_parts() {
    let mut p = grown_pet("shown");
    p.add_coins(5000);
    p.buy("jungle").unwrap();
    for part in &parts::PARTS {
        p.buy(part.id).unwrap();
    }
    p.buy("crown").unwrap();
    assert_eq!(p.owned().len(), 2 + parts::PARTS.len());
    assert_eq!(p.owned_shown(), ["jungle", "crown"]);
    // and a swap leaves the parts where they are
    assert!(p.swap_item("crown", "party"));
    assert_eq!(p.parts("jungle").len(), parts::PARTS.len());
}

/// A save from before there were parts, and one with things only a later Blip knows.
#[test]
fn older_and_newer_saves_lose_nothing() {
    let path = std::env::temp_dir().join(format!("blip-coins-old-{}.json", std::process::id()));
    let bag = json!({"coins": 700, "owned": ["shades", "hoops", "plasma", "jungle", "party", "from-the-future"], "head": "party", "pick": 2, "pills": {"energy": 1}, "plasma_keep": "7.2", "plasma_best": 9});
    std::fs::write(&path, json!({"stage": "adult", "age": 200000.0, "species": "bunny", "bag": bag}).to_string()).unwrap();
    let mut p = Pet::load(path.clone(), 1000.0);
    assert!(p.parts("jungle").is_empty());
    p.buy("jungle-tiger").unwrap();
    let s = saved(&p);
    assert_eq!(s["bag"]["owned"], json!(["shades", "hoops", "plasma", "jungle", "party", "from-the-future", "jungle-tiger"]), "added at the end, the rest as it was");
    for k in ["head", "pick", "pills", "plasma_keep", "plasma_best"] {
        assert_eq!(s["bag"][k], bag[k], "{k}");
    }
    assert_eq!(s["bag"]["coins"], json!(640));
    let _ = std::fs::remove_file(path);
}
