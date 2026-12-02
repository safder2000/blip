//! Headless test of the engine Blip uses (no window needed, e.g. on a Mac nobody is logged in to):
//! join by code, wait for a direct path, send a big reliable message (many fragments, acked) and a
//! burst of datagrams (like call audio), and report what arrived.
//!
//!   p2p-engine-test --code <team code> --id <pet id> [--secs 60]

use std::time::{Duration, Instant};

use blip_p2p::defaults;
use blip_p2p::engine::{Config, Engine, Ev};

fn main() {
    let v: Vec<String> = std::env::args().collect();
    let arg = |k: &str| v.iter().position(|a| a == k).and_then(|i| v.get(i + 1)).cloned().unwrap_or_default();
    let (code, id) = (arg("--code"), arg("--id"));
    let secs: u64 = arg("--secs").parse().unwrap_or(60);
    let t0 = Instant::now();
    let say = |s: String| println!("[{:6.1} s] {s}", t0.elapsed().as_secs_f64());
    let (eng, rx) = Engine::start(Config {
        code,
        pid: id.clone(),
        url: defaults::URL.into(),
        key: defaults::KEY.into(),
        stun: defaults::STUN.iter().map(|s| s.to_string()).collect(),
        no_lan: false,
    });
    let big: Vec<u8> = (0..40_000u32).map(|i| (i % 251) as u8).collect();
    let (mut sent_big, mut got_big, mut dg_got, mut dg_sent) = (None::<bool>, false, 0, 0);
    let mut peer: Option<String> = None;
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Ev::Log(s)) => say(s),
            Ok(Ev::State(s)) => say(format!("state: {s}")),
            Ok(Ev::Up { pid, kind, addr }) => {
                say(format!("UP {pid} via {kind} {addr}"));
                peer = Some(pid);
            }
            Ok(Ev::Down(pid)) => say(format!("DOWN {pid}")),
            Ok(Ev::Data(pid, d)) => {
                let ok = d == big;
                say(format!("got a {} byte message from {pid}: {}", d.len(), if ok { "intact" } else { "DIFFERENT" }));
                got_big |= ok;
            }
            Ok(Ev::Datagram(_, _)) => dg_got += 1,
            Err(_) => {}
        }
        if let (Some(p), None) = (&peer, sent_big) {
            let t = Instant::now();
            let ok = eng.send_wait(p, big.clone(), Duration::from_secs(10));
            say(format!("sent 40000 bytes ({} fragments): {} in {:.0} ms", 40_000usize.div_ceil(760), if ok { "acked" } else { "NOT acked" }, t.elapsed().as_secs_f64() * 1000.0));
            sent_big = Some(ok);
            // 3 s of "call audio": 50 packets a second
            let p = p.clone();
            for i in 0..150u32 {
                eng.datagram(&p, format!("audio frame {i:04} ................................................").into_bytes());
                dg_sent += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        if sent_big.is_some() && got_big && dg_got >= 140 && Instant::now() + Duration::from_secs(8) < end {
            // done both ways: linger a little so the other side finishes too
            std::thread::sleep(Duration::from_secs(8));
            break;
        }
    }
    let p = eng.peers();
    println!(
        "SUMMARY {}",
        serde_json::json!({"id": id, "path": p.first().map(|x| format!("{} {}", x.kind, x.addr)), "rtt_ms": p.first().map(|x| x.rtt_ms.round()),
            "big_sent_acked": sent_big, "big_received_intact": got_big, "datagrams_sent": dg_sent, "datagrams_received": dg_got})
    );
}
