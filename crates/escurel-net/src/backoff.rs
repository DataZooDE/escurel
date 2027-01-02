//! Shared exponential backoff with bounded CSPRNG-seeded jitter for Escurel
//! reconnect and retry loops.

use std::time::Duration;

/// Default symmetric jitter fraction (`±25%`, i.e., `[0.75 * base, 1.25 * base]`).
pub const DEFAULT_JITTER_RATIO: f64 = 0.25;

/// Exponential backoff configuration (`initial * 2^attempt`, capped at `max`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackoffConfig {
    pub initial: Duration,
    pub max: Duration,
}

impl Default for BackoffConfig {
    /// Default reconnect schedule (`500ms -> 30s`).
    fn default() -> Self {
        Self {
            initial: Duration::from_millis(500),
            max: Duration::from_secs(30),
        }
    }
}

impl BackoffConfig {
    /// Construct a schedule from `initial` up to `max` (clamping `max >= initial`).
    #[must_use]
    pub fn new(initial: Duration, max: Duration) -> Self {
        Self {
            initial,
            max: max.max(initial),
        }
    }

    /// Normalize the schedule with a minimum floor on `initial` (ensuring `max >= initial`).
    #[must_use]
    pub fn normalized(self, min_initial: Duration) -> Self {
        let initial = self.initial.max(min_initial);
        let max = self.max.max(initial);
        Self { initial, max }
    }

    /// Deterministic unjittered delay for 0-based `attempt` (`initial * 2^attempt`, capped at `max`).
    /// Never overflows even for large `attempt` (e.g. `u32::MAX`).
    #[must_use]
    pub fn delay_for_attempt(&self, attempt: u32) -> Duration {
        let max = self.max.max(self.initial);
        if self.initial.is_zero() || max.is_zero() {
            return Duration::ZERO;
        }
        let shift = attempt.min(62);
        if let Some(mult) = 1u32.checked_shl(shift) {
            self.initial.saturating_mul(mult).min(max)
        } else {
            let mut d = self.initial;
            for _ in 0..shift {
                d = d.saturating_mul(2);
                if d >= max {
                    return max;
                }
            }
            d.min(max)
        }
    }

    /// CSPRNG-jittered (`±25%`) delay for 0-based `attempt`.
    #[must_use]
    pub fn jittered_delay_for_attempt(&self, attempt: u32) -> Duration {
        jittered_backoff_delay(self.delay_for_attempt(attempt))
    }

    /// Create a stateful [`ExponentialBackoff`] tracker initialized at attempt 0.
    #[must_use]
    pub fn into_state(self) -> ExponentialBackoff {
        ExponentialBackoff::new(self)
    }
}

/// Stateful exponential backoff tracker with `reset()` support.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExponentialBackoff {
    config: BackoffConfig,
    attempt: u32,
}

impl ExponentialBackoff {
    /// Create a new tracker starting at attempt 0.
    #[must_use]
    pub fn new(config: BackoffConfig) -> Self {
        Self {
            config: BackoffConfig::new(config.initial, config.max),
            attempt: 0,
        }
    }

    /// Return the current deterministic delay and advance the attempt counter.
    pub fn next_delay(&mut self) -> Duration {
        let d = self.config.delay_for_attempt(self.attempt);
        self.attempt = self.attempt.saturating_add(1);
        d
    }

    /// Return the current `±25%` CSPRNG-jittered delay and advance the attempt counter.
    pub fn next_jittered_delay(&mut self) -> Duration {
        jittered_backoff_delay(self.next_delay())
    }

    /// Reset attempt count back to 0 (e.g. after a successful connection).
    pub fn reset(&mut self) {
        self.attempt = 0;
    }

    /// Current 0-based attempt count.
    #[must_use]
    pub const fn attempt(&self) -> u32 {
        self.attempt
    }
}

/// Apply bounded symmetric jitter (`±jitter_ratio`) to `base` using a uniform sample
/// `unit_sample` in `[0.0, 1.0]` (`0.0 => 1 - ratio`, `0.5 => 1.0`, `1.0 => 1 + ratio`).
///
/// Non-finite `unit_sample` falls back to `0.5` (no jitter); `jitter_ratio` is clamped to
/// `[0.0, 0.99]`.
#[must_use]
pub fn jittered_delay_with_ratio_and_unit(
    base: Duration,
    jitter_ratio: f64,
    unit_sample: f64,
) -> Duration {
    if base.is_zero() {
        return Duration::ZERO;
    }
    let ratio = if jitter_ratio.is_finite() {
        jitter_ratio.clamp(0.0, 0.99)
    } else {
        DEFAULT_JITTER_RATIO
    };
    let u = if unit_sample.is_finite() {
        unit_sample.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let factor = (1.0 - ratio) + (2.0 * ratio) * u;
    let nanos = (base.as_nanos() as f64 * factor).round().max(1.0);
    if nanos >= u64::MAX as f64 {
        Duration::from_nanos(u64::MAX)
    } else {
        Duration::from_nanos(nanos as u64)
    }
}

/// Apply bounded `±25%` jitter to `base` using a uniform sample `unit_sample` in `[0.0, 1.0]`.
#[must_use]
pub fn jittered_backoff_delay_with_unit(base: Duration, unit_sample: f64) -> Duration {
    jittered_delay_with_ratio_and_unit(base, DEFAULT_JITTER_RATIO, unit_sample)
}

/// Apply bounded `±25%` CSPRNG-seeded jitter to a reconnect backoff delay so clients do not
/// stampede the gateway simultaneously after a restart.
#[must_use]
pub fn jittered_backoff_delay(base: Duration) -> Duration {
    let bytes = datazoo_link_core::rand_bytes(8);
    let mut arr = [0u8; 8];
    arr.copy_from_slice(&bytes[..8]);
    let raw = u64::from_le_bytes(arr);
    let unit = ((raw >> 11) as f64) / ((1u64 << 53) as f64);
    jittered_backoff_delay_with_unit(base, unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_config_grows_exponentially_caps_and_never_overflows() {
        let cfg = BackoffConfig::new(Duration::from_secs(1), Duration::from_secs(30));
        assert_eq!(cfg.delay_for_attempt(0), Duration::from_secs(1));
        assert_eq!(cfg.delay_for_attempt(1), Duration::from_secs(2));
        assert_eq!(cfg.delay_for_attempt(2), Duration::from_secs(4));
        assert_eq!(cfg.delay_for_attempt(3), Duration::from_secs(8));
        assert_eq!(cfg.delay_for_attempt(4), Duration::from_secs(16));
        assert_eq!(cfg.delay_for_attempt(5), Duration::from_secs(30));
        assert_eq!(cfg.delay_for_attempt(99), Duration::from_secs(30));
        assert_eq!(cfg.delay_for_attempt(u32::MAX), Duration::from_secs(30));

        // max < initial clamps to initial.
        let inverted = BackoffConfig::new(Duration::from_secs(5), Duration::from_secs(1));
        assert_eq!(inverted.delay_for_attempt(0), Duration::from_secs(5));
        assert_eq!(inverted.delay_for_attempt(10), Duration::from_secs(5));

        // Zero initial yields zero without panicking.
        let zero = BackoffConfig::new(Duration::ZERO, Duration::from_secs(5));
        assert_eq!(zero.delay_for_attempt(0), Duration::ZERO);
    }

    #[test]
    fn exponential_backoff_state_advances_and_resets() {
        let mut st = BackoffConfig::new(Duration::from_millis(500), Duration::from_secs(2))
            .normalized(Duration::from_millis(10))
            .into_state();
        assert_eq!(st.attempt(), 0);
        assert_eq!(st.next_delay(), Duration::from_millis(500));
        assert_eq!(st.next_delay(), Duration::from_secs(1));
        assert_eq!(st.next_delay(), Duration::from_secs(2));
        assert_eq!(st.next_delay(), Duration::from_secs(2));
        assert_eq!(st.attempt(), 4);

        st.reset();
        assert_eq!(st.attempt(), 0);
        assert_eq!(st.next_delay(), Duration::from_millis(500));
    }

    #[test]
    fn jittered_backoff_delay_is_bounded_and_spreads_samples() {
        let base = Duration::from_secs(4);
        let min_bound = Duration::from_secs(3); // 0.75 * 4s
        let max_bound = Duration::from_secs(5); // 1.25 * 4s

        assert_eq!(
            jittered_backoff_delay_with_unit(Duration::ZERO, 0.5),
            Duration::ZERO
        );
        assert_eq!(jittered_backoff_delay_with_unit(base, 0.0), min_bound);
        assert_eq!(jittered_backoff_delay_with_unit(base, 0.5), base);
        assert_eq!(jittered_backoff_delay_with_unit(base, 1.0), max_bound);
        assert_eq!(jittered_backoff_delay_with_unit(base, -10.0), min_bound);
        assert_eq!(jittered_backoff_delay_with_unit(base, 10.0), max_bound);
        assert_eq!(jittered_backoff_delay_with_unit(base, f64::NAN), base);
        assert_eq!(jittered_backoff_delay_with_unit(base, f64::INFINITY), base);

        let mut distinct = std::collections::BTreeSet::new();
        for _ in 0..32 {
            let d = jittered_backoff_delay(base);
            assert!(
                d >= min_bound && d <= max_bound,
                "jittered delay {d:?} outside [{min_bound:?}, {max_bound:?}]"
            );
            distinct.insert(d);
        }
        assert!(
            distinct.len() > 1,
            "CSPRNG jitter should produce non-constant delays across reconnects"
        );
    }
}
