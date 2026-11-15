//! Editing rules shared by mouse and keyboard: how a move or resize snaps to
//! working days, and which links a proposed change would break. Pure
//! functions, unit-tested; the widget only proposes, the caller decides.

use crate::calendar::Calendar;
use crate::model::{GanttModel, LinkKind, Row, RowId, RowKind};
use chrono::{Days, NaiveDate};

/// Can this row be moved by dragging or Alt+arrows?
#[must_use]
pub fn movable(row: &Row) -> bool {
    matches!(row.kind, RowKind::Task | RowKind::Milestone)
}

/// Can this row's finish be changed?
#[must_use]
pub fn resizable(row: &Row) -> bool {
    row.kind == RowKind::Task
}

/// Dates after moving a row by `day_delta` calendar days (from a drag).
///
/// The new start snaps to a working day in the direction of travel, and a
/// task keeps its number of working days. `None` for summaries or on date
/// overflow.
#[must_use]
pub fn moved(cal: &Calendar, row: &Row, day_delta: i64) -> Option<(NaiveDate, NaiveDate)> {
    if !movable(row) {
        return None;
    }
    if day_delta == 0 {
        return Some((row.start, row.drawn_finish()));
    }
    let raw = if day_delta > 0 {
        row.start
            .checked_add_days(Days::new(day_delta.unsigned_abs()))?
    } else {
        row.start
            .checked_sub_days(Days::new(day_delta.unsigned_abs()))?
    };
    let start = if day_delta > 0 {
        cal.next_working_day(raw)?
    } else {
        cal.prev_working_day(raw)?
    };
    keep_duration(cal, row, start)
}

/// Dates after moving a row by `n` working days (from Alt+Left/Right).
#[must_use]
pub fn nudged(cal: &Calendar, row: &Row, n: i32) -> Option<(NaiveDate, NaiveDate)> {
    if !movable(row) {
        return None;
    }
    let start = cal.shift_working_days(cal.next_working_day(row.start)?, n)?;
    keep_duration(cal, row, start)
}

fn keep_duration(cal: &Calendar, row: &Row, start: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    match row.kind {
        RowKind::Milestone => Some((start, start)),
        _ => {
            let days = cal.working_days(row.start, row.drawn_finish()).max(1);
            Some((start, cal.finish_for(start, days)?))
        }
    }
}

/// New finish when the right edge is dragged onto `target` (the date under
/// the pointer). Snaps back to a working day and never goes before the
/// first working day of the task.
#[must_use]
pub fn resized(cal: &Calendar, row: &Row, target: NaiveDate) -> Option<NaiveDate> {
    if !resizable(row) {
        return None;
    }
    let first = cal.next_working_day(row.start)?;
    let snapped = cal.prev_working_day(target)?;
    Some(snapped.max(first))
}

/// New finish after changing the duration by `n` working days (from
/// Alt+Shift+Left/Right). Never shorter than one working day.
#[must_use]
pub fn nudged_finish(cal: &Calendar, row: &Row, n: i32) -> Option<NaiveDate> {
    if !resizable(row) {
        return None;
    }
    let first = cal.next_working_day(row.start)?;
    let finish = cal.shift_working_days(cal.prev_working_day(row.drawn_finish())?, n)?;
    Some(finish.max(first))
}

/// Indices into `model.links` that would be broken if row `id` had these
/// dates. Lags are in working days.
///
/// - Finish-to-start: successor starts on or after the working day after the
///   predecessor finishes (plus lag).
/// - Start-to-start: successor starts on or after the predecessor's start
///   (plus lag).
/// - Finish-to-finish: successor finishes on or after the predecessor's
///   finish (plus lag).
#[must_use]
pub fn violations(
    model: &GanttModel,
    id: RowId,
    start: NaiveDate,
    finish: NaiveDate,
) -> Vec<usize> {
    let cal = &model.calendar;
    let dates = |rid: RowId| -> Option<(NaiveDate, NaiveDate)> {
        if rid == id {
            Some((start, finish))
        } else {
            let r = model.rows.iter().find(|r| r.id == rid)?;
            Some((r.start, r.drawn_finish()))
        }
    };
    let mut out = Vec::new();
    for (i, link) in model.links.iter().enumerate() {
        if link.from != id && link.to != id {
            continue;
        }
        let (Some((ps, pf)), Some((ss, sf))) = (dates(link.from), dates(link.to)) else {
            continue;
        };
        let broken = match link.kind {
            LinkKind::FinishToStart => cal
                .shift_working_days(pf, 1 + link.lag_days)
                .is_some_and(|earliest| ss < earliest),
            LinkKind::StartToStart => cal
                .shift_working_days(ps, link.lag_days)
                .is_some_and(|earliest| ss < earliest),
            LinkKind::FinishToFinish => cal
                .shift_working_days(pf, link.lag_days)
                .is_some_and(|earliest| sf < earliest),
        };
        if broken {
            out.push(i);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Link;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap_or_default()
    }

    fn fixture_a() -> GanttModel {
        GanttModel {
            rows: vec![
                Row::task(1, "A", "A", d(2026, 11, 2), d(2026, 11, 4)),
                Row::task(2, "B", "B", d(2026, 11, 5), d(2026, 11, 6)),
                Row::task(3, "C", "C", d(2026, 11, 5), d(2026, 11, 10)),
                Row::task(4, "D", "D", d(2026, 11, 11), d(2026, 11, 12)),
                Row::milestone(5, "M", "M", d(2026, 11, 12)),
                Row::summary(6, "S", "S", d(2026, 11, 2), d(2026, 11, 12)),
            ],
            links: vec![
                Link::fs(1, 2),
                Link::fs(1, 3),
                Link::fs(2, 4),
                Link::fs(3, 4),
                Link::new(4, 5, LinkKind::FinishToFinish),
            ],
            ..GanttModel::default()
        }
    }

    #[test]
    fn move_keeps_working_days_and_snaps() {
        let m = fixture_a();
        let cal = &m.calendar;
        // B (Thu-Fri) moved +2 calendar days lands on Sat: snaps to Mon 9,
        // keeps 2 working days: Mon 9 - Tue 10.
        assert_eq!(
            moved(cal, &m.rows[1], 2),
            Some((d(2026, 11, 9), d(2026, 11, 10)))
        );
        // Moved -1 lands on Wed 4.
        assert_eq!(
            moved(cal, &m.rows[1], -1),
            Some((d(2026, 11, 4), d(2026, 11, 5)))
        );
        // C (4 working days) moved +1: Fri 6 to Wed 11.
        assert_eq!(
            moved(cal, &m.rows[2], 1),
            Some((d(2026, 11, 6), d(2026, 11, 11)))
        );
        assert_eq!(
            moved(cal, &m.rows[2], 0),
            Some((d(2026, 11, 5), d(2026, 11, 10)))
        );
        // Milestone keeps start = finish; summaries cannot move.
        assert_eq!(
            moved(cal, &m.rows[4], 1),
            Some((d(2026, 11, 13), d(2026, 11, 13)))
        );
        assert_eq!(moved(cal, &m.rows[5], 1), None);
    }

    #[test]
    fn nudge_by_working_days() {
        let m = fixture_a();
        let cal = &m.calendar;
        // B Thu 5 - Fri 6, +1 working day: Fri 6 - Mon 9.
        assert_eq!(
            nudged(cal, &m.rows[1], 1),
            Some((d(2026, 11, 6), d(2026, 11, 9)))
        );
        assert_eq!(
            nudged(cal, &m.rows[1], -1),
            Some((d(2026, 11, 4), d(2026, 11, 5)))
        );
        assert_eq!(nudged_finish(cal, &m.rows[1], 1), Some(d(2026, 11, 9)));
        // Cannot shrink below one day.
        assert_eq!(nudged_finish(cal, &m.rows[1], -5), Some(d(2026, 11, 5)));
        assert_eq!(nudged_finish(cal, &m.rows[4], 1), None);
    }

    #[test]
    fn resize_snaps_back_and_clamps() {
        let m = fixture_a();
        let cal = &m.calendar;
        // Dropped on Sun 8: snaps back to Fri 6.
        assert_eq!(
            resized(cal, &m.rows[2], d(2026, 11, 8)),
            Some(d(2026, 11, 6))
        );
        assert_eq!(
            resized(cal, &m.rows[2], d(2026, 11, 12)),
            Some(d(2026, 11, 12))
        );
        // Before the start: one day.
        assert_eq!(
            resized(cal, &m.rows[2], d(2026, 11, 1)),
            Some(d(2026, 11, 5))
        );
        assert_eq!(resized(cal, &m.rows[4], d(2026, 11, 20)), None);
    }

    #[test]
    fn violations_follow_link_rules() {
        let m = fixture_a();
        // As planned: nothing broken.
        assert!(violations(&m, 3, d(2026, 11, 5), d(2026, 11, 10)).is_empty());
        // C one day longer collides with D (FS link index 3).
        assert_eq!(violations(&m, 3, d(2026, 11, 5), d(2026, 11, 11)), vec![3]);
        // B starting on A's last day breaks A -> B (index 0).
        assert_eq!(violations(&m, 2, d(2026, 11, 4), d(2026, 11, 5)), vec![0]);
        // D moved later is fine for its predecessors but breaks FF to the
        // milestone (D finishes after M).
        assert_eq!(violations(&m, 4, d(2026, 11, 12), d(2026, 11, 13)), vec![4]);
    }
}
