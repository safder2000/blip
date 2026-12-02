//! The P2P engine Blip runs (docs/p2p.md): one team room on the rendezvous, direct UDP paths to
//! each teammate (office network first, the birthday trick for hard NATs), reliable messages in
//! small sealed fragments, and unreliable datagrams for call audio.
//!
//! It runs on its own thread with its own tokio runtime. Blip talks to it through [`Engine`]
//! (any thread) and hears from it on a std channel of [`Ev`].

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::json;
use tokio::net::UdpSocket;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::crypto::{Opener, Refused, TeamKeys};
use crate::guard::{self, Bucket, Guard};
use crate::rendezvous::{Event, Rendezvous};
use crate::{is_private, local_ip, random_hex, stun};

const TAG: &[u8] = b"BLP2";
/// Biggest UDP packet we spend any work on.
const MAX_UDP: usize = 1400;
/// Raw bytes per fragment (sealed + base64 + JSON it stays under MAX_UDP).
const FRAG: usize = 760;
/// Biggest reliable message.
pub const MAX_MSG: usize = 96 * 1024;
const MAX_CAND: usize = 2048;
const RESEND: Duration = Duration::from_millis(700);
const TRIES: u32 = 6;
const KEEPALIVE: Duration = Duration::from_secs(10);
const PEER_TIMEOUT: Duration = Duration::from_secs(45);
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

#[derive(Clone, Debug)]
pub struct Config {
    pub code: String,
    /// this pet's id (Blip's node id)
    pub pid: String,
    pub url: String,
    pub key: String,
    pub stun: Vec<String>,
    /// test only: ignore office-network candidates
    pub no_lan: bool,
}

#[derive(Debug)]
pub enum Ev {
    /// starting | looking | error: ...
    State(String),
    /// a direct path to this teammate works (again)
    Up { pid: String, kind: &'static str, addr: String },
    Down(String),
    /// a reliable message
    Data(String, Vec<u8>),
    /// an unreliable datagram (call audio)
    Datagram(String, Vec<u8>),
    Log(String),
}

#[derive(Clone, Debug)]
pub struct PeerView {
    pub pid: String,
    pub kind: &'static str,
    pub addr: String,
    pub rtt_ms: f64,
}

enum Cmd {
    Send { pid: String, data: Vec<u8>, done: std::sync::mpsc::Sender<bool> },
    Dgram { pid: String, data: Vec<u8> },
    Stop,
}

pub struct Engine {
    cmd: UnboundedSender<Cmd>,
    keys: Arc<Mutex<Option<TeamKeys>>>,
    peers: Arc<Mutex<HashMap<String, PeerView>>>,
    state: Arc<Mutex<String>>,
}

impl Engine {
    pub fn start(cfg: Config) -> (Engine, std::sync::mpsc::Receiver<Ev>) {
        let (cmd, cmd_rx) = unbounded_channel();
        let (ev_tx, ev_rx) = std::sync::mpsc::channel();
        let keys = Arc::new(Mutex::new(None));
        let peers = Arc::new(Mutex::new(HashMap::new()));
        let state = Arc::new(Mutex::new("starting".to_string()));
        let e = Engine { cmd, keys: keys.clone(), peers: peers.clone(), state: state.clone() };
        std::thread::Builder::new()
            .name("blip-p2p".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                    Ok(rt) => rt,
                    Err(err) => {
                        let _ = ev_tx.send(Ev::State(format!("error: {err}")));
                        return;
                    }
                };
                rt.block_on(run(cfg, cmd_rx, Out { ev: ev_tx, state }, keys, peers));
            })
            .ok();
        (e, ev_rx)
    }

    /// Send reliably and wait (from a plain thread): true once the teammate acked it. False
    /// right away when there's no direct path, so the caller can use another way.
    pub fn send_wait(&self, pid: &str, data: Vec<u8>, timeout: Duration) -> bool {
        if data.len() > MAX_MSG || !self.has_path(pid) {
            return false;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        if self.cmd.send(Cmd::Send { pid: pid.to_string(), data, done: tx }).is_err() {
            return false;
        }
        rx.recv_timeout(timeout).unwrap_or(false)
    }

    /// Fire and forget (call audio).
    pub fn datagram(&self, pid: &str, data: Vec<u8>) {
        let _ = self.cmd.send(Cmd::Dgram { pid: pid.to_string(), data });
    }

    pub fn has_path(&self, pid: &str) -> bool {
        self.peers.lock().unwrap().contains_key(pid)
    }

    pub fn peers(&self) -> Vec<PeerView> {
        self.peers.lock().unwrap().values().cloned().collect()
    }

    pub fn state(&self) -> String {
        self.state.lock().unwrap().clone()
    }

    /// A key for one purpose, once the team keys are ready.
    pub fn subkey(&self, label: &str) -> Option<[u8; 32]> {
        self.keys.lock().unwrap().as_ref().map(|k| k.subkey(label))
    }

    pub fn stop(&self) {
        let _ = self.cmd.send(Cmd::Stop);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Out {
    ev: std::sync::mpsc::Sender<Ev>,
    state: Arc<Mutex<String>>,
}

impl Out {
    fn log(&self, s: String) {
        let _ = self.ev.send(Ev::Log(s));
    }
    fn state(&self, s: &str) {
        *self.state.lock().unwrap() = s.to_string();
        let _ = self.ev.send(Ev::State(s.to_string()));
    }
}

fn kind(a: &SocketAddr) -> &'static str {
    if is_private(a) {
        "lan"
    } else {
        "internet"
    }
}

struct Peer {
    cands: Vec<SocketAddr>,
    hard: bool,
    paths: HashMap<(usize, SocketAddr), f64>,
    chosen: Option<(usize, SocketAddr)>,
    last_rx: Instant,
    punch_from: Instant,
    up: bool,
    sprayed: usize,
}

struct Pending {
    pid: String,
    parts: Vec<Vec<u8>>,
    next_send: Instant,
    tries: u32,
    done: std::sync::mpsc::Sender<bool>,
}

struct Reasm {
    parts: Vec<Option<Vec<u8>>>,
    got: usize,
    at: Instant,
}

type Packet = (usize, SocketAddr, Vec<u8>);

fn spawn_reader(idx: usize, s: Arc<UdpSocket>, tx: UnboundedSender<Packet>) {
    tokio::spawn(async move {
        let mut buf = vec![0u8; 2048];
        loop {
            match s.recv_from(&mut buf).await {
                Ok((n, from)) => {
                    if tx.send((idx, from, buf[..n.min(buf.len())].to_vec())).is_err() {
                        return;
                    }
                }
                // Windows reports ICMP "port unreachable" as an error on the next read: keep going
                Err(_) => tokio::time::sleep(Duration::from_millis(5)).await,
            }
        }
    });
}

async fn run(cfg: Config, mut cmds: UnboundedReceiver<Cmd>, out: Out, keys_slot: Arc<Mutex<Option<TeamKeys>>>, views: Arc<Mutex<HashMap<String, PeerView>>>) {
    out.state("starting");
    let code = cfg.code.clone();
    let Ok(keys) = tokio::task::spawn_blocking(move || TeamKeys::derive(&code)).await else { return };
    *keys_slot.lock().unwrap() = Some(keys.clone());
    let mut opener = Opener::new(keys.clone());
    let me = cfg.pid.clone();

    // ---- sockets and addresses
    let main_sock = match UdpSocket::bind("0.0.0.0:0").await {
        Ok(s) => Arc::new(s),
        Err(e) => {
            out.state(&format!("error: {e}"));
            return;
        }
    };
    let port = main_sock.local_addr().map(|a| a.port()).unwrap_or(0);
    let mut mine: Vec<SocketAddr> = vec![];
    if !cfg.no_lan {
        if let Some(ip) = local_ip() {
            mine.push(SocketAddr::new(ip, port));
        }
    }
    let stun_list: Vec<&str> = cfg.stun.iter().map(|s| s.as_str()).collect();
    let p1 = stun::public_addr(&main_sock, &stun_list[..1.min(stun_list.len())]).await;
    let p2 = if stun_list.len() > 1 { stun::public_addr(&main_sock, &stun_list[1..]).await } else { None };
    let me_hard = matches!((p1, p2), (Some(x), Some(y)) if x.port() != y.port());
    if let Some(p) = p1.or(p2) {
        mine.push(p);
    }
    out.log(format!("p2p: my addresses {mine:?}{}", if me_hard { " (hard NAT)" } else { "" }));
    let (udp_tx, mut udp_rx) = unbounded_channel::<Packet>();
    let mut socks: Vec<Arc<UdpSocket>> = vec![main_sock.clone()];
    spawn_reader(0, main_sock.clone(), udp_tx.clone());

    let my_cands = json!({"pid": me, "hard": me_hard, "cands": mine.iter().map(|c| c.to_string()).collect::<Vec<_>>()});
    let cand_box = |k: &TeamKeys| json!({"from": me, "box": B64.encode(k.seal(b"cand", &my_cands))});

    // ---- limits (see guard.rs and docs/p2p.md "Abuse and limits")
    let mut budget = Bucket::new(1.0 / 3.0, 3.0);
    let mut rv_all = Bucket::new(30.0, 60.0);
    let mut rv_seen: HashSet<u64> = HashSet::new();
    let mut rv_guard: Guard<String> = Guard::new(guard::RENDEZVOUS);
    let mut udp_guard: Guard<SocketAddr> = Guard::new(guard::UDP);

    let mut rv: Option<Rendezvous> = None;
    let mut rv_events: Option<UnboundedReceiver<Event>> = None;
    let mut rejoin_at = Instant::now();
    let mut rejoin_delay = 2.0f64;
    let mut last_announce = Instant::now() - Duration::from_secs(60);

    let mut peers: HashMap<String, Peer> = HashMap::new();
    let mut pending: HashMap<String, Pending> = HashMap::new();
    let mut reasm: HashMap<(String, String), Reasm> = HashMap::new();
    let mut done_recent: VecDeque<(String, String)> = VecDeque::new();
    let mut tick = tokio::time::interval(Duration::from_millis(200));
    let mut tick_n: u64 = 0;
    out.state("looking");

    macro_rules! send_pkt {
        ($sock:expr, $v:expr, $to:expr) => {{
            let mut p = TAG.to_vec();
            p.extend_from_slice(&keys.seal(b"udp", &$v));
            let _ = $sock.send_to(&p, $to).await;
        }};
    }

    loop {
        tokio::select! {
            // ------------------------------------------------ the rendezvous
            ev = async { match rv_events.as_mut() { Some(r) => r.recv().await, None => std::future::pending().await } } => match ev {
                Some(Event::Joined) => {
                    rejoin_delay = 2.0;
                    if let Some(r) = &rv { if budget.take() { r.broadcast("cand", cand_box(&keys)); last_announce = Instant::now(); } }
                }
                Some(Event::Here(ids)) => {
                    if !ids.is_empty() { if let Some(r) = &rv { if budget.take() { r.broadcast("cand", cand_box(&keys)); last_announce = Instant::now(); } } }
                }
                Some(Event::Left(_)) => {}
                Some(Event::Got(ev, p)) if ev == "cand" => {
                    let bx = p["box"].as_str().unwrap_or("");
                    if bx.len() > MAX_CAND { continue }
                    let h = { use std::hash::{Hash, Hasher}; let mut s = std::collections::hash_map::DefaultHasher::new(); bx.hash(&mut s); s.finish() };
                    if !rv_seen.insert(h) { continue }
                    if rv_seen.len() > 4096 { rv_seen.clear(); }
                    if !rv_all.take() { continue }
                    let Ok(raw) = B64.decode(bx) else { continue };
                    let Ok(v) = opener.open(b"cand", &raw) else { continue };
                    let who: String = v["pid"].as_str().unwrap_or("").chars().take(64).collect();
                    if who.is_empty() || who == me || !rv_guard.allow(&who) { continue }
                    let mut cands: Vec<SocketAddr> = v["cands"].as_array().map(|x| x.iter().take(8).filter_map(|c| c.as_str()?.parse().ok()).collect()).unwrap_or_default();
                    if cfg.no_lan { cands.retain(|c| !is_private(c)); }
                    let hard = v["hard"].as_bool().unwrap_or(false);
                    let fresh = !peers.contains_key(&who);
                    let p = peers.entry(who.clone()).or_insert_with(|| Peer { cands: vec![], hard, paths: HashMap::new(), chosen: None, last_rx: Instant::now(), punch_from: Instant::now(), up: false, sprayed: 0 });
                    if p.cands != cands {
                        out.log(format!("p2p: candidates from {who}: {cands:?}{}", if hard { " (hard NAT)" } else { "" }));
                        p.cands = cands;
                        p.hard = hard;
                        p.paths.clear();
                        p.chosen = None;
                        p.sprayed = 0;
                        p.punch_from = Instant::now();
                        views.lock().unwrap().remove(&who);
                    }
                    if fresh { if let Some(r) = &rv { if budget.take() { r.broadcast("cand", cand_box(&keys)); last_announce = Instant::now(); } } }
                }
                Some(Event::Got(..)) => {}
                Some(Event::Closed(why)) => {
                    out.log(format!("p2p: rendezvous closed: {why}"));
                    rv = None;
                    rv_events = None;
                    rejoin_at = Instant::now() + Duration::from_secs_f64(rejoin_delay);
                    rejoin_delay = (rejoin_delay * 2.0).min(60.0);
                }
                None => {
                    rv = None;
                    rv_events = None;
                    rejoin_at = Instant::now() + Duration::from_secs_f64(rejoin_delay);
                }
            },
            // ------------------------------------------------ packets
            r = udp_rx.recv() => {
                let Some((idx, from, data)) = r else { continue };
                let trusted = peers.values().any(|p| p.paths.contains_key(&(idx, from)));
                if data.len() > MAX_UDP || (!trusted && !udp_guard.allow(&from)) { continue }
                let Some(body) = data.strip_prefix(TAG) else { if !trusted { udp_guard.bad(&from); } continue };
                let v = match opener.open(b"udp", body) {
                    Ok(v) => v,
                    Err(Refused::Forged) => { if !trusted && udp_guard.bad(&from) { out.log(format!("p2p: {from} sent forged packets: blocked 5 min")); } continue }
                    Err(Refused::Stale) => continue,
                };
                if v["to"] != me.as_str() { continue }
                let src: String = v["from"].as_str().unwrap_or("").chars().take(64).collect();
                let Some(p) = peers.get_mut(&src) else { continue };
                p.last_rx = Instant::now();
                let sock = socks[idx].clone();
                match v["t"].as_str().unwrap_or("") {
                    "punch" => send_pkt!(sock, json!({"t": "punch_ok", "from": me, "to": src, "sent": v["sent"]}), from),
                    "punch_ok" => {
                        let sent = v["sent"].as_f64().unwrap_or(0.0);
                        let rtt = (crate::crypto::now() - sent).max(0.0) * 1000.0;
                        let e = p.paths.entry((idx, from)).or_insert(rtt);
                        *e = *e * 0.7 + rtt * 0.3;
                        let best = p.paths.iter().min_by(|x, y| {
                            let sx = *x.1 - if is_private(&x.0 .1) { 5.0 } else { 0.0 };
                            let sy = *y.1 - if is_private(&y.0 .1) { 5.0 } else { 0.0 };
                            sx.partial_cmp(&sy).unwrap()
                        }).map(|(k, r)| (*k, *r));
                        if let Some((best, r)) = best {
                            if p.chosen != Some(best) {
                                p.chosen = Some(best);
                                out.log(format!("p2p: {src} via {} ({}), {r:.0} ms", best.1, kind(&best.1)));
                            }
                            views.lock().unwrap().insert(src.clone(), PeerView { pid: src.clone(), kind: kind(&best.1), addr: best.1.to_string(), rtt_ms: r });
                            if !p.up {
                                p.up = true;
                                let _ = out.ev.send(Ev::Up { pid: src.clone(), kind: kind(&best.1), addr: best.1.to_string() });
                            }
                        }
                    }
                    "frag" => {
                        let mid: String = v["m"].as_str().unwrap_or("").chars().take(32).collect();
                        let (i, c) = (v["i"].as_u64().unwrap_or(0) as usize, v["c"].as_u64().unwrap_or(0) as usize);
                        if mid.is_empty() || c == 0 || c > MAX_MSG.div_ceil(FRAG) || i >= c { continue }
                        let key = (src.clone(), mid.clone());
                        if done_recent.contains(&key) {
                            send_pkt!(sock, json!({"t": "ack", "from": me, "to": src, "m": mid}), from);
                            continue;
                        }
                        let Some(d) = v["d"].as_str().and_then(|d| B64.decode(d).ok()).filter(|d| d.len() <= FRAG) else { continue };
                        if reasm.len() >= 64 && !reasm.contains_key(&key) { continue }
                        let r = reasm.entry(key.clone()).or_insert_with(|| Reasm { parts: vec![None; c], got: 0, at: Instant::now() });
                        if r.parts.len() != c || r.parts[i].is_some() { continue }
                        r.parts[i] = Some(d);
                        r.got += 1;
                        r.at = Instant::now();
                        if r.got == c {
                            let r = reasm.remove(&key).unwrap();
                            let msg: Vec<u8> = r.parts.into_iter().flatten().flatten().collect();
                            done_recent.push_back(key);
                            while done_recent.len() > 512 { done_recent.pop_front(); }
                            send_pkt!(sock, json!({"t": "ack", "from": me, "to": src, "m": mid}), from);
                            let _ = out.ev.send(Ev::Data(src.clone(), msg));
                        }
                    }
                    "ack" => {
                        let mid = v["m"].as_str().unwrap_or("");
                        if pending.get(mid).map_or(false, |pd| pd.pid == src) {
                            let pd = pending.remove(mid).unwrap();
                            let _ = pd.done.send(true);
                        }
                    }
                    "dg" => {
                        if let Some(d) = v["d"].as_str().and_then(|d| B64.decode(d).ok()) {
                            let _ = out.ev.send(Ev::Datagram(src.clone(), d));
                        }
                    }
                    _ => {}
                }
            },
            // ------------------------------------------------ Blip asks
            c = cmds.recv() => match c {
                None | Some(Cmd::Stop) => break,
                Some(Cmd::Send { pid, data, done }) => {
                    let Some((idx, to)) = peers.get(&pid).and_then(|p| p.chosen) else { let _ = done.send(false); continue };
                    let mid = random_hex(16);
                    let parts: Vec<Vec<u8>> = data.chunks(FRAG).map(|c| c.to_vec()).collect();
                    let n = parts.len().max(1);
                    for (i, part) in parts.iter().enumerate() {
                        send_pkt!(socks[idx], json!({"t": "frag", "from": me, "to": pid, "m": mid, "i": i, "c": n, "d": B64.encode(part)}), to);
                    }
                    pending.insert(mid, Pending { pid, parts, next_send: Instant::now() + RESEND, tries: 1, done });
                }
                Some(Cmd::Dgram { pid, data }) => {
                    if data.len() > FRAG { continue }
                    if let Some((idx, to)) = peers.get(&pid).and_then(|p| p.chosen) {
                        send_pkt!(socks[idx], json!({"t": "dg", "from": me, "to": pid, "d": B64.encode(&data)}), to);
                    }
                }
            },
            // ------------------------------------------------ every 200 ms
            _ = tick.tick() => {
                tick_n += 1;
                let now = Instant::now();
                // (re)join the rendezvous
                if rv.is_none() && now >= rejoin_at {
                    match Rendezvous::join(&cfg.url, &cfg.key, &keys.room, &me).await {
                        Ok((r, e)) => { rv = Some(r); rv_events = Some(e); out.log("p2p: joined the team room".into()); out.state("looking"); }
                        Err(e) => {
                            out.state(&format!("error: {e}"));
                            rejoin_at = now + Duration::from_secs_f64(rejoin_delay);
                            rejoin_delay = (rejoin_delay * 2.0).min(60.0);
                        }
                    }
                }
                // nobody connected yet: say it again now and then (the budget caps it)
                let anyone_up = peers.values().any(|p| p.up);
                if !anyone_up && now.duration_since(last_announce) > Duration::from_secs(20) {
                    if let Some(r) = &rv { if budget.take() { r.broadcast("cand", cand_box(&keys)); } }
                    last_announce = now;
                }
                // resend what wasn't acked
                let mut failed = vec![];
                for (mid, pd) in pending.iter_mut() {
                    if now < pd.next_send { continue }
                    let path = peers.get(&pd.pid).and_then(|p| p.chosen);
                    if pd.tries >= TRIES || path.is_none() { failed.push(mid.clone()); continue }
                    let (idx, to) = path.unwrap();
                    let n = pd.parts.len().max(1);
                    for (i, part) in pd.parts.iter().enumerate() {
                        send_pkt!(socks[idx], json!({"t": "frag", "from": me, "to": pd.pid, "m": mid, "i": i, "c": n, "d": B64.encode(part)}), to);
                    }
                    pd.tries += 1;
                    pd.next_send = now + RESEND;
                }
                for mid in failed {
                    if let Some(pd) = pending.remove(&mid) { let _ = pd.done.send(false); }
                }
                reasm.retain(|_, r| now.duration_since(r.at) < Duration::from_secs(30));
                // punch, keep alive, notice when someone's gone
                let main = socks[0].clone();
                let mut need_sockets = false;
                for (pid, p) in peers.iter_mut() {
                    if p.up && now.duration_since(p.last_rx) > PEER_TIMEOUT {
                        p.up = false;
                        p.chosen = None;
                        p.paths.clear();
                        p.punch_from = now;
                        views.lock().unwrap().remove(pid);
                        out.log(format!("p2p: lost {pid}"));
                        let _ = out.ev.send(Ev::Down(pid.clone()));
                    }
                    let punching = now.duration_since(p.punch_from) < Duration::from_secs(8);
                    let keepalive = tick_n % (KEEPALIVE.as_millis() as u64 / 200) == 0;
                    if punching || keepalive || (p.chosen.is_none() && tick_n % 10 == 0) {
                        for c in &p.cands {
                            send_pkt!(main, json!({"t": "punch", "from": me, "to": pid, "sent": crate::crypto::now()}), c);
                        }
                    }
                    if keepalive {
                        if let Some((idx, to)) = p.chosen {
                            if idx != 0 { send_pkt!(socks[idx], json!({"t": "punch", "from": me, "to": pid, "sent": crate::crypto::now()}), to); }
                        }
                    }
                    // hard NAT on one side: the birthday trick
                    let spraying = p.chosen.is_none() && now.duration_since(p.punch_from) < Duration::from_secs(25);
                    let Some(their_pub) = p.cands.iter().find(|c| !is_private(c)).copied() else { continue };
                    if !spraying { continue }
                    match (me_hard, p.hard) {
                        (true, false) => {
                            if socks.len() == 1 { need_sockets = true; }
                            else if tick_n % 3 == 0 {
                                for s in socks.iter().skip(1) {
                                    send_pkt!(s, json!({"t": "punch", "from": me, "to": pid, "sent": crate::crypto::now()}), their_pub);
                                }
                            }
                        }
                        (false, true) => {
                            for _ in 0..60 {
                                let mut b = [0u8; 2];
                                let _ = getrandom::getrandom(&mut b);
                                let port = 1024 + (u16::from_le_bytes(b) % (65535 - 1024));
                                send_pkt!(main, json!({"t": "punch", "from": me, "to": pid, "sent": crate::crypto::now()}), SocketAddr::new(their_pub.ip(), port));
                                p.sprayed += 1;
                            }
                        }
                        _ => {}
                    }
                }
                if need_sockets {
                    out.log("p2p: my NAT is hard: opening 256 sockets for the birthday trick".into());
                    for i in 1..=256 {
                        if let Ok(s) = UdpSocket::bind("0.0.0.0:0").await {
                            let s = Arc::new(s);
                            spawn_reader(i, s.clone(), udp_tx.clone());
                            socks.push(s);
                        }
                    }
                }
                let n_up = peers.values().filter(|p| p.up).count();
                let cur = out.state.lock().unwrap().clone();
                let st = if n_up > 0 { format!("connected:{n_up}") } else if rv.is_none() && cur.starts_with("error") { cur.clone() } else { "looking".to_string() };
                if cur != st { out.state(&st); }
            }
        }
    }
    for (_, pd) in pending.drain() {
        let _ = pd.done.send(false);
    }
}
