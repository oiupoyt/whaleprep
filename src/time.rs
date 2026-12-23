use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

/// Current time in UTC epoch milliseconds. Holds 0 for real time; tests set and advance it.
#[derive(Clone, Default)]
pub struct Clock(Arc<AtomicI64>);

impl Clock {
    pub fn now(&self) -> i64 {
        match self.0.load(Ordering::Relaxed) {
            0 => chrono::Utc::now().timestamp_millis(),
            set => set,
        }
    }

    pub fn set(&self, ms: i64) {
        self.0.store(ms, Ordering::Relaxed);
    }

    pub fn advance(&self, ms: i64) {
        self.set(self.now() + ms);
    }
}

const IST_OFFSET: i64 = 330 * 60_000;
const DAY: i64 = 24 * 3_600_000;

/// Days since the epoch in IST (UTC+05:30).
pub fn ist_day(ms: i64) -> i64 {
    (ms + IST_OFFSET).div_euclid(DAY)
}

/// The date in IST, such as "7 April 2025".
pub fn ist_date(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms + IST_OFFSET).map(|time| date_words(time.date_naive())).unwrap_or_default()
}

pub fn date_words(date: chrono::NaiveDate) -> String {
    date.format("%-d %B %Y").to_string()
}

/// When an IST day begins.
pub fn ist_midnight(day: i64) -> i64 {
    day * DAY - IST_OFFSET
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_real_time_until_set() {
        let real = chrono::Utc::now().timestamp_millis();
        assert!((Clock::default().now() - real).abs() < 5_000);
    }

    #[test]
    fn copies_share_a_set_time() {
        let clock = Clock::default();
        let copy = clock.clone();
        clock.set(1_000);
        copy.advance(500);
        assert_eq!((clock.now(), copy.now()), (1_500, 1_500));
    }

    #[test]
    fn advancing_an_unset_clock_starts_from_real_time() {
        let clock = Clock::default();
        clock.advance(3_600_000);
        let ahead = clock.now() - chrono::Utc::now().timestamp_millis();
        assert!((3_595_000..=3_600_000).contains(&ahead), "{ahead}");
    }

    #[test]
    fn ist_days_change_at_half_past_six_utc() {
        let half_past_six = (18 * 60 + 30) * 60_000;
        assert_eq!(ist_day(0), 0);
        assert_eq!(ist_day(half_past_six - 1), 0);
        assert_eq!(ist_day(half_past_six), 1);
        assert_eq!(ist_day(-half_past_six), -1);
        assert_eq!((ist_midnight(1), ist_day(ist_midnight(20_000)), ist_day(ist_midnight(20_000) - 1)), (half_past_six, 20_000, 19_999));
    }
}
