//! Working-day calendar: weekends, public holidays, company closures and
//! extra working days. The widget uses it to shade non-working days; callers
//! (schedulers, examples) use it for working-day arithmetic.

use chrono::{Datelike, NaiveDate, Weekday};
use std::collections::{BTreeMap, BTreeSet};

/// Upper bound for any forward scan, so a calendar that closes every day
/// cannot hang the caller. Ten years of days.
const MAX_SCAN_DAYS: u32 = 3660;

/// What kind of day a date is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayKind {
    /// A normal working day.
    Working,
    /// Saturday or Sunday (when weekends are off).
    Weekend,
    /// A public holiday.
    Holiday,
    /// A company closure (e.g. the office is shut between holidays).
    Closure,
}

impl DayKind {
    /// True for every kind except [`DayKind::Working`].
    #[must_use]
    pub fn is_off(self) -> bool {
        self != DayKind::Working
    }
}

/// A working-day calendar.
///
/// Precedence when a date has several entries: an extra working day wins over
/// everything, then closure, then holiday, then weekend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calendar {
    weekends_off: bool,
    holidays: BTreeMap<NaiveDate, String>,
    closures: BTreeMap<NaiveDate, String>,
    extra_working: BTreeSet<NaiveDate>,
}

impl Default for Calendar {
    fn default() -> Self {
        Self::new()
    }
}

impl Calendar {
    /// Monday to Friday working week, no holidays.
    #[must_use]
    pub fn new() -> Self {
        Self {
            weekends_off: true,
            holidays: BTreeMap::new(),
            closures: BTreeMap::new(),
            extra_working: BTreeSet::new(),
        }
    }

    /// Seven-day working week (no weekends), no holidays.
    #[must_use]
    pub fn every_day() -> Self {
        Self {
            weekends_off: false,
            ..Self::new()
        }
    }

    /// Add a public holiday with a display name.
    #[must_use]
    pub fn with_holiday(mut self, date: NaiveDate, name: impl Into<String>) -> Self {
        self.holidays.insert(date, name.into());
        self
    }

    /// Add a company closure with a display name.
    #[must_use]
    pub fn with_closure(mut self, date: NaiveDate, name: impl Into<String>) -> Self {
        self.closures.insert(date, name.into());
        self
    }

    /// Make a date a working day even if it is a weekend, holiday or closure.
    #[must_use]
    pub fn with_extra_working_day(mut self, date: NaiveDate) -> Self {
        self.extra_working.insert(date);
        self
    }

    /// Add or replace a holiday in place.
    pub fn add_holiday(&mut self, date: NaiveDate, name: impl Into<String>) {
        self.holidays.insert(date, name.into());
    }

    /// Add or replace a closure in place.
    pub fn add_closure(&mut self, date: NaiveDate, name: impl Into<String>) {
        self.closures.insert(date, name.into());
    }

    /// Remove a closure. Returns true if there was one.
    pub fn remove_closure(&mut self, date: NaiveDate) -> bool {
        self.closures.remove(&date).is_some()
    }

    /// Classify a date.
    #[must_use]
    pub fn day_kind(&self, date: NaiveDate) -> DayKind {
        if self.extra_working.contains(&date) {
            DayKind::Working
        } else if self.closures.contains_key(&date) {
            DayKind::Closure
        } else if self.holidays.contains_key(&date) {
            DayKind::Holiday
        } else if self.weekends_off && matches!(date.weekday(), Weekday::Sat | Weekday::Sun) {
            DayKind::Weekend
        } else {
            DayKind::Working
        }
    }

    /// True if work happens on this date.
    #[must_use]
    pub fn is_working(&self, date: NaiveDate) -> bool {
        self.day_kind(date) == DayKind::Working
    }

    /// Holiday or closure name for a date, if any.
    #[must_use]
    pub fn name_of(&self, date: NaiveDate) -> Option<&str> {
        self.closures
            .get(&date)
            .or_else(|| self.holidays.get(&date))
            .map(String::as_str)
    }

    /// First working day on or after `date`. `None` if none is found within
    /// ten years or the date range overflows.
    #[must_use]
    pub fn next_working_day(&self, date: NaiveDate) -> Option<NaiveDate> {
        let mut d = date;
        for _ in 0..MAX_SCAN_DAYS {
            if self.is_working(d) {
                return Some(d);
            }
            d = d.succ_opt()?;
        }
        None
    }

    /// Last working day on or before `date`. `None` if none is found within
    /// ten years or the date range underflows.
    #[must_use]
    pub fn prev_working_day(&self, date: NaiveDate) -> Option<NaiveDate> {
        let mut d = date;
        for _ in 0..MAX_SCAN_DAYS {
            if self.is_working(d) {
                return Some(d);
            }
            d = d.pred_opt()?;
        }
        None
    }

    /// Move `n` working days from `date` (forward if positive, back if
    /// negative). `date` itself is not counted; `n = 0` returns `date`.
    #[must_use]
    pub fn shift_working_days(&self, date: NaiveDate, n: i32) -> Option<NaiveDate> {
        let mut d = date;
        let mut left = n.unsigned_abs();
        let mut scanned = 0u32;
        while left > 0 {
            d = if n > 0 { d.succ_opt()? } else { d.pred_opt()? };
            scanned += 1;
            if scanned > MAX_SCAN_DAYS {
                return None;
            }
            if self.is_working(d) {
                left -= 1;
            }
        }
        Some(d)
    }

    /// Last working day of a task that starts on `start` (moved forward to
    /// the next working day if needed) and lasts `duration` working days.
    ///
    /// A duration of 0 is a milestone: the result is the start working day.
    #[must_use]
    pub fn finish_for(&self, start: NaiveDate, duration: u32) -> Option<NaiveDate> {
        let first = self.next_working_day(start)?;
        if duration <= 1 {
            return Some(first);
        }
        let mut remaining = duration - 1;
        let mut d = first;
        let mut scanned = 0u32;
        while remaining > 0 {
            d = d.succ_opt()?;
            scanned += 1;
            if scanned > MAX_SCAN_DAYS {
                return None;
            }
            if self.is_working(d) {
                remaining -= 1;
            }
        }
        Some(d)
    }

    /// Number of working days from `start` to `finish`, both inclusive.
    /// Zero if `finish` is before `start`.
    #[must_use]
    pub fn working_days(&self, start: NaiveDate, finish: NaiveDate) -> u32 {
        let mut n = 0u32;
        let mut d = start;
        let mut scanned = 0u32;
        while d <= finish && scanned <= MAX_SCAN_DAYS {
            if self.is_working(d) {
                n += 1;
            }
            match d.succ_opt() {
                Some(next) => d = next,
                None => break,
            }
            scanned += 1;
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap_or_default()
    }

    /// Austrian public holidays around Christmas 2026 (PM_SPEC fixture C).
    fn at_christmas() -> Calendar {
        Calendar::new()
            .with_holiday(d(2026, 12, 8), "Mariae Empfaengnis")
            .with_holiday(d(2026, 12, 25), "Christtag")
            .with_holiday(d(2026, 12, 26), "Stefanitag")
            .with_holiday(d(2027, 1, 1), "Neujahr")
            .with_holiday(d(2027, 1, 6), "Heilige Drei Koenige")
    }

    #[test]
    fn day_kinds_and_precedence() {
        let cal = at_christmas()
            .with_closure(d(2026, 12, 24), "Office closed")
            .with_extra_working_day(d(2026, 12, 26));
        assert_eq!(cal.day_kind(d(2026, 12, 23)), DayKind::Working);
        assert_eq!(cal.day_kind(d(2026, 12, 24)), DayKind::Closure);
        assert_eq!(cal.day_kind(d(2026, 12, 25)), DayKind::Holiday);
        // Saturday, holiday and extra working day: extra wins.
        assert_eq!(cal.day_kind(d(2026, 12, 26)), DayKind::Working);
        assert_eq!(cal.day_kind(d(2026, 12, 27)), DayKind::Weekend);
        assert_eq!(cal.name_of(d(2026, 12, 25)), Some("Christtag"));
        assert_eq!(cal.name_of(d(2026, 12, 23)), None);
    }

    #[test]
    fn fixture_c_without_closure() {
        // A 3 days from Wed 23 Dec, B 2 days after A, C 1 day after B.
        let cal = at_christmas();
        let a_finish = cal.finish_for(d(2026, 12, 23), 3);
        assert_eq!(a_finish, Some(d(2026, 12, 28)));
        let b_start = cal.next_working_day(d(2026, 12, 29));
        assert_eq!(b_start, Some(d(2026, 12, 29)));
        assert_eq!(cal.finish_for(d(2026, 12, 29), 2), Some(d(2026, 12, 30)));
        assert_eq!(cal.finish_for(d(2026, 12, 31), 1), Some(d(2026, 12, 31)));
    }

    #[test]
    fn fixture_c_with_closure_on_24th() {
        let cal = at_christmas().with_closure(d(2026, 12, 24), "Office closed");
        assert_eq!(cal.finish_for(d(2026, 12, 23), 3), Some(d(2026, 12, 29)));
        assert_eq!(cal.finish_for(d(2026, 12, 30), 2), Some(d(2026, 12, 31)));
        // C would start on 1 Jan (holiday), 2-3 Jan is a weekend.
        assert_eq!(cal.next_working_day(d(2027, 1, 1)), Some(d(2027, 1, 4)));
    }

    #[test]
    fn milestone_and_counting() {
        let cal = Calendar::new();
        // Saturday start moves to Monday.
        assert_eq!(cal.finish_for(d(2026, 11, 7), 0), Some(d(2026, 11, 9)));
        assert_eq!(cal.working_days(d(2026, 11, 2), d(2026, 11, 13)), 10);
        assert_eq!(cal.working_days(d(2026, 11, 13), d(2026, 11, 2)), 0);
        let every = Calendar::every_day();
        assert_eq!(every.working_days(d(2026, 11, 2), d(2026, 11, 8)), 7);
    }

    #[test]
    fn shifting_and_prev() {
        let cal = at_christmas();
        // Wed 23 Dec + 1 working day = Thu 24; + 2 = Mon 28 (25, 26, 27 off).
        assert_eq!(
            cal.shift_working_days(d(2026, 12, 23), 1),
            Some(d(2026, 12, 24))
        );
        assert_eq!(
            cal.shift_working_days(d(2026, 12, 23), 2),
            Some(d(2026, 12, 28))
        );
        assert_eq!(
            cal.shift_working_days(d(2026, 12, 28), -1),
            Some(d(2026, 12, 24))
        );
        assert_eq!(
            cal.shift_working_days(d(2026, 12, 27), 0),
            Some(d(2026, 12, 27))
        );
        assert_eq!(cal.prev_working_day(d(2026, 12, 27)), Some(d(2026, 12, 24)));
        assert_eq!(cal.prev_working_day(d(2026, 12, 23)), Some(d(2026, 12, 23)));
    }

    #[test]
    fn closing_every_day_does_not_hang() {
        let mut cal = Calendar::every_day();
        let mut day = d(2026, 1, 1);
        for _ in 0..40 {
            cal.add_closure(day, "x");
            day = day.succ_opt().unwrap_or(day);
        }
        // Still finds the first open day after the closed block.
        assert_eq!(cal.next_working_day(d(2026, 1, 1)), Some(d(2026, 2, 10)));
        assert!(cal.remove_closure(d(2026, 1, 1)));
        assert_eq!(cal.next_working_day(d(2026, 1, 1)), Some(d(2026, 1, 1)));
    }
}
