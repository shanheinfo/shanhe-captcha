//! 挑战与票据的存储接口；默认进程内实现，多实例换共享存储。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub trait Store: Send + Sync {
    fn get(&self, key: &str) -> Option<Vec<u8>>;
    fn set(&self, key: &str, value: Vec<u8>, ttl: Duration);
    fn delete(&self, key: &str);
    /// 原子取走；默认 get+delete。
    fn take(&self, key: &str) -> Option<Vec<u8>> {
        let v = self.get(key)?;
        self.delete(key);
        Some(v)
    }
    /// 释放资源；默认无操作。
    fn close(&self) {}
}

struct Inner {
    items: Mutex<HashMap<String, (Vec<u8>, Option<Instant>)>>,
    closed: AtomicBool,
}

/// 进程内存储，带 30 秒清理线程；进程重启数据丢失。
pub struct MemoryStore {
    inner: Arc<Inner>,
}

impl MemoryStore {
    pub fn new() -> MemoryStore {
        let inner = Arc::new(Inner {
            items: Mutex::new(HashMap::new()),
            closed: AtomicBool::new(false),
        });
        let weak = Arc::downgrade(&inner);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(30));
            let Some(arc) = weak.upgrade() else { return };
            if arc.closed.load(Ordering::Relaxed) {
                return;
            }
            let now = Instant::now();
            let mut items = arc.items.lock().unwrap();
            items.retain(|_, (_, exp)| exp.map(|e| e > now).unwrap_or(true));
        });
        MemoryStore { inner }
    }

    pub fn len(&self) -> usize {
        self.inner.items.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn close(&self) {
        self.inner.closed.store(true, Ordering::Relaxed);
        self.inner.items.lock().unwrap().clear();
    }
}

impl Default for MemoryStore {
    fn default() -> Self {
        Self::new()
    }
}

impl Store for MemoryStore {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        let mut items = self.inner.items.lock().unwrap();
        let (value, exp) = items.get(key)?;
        if exp.map(|e| Instant::now() > e).unwrap_or(false) {
            items.remove(key);
            return None;
        }
        Some(value.clone())
    }

    fn set(&self, key: &str, value: Vec<u8>, ttl: Duration) {
        if self.inner.closed.load(Ordering::Relaxed) {
            return;
        }
        let exp = if ttl > Duration::ZERO { Some(Instant::now() + ttl) } else { None };
        self.inner.items.lock().unwrap().insert(key.to_string(), (value, exp));
    }

    fn delete(&self, key: &str) {
        self.inner.items.lock().unwrap().remove(key);
    }

    fn take(&self, key: &str) -> Option<Vec<u8>> {
        let mut items = self.inner.items.lock().unwrap();
        let (value, exp) = items.remove(key)?;
        if exp.map(|e| Instant::now() > e).unwrap_or(false) {
            return None;
        }
        Some(value)
    }

    fn close(&self) {
        MemoryStore::close(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_once() {
        let s = MemoryStore::new();
        s.set("k", b"v".to_vec(), Duration::from_secs(60));
        assert_eq!(s.take("k").unwrap(), b"v");
        assert!(s.take("k").is_none());
        s.close();
    }

    #[test]
    fn ttl_expires() {
        let s = MemoryStore::new();
        s.set("k", b"v".to_vec(), Duration::from_millis(10));
        std::thread::sleep(Duration::from_millis(30));
        assert!(s.get("k").is_none());
    }
}