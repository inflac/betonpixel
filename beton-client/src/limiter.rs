//! Keeps a worker at a fixed number of messages per second.

use std::thread;
use std::time::{Duration, Instant};

/// Sleeping is too coarse for single messages, so send small bursts of this length.
const BURST: Duration = Duration::from_millis(2);
/// Time that can be caught up after a delay, e.g. a reconnect.
const MAX_LAG: Duration = Duration::from_millis(50);

pub struct Limiter {
    interval: Duration,
    next: Instant,
}

impl Limiter {
    pub fn new(messages_per_second: f64) -> Self {
        Self { interval: Duration::from_secs_f64(1.0 / messages_per_second), next: Instant::now() }
    }

    /// Waits until the next message may be sent.
    pub fn wait(&mut self) {
        let now = Instant::now();
        if self.next > now + BURST {
            thread::sleep(self.next - now);
        } else if self.next + MAX_LAG < now {
            self.next = now;
        }
        self.next += self.interval;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_rate() {
        let start = Instant::now();
        let mut limiter = Limiter::new(20_000.0);
        for _ in 0..10_000 {
            limiter.wait();
        }
        // 0.5 s, minus the burst at the end. No upper limit, the computer may be busy.
        assert!(start.elapsed() >= Duration::from_millis(495), "{:?}", start.elapsed());
    }
}
