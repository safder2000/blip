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
        "plasma-lime", "plasma-rose", "plasma-ember", "plasma-gold", "plasma-aurora", "plasma-donut", "plasma-stone", "plasma-hole",
        "plasma-wood", "plasma-crystal",
    ];
    assert_eq!(ids[..released.len()], released);
    let ids: Vec<&str> = coins::ITEMS.iter().map(|i| i.id).collect();
    let released = [
        "pick1", "pick2", "pick3", "pick4", "shades", "specs", "party", "flower", "hardhat", "crown", "energy", "dream", "hoops", "plasma",
        "jungle", "basket", "beanie", "hearts", "phones", "monocle", "wizard", "propeller",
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
    for game in ["jungle", "plasma"] {
        p.buy(game).unwrap();
    }
    for part in &parts::PARTS {
        p.buy(part.id).unwrap();
    }
    p.buy("crown").unwrap();
    assert_eq!(p.owned().len(), 3 + parts::PARTS.len());
    assert_eq!(p.owned_shown(), ["crown", "jungle", "plasma"], "what can be swapped comes first");
    // and a swap leaves the parts where they are
    assert!(p.swap_item("crown", "party"));
    assert_eq!(p.parts("jungle").len() + p.parts("plasma").len(), parts::PARTS.len());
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

/// What v0.14.0 (the last one without parts and the newer things) had in its shop, with its prices.
const V014: [(&str, u64); 13] = [
    ("pick1", 15), ("pick2", 150), ("pick3", 450), ("pick4", 1200), ("shades", 30), ("specs", 50), ("party", 40), ("flower", 80), ("hardhat", 120),
    ("crown", 1500), ("energy", 20), ("dream", 15), ("hoops", 4),
];

/// A save as v0.14.0 wrote it.
fn old_save(name: &str, bag: &serde_json::Value) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("blip-coins-{name}-{}.json", std::process::id()));
    let st = json!({"stage": "adult", "age": 200000.0, "species": "cat", "palette": "gold", "name": "Mo", "asleep": false, "stats": {"full": 80.0, "happy": 80.0, "energy": 40.0, "hygiene": 80.0, "health": 100.0}, "bag": bag});
    std::fs::write(&path, st.to_string()).unwrap();
    path
}

#[test]
fn an_old_save_with_each_thing_and_with_everything_is_as_it_was() {
    let mut bags = vec![];
    for (id, _) in V014.iter().chain([("basket", 50)].iter()) {
        let slot = match *id {
            "shades" | "specs" => "face",
            _ => "head",
        };
        bags.push(match *id {
            "pick1" | "pick2" | "pick3" | "pick4" => json!({"coins": 33, "pick": id[4..].parse::<u8>().unwrap()}),
            "energy" | "dream" => json!({"coins": 33, "pills": {*id: 3}}),
            "hoops" | "basket" => json!({"coins": 33, "owned": [id], "hoops": 17}),
            _ => json!({"coins": 33, "owned": [id], slot: id, "ever_worn": [id]}),
        });
    }
    bags.push(json!({
        "coins": 4321, "pick": 4, "owned": ["party", "hoops", "crown", "shades", "basket", "specs", "flower", "hardhat"], "head": "crown", "face": "specs",
        "ever_worn": ["party", "crown", "shades", "specs"], "pills": {"energy": 2, "dream": 1}, "finds": {"cap": 4, "gem": 1}, "hoops": 31, "game_hour": 5, "game_hour_coins": 40,
    }));
    for (i, bag) in bags.iter().enumerate() {
        let path = old_save(&format!("v014-{i}"), bag);
        let mut p = Pet::load(path.clone(), 1000.0);
        let list = |k: &str| bag.get(k).and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_str().unwrap().to_string()).collect::<Vec<_>>()).unwrap_or_default();
        let one = |k: &str| bag.get(k).and_then(|v| v.as_str()).map(str::to_string);
        assert_eq!((p.coins(), p.owned()), (bag["coins"].as_u64().unwrap(), list("owned")), "{bag}");
        assert_eq!((p.worn("head"), p.worn("face"), p.pick() as u64), (one("head"), one("face"), bag.get("pick").and_then(|v| v.as_u64()).unwrap_or(0)));
        assert_eq!(p.wearing().len(), one("head").iter().chain(one("face").iter()).count());
        for id in ["energy", "dream"] {
            assert_eq!(p.pills(id), bag.get("pills").and_then(|b| b.get(id)).and_then(|v| v.as_u64()).unwrap_or(0));
        }
        // and what it had works: used, taken off, put on, and it all comes back the same
        if p.pills("energy") > 0 {
            p.use_pill("energy").unwrap();
        }
        for id in p.owned() {
            assert!(p.buy(&id).is_err(), "{id} is never sold twice");
            p.wear(&id);
        }
        p.save();
        let again = Pet::load(path.clone(), 1000.0);
        assert_eq!((again.coins(), again.owned(), again.wearing(), again.finds(), again.pick()), (p.coins(), list("owned"), p.wearing(), p.finds(), p.pick()));
        let _ = std::fs::remove_file(path);
    }
}

#[test]
fn everything_costs_its_price_once() {
    let mut p = grown_pet("prices");
    assert!(V014.iter().all(|(id, price)| coins::item(id).unwrap().price == *price), "the old prices are as they were");
    p.add_coins(100_000);
    let things: Vec<(&str, u64, bool)> = coins::ITEMS.iter().map(|i| (i.id, i.price, i.kind == coins::Kind::Pill)).chain(parts::PARTS.iter().map(|q| (q.id, q.price, false))).collect();
    for (id, price, again) in things {
        let before = p.coins();
        p.buy(id).unwrap();
        assert_eq!(p.coins(), before - price, "{id}");
        assert_eq!(p.buy(id).is_ok(), again, "{id}");
        assert_eq!(p.coins(), before - price * (1 + again as u64), "{id}");
    }
    assert_eq!(p.owned().len(), coins::ITEMS.len() - 6 + parts::PARTS.len(), "all but pickaxes and pills are in the list");
    // one coin short is not enough
    let mut p = grown_pet("short");
    p.add_coins(coins::item("wizard").unwrap().price - 1);
    assert!(p.buy("wizard").is_err() && p.owned().is_empty());
    p.add_coins(1);
    assert!(p.buy("wizard").is_ok() && p.coins() == 0);
}

#[test]
fn junk_in_the_file_does_no_harm() {
    let junk = [
        json!(null), json!([]), json!("bag"), json!(7),
        json!({"coins": "many", "owned": "crown", "head": 5, "pick": "best", "pills": [], "finds": 3, "offers": {}}),
        json!({"coins": -5, "owned": [1, null, {"a": 1}, "party", "party", ""], "head": "crown", "face": {}, "pick": 99, "pills": {"energy": -1}, "offers": [1, ["a"], ["a", "b", "party", "crown", "now"], [1, 2, 3, 4, 5]]}),
        json!({"coins": 12.0, "owned": {}, "ever_worn": "x"}),
    ];
    for (i, bag) in junk.iter().enumerate() {
        let path = old_save(&format!("junk-{i}"), bag);
        let mut p = Pet::load(path.clone(), 1000.0);
        let had = p.coins();
        assert_eq!(had, if i == 6 { 12 } else { 0 }, "{bag}");
        let _ = (p.owned_shown(), p.wearing(), p.finds(), p.pick(), p.parts("jungle"), p.promised("party", 5.0));
        p.add_coins(500);
        p.buy("beanie").unwrap();
        p.buy("energy").unwrap();
        assert_eq!((p.coins(), p.worn("head").as_deref()), (had + 445, Some("beanie")), "{bag}");
        assert_eq!(p.owns("party"), i == 5);
        let _ = std::fs::remove_file(path);
    }
}

/// What a buddy's Blip makes of our list: v0.14.0's own rule was to keep the first 16 ids it knows.
#[test]
fn hats_show_rightly_on_both_sides() {
    let mut p = grown_pet("both");
    p.add_coins(100_000);
    // hats last, so they'd be the ones to drop off
    for i in coins::ITEMS.iter().rev().filter(|i| !matches!(i.kind, coins::Kind::Pick(_) | coins::Kind::Pill)) {
        p.buy(i.id).unwrap();
    }
    for q in &parts::PARTS {
        p.buy(q.id).unwrap();
    }
    let sent = json!(p.owned_shown());
    let old: Vec<&str> = sent.as_array().unwrap().iter().filter_map(|v| v.as_str()).filter(|x| V014.iter().any(|v| v.0 == *x) || *x == "basket").take(16).collect();
    for hat in ["shades", "specs", "party", "flower", "hardhat", "crown"] {
        assert!(old.contains(&hat), "v0.14.0 sees the {hat}");
    }
    let new = coins::from_buddy(Some(&sent));
    assert_eq!(new, p.owned_shown(), "and a new one sees everything");
    // whatever comes, no more than there is, each once
    let odd = json!(["crown", "crown", 5, null, "from-the-future", "party"]);
    assert_eq!(coins::from_buddy(Some(&odd)), ["crown", "party"]);
    assert!(coins::from_buddy(Some(&json!("crown"))).is_empty() && coins::from_buddy(None).is_empty());
    // a Blip that doesn't say knows the first six wearables; this one knows them all
    assert!(coins::knows(coins::KNOWN_BEFORE, "crown") && !coins::knows(coins::KNOWN_BEFORE, "beanie") && !coins::knows(99, "hoops"));
    assert!(coins::knows(coins::known(), "propeller"));
}

/// How v0.14.0 answers an offer (its own rules, from its `office.rs`): it takes nothing it doesn't know.
fn old_takes(p: &mut Pet, give: &str, want: &str) -> bool {
    let known = |id: &str| coins::knows(coins::KNOWN_BEFORE, id);
    known(give) && known(want) && p.owns(want) && !p.owns(give) && p.swap_item(want, give)
}

#[test]
fn swaps_never_lose_or_double_anything() {
    let now = 1000.0;
    let pet = |name: &str, has: &[&str]| {
        let mut p = grown_pet(name);
        p.add_coins(9000);
        has.iter().for_each(|i| p.buy(i).unwrap());
        p
    };
    let (mut a, mut b) = (pet("swap-a", &["beanie", "party", "shades"]), pet("swap-b", &["crown", "flower"]));
    let all = |a: &Pet, b: &Pet| {
        let mut v = [a.owned(), b.owned()].concat();
        v.sort();
        v
    };
    let before = all(&a, &b);
    // to an old Blip only what it knows is offered, either way
    assert!(!a.offer("1", "b", coins::KNOWN_BEFORE, "beanie", "crown", now));
    assert!(!old_takes(&mut b, "beanie", "crown"), "and it would say no by itself");
    assert_eq!(all(&a, &b), before);
    assert!(a.offer("2", "b", coins::KNOWN_BEFORE, "party", "crown", now));
    // while that's open neither thing can go anywhere else
    assert!(!a.offer("3", "c", 99, "party", "flower", now) && !a.offer("4", "c", 99, "shades", "crown", now));
    assert!(!a.can_take("flower", "party", now) && !a.can_take("crown", "shades", now) && a.can_take("flower", "shades", now));
    assert!(old_takes(&mut b, "party", "crown"));
    // our Blip was closed and started again meanwhile; the answer still counts, once, and only from b
    let mut a = Pet::load(a.path.clone(), 1000.0);
    assert!(a.offer_answered("2", "c", true).is_none() && a.offer_answered("9", "b", true).is_none());
    assert_eq!(a.offer_answered("2", "b", true), Some(Ok(("party".into(), "crown".into()))));
    assert!(a.offer_answered("2", "b", true).is_none());
    assert_eq!(all(&a, &b), before);
    assert!(a.owns("crown") && b.owns("party") && a.worn("head").as_deref() == Some("crown"));
    // no: everything stays, and can be offered again
    assert!(a.offer("5", "b", 99, "beanie", "flower", now));
    assert_eq!(a.offer_answered("5", "b", false), Some(Err("flower".into())));
    assert_eq!(all(&a, &b), before);
    assert!(a.offer("6", "b", 99, "beanie", "flower", now) && a.promised("beanie", now + 300.0) && !a.promised("beanie", now + 400.0));
    // something that isn't bought twice while it's on its way
    let mut c = pet("swap-c", &["party"]);
    assert!(c.offer("7", "b", 99, "party", "flower", blip_core::now()));
    let coins = c.coins();
    assert!(c.buy("flower").is_err() && c.coins() == coins);
    // from a Blip newer than this one: unknown things are turned down
    assert!(!a.can_take("hat-of-2030", "crown", now) && !a.can_take("flower", "hat-of-2030", now));
}
