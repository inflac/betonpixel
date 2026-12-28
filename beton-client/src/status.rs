//! Status line: open connections, pixels and bytes per second.

use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

static CONNECTED: AtomicUsize = AtomicUsize::new(0);
static WORKERS: AtomicUsize = AtomicUsize::new(0);
static PIXELS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);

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

pub fn add_sent(pixels: u32, bytes: usize) {
    PIXELS.fetch_add(pixels as u64, Ordering::Relaxed);
    BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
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

/// 6250000.0 -> "6.25 MB/s (50 Mbit/s)", from 1000 MB/s on in GB/s and Gbit/s
fn format_bytes(per_second: f64) -> String {
    let (value, unit) = if per_second < 1e9 { (per_second / 1e6, 'M') } else { (per_second / 1e9, 'G') };
    let bits = value * 8.0;
    let decimals = if bits < 10.0 || unit == 'G' { 1 } else { 0 };
    format!("{value:.2} {unit}B/s ({bits:.decimals$} {unit}bit/s)")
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
            let bytes = BYTES.swap(0, Ordering::Relaxed);
            let seconds = last.elapsed().as_secs_f64();
            let rate = (pixels as f64 / seconds).round() as u64;
            last = Instant::now();

            let line = format!(
                "Connections: {}/{} up | {} px/s | {}",
                CONNECTED.load(Ordering::Relaxed),
                WORKERS.load(Ordering::Relaxed),
                group_digits(rate),
                format_bytes(bytes as f64 / seconds)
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
    use super::{format_bytes, group_digits};

    #[test]
    fn formats_bytes() {
        assert_eq!(format_bytes(0.0), "0.00 MB/s (0.0 Mbit/s)");
        assert_eq!(format_bytes(6_250_000.0), "6.25 MB/s (50 Mbit/s)");
        assert_eq!(format_bytes(1_250_000_000.0), "1.25 GB/s (10.0 Gbit/s)");
    }

    #[test]
    fn groups_digits() {
        assert_eq!(group_digits(0), "0");
        assert_eq!(group_digits(999), "999");
        assert_eq!(group_digits(48000), "48 000");
        assert_eq!(group_digits(1234567), "1 234 567");
    }
}
