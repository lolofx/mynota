//! Groups the re-exports a burst of typing would trigger (bug 8).
//!
//! Notes are saved every 600 ms while the user types; rewriting the exported
//! file that often races with whatever else touches it. A burst is exported
//! once, when it has been quiet for a while.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Tracks, per key, when the last change happened.
pub struct Debouncer<K> {
    quiet: Duration,
    last: Mutex<HashMap<K, Instant>>,
}

impl<K: Hash + Eq + Copy> Debouncer<K> {
    pub fn new(quiet: Duration) -> Self {
        Self {
            quiet,
            last: Mutex::new(HashMap::new()),
        }
    }

    /// Records a change at `now`. Returns `true` when no wait is running for
    /// `key`: the caller must start one.
    pub fn touch(&self, key: K, now: Instant) -> bool {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        last.insert(key, now).is_none()
    }

    /// How long a waiter must still sleep for `key`; `None` once it has been
    /// quiet long enough (the entry is then forgotten and the export is due).
    pub fn remaining(&self, key: K, now: Instant) -> Option<Duration> {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        let due = *last.get(&key)? + self.quiet;
        if now >= due {
            last.remove(&key);
            None
        } else {
            Some(due - now)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_starts_one_wait_and_is_due_after_the_quiet_time() {
        let d = Debouncer::new(Duration::from_secs(5));
        let t0 = Instant::now();

        assert!(d.touch(1, t0), "first change starts a wait");
        assert!(!d.touch(1, t0 + Duration::from_secs(2)), "same burst");
        assert!(!d.touch(1, t0 + Duration::from_secs(4)), "same burst");

        // 4 s + 5 s quiet = due at t0 + 9 s.
        assert_eq!(
            d.remaining(1, t0 + Duration::from_secs(6)),
            Some(Duration::from_secs(3))
        );
        assert_eq!(d.remaining(1, t0 + Duration::from_secs(9)), None);
        assert_eq!(d.remaining(1, t0 + Duration::from_secs(10)), None);
        assert!(d.touch(1, t0 + Duration::from_secs(11)), "a new burst");
    }

    #[test]
    fn keys_do_not_wait_for_each_other() {
        let d = Debouncer::new(Duration::from_secs(5));
        let t0 = Instant::now();
        assert!(d.touch(1, t0));
        assert!(d.touch(2, t0 + Duration::from_secs(3)));
        assert_eq!(d.remaining(1, t0 + Duration::from_secs(5)), None);
        assert_eq!(
            d.remaining(2, t0 + Duration::from_secs(5)),
            Some(Duration::from_secs(3))
        );
    }
}
