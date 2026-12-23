use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Changes a student can make in one burst, and how many milliseconds bring one back: 120 a minute.
const BURST: i64 = 120;
const REFILL: i64 = 500;

/// Slows down a student who sends changes faster than anyone could by hand.
#[derive(Default)]
pub struct Limiter(Mutex<HashMap<String, i64>>);

impl Limiter {
    /// Whether this student may make one more change now.
    pub fn allow(&self, user: &str, now: i64) -> bool {
        // Holds when each student's allowance will be full again. A poisoned lock still has good numbers.
        let mut full_at = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if full_at.len() > 1_000 {
            full_at.retain(|_, at| *at > now);
        }
        let before = full_at.get(user).copied().unwrap_or(now);
        // Further ahead than a burst reaches means the clock was set back, which must not lock anyone out.
        let before = if before > now + BURST * REFILL { now } else { before.max(now) };
        let after = before + REFILL;
        if after > now + BURST * REFILL {
            return false;
        }
        full_at.insert(user.to_string(), after);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_then_two_a_second() {
        let limiter = Limiter::default();
        assert!((0..120).all(|_| limiter.allow("a", 1_000)));
        assert!(!limiter.allow("a", 1_000));
        assert!(limiter.allow("b", 1_000), "each student has their own");
        assert!(!limiter.allow("a", 1_499));
        assert!(limiter.allow("a", 1_500));
        assert!(!limiter.allow("a", 1_500));
        assert!((0..120).all(|_| limiter.allow("a", 61_500)), "full again after a minute");
        assert!(!limiter.allow("a", 61_500));
    }

    #[test]
    fn a_steady_two_a_second_is_never_refused() {
        let limiter = Limiter::default();
        assert!((0..5_000).all(|i| limiter.allow("a", i * 500)));
    }

    #[test]
    fn setting_the_clock_back_locks_nobody_out() {
        let limiter = Limiter::default();
        assert!((0..120).all(|_| limiter.allow("a", 1_000_000_000)));
        assert!(limiter.allow("a", 5));
    }

    #[test]
    fn students_who_left_are_forgotten() {
        let limiter = Limiter::default();
        for i in 0..1_500 {
            limiter.allow(&i.to_string(), i * 1_000);
        }
        assert!(limiter.0.lock().unwrap().len() <= 1_001);
    }
}
