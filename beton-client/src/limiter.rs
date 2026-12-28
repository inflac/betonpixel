//! Keeps all connections together at a number of pixels per second, which can change at any time.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

/// Sleeping is too coarse for single messages, so send small bursts of this length.
const BURST: f64 = 0.002;
/// Time that can be caught up after a delay, e.g. a reconnect.
const MAX_LAG: f64 = 0.05;
/// Longest sleep before looking at the limit again.
const MAX_SLEEP: f64 = 0.05;

pub struct Limiter {
    /// Pixels per second, 0 = unlimited
    rate: AtomicU32,
    state: Mutex<State>,
}

struct State {
    /// Pixels that were sent, but not yet allowed by the time that has passed
    debt: f64,
    updated: Instant,
}

impl Limiter {
    pub fn new() -> Self {
        Self { rate: AtomicU32::new(0), state: Mutex::new(State { debt: 0.0, updated: Instant::now() }) }
    }

    /// Takes effect immediately, None = unlimited.
    pub fn set_rate(&self, rate: Option<u32>) {
        self.rate.store(rate.map_or(0, |r| r.max(1)), Ordering::Relaxed);
    }

    /// Waits until the pixels may be sent. Returns false if `running` became false while waiting.
    pub fn wait(&self, pixels: u32, running: impl Fn() -> bool) -> bool {
        if self.rate.load(Ordering::Relaxed) == 0 {
            return running();
        }
        // Only one connection sleeps, the others queue up at the lock
        let mut state = self.state.lock().unwrap();
        while running() {
            let rate = self.rate.load(Ordering::Relaxed) as f64;
            if rate == 0.0 {
                state.debt = 0.0;
                return true;
            }
            let now = Instant::now();
            let passed = now.duration_since(state.updated).as_secs_f64();
            state.updated = now;
            state.debt = (state.debt - passed * rate).max(-MAX_LAG * rate);
            if state.debt <= BURST * rate {
                state.debt += pixels as f64;
                return true;
            }
            thread::sleep(Duration::from_secs_f64((state.debt / rate).min(MAX_SLEEP)));
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    #[test]
    fn keeps_the_rate_with_many_connections() {
        let limiter = Limiter::new();
        limiter.set_rate(Some(20_000));
        let (sent, start) = (AtomicU64::new(0), Instant::now());
        thread::scope(|s| {
            for _ in 0..30 {
                s.spawn(|| {
                    while limiter.wait(20, || start.elapsed() < Duration::from_millis(500)) {
                        sent.fetch_add(20, Ordering::Relaxed);
                    }
                });
            }
        });
        // 10 000 plus the allowed lag. No tight lower limit, the computer may be busy.
        let sent = sent.into_inner();
        assert!((5_000..=11_200).contains(&sent), "{sent}");
    }

    #[test]
    fn a_new_rate_ends_a_long_wait() {
        let limiter = Limiter::new();
        limiter.set_rate(Some(1));
        assert!(limiter.wait(1000, || true)); // The next one would have to wait for 1000 s
        let start = Instant::now();
        thread::scope(|s| {
            s.spawn(|| assert!(limiter.wait(1, || true)));
            thread::sleep(Duration::from_millis(20));
            limiter.set_rate(None);
        });
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
