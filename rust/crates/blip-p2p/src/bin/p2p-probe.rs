//! docs/p2p.md, milestones 1-2: two pets with the same team code find each other through the
//! rendezvous, hole-punch a direct UDP path (office network first) and swap a sealed note.
//!
//!   p2p-probe --new-code
//!   p2p-probe --code otter-maple-river-cloud-482913 --name Asha [--note "hi"] [--no-lan] [--secs 40]
//!
//! Keys: Argon2id from the code (crypto.rs). Every UDP packet is "BLP2" + an XChaCha20-Poly1305
//! box with a time and id inside (replays refused). Senders are rate-limited and forgers get a
//! cooldown (guard.rs). The rendezvous gets a handful of messages per session. The last line
//! printed is a JSON summary.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use blip_p2p::crypto::{Opener, Refused, TeamKeys};
use blip_p2p::guard::{self, Bucket, Guard};
use blip_p2p::rendezvous::{Event, Rendezvous};
use blip_p2p::{code, is_private, local_ip, random_hex, stun};
use serde_json::{json, Value};
use tokio::net::UdpSocket;

const URL: &str = "https://vfjofhrzsovkwdqbnnun.supabase.co";
const KEY: &str = "sb_publishable_vrIiA06KhLZrJZ30w9rltg_ruOxDvMC";
const STUN: [&str; 2] = ["stun.cloudflare.com:3478", "stun.l.google.com:19302"];
const TAG: &[u8] = b"BLP2";
/// Biggest UDP packet we spend any work on (control packets are far smaller).
const MAX_UDP: usize = 1400;
/// Biggest rendezvous payload we look at.
const MAX_CAND: usize = 2048;
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

struct Args {
    code: String,
    name: String,
    note: String,
    no_lan: bool,
    secs: u64,
    attack: bool,
}

fn args() -> Args {
    let mut a = Args { code: String::new(), name: "pet".into(), note: String::new(), no_lan: false, secs: 40, attack: false };
    let v: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < v.len() {
        let next = v.get(i + 1).cloned().unwrap_or_default();
        match v[i].as_str() {
            "--code" => (a.code, i) = (next, i + 1),
            "--name" => (a.name, i) = (next, i + 1),
            "--note" => (a.note, i) = (next, i + 1),
            "--secs" => (a.secs, i) = (next.parse().unwrap_or(40), i + 1),
            "--no-lan" => a.no_lan = true,
            "--attack" => a.attack = true,
            "--new-code" => {
                println!("{}", code::generate());
                std::process::exit(0);
            }
            _ => {}
        }
        i += 1;
    }
    if a.note.is_empty() {
        a.note = format!("hello from {}", a.name);
    }
    a
}

fn t0() -> &'static Instant {
    static T: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    T.get_or_init(Instant::now)
}

fn ms() -> f64 {
    t0().elapsed().as_secs_f64() * 1000.0
}

macro_rules! say {
    ($($a:tt)*) => { println!("[{:6.0} ms] {}", ms(), format!($($a)*)) };
}

fn kind(a: &SocketAddr) -> &'static str {
    if is_private(a) {
        "office network"
    } else {
        "internet"
    }
}

fn packet(k: &TeamKeys, v: Value) -> Vec<u8> {
    let mut p = TAG.to_vec();
    p.extend_from_slice(&k.seal(b"udp", &v));
    p
}

#[tokio::main]
async fn main() {
    let a = args();
    t0();
    if !code::strong(&a.code) {
        eprintln!("That team code is too easy to guess. Make one with: p2p-probe --new-code");
        std::process::exit(2);
    }
    let code_text = a.code.clone();
    let keys = tokio::task::spawn_blocking(move || TeamKeys::derive(&code_text)).await.expect("keys");
    let pid = random_hex(12);
    say!("I am {} ({pid}); keys ready; room {}", a.name, keys.room);
    let mut opener = Opener::new(keys.clone());
    if a.attack {
        attack(&keys, &pid, a.secs).await;
        return;
    }

    // socket 0 is the main one; a pet behind a "hard" (symmetric) NAT opens more for the
    // birthday trick. Every socket's packets arrive on one channel as (socket, from, bytes).
    let main_sock = Arc::new(UdpSocket::bind("0.0.0.0:0").await.expect("udp socket"));
    let port = main_sock.local_addr().unwrap().port();
    let mut mine: Vec<SocketAddr> = vec![];
    if !a.no_lan {
        if let Some(ip) = local_ip() {
            mine.push(SocketAddr::new(ip, port));
        }
    }
    // the same socket asked by two STUN servers: a different public port each time = hard NAT
    let p1 = stun::public_addr(&main_sock, &STUN[..1]).await;
    let p2 = stun::public_addr(&main_sock, &STUN[1..]).await;
    let me_hard = matches!((p1, p2), (Some(x), Some(y)) if x.port() != y.port());
    match p1.or(p2) {
        Some(p) => {
            say!("public address (STUN): {p}{}", if me_hard { "  - my NAT is HARD (a new port per destination)" } else { "" });
            mine.push(p);
        }
        None => say!("STUN gave no answer: only the office-network address"),
    }
    let (udp_tx, mut udp_rx) = tokio::sync::mpsc::unbounded_channel::<(usize, SocketAddr, Vec<u8>)>();
    let reader = |idx: usize, s: Arc<UdpSocket>, tx: tokio::sync::mpsc::UnboundedSender<(usize, SocketAddr, Vec<u8>)>| {
        tokio::spawn(async move {
            let mut buf = vec![0u8; 2048];
            while let Ok((n, from)) = s.recv_from(&mut buf).await {
                if tx.send((idx, from, buf[..n.min(buf.len())].to_vec())).is_err() {
                    return;
                }
            }
        });
    };
    let mut socks: Vec<Arc<UdpSocket>> = vec![main_sock.clone()];
    reader(0, main_sock.clone(), udp_tx.clone());

    let (rv, mut events) = match Rendezvous::join(URL, KEY, &keys.room, &pid).await {
        Ok(x) => x,
        Err(e) => {
            say!("{e}");
            std::process::exit(1);
        }
    };
    let my_cands = json!({"pid": pid, "name": a.name, "hard": me_hard, "cands": mine.iter().map(|c| c.to_string()).collect::<Vec<_>>()});
    // what we send the rendezvous is capped: at most one candidate message per 3 s (burst 3)
    let mut budget = Bucket::new(1.0 / 3.0, 3.0);
    let mut rv_sent = 0u32;
    let announce = |budget: &mut Bucket, rv_sent: &mut u32| {
        if budget.take() {
            rv.broadcast("cand", json!({"from": pid, "box": B64.encode(keys.seal(b"cand", &my_cands))}));
            *rv_sent += 1;
        }
    };
    // Who sent a rendezvous message is only known once its box opens (the outer "from" can be
    // faked), so before the crypto there is just a global cap and a dedupe of identical boxes;
    // per-pet limits use the id from inside the box.
    let mut rv_all = Bucket::new(30.0, 60.0);
    let mut rv_seen: HashSet<u64> = HashSet::new();
    let mut rv_guard: Guard<String> = Guard::new(guard::RENDEZVOUS);
    let mut rv_dropped = 0u64;
    // UDP: per source address. A path that already proved itself is never blocked by forged
    // packets (someone faking a teammate's address can't get the teammate cut off).
    let mut udp_guard: Guard<SocketAddr> = Guard::new(guard::UDP);
    let (mut forged, mut stale) = (0u64, 0u64);

    // pid -> (name, candidates, their NAT is hard)
    let mut theirs: HashMap<String, (String, Vec<SocketAddr>, bool)> = HashMap::new();
    // a working path = (our socket, their address) -> round trip ms
    let mut paths: HashMap<(usize, SocketAddr), f64> = HashMap::new();
    let mut chosen: Option<(usize, SocketAddr)> = None;
    let (mut t_found, mut t_direct) = (None::<f64>, None::<f64>);
    let (mut note_ok, mut got_notes) = (false, vec![]);
    let mut seen_notes: HashSet<String> = HashSet::new();
    let note_id = random_hex(8);
    let mut punch_from = Instant::now();
    let mut tick = tokio::time::interval(Duration::from_millis(200));
    let mut last_announce = Instant::now();
    let end = Instant::now() + Duration::from_secs(a.secs);
    let mut sprayed: HashSet<u16> = HashSet::new();
    let mut said_both_hard = false;

    while Instant::now() < end {
        tokio::select! {
            ev = events.recv() => match ev {
                Some(Event::Joined) => { say!("rendezvous: joined the room"); announce(&mut budget, &mut rv_sent); last_announce = Instant::now(); }
                Some(Event::Here(ids)) => {
                    say!("rendezvous: here now {ids:?}");
                    if !ids.is_empty() { announce(&mut budget, &mut rv_sent); last_announce = Instant::now(); }
                }
                Some(Event::Left(ids)) => say!("rendezvous: left {ids:?}"),
                Some(Event::Got(ev, p)) if ev == "cand" => {
                    let bx = p["box"].as_str().unwrap_or("");
                    if bx.len() > MAX_CAND { rv_dropped += 1; continue }
                    let h = { use std::hash::{Hash, Hasher}; let mut s = std::collections::hash_map::DefaultHasher::new(); bx.hash(&mut s); s.finish() };
                    if !rv_seen.insert(h) { stale += 1; continue } // the same box again: a replay
                    if rv_seen.len() > 4096 { rv_seen.clear(); }
                    if !rv_all.take() { rv_dropped += 1; continue }
                    let Ok(raw) = B64.decode(bx) else { forged += 1; continue };
                    let v = match opener.open(b"cand", &raw) {
                        Ok(v) => v,
                        Err(Refused::Forged) => { forged += 1; continue }
                        Err(Refused::Stale) => { stale += 1; continue }
                    };
                    let who: String = v["pid"].as_str().unwrap_or("").chars().take(32).collect();
                    if who.is_empty() || who == pid || !rv_guard.allow(&who) { continue }
                    let mut cands: Vec<SocketAddr> = v["cands"].as_array().map(|x| x.iter().take(8).filter_map(|c| c.as_str()?.parse().ok()).collect()).unwrap_or_default();
                    if a.no_lan { cands.retain(|c| !is_private(c)); }
                    let name: String = v["name"].as_str().unwrap_or("?").chars().take(40).collect();
                    let hard = v["hard"].as_bool().unwrap_or(false);
                    if theirs.get(&who).map(|t| &t.1) != Some(&cands) {
                        say!("candidates from {name}: {cands:?}{}", if hard { " (their NAT is hard)" } else { "" });
                        if t_found.is_none() { t_found = Some(ms()); }
                        let fresh = !theirs.contains_key(&who);
                        theirs.insert(who, (name, cands, hard));
                        punch_from = Instant::now();
                        if fresh { announce(&mut budget, &mut rv_sent); }
                    }
                }
                Some(Event::Got(..)) => {}
                Some(Event::Closed(why)) => say!("rendezvous closed: {why}"),
                None => {}
            },
            r = udp_rx.recv() => {
                let Some((idx, from, data)) = r else { continue };
                let sock = socks[idx].clone();
                // cheap checks first: size, rate per address, tag; only then the crypto
                let trusted = paths.contains_key(&(idx, from));
                if data.len() > MAX_UDP || (!trusted && !udp_guard.allow(&from)) { continue }
                let Some(body) = data.strip_prefix(TAG) else { if !trusted { udp_guard.bad(&from); } continue };
                let v = match opener.open(b"udp", body) {
                    Ok(v) => v,
                    Err(Refused::Forged) => { forged += 1; if !trusted && udp_guard.bad(&from) { say!("{from} sent forged packets: blocked for 5 min"); } continue }
                    Err(Refused::Stale) => { stale += 1; continue }
                };
                if v["to"] != pid.as_str() { continue }
                match v["t"].as_str().unwrap_or("") {
                    "punch" => {
                        let _ = sock.send_to(&packet(&keys, json!({"t": "punch_ok", "from": pid, "to": v["from"], "sent": v["sent"]})), from).await;
                    }
                    "punch_ok" => {
                        let rtt = ms() - v["sent"].as_f64().unwrap_or(0.0);
                        let key = (idx, from);
                        let first = !paths.contains_key(&key);
                        let e = paths.entry(key).or_insert(rtt);
                        *e = *e * 0.7 + rtt * 0.3;
                        if first {
                            say!("direct path works: {from} via my socket {idx} ({}), {rtt:.1} ms round trip", kind(&from));
                            if t_direct.is_none() { t_direct = Some(ms()); }
                        }
                        let best = paths.iter().min_by(|x, y| {
                            let sx = *x.1 - if is_private(&x.0 .1) { 5.0 } else { 0.0 };
                            let sy = *y.1 - if is_private(&y.0 .1) { 5.0 } else { 0.0 };
                            sx.partial_cmp(&sy).unwrap()
                        }).map(|(k, _)| *k);
                        if best != chosen {
                            chosen = best;
                            if let Some((i, c)) = chosen { say!("using {c} via my socket {i} ({})", kind(&c)); }
                        }
                    }
                    "note" => {
                        let id: String = v["id"].as_str().unwrap_or("").chars().take(32).collect();
                        let _ = sock.send_to(&packet(&keys, json!({"t": "note_ok", "from": pid, "to": v["from"], "id": id})), from).await;
                        if seen_notes.insert(id) {
                            let text: String = v["text"].as_str().unwrap_or("").chars().take(2000).collect();
                            say!("NOTE received over {from}: {text:?}");
                            got_notes.push(text);
                        }
                    }
                    "note_ok" if v["id"] == note_id.as_str() && !note_ok => {
                        note_ok = true;
                        say!("my note was delivered");
                    }
                    _ => {}
                }
            },
            _ = tick.tick() => {
                let punching = punch_from.elapsed() < Duration::from_secs(8);
                let tick_n = (ms() / 200.0) as u64;
                let main = socks[0].clone();
                if punching || tick_n % 10 == 0 {
                    for (who, (_, cands, _)) in &theirs {
                        for c in cands {
                            let _ = main.send_to(&packet(&keys, json!({"t": "punch", "from": pid, "to": who, "sent": ms()})), c).await;
                        }
                    }
                }
                // a hard NAT on one side: the birthday trick (docs/p2p.md, "Connecting")
                let spraying = chosen.is_none() && punch_from.elapsed() < Duration::from_secs(25);
                for (who, (name, cands, they_hard)) in &theirs {
                    let Some(their_pub) = cands.iter().find(|c| !is_private(c)).copied() else { continue };
                    if !spraying { break }
                    match (me_hard, *they_hard) {
                        (true, false) => {
                            // many sockets -> many random mappings on my router, all aimed at them
                            if socks.len() == 1 {
                                say!("{name} is easy, I'm hard: opening 256 sockets towards them");
                                for i in 1..=256 {
                                    if let Ok(s) = UdpSocket::bind("0.0.0.0:0").await {
                                        let s = Arc::new(s);
                                        reader(i, s.clone(), udp_tx.clone());
                                        socks.push(s);
                                    }
                                }
                            }
                            if tick_n % 3 == 0 {
                                for s in socks.iter().skip(1) {
                                    let _ = s.send_to(&packet(&keys, json!({"t": "punch", "from": pid, "to": who, "sent": ms()})), their_pub).await;
                                }
                            }
                        }
                        (false, true) => {
                            // their router hands out random ports: spray ours at many of them
                            if sprayed.is_empty() { say!("{name} is hard, I'm easy: spraying random ports on {}", their_pub.ip()); }
                            for _ in 0..60 {
                                let mut b = [0u8; 2];
                                let _ = getrandom::getrandom(&mut b);
                                let port = 1024 + (u16::from_le_bytes(b) % (65535 - 1024));
                                sprayed.insert(port);
                                let to = SocketAddr::new(their_pub.ip(), port);
                                let _ = main.send_to(&packet(&keys, json!({"t": "punch", "from": pid, "to": who, "sent": ms()})), to).await;
                            }
                        }
                        (true, true) if !said_both_hard => {
                            said_both_hard = true;
                            say!("both sides are behind hard NATs: this pair needs a relay");
                        }
                        _ => {}
                    }
                }
                if let (Some((i, c)), false) = (chosen, note_ok) {
                    if tick_n % 5 == 0 {
                        for who in theirs.keys() {
                            let _ = socks[i].send_to(&packet(&keys, json!({"t": "note", "from": pid, "to": who, "id": note_id, "text": a.note})), c).await;
                        }
                    }
                }
                // nobody answered yet: say it again now and then (the budget caps it)
                if chosen.is_none() && last_announce.elapsed() > Duration::from_secs(15) {
                    announce(&mut budget, &mut rv_sent);
                    last_announce = Instant::now();
                }
            }
        }
    }
    let rtt = chosen.and_then(|c| paths.get(&c).copied());
    let summary = json!({
        "name": a.name,
        "my_nat": if me_hard { "hard" } else { "easy" },
        "connected": chosen.is_some(),
        "path": chosen.map(|(i, c)| format!("{c} via socket {i}")),
        "path_kind": chosen.map(|(_, c)| kind(&c)),
        "rtt_ms": rtt.map(|r| (r * 10.0).round() / 10.0),
        "found_peer_ms": t_found.map(|t| t.round()),
        "direct_ms": t_direct.map(|t| t.round()),
        "note_delivered": note_ok,
        "notes_received": got_notes,
        "ports_sprayed": sprayed.len(),
        "sockets_opened": socks.len(),
        "rendezvous_messages_sent": rv_sent,
        "refused_forged": forged,
        "refused_replays": stale,
        "dropped_by_limits": udp_guard.dropped + rv_guard.dropped + rv_dropped,
    });
    println!("SUMMARY {summary}");
}

/// Test only: someone who learned the room id (say, the rendezvous operator) but not the code.
/// Floods forged candidate boxes and replays the genuine ones it sees. The pets must shrug it off.
async fn attack(keys: &TeamKeys, pid: &str, secs: u64) {
    let wrong = TeamKeys::derive_with("not-the-team-code-at-all", 256, 1);
    let (rv, mut events) = Rendezvous::join(URL, KEY, &keys.room, pid).await.expect("join");
    let end = Instant::now() + Duration::from_secs(secs);
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    let (mut forged, mut replayed) = (0, 0);
    let mut captured: Vec<Value> = vec![];
    let mut victims: Vec<String> = vec![];
    while Instant::now() < end {
        tokio::select! {
            ev = events.recv() => match ev {
                Some(Event::Got(e, p)) if e == "cand" && captured.len() < 5 => { say!("attacker captured a sealed candidate box (can't read it)"); captured.push(p); }
                Some(Event::Here(ids)) => victims.extend(ids),
                _ => {}
            },
            _ = tick.tick() => {
                let junk = json!({"pid": pid, "name": "evil", "cands": ["6.6.6.6:666"]});
                rv.broadcast("cand", json!({"from": pid, "box": B64.encode(wrong.seal(b"cand", &junk))}));
                forged += 1;
                // pretend to be a real pet (its presence id is visible), hoping to get it blocked
                for v in &victims {
                    rv.broadcast("cand", json!({"from": v, "box": B64.encode(wrong.seal(b"cand", &junk))}));
                    forged += 1;
                }
                for p in &captured {
                    rv.broadcast("cand", p.clone());
                    replayed += 1;
                }
            }
        }
    }
    println!("SUMMARY {}", json!({"attacker": true, "forged_sent": forged, "replays_sent": replayed}));
}
