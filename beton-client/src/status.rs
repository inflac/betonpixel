//! Status line: open connections and pixels per second.

use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

static CONNECTED: AtomicUsize = AtomicUsize::new(0);
static WORKERS: AtomicUsize = AtomicUsize::new(0);
static PIXELS: AtomicU64 = AtomicU64::new(0);

/// Prints a line above the status line.
pub fn log(text: &str) {
    let mut out = io::stdout().lock();
    let clear = if out.is_terminal() { "\r\x1b[K" } else { "" };
    let _ = writeln!(out, "{clear}{text}");
}

/// Prints an error, but not again within 10 seconds. Usually all workers have the same one.
pub fn log_error(text: &str) {
    static LAST: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some((old, time)) = last.as_ref() {
        if old == text && time.elapsed() < Duration::from_secs(10) {
            return;
        }
    }
    *last = Some((text.to_string(), Instant::now()));
    log(text);
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::status::log(&format!($($arg)*)) };
}

pub fn set_workers(workers: usize) {
    WORKERS.store(workers, Ordering::Relaxed);
}

pub fn add_pixels(pixels: u32) {
    PIXELS.fetch_add(pixels as u64, Ordering::Relaxed);
}

/// Counts a connection as open until it is dropped.
pub struct Connected(());

impl Connected {
    pub fn new() -> Self {
        CONNECTED.fetch_add(1, Ordering::Relaxed);
        Self(())
    }
}

impl Drop for Connected {
    fn drop(&mut self) {
        CONNECTED.fetch_sub(1, Ordering::Relaxed);
    }
}

/// 1234567 -> "1 234 567"
fn group_digits(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(digit);
    }
    out
}

/// Updates the status line every second. If the output is not a terminal, prints a line every 15 seconds.
pub fn start() {
    thread::spawn(|| {
        let terminal = io::stdout().is_terminal();
        let interval = Duration::from_secs(if terminal { 1 } else { 15 });
        let mut last = Instant::now();
        loop {
            thread::sleep(interval);
            let pixels = PIXELS.swap(0, Ordering::Relaxed);
            let rate = (pixels as f64 / last.elapsed().as_secs_f64()).round() as u64;
            last = Instant::now();

            let line = format!(
                "Connections: {}/{} up | {} px/s",
                CONNECTED.load(Ordering::Relaxed),
                WORKERS.load(Ordering::Relaxed),
                group_digits(rate)
            );
            if terminal {
                let mut out = io::stdout().lock();
                let _ = write!(out, "\r\x1b[K{line}");
                let _ = out.flush();
            } else {
                log(&line);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::group_digits;

    #[test]
    fn groups_digits() {
        assert_eq!(group_digits(0), "0");
        assert_eq!(group_digits(999), "999");
        assert_eq!(group_digits(48000), "48 000");
        assert_eq!(group_digits(1234567), "1 234 567");
    }
}
