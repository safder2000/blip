//! Rate limits and cooldowns, kept on each pet so the rendezvous stays dumb and light.
//!
//! A [`Guard`] gives every sender (an IP address for UDP, a pet id on the rendezvous) a token
//! bucket. Senders that keep failing (forged boxes) are blocked for a cooldown. The table is
//! bounded, so a flood of made-up senders can't use up memory either.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

/// A token bucket: `rate` per second, up to `burst` saved up.
#[derive(Clone, Debug)]
pub struct Bucket {
    tokens: f64,
    last: Instant,
    rate: f64,
    burst: f64,
}

impl Bucket {
    pub fn new(rate: f64, burst: f64) -> Bucket {
        Bucket { tokens: burst, last: Instant::now(), rate, burst }
    }

    pub fn take(&mut self) -> bool {
        let now = Instant::now();
        self.tokens = (self.tokens + now.duration_since(self.last).as_secs_f64() * self.rate).min(self.burst);
        self.last = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub rate: f64,
    pub burst: f64,
    /// this many failures inside `window` ...
    pub max_bad: u32,
    pub window: Duration,
    /// ... blocks the sender for this long
    pub cooldown: Duration,
    /// most senders tracked at once
    pub max_keys: usize,
}

/// Direct UDP packets, per source IP. Voice later is ~50/s, so this leaves room.
pub const UDP: Limits = Limits { rate: 200.0, burst: 400.0, max_bad: 20, window: Duration::from_secs(60), cooldown: Duration::from_secs(300), max_keys: 4096 };
/// Rendezvous broadcasts, per sending pet id. Pets send a handful per session.
pub const RENDEZVOUS: Limits = Limits { rate: 2.0, burst: 6.0, max_bad: 3, window: Duration::from_secs(600), cooldown: Duration::from_secs(600), max_keys: 1024 };

struct Entry {
    bucket: Bucket,
    bad: u32,
    bad_since: Instant,
    blocked_until: Option<Instant>,
    seen: Instant,
}

pub struct Guard<K: Hash + Eq + Clone> {
    limits: Limits,
    map: HashMap<K, Entry>,
    /// everything together (a swarm of senders still can't flood us)
    all: Bucket,
    pub dropped: u64,
}

impl<K: Hash + Eq + Clone> Guard<K> {
    pub fn new(limits: Limits) -> Guard<K> {
        Guard { limits, map: HashMap::new(), all: Bucket::new(limits.rate * 4.0, limits.burst * 4.0), dropped: 0 }
    }

    fn entry(&mut self, k: &K) -> &mut Entry {
        if !self.map.contains_key(k) && self.map.len() >= self.limits.max_keys {
            // forget the longest-quiet sender that isn't blocked
            let now = Instant::now();
            if let Some(old) = self.map.iter().filter(|(_, e)| e.blocked_until.map_or(true, |t| t < now)).min_by_key(|(_, e)| e.seen).map(|(k, _)| k.clone()) {
                self.map.remove(&old);
            } else if let Some(old) = self.map.keys().next().cloned() {
                self.map.remove(&old);
            }
        }
        let l = self.limits;
        self.map.entry(k.clone()).or_insert_with(|| Entry { bucket: Bucket::new(l.rate, l.burst), bad: 0, bad_since: Instant::now(), blocked_until: None, seen: Instant::now() })
    }

    /// May we spend any work on this sender right now?
    pub fn allow(&mut self, k: &K) -> bool {
        let now = Instant::now();
        let ok_all = self.all.take();
        let e = self.entry(k);
        e.seen = now;
        let ok = match e.blocked_until {
            Some(t) if t > now => false,
            _ => e.bucket.take(),
        };
        let ok = ok && ok_all;
        if !ok {
            self.dropped += 1;
        }
        ok
    }

    /// The sender sent something forged. Too many in a row and it's blocked for the cooldown.
    pub fn bad(&mut self, k: &K) -> bool {
        let l = self.limits;
        let now = Instant::now();
        let e = self.entry(k);
        if now.duration_since(e.bad_since) > l.window {
            e.bad = 0;
            e.bad_since = now;
        }
        e.bad += 1;
        if e.bad >= l.max_bad {
            e.blocked_until = Some(now + l.cooldown);
            e.bad = 0;
            return true;
        }
        false
    }

    pub fn blocked(&self, k: &K) -> bool {
        self.map.get(k).and_then(|e| e.blocked_until).map_or(false, |t| t > Instant::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bursts_then_limits() {
        let mut g: Guard<&str> = Guard::new(Limits { rate: 1.0, burst: 3.0, max_bad: 2, window: Duration::from_secs(60), cooldown: Duration::from_secs(60), max_keys: 8 });
        assert!(g.allow(&"a") && g.allow(&"a") && g.allow(&"a"));
        assert!(!g.allow(&"a"));
        assert!(g.allow(&"b")); // others are unaffected
    }

    #[test]
    fn forgers_get_a_cooldown() {
        let mut g: Guard<&str> = Guard::new(Limits { rate: 100.0, burst: 100.0, max_bad: 3, window: Duration::from_secs(60), cooldown: Duration::from_secs(60), max_keys: 8 });
        assert!(!g.bad(&"x") && !g.bad(&"x"));
        assert!(g.bad(&"x"));
        assert!(g.blocked(&"x") && !g.allow(&"x"));
        assert!(g.allow(&"y"));
    }

    #[test]
    fn table_stays_bounded() {
        let mut g: Guard<u32> = Guard::new(Limits { rate: 1e6, burst: 1e6, max_bad: 3, window: Duration::from_secs(60), cooldown: Duration::from_secs(60), max_keys: 16 });
        for i in 0..1000 {
            g.allow(&i);
        }
        assert!(g.map.len() <= 16);
    }
}
