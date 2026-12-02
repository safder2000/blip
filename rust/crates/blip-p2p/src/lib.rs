//! Teams without a server (docs/p2p.md), milestone 1.
//!
//! - [`stun`]: "what's my public address?" from a free public STUN server, over the same UDP
//!   socket the pets then talk on.
//! - [`rendezvous`]: Supabase Realtime (Phoenix channels over a WebSocket): presence says who's in
//!   the room, broadcast carries each pet's sealed connection candidates. Nothing readable goes there.
//! - Hole punching and the direct link live in the probe for now (`src/bin/p2p-probe.rs`).

pub mod code;
pub mod crypto;
pub mod engine;
pub mod guard;
pub mod rendezvous;
pub mod stun;

/// Where the rendezvous lives until the signed `servers.json` (docs/p2p.md) takes over.
/// The publishable key is public by design: the project has no tables, Realtime only.
pub mod defaults {
    pub const URL: &str = "https://vfjofhrzsovkwdqbnnun.supabase.co";
    pub const KEY: &str = "sb_publishable_vrIiA06KhLZrJZ30w9rltg_ruOxDvMC";
    pub const STUN: [&str; 2] = ["stun.cloudflare.com:3478", "stun.l.google.com:19302"];
}

use std::net::{IpAddr, SocketAddr};

/// The LAN address this PC would use to reach the internet (no packet is sent).
pub fn local_ip() -> Option<IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    Some(s.local_addr().ok()?.ip())
}

/// A private (office / home network) address: 10/8, 172.16/12, 192.168/16, link-local, loopback.
pub fn is_private(a: &SocketAddr) -> bool {
    match a.ip() {
        IpAddr::V4(v) => v.is_private() || v.is_link_local() || v.is_loopback(),
        IpAddr::V6(v) => v.is_loopback() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80,
    }
}

pub fn random_hex(n: usize) -> String {
    let mut b = vec![0u8; n.div_ceil(2)];
    getrandom::getrandom(&mut b).expect("system randomness");
    blip_proto::hex_of(&b)[..n].to_string()
}
