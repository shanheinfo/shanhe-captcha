//! 按 key 的令牌桶限流；key 形如 "ch:1.2.3.0/24"。

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub struct RateLimitConfig {
    pub enabled: bool,
    pub burst: u32,
    pub refill_per_second: f64,
    pub max_keys: usize,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        RateLimitConfig { enabled: true, burst: 8, refill_per_second: 0.5, max_keys: 10000 }
    }
}

pub trait RateLimiter: Send + Sync {
    fn allow(&self, key: &str) -> bool;
}

struct Bucket {
    tokens: f64,
    last: Instant,
    seen: Instant,
}

pub struct MemoryRateLimiter {
    cfg: RateLimitConfig,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl MemoryRateLimiter {
    pub fn new(cfg: RateLimitConfig) -> MemoryRateLimiter {
        MemoryRateLimiter { cfg, buckets: Mutex::new(HashMap::new()) }
    }
}

impl RateLimiter for MemoryRateLimiter {
    fn allow(&self, key: &str) -> bool {
        if !self.cfg.enabled {
            return true;
        }
        let now = Instant::now();
        let mut buckets = self.buckets.lock().unwrap();
        if buckets.len() >= self.cfg.max_keys {
            buckets.retain(|_, b| now.duration_since(b.seen) <= Duration::from_secs(600));
        }
        if !buckets.contains_key(key) && buckets.len() >= self.cfg.max_keys {
            if let Some(oldest) = buckets.iter().min_by_key(|(_, b)| b.seen).map(|(k, _)| k.clone()) {
                buckets.remove(&oldest);
            }
        }
        let b = buckets.entry(key.to_string()).or_insert(Bucket {
            tokens: self.cfg.burst as f64,
            last: now,
            seen: now,
        });
        let elapsed = now.duration_since(b.last).as_secs_f64();
        if elapsed > 0.0 {
            b.tokens = (self.cfg.burst as f64).min(b.tokens + elapsed * self.cfg.refill_per_second);
            b.last = now;
        }
        b.seen = now;
        if b.tokens < 1.0 {
            return false;
        }
        b.tokens -= 1.0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burst_then_block() {
        let rl = MemoryRateLimiter::new(RateLimitConfig { enabled: true, burst: 3, refill_per_second: 0.0, max_keys: 100 });
        assert!(rl.allow("a"));
        assert!(rl.allow("a"));
        assert!(rl.allow("a"));
        assert!(!rl.allow("a"));
        assert!(rl.allow("b"));
    }
}