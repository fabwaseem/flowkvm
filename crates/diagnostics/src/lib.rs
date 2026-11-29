//! Diagnostics primitives safe to use from the input hot path.
//!
//! Recording is a single `fetch_add` + `store` (wait-free, no allocation, no locks).
//! Reading copies the window and sorts it — done by the UI at a few Hz, never on the hot path.

use serde::Serialize;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Rolling window of the most recent N samples (microseconds).
pub struct LatencyWindow {
    slots: Box<[AtomicU32]>,
    mask: usize,
    head: AtomicUsize,
    total: AtomicU64,
}

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq)]
pub struct Percentiles {
    /// Number of samples in the window.
    pub samples: u64,
    /// Total samples ever recorded.
    pub total: u64,
    pub p50_us: u32,
    pub p95_us: u32,
    pub p99_us: u32,
    pub max_us: u32,
    pub mean_us: f64,
}

impl Default for LatencyWindow {
    fn default() -> Self {
        Self::new(1024)
    }
}

impl LatencyWindow {
    /// `capacity` is rounded up to a power of two.
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(2).next_power_of_two();
        Self {
            slots: (0..cap).map(|_| AtomicU32::new(0)).collect(),
            mask: cap - 1,
            head: AtomicUsize::new(0),
            total: AtomicU64::new(0),
        }
    }

    #[inline]
    pub fn record_us(&self, us: u32) {
        let i = self.head.fetch_add(1, Relaxed);
        self.slots[i & self.mask].store(us, Relaxed);
        self.total.fetch_add(1, Relaxed);
    }

    #[inline]
    pub fn record(&self, d: Duration) {
        self.record_us(d.as_micros().min(u32::MAX as u128) as u32);
    }

    #[inline]
    pub fn record_since(&self, start: Instant) {
        self.record(start.elapsed());
    }

    pub fn reset(&self) {
        self.head.store(0, Relaxed);
        self.total.store(0, Relaxed);
    }

    pub fn percentiles(&self) -> Percentiles {
        let total = self.total.load(Relaxed);
        let n = (total as usize).min(self.slots.len());
        if n == 0 {
            return Percentiles {
                total,
                ..Default::default()
            };
        }
        let head = self.head.load(Relaxed);
        let mut v: Vec<u32> = (0..n)
            .map(|k| self.slots[(head.wrapping_sub(1 + k)) & self.mask].load(Relaxed))
            .collect();
        v.sort_unstable();
        let pick = |q: f64| v[(((n as f64) * q).ceil() as usize).clamp(1, n) - 1];
        let sum: u64 = v.iter().map(|&x| x as u64).sum();
        Percentiles {
            samples: n as u64,
            total,
            p50_us: pick(0.50),
            p95_us: pick(0.95),
            p99_us: pick(0.99),
            max_us: v[n - 1],
            mean_us: sum as f64 / n as f64,
        }
    }
}

/// Relaxed monotonic counter.
#[derive(Default)]
pub struct Counter(AtomicU64);

impl Counter {
    pub const fn new() -> Self {
        Self(AtomicU64::new(0))
    }
    #[inline]
    pub fn inc(&self) {
        self.0.fetch_add(1, Relaxed);
    }
    #[inline]
    pub fn add(&self, n: u64) {
        self.0.fetch_add(n, Relaxed);
    }
    pub fn get(&self) -> u64 {
        self.0.load(Relaxed)
    }
    pub fn set(&self, v: u64) {
        self.0.store(v, Relaxed);
    }
}

/// Events-per-second meter derived from a counter, sampled by the reader.
#[derive(Debug, Clone, Copy)]
pub struct RateMeter {
    last_count: u64,
    last_at: Instant,
    pub rate: f64,
}

impl RateMeter {
    pub fn new(now: Instant) -> Self {
        Self {
            last_count: 0,
            last_at: now,
            rate: 0.0,
        }
    }
    pub fn sample(&mut self, count: u64, now: Instant) -> f64 {
        let dt = now.duration_since(self.last_at).as_secs_f64();
        if dt >= 0.25 {
            self.rate = count.saturating_sub(self.last_count) as f64 / dt;
            self.last_count = count;
            self.last_at = now;
        }
        self.rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_basic() {
        let w = LatencyWindow::new(1000);
        for i in 1..=100 {
            w.record_us(i);
        }
        let p = w.percentiles();
        assert_eq!(p.samples, 100);
        assert_eq!(p.p50_us, 50);
        assert_eq!(p.p95_us, 95);
        assert_eq!(p.p99_us, 99);
        assert_eq!(p.max_us, 100);
        assert!((p.mean_us - 50.5).abs() < 1e-9);
    }

    #[test]
    fn window_rolls_over() {
        let w = LatencyWindow::new(8);
        for _ in 0..100 {
            w.record_us(1000);
        }
        for _ in 0..8 {
            w.record_us(5);
        }
        let p = w.percentiles();
        assert_eq!(p.samples, 8);
        assert_eq!(p.total, 108);
        assert_eq!(p.max_us, 5);
    }

    #[test]
    fn empty_window() {
        let w = LatencyWindow::new(16);
        assert_eq!(w.percentiles().samples, 0);
    }

    #[test]
    fn concurrent_recording_is_safe() {
        let w = std::sync::Arc::new(LatencyWindow::new(4096));
        let hs: Vec<_> = (0..4)
            .map(|_| {
                let w = w.clone();
                std::thread::spawn(move || {
                    for i in 0..10_000 {
                        w.record_us(i % 100);
                    }
                })
            })
            .collect();
        for h in hs {
            h.join().unwrap();
        }
        let p = w.percentiles();
        assert_eq!(p.total, 40_000);
        assert!(p.max_us < 100);
    }
}
