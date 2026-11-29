use rand::Rng;
use std::time::Duration;

/// Exponential backoff with ±`jitter` proportional randomisation.
#[derive(Debug, Clone)]
pub struct Backoff {
    base: Duration,
    max: Duration,
    jitter: f64,
    attempt: u32,
}

impl Default for Backoff {
    fn default() -> Self {
        Self::new(Duration::from_millis(100), Duration::from_secs(5), 0.25)
    }
}

impl Backoff {
    pub fn new(base: Duration, max: Duration, jitter: f64) -> Self {
        Self {
            base,
            max,
            jitter: jitter.clamp(0.0, 1.0),
            attempt: 0,
        }
    }

    pub fn attempt(&self) -> u32 {
        self.attempt
    }

    pub fn reset(&mut self) {
        self.attempt = 0;
    }

    /// Delay before the next attempt (without jitter), then advances.
    pub fn next_raw(&mut self) -> Duration {
        let exp = self.attempt.min(20);
        self.attempt = self.attempt.saturating_add(1);
        self.base.saturating_mul(1u32 << exp).min(self.max)
    }

    pub fn next_delay(&mut self) -> Duration {
        let raw = self.next_raw();
        if self.jitter == 0.0 {
            return raw;
        }
        let f = rand::thread_rng().gen_range(1.0 - self.jitter..=1.0 + self.jitter);
        raw.mul_f64(f).min(self.max.mul_f64(1.0 + self.jitter))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_exponentially_and_caps() {
        let mut b = Backoff::new(Duration::from_millis(100), Duration::from_secs(5), 0.0);
        let v: Vec<u128> = (0..9).map(|_| b.next_raw().as_millis()).collect();
        assert_eq!(v, vec![100, 200, 400, 800, 1600, 3200, 5000, 5000, 5000]);
        b.reset();
        assert_eq!(b.next_raw().as_millis(), 100);
    }

    #[test]
    fn jitter_stays_in_bounds() {
        let mut b = Backoff::default();
        for i in 0..200 {
            let d = b.next_delay();
            let raw = Duration::from_millis(100)
                .saturating_mul(1 << i.min(20))
                .min(Duration::from_secs(5));
            assert!(
                d >= raw.mul_f64(0.75) && d <= raw.mul_f64(1.25),
                "{d:?} vs {raw:?}"
            );
        }
    }

    #[test]
    fn never_overflows() {
        let mut b = Backoff::new(Duration::from_secs(1), Duration::from_secs(60), 0.0);
        for _ in 0..1000 {
            assert!(b.next_raw() <= Duration::from_secs(60));
        }
    }
}
