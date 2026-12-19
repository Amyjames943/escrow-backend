//! Bounded random jitter helpers for retry backoff schedules.

use rand::RngExt;
use std::time::Duration;

/// Default symmetric jitter percentage (±20%) applied to exponential retry backoffs.
pub const BACKOFF_JITTER_PCT: u32 = 20;

/// Inclusive `(min, max)` bounds for [`jitter_secs`].
///
/// Rounds `base_secs * pct / 100` to the nearest whole second, ensuring at least ±1 s when
/// `base_secs > 1` and `pct > 0` so small whole-second delays still spread out.
pub fn jitter_secs_bounds(base_secs: i64, pct: u32) -> (i64, i64) {
    let base = base_secs.max(1);
    if pct == 0 {
        return (base, base);
    }
    let delta = ((base as f64) * (f64::from(pct) / 100.0)).round() as i64;
    let delta = if base > 1 { delta.max(1) } else { delta };
    ((base - delta).max(1), base.saturating_add(delta))
}

/// Applies symmetric ±`pct`% random jitter to `base_secs`, staying within [`jitter_secs_bounds`].
pub fn jitter_secs(base_secs: i64, pct: u32) -> i64 {
    let (low, high) = jitter_secs_bounds(base_secs, pct);
    if low >= high {
        return low;
    }
    rand::rng().random_range(low..=high)
}

/// Inclusive `(min, max)` bounds for [`jitter_duration`] at millisecond granularity.
pub fn jitter_duration_bounds(base: Duration, pct: u32) -> (Duration, Duration) {
    let base_ms = u64::try_from(base.as_millis()).unwrap_or(u64::MAX);
    let delta_ms = (u128::from(base_ms) * u128::from(pct) / 100) as u64;
    (Duration::from_millis(base_ms.saturating_sub(delta_ms)), Duration::from_millis(base_ms.saturating_add(delta_ms)))
}

/// Applies symmetric ±`pct`% random jitter to `base` at millisecond granularity, staying within
/// [`jitter_duration_bounds`].
pub fn jitter_duration(base: Duration, pct: u32) -> Duration {
    let (low, high) = jitter_duration_bounds(base, pct);
    let low_ms = low.as_millis() as u64;
    let high_ms = high.as_millis() as u64;
    if low_ms >= high_ms {
        return low;
    }
    Duration::from_millis(rand::rng().random_range(low_ms..=high_ms))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn jitter_secs_stays_within_bounds_and_varies() {
        for base in [1, 4, 8, 16, 64, 900] {
            let (low, high) = jitter_secs_bounds(base, BACKOFF_JITTER_PCT);
            for _ in 0..200 {
                let v = jitter_secs(base, BACKOFF_JITTER_PCT);
                assert!((low..=high).contains(&v), "base={base}: {v} outside [{low}, {high}]");
            }
        }
        let distinct: HashSet<i64> = (0..200).map(|_| jitter_secs(900, BACKOFF_JITTER_PCT)).collect();
        assert!(distinct.len() > 1, "expected jitter to vary across samples");
    }

    #[test]
    fn jitter_duration_stays_within_bounds_and_varies() {
        for secs in [2, 4, 8, 60, 300] {
            let base = Duration::from_secs(secs);
            let (low, high) = jitter_duration_bounds(base, BACKOFF_JITTER_PCT);
            for _ in 0..200 {
                let d = jitter_duration(base, BACKOFF_JITTER_PCT);
                assert!((low..=high).contains(&d), "base={base:?}: {d:?} outside [{low:?}, {high:?}]");
            }
        }
        let distinct: HashSet<u128> = (0..200).map(|_| jitter_duration(Duration::from_secs(300), BACKOFF_JITTER_PCT).as_millis()).collect();
        assert!(distinct.len() > 1, "expected jitter to vary across samples");
    }
}
