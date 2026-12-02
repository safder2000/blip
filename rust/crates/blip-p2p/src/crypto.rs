//! Team keys from a team code, and sealed boxes (docs/p2p.md, "Team codes and keys").
//!
//! master = Argon2id(code, "blip-team-v2", 64 MiB, 3 passes)  - slow on purpose: guessing codes
//!          against a room id costs ~0.3 s and 64 MiB per guess, which also blunts GPUs.
//! seal   = HKDF-SHA256(master, "blip-p2p seal v1")           - XChaCha20-Poly1305 key
//! room   = HKDF-SHA256(master, "blip-p2p room v1")[..16]     - what the rendezvous sees
//!
//! Every box carries a time and a random id inside the encryption; [`Opener`] refuses boxes older
//! than [`MAX_AGE`] or seen before, so a recorded packet can't be played back later.

use std::collections::{HashSet, VecDeque};

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde_json::{json, Value};

pub const MAX_AGE: f64 = 60.0;
const SALT: &[u8] = b"blip-team-v2 salt";

/// Typing is forgiving: case, spaces, dashes and dots don't matter.
pub fn normalize(code: &str) -> String {
    code.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

#[derive(Clone)]
pub struct TeamKeys {
    master: [u8; 32],
    seal: [u8; 32],
    /// 32 hex chars; the only thing about the team the rendezvous ever sees
    pub room: String,
}

impl TeamKeys {
    /// Slow (Argon2id, ~0.3 s in a release build): call once per join, off the UI thread.
    pub fn derive(code: &str) -> TeamKeys {
        Self::derive_with(code, 64 * 1024, 3)
    }

    /// Smaller Argon2 cost, for tests only.
    pub fn derive_with(code: &str, mem_kib: u32, passes: u32) -> TeamKeys {
        let params = argon2::Params::new(mem_kib, passes, 1, Some(32)).expect("argon2 params");
        let a2 = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
        let mut master = [0u8; 32];
        a2.hash_password_into(normalize(code).as_bytes(), SALT, &mut master).expect("argon2");
        let hk = hkdf::Hkdf::<sha2::Sha256>::new(None, &master);
        let mut seal = [0u8; 32];
        hk.expand(b"blip-p2p seal v1", &mut seal).expect("hkdf");
        let mut room = [0u8; 16];
        hk.expand(b"blip-p2p room v1", &mut room).expect("hkdf");
        TeamKeys { master, seal, room: blip_proto::hex_of(&room) }
    }

    /// Another key for one purpose (e.g. "blip env v1" signs Blip's messages, "blip voice v1"
    /// seals call audio), so no key is ever used for two things.
    pub fn subkey(&self, label: &str) -> [u8; 32] {
        let hk = hkdf::Hkdf::<sha2::Sha256>::new(None, &self.master);
        let mut k = [0u8; 32];
        hk.expand(label.as_bytes(), &mut k).expect("hkdf");
        k
    }

    /// Encrypt + authenticate `v` for the team. `kind` is bound in (a candidate box can't be
    /// replayed as a UDP packet and the other way round). Adds `ts` and a random `n` inside.
    pub fn seal(&self, kind: &[u8], v: &Value) -> Vec<u8> {
        let mut v = v.clone();
        if let Some(o) = v.as_object_mut() {
            o.insert("ts".into(), json!(now()));
            o.insert("n".into(), json!(crate::random_hex(16)));
        }
        let mut nonce = [0u8; 24];
        getrandom::getrandom(&mut nonce).expect("system randomness");
        let c = XChaCha20Poly1305::new((&self.seal).into());
        let ct = c.encrypt(XNonce::from_slice(&nonce), Payload { msg: v.to_string().as_bytes(), aad: kind }).expect("encrypt");
        let mut out = nonce.to_vec();
        out.extend_from_slice(&ct);
        out
    }

    /// Decrypt only: None if it isn't for this team, was changed, or is the wrong kind.
    fn open_raw(&self, kind: &[u8], data: &[u8]) -> Option<Value> {
        if data.len() < 24 + 16 {
            return None;
        }
        let (nonce, ct) = data.split_at(24);
        let c = XChaCha20Poly1305::new((&self.seal).into());
        let pt = c.decrypt(XNonce::from_slice(nonce), Payload { msg: ct, aad: kind }).ok()?;
        serde_json::from_slice(&pt).ok()
    }
}

pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Why a box was refused (the caller counts `Forged` against the sender, the rest are harmless).
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// not for this team or tampered with
    Forged,
    /// sealed by a teammate, but too old or already seen (a replay)
    Stale,
}

/// Opens boxes and remembers recent ids (bounded) to refuse replays.
pub struct Opener {
    keys: TeamKeys,
    seen: HashSet<String>,
    order: VecDeque<String>,
}

impl Opener {
    pub fn new(keys: TeamKeys) -> Opener {
        Opener { keys, seen: HashSet::new(), order: VecDeque::new() }
    }

    pub fn keys(&self) -> &TeamKeys {
        &self.keys
    }

    pub fn open(&mut self, kind: &[u8], data: &[u8]) -> Result<Value, Refused> {
        let v = self.keys.open_raw(kind, data).ok_or(Refused::Forged)?;
        let ts = v["ts"].as_f64().unwrap_or(0.0);
        let n = v["n"].as_str().unwrap_or("").to_string();
        if (now() - ts).abs() > MAX_AGE || n.len() != 16 || self.seen.contains(&n) {
            return Err(Refused::Stale);
        }
        self.seen.insert(n.clone());
        self.order.push_back(n);
        while self.order.len() > 8192 {
            if let Some(old) = self.order.pop_front() {
                self.seen.remove(&old);
            }
        }
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(code: &str) -> TeamKeys {
        TeamKeys::derive_with(code, 256, 1)
    }

    #[test]
    fn same_code_same_room_any_typing() {
        assert_eq!(keys("Otter-Maple river 4821").room, keys("ottermapleriver4821").room);
        assert_ne!(keys("ottermapleriver4821").room, keys("ottermapleriver4822").room);
    }

    #[test]
    fn boxes_open_once_for_the_team_only() {
        let k = keys("otter-maple-river-4821");
        let b = k.seal(b"udp", &json!({"t": "punch"}));
        let mut o = Opener::new(k.clone());
        assert_eq!(o.open(b"udp", &b).unwrap()["t"], "punch");
        assert_eq!(o.open(b"udp", &b), Err(Refused::Stale)); // replay
        let b2 = k.seal(b"udp", &json!({"t": "punch"}));
        assert_eq!(o.open(b"cand", &b2), Err(Refused::Forged)); // wrong kind
        let mut other = Opener::new(keys("someone-else-entirely"));
        assert_eq!(other.open(b"udp", &b2), Err(Refused::Forged));
        let mut bad = b2.clone();
        let last = bad.len() - 1;
        bad[last] ^= 1;
        assert_eq!(o.open(b"udp", &bad), Err(Refused::Forged)); // tampered
    }
}
