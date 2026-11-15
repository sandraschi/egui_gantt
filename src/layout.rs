//! Pure geometry: where bars, arrows and axis ticks go. No egui painting
//! here, so all of it is unit-tested.
//!
//! Coordinates are in "chart space": x = 0 is the start of the scale's
//! origin date, y = 0 is the top of the first row. The widget translates to
//! screen space.

use crate::model::{GanttModel, LinkKind, Row, RowId, RowKind};
use chrono::{Datelike, Days, NaiveDate};
use egui::{Pos2, Rect};
use std::collections::BTreeSet;
use std::ops::Range;

/// Horizontal gap before an arrow turns.
pub const LINK_STUB: f32 = 8.0;
/// Arrowhead length.
pub const ARROW_SIZE: f32 = 6.0;
/// Hard cap on axis segments, so a huge range cannot allocate without bound.
const MAX_TICKS: usize = 20_000;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Named zoom levels. The widget zooms continuously; these are presets and
/// decide which axis labels are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zoom {
    /// Days visible: top row weeks, bottom row days.
    Day,
    /// Weeks visible: top row months, bottom row ISO weeks.
    Week,
    /// Months visible: top row years, bottom row months.
    Month,
}

impl Zoom {
    /// Pixels per day for this preset.
    #[must_use]
    pub fn px_per_day(self) -> f32 {
        match self {
            Zoom::Day => 32.0,
            Zoom::Week => 12.0,
            Zoom::Month => 4.0,
        }
    }

    /// Which preset's axis fits a continuous zoom value.
    #[must_use]
    pub fn from_px_per_day(px_per_day: f32) -> Self {
        if px_per_day >= 20.0 {
            Zoom::Day
        } else if px_per_day >= 7.0 {
            Zoom::Week
        } else {
            Zoom::Month
        }
    }
}

/// Maps dates to x positions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeScale {
    /// Date at x = 0.
    pub origin: NaiveDate,
    /// Width of one day.
    pub px_per_day: f32,
}

impl TimeScale {
    /// x of the start (midnight) of `date`.
    #[must_use]
    pub fn x_of(&self, date: NaiveDate) -> f32 {
        (date - self.origin).num_days() as f32 * self.px_per_day
    }

    /// x of the end of `date` (start of the next day).
    #[must_use]
    pub fn x_after(&self, date: NaiveDate) -> f32 {
        self.x_of(date) + self.px_per_day
    }

    /// Date whose column contains `x`. `None` on date overflow or a zero scale.
    #[must_use]
    pub fn date_at(&self, x: f32) -> Option<NaiveDate> {
        if self.px_per_day <= 0.0 || !x.is_finite() {
            return None;
        }
        let days = (x / self.px_per_day).floor();
        if days >= 0.0 {
            self.origin.checked_add_days(Days::new(days as u64))
        } else {
            self.origin.checked_sub_days(Days::new((-days) as u64))
        }
    }
}

/// Row and bar sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    /// Height of one row.
    pub row_height: f32,
    /// Height of a task bar.
    pub bar_height: f32,
}

impl Default for Geometry {
    fn default() -> Self {
        Self {
            row_height: 28.0,
            bar_height: 14.0,
        }
    }
}

impl Geometry {
    /// Top of row `index`.
    #[must_use]
    pub fn row_top(&self, index: usize) -> f32 {
        index as f32 * self.row_height
    }

    /// Vertical centre of the bar in row `index`. Slightly above the row
    /// centre so a baseline bar fits underneath.
    #[must_use]
    pub fn bar_center_y(&self, index: usize) -> f32 {
        self.row_top(index) + self.row_height / 2.0 - 2.0
    }

    /// Bar rectangle of a task or summary. For milestones, the bounding box
    /// of the diamond.
    #[must_use]
    pub fn bar_rect(&self, scale: &TimeScale, index: usize, row: &Row) -> Rect {
        let cy = self.bar_center_y(index);
        match row.kind {
            RowKind::Task => {
                let h = self.bar_height / 2.0;
                Rect::from_min_max(
                    Pos2::new(scale.x_of(row.start), cy - h),
                    Pos2::new(scale.x_after(row.drawn_finish()), cy + h),
                )
            }
            RowKind::Summary => Rect::from_min_max(
                Pos2::new(scale.x_of(row.start), cy - self.bar_height / 2.0),
                Pos2::new(
                    scale.x_after(row.drawn_finish()),
                    cy - self.bar_height / 2.0 + 6.0,
                ),
            ),
            RowKind::Milestone => {
                let c = self.milestone_center(scale, index, row);
                let h = self.milestone_half(scale);
                Rect::from_center_size(c, egui::vec2(2.0 * h, 2.0 * h))
            }
        }
    }

    /// Centre of a milestone diamond: the middle of its day.
    #[must_use]
    pub fn milestone_center(&self, scale: &TimeScale, index: usize, row: &Row) -> Pos2 {
        Pos2::new(
            scale.x_of(row.start) + scale.px_per_day / 2.0,
            self.bar_center_y(index),
        )
    }

    /// Half the diagonal of a milestone diamond.
    #[must_use]
    pub fn milestone_half(&self, _scale: &TimeScale) -> f32 {
        self.bar_height / 2.0 + 1.0
    }

    /// Diamond corners (top, right, bottom, left).
    #[must_use]
    pub fn milestone_diamond(&self, scale: &TimeScale, index: usize, row: &Row) -> [Pos2; 4] {
        let c = self.milestone_center(scale, index, row);
        let h = self.milestone_half(scale);
        [
            Pos2::new(c.x, c.y - h),
            Pos2::new(c.x + h, c.y),
            Pos2::new(c.x, c.y + h),
            Pos2::new(c.x - h, c.y),
        ]
    }

    /// Where arrows attach to the start of a row.
    #[must_use]
    pub fn anchor_start(&self, scale: &TimeScale, index: usize, row: &Row) -> Pos2 {
        match row.kind {
            RowKind::Milestone => self.milestone_diamond(scale, index, row)[3],
            _ => Pos2::new(scale.x_of(row.start), self.bar_center_y(index)),
        }
    }

    /// Where arrows attach to the finish of a row.
    #[must_use]
    pub fn anchor_finish(&self, scale: &TimeScale, index: usize, row: &Row) -> Pos2 {
        match row.kind {
            RowKind::Milestone => self.milestone_diamond(scale, index, row)[1],
            _ => Pos2::new(scale.x_after(row.drawn_finish()), self.bar_center_y(index)),
        }
    }

    /// Orthogonal arrow path. The last point is the arrow tip.
    ///
    /// - Finish-to-start: out of the predecessor's right end, into the
    ///   successor's left end; if there is no room, it drops to the row
    ///   boundary and doubles back.
    /// - Start-to-start: out of both left ends, joined left of both.
    /// - Finish-to-finish: out of both right ends, joined right of both.
    #[must_use]
    pub fn link_path(
        &self,
        scale: &TimeScale,
        from_index: usize,
        from: &Row,
        to_index: usize,
        to: &Row,
        kind: LinkKind,
    ) -> Vec<Pos2> {
        let pts = match kind {
            LinkKind::FinishToStart => {
                let p = self.anchor_finish(scale, from_index, from);
                let q = self.anchor_start(scale, to_index, to);
                if q.x - LINK_STUB >= p.x + LINK_STUB || (p.y - q.y).abs() < f32::EPSILON {
                    let x = (p.x + LINK_STUB).min(q.x - LINK_STUB).max(p.x);
                    vec![p, Pos2::new(x, p.y), Pos2::new(x, q.y), q]
                } else {
                    let mid_y = if to_index > from_index {
                        self.row_top(to_index)
                    } else {
                        self.row_top(from_index)
                    };
                    vec![
                        p,
                        Pos2::new(p.x + LINK_STUB, p.y),
                        Pos2::new(p.x + LINK_STUB, mid_y),
                        Pos2::new(q.x - LINK_STUB, mid_y),
                        Pos2::new(q.x - LINK_STUB, q.y),
                        q,
                    ]
                }
            }
            LinkKind::StartToStart => {
                let p = self.anchor_start(scale, from_index, from);
                let q = self.anchor_start(scale, to_index, to);
                let x = p.x.min(q.x) - LINK_STUB;
                vec![p, Pos2::new(x, p.y), Pos2::new(x, q.y), q]
            }
            LinkKind::FinishToFinish => {
                let p = self.anchor_finish(scale, from_index, from);
                let q = self.anchor_finish(scale, to_index, to);
                let x = p.x.max(q.x) + LINK_STUB;
                vec![p, Pos2::new(x, p.y), Pos2::new(x, q.y), q]
            }
        };
        dedup(pts)
    }

    /// Rows whose band intersects the vertical window `[top, top + height)`
    /// in chart space.
    #[must_use]
    pub fn visible_rows(&self, top: f32, height: f32, count: usize) -> Range<usize> {
        if count == 0 || self.row_height <= 0.0 || height <= 0.0 {
            return 0..0;
        }
        let first = (top.max(0.0) / self.row_height).floor() as usize;
        let last = ((top + height) / self.row_height).ceil().max(0.0) as usize;
        first.min(count)..last.min(count)
    }
}

/// Remove consecutive duplicate points.
fn dedup(points: Vec<Pos2>) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::with_capacity(points.len());
    for p in points {
        if out.last().is_none_or(|q| q.distance(p) > 0.01) {
            out.push(p);
        }
    }
    out
}

/// Arrowhead triangle (tip first) for the last segment of `path`.
#[must_use]
pub fn arrowhead(path: &[Pos2]) -> Option<[Pos2; 3]> {
    let n = path.len();
    if n < 2 {
        return None;
    }
    let tip = path[n - 1];
    let prev = path[n - 2];
    let dir = (tip - prev).normalized();
    if !dir.x.is_finite() || !dir.y.is_finite() {
        return None;
    }
    let back = tip - dir * ARROW_SIZE;
    let side = egui::vec2(-dir.y, dir.x) * (ARROW_SIZE * 0.55);
    Some([tip, back + side, back - side])
}

/// One labelled span on an axis row.
#[derive(Clone, Debug, PartialEq)]
pub struct Tick {
    /// Left edge (chart space).
    pub x0: f32,
    /// Right edge (chart space).
    pub x1: f32,
    /// Text.
    pub label: String,
}

/// Axis ticks for days `first ..< end` at a zoom level. Returns
/// `(top_row, bottom_row)`.
#[must_use]
pub fn axis(
    scale: &TimeScale,
    first: NaiveDate,
    end: NaiveDate,
    zoom: Zoom,
) -> (Vec<Tick>, Vec<Tick>) {
    match zoom {
        Zoom::Day => (
            segments(scale, first, end, next_monday, |d| {
                format!("W{} {} {}", d.iso_week().week(), month_name(d), d.day())
            }),
            segments(scale, first, end, |d| d.succ_opt(), |d| d.day().to_string()),
        ),
        Zoom::Week => (
            segments(scale, first, end, first_of_next_month, |d| {
                format!("{} {}", month_name(d), d.year())
            }),
            segments(scale, first, end, next_monday, |d| {
                format!("W{}", d.iso_week().week())
            }),
        ),
        Zoom::Month => (
            segments(scale, first, end, first_of_next_year, |d| {
                d.year().to_string()
            }),
            segments(scale, first, end, first_of_next_month, |d| {
                month_name(d).to_string()
            }),
        ),
    }
}

fn segments(
    scale: &TimeScale,
    first: NaiveDate,
    end: NaiveDate,
    next: impl Fn(NaiveDate) -> Option<NaiveDate>,
    label: impl Fn(NaiveDate) -> String,
) -> Vec<Tick> {
    let mut out = Vec::new();
    let mut cur = first;
    while cur < end && out.len() < MAX_TICKS {
        let Some(nb) = next(cur) else { break };
        let nb = nb.min(end);
        if nb <= cur {
            break;
        }
        out.push(Tick {
            x0: scale.x_of(cur),
            x1: scale.x_of(nb),
            label: label(cur),
        });
        cur = nb;
    }
    out
}

fn month_name(d: NaiveDate) -> &'static str {
    MONTHS.get(d.month0() as usize).copied().unwrap_or("?")
}

fn next_monday(d: NaiveDate) -> Option<NaiveDate> {
    let ahead = 7 - d.weekday().num_days_from_monday();
    d.checked_add_days(Days::new(u64::from(ahead)))
}

fn first_of_next_month(d: NaiveDate) -> Option<NaiveDate> {
    if d.month() == 12 {
        NaiveDate::from_ymd_opt(d.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(d.year(), d.month() + 1, 1)
    }
}

fn first_of_next_year(d: NaiveDate) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(d.year() + 1, 1, 1)
}

/// True if row `index` has children (the next row is deeper).
#[must_use]
pub fn has_children(rows: &[Row], index: usize) -> bool {
    match (rows.get(index), rows.get(index + 1)) {
        (Some(r), Some(next)) => next.depth > r.depth,
        _ => false,
    }
}

/// Indices of the rows to show: children of collapsed rows are hidden, and
/// with `critical_only` only critical rows and summaries remain.
#[must_use]
pub fn display_rows(rows: &[Row], collapsed: &BTreeSet<RowId>, critical_only: bool) -> Vec<usize> {
    let mut out = Vec::with_capacity(rows.len());
    let mut hide_deeper_than: Option<u8> = None;
    for (i, r) in rows.iter().enumerate() {
        if let Some(depth) = hide_deeper_than {
            if r.depth > depth {
                continue;
            }
            hide_deeper_than = None;
        }
        if collapsed.contains(&r.id) && has_children(rows, i) {
            hide_deeper_than = Some(r.depth);
        }
        if critical_only && !(r.critical || r.kind == RowKind::Summary) {
            continue;
        }
        out.push(i);
    }
    out
}

/// Index of the parent of row `index` (the nearest earlier row that is
/// shallower).
#[must_use]
pub fn parent_of(rows: &[Row], index: usize) -> Option<usize> {
    let depth = rows.get(index)?.depth;
    (0..index).rev().find(|&i| rows[i].depth < depth)
}

/// Date range the chart covers: from the Monday on or before one week
/// before the earliest date, to three weeks after the latest (exclusive).
/// An empty model shows four weeks from the Monday of `today`'s week.
#[must_use]
pub fn chart_range(model: &GanttModel, today: NaiveDate) -> (NaiveDate, NaiveDate) {
    let (lo, hi) = match model.date_range() {
        Some((lo, hi)) => (lo.min(today), hi.max(today)),
        None => (today, today),
    };
    let lo = lo.checked_sub_days(Days::new(7)).unwrap_or(lo);
    let start = lo
        .checked_sub_days(Days::new(u64::from(lo.weekday().num_days_from_monday())))
        .unwrap_or(lo);
    let end = hi.checked_add_days(Days::new(22)).unwrap_or(hi);
    (
        start,
        end.max(start.checked_add_days(Days::new(28)).unwrap_or(end)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::Calendar;
    use crate::model::Row;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap_or_default()
    }

    /// PM_SPEC fixture A on a Mon-Fri calendar from Mon 2 Nov 2026:
    /// A 3, B 2, C 4, D 2, E 3 working days.
    fn fixture_a() -> Vec<Row> {
        vec![
            Row::task(1, "A", "A", d(2026, 11, 2), d(2026, 11, 4)),
            Row::task(2, "B", "B", d(2026, 11, 5), d(2026, 11, 6)),
            Row::task(3, "C", "C", d(2026, 11, 5), d(2026, 11, 10)),
            Row::task(4, "D", "D", d(2026, 11, 11), d(2026, 11, 12)),
            Row::task(5, "E", "E", d(2026, 11, 13), d(2026, 11, 17)),
        ]
    }

    fn scale() -> TimeScale {
        TimeScale {
            origin: d(2026, 11, 2),
            px_per_day: 32.0,
        }
    }

    #[test]
    fn fixture_a_dates_match_working_days() {
        let cal = Calendar::new();
        let rows = fixture_a();
        let durations = [3, 2, 4, 2, 3];
        for (r, n) in rows.iter().zip(durations) {
            assert_eq!(cal.finish_for(r.start, n), Some(r.finish), "row {}", r.key);
            assert_eq!(cal.working_days(r.start, r.finish), n);
        }
    }

    #[test]
    fn bar_rects_follow_the_scale() {
        let g = Geometry::default();
        let s = scale();
        let rows = fixture_a();
        let a = g.bar_rect(&s, 0, &rows[0]);
        assert_eq!(a.left(), 0.0);
        assert_eq!(a.right(), 96.0);
        // C spans Thu 5 to Tue 10 including a weekend: 6 calendar days.
        let c = g.bar_rect(&s, 2, &rows[2]);
        assert_eq!(c.left(), 3.0 * 32.0);
        assert_eq!(c.right(), 9.0 * 32.0);
        assert!((c.center().y - (2.0 * 28.0 + 12.0)).abs() < 0.01);
    }

    #[test]
    fn date_at_inverts_x_of() {
        let s = scale();
        for day in 0..40u64 {
            let date = d(2026, 11, 2)
                .checked_add_days(Days::new(day))
                .unwrap_or_default();
            let x = s.x_of(date);
            assert_eq!(s.date_at(x + 1.0), Some(date));
            assert_eq!(s.date_at(x + 31.0), Some(date));
        }
        assert_eq!(s.date_at(-1.0), Some(d(2026, 11, 1)));
        assert_eq!(
            TimeScale {
                px_per_day: 0.0,
                ..s
            }
            .date_at(5.0),
            None
        );
    }

    #[test]
    fn finish_to_start_with_room_is_three_segments() {
        let g = Geometry::default();
        let s = scale();
        let rows = fixture_a();
        // C (ends x=288) -> E (starts x=352): room for a direct elbow.
        let path = g.link_path(&s, 2, &rows[2], 4, &rows[4], LinkKind::FinishToStart);
        assert_eq!(path.len(), 4);
        assert_eq!(path[0], Pos2::new(288.0, g.bar_center_y(2)));
        assert_eq!(path[3], Pos2::new(352.0, g.bar_center_y(4)));
        assert_eq!(path[1].x, 296.0);
    }

    #[test]
    fn finish_to_start_without_room_doubles_back() {
        let g = Geometry::default();
        let s = scale();
        let rows = fixture_a();
        // A ends at x=96, B starts at x=96: no room, so it detours.
        let path = g.link_path(&s, 0, &rows[0], 1, &rows[1], LinkKind::FinishToStart);
        assert_eq!(path.len(), 6);
        assert_eq!(path[2].y, g.row_top(1));
        assert_eq!(path[3].x, 96.0 - LINK_STUB);
        assert_eq!(path[5], Pos2::new(96.0, g.bar_center_y(1)));
    }

    #[test]
    fn start_and_finish_links() {
        let g = Geometry::default();
        let s = scale();
        let rows = fixture_a();
        let ss = g.link_path(&s, 1, &rows[1], 2, &rows[2], LinkKind::StartToStart);
        assert_eq!(ss[1].x, 96.0 - LINK_STUB);
        let ff = g.link_path(&s, 1, &rows[1], 2, &rows[2], LinkKind::FinishToFinish);
        assert_eq!(ff[1].x, 288.0 + LINK_STUB);
        assert_eq!(
            ff.last().copied(),
            Some(Pos2::new(288.0, g.bar_center_y(2)))
        );
    }

    #[test]
    fn milestone_anchors_are_diamond_tips() {
        let g = Geometry::default();
        let s = scale();
        let m = Row::milestone(9, "M1", "Release", d(2026, 11, 17));
        let c = g.milestone_center(&s, 5, &m);
        assert_eq!(c.x, 15.0 * 32.0 + 16.0);
        assert_eq!(g.anchor_start(&s, 5, &m).x, c.x - 8.0);
        assert_eq!(g.anchor_finish(&s, 5, &m).x, c.x + 8.0);
    }

    #[test]
    fn arrowhead_points_along_last_segment() {
        let head = arrowhead(&[Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0)]);
        let Some([tip, a, b]) = head else {
            unreachable!("two points always give a head")
        };
        assert_eq!(tip, Pos2::new(10.0, 0.0));
        assert!((a.x - 4.0).abs() < 0.01 && (b.x - 4.0).abs() < 0.01);
        assert!(a.y > 0.0 && b.y < 0.0);
        assert!(arrowhead(&[Pos2::ZERO]).is_none());
    }

    #[test]
    fn visible_rows_clamp() {
        let g = Geometry::default();
        assert_eq!(g.visible_rows(0.0, 100.0, 10), 0..4);
        assert_eq!(g.visible_rows(56.0, 28.0, 10), 2..3);
        assert_eq!(g.visible_rows(250.0, 500.0, 10), 8..10);
        assert_eq!(g.visible_rows(0.0, 100.0, 0), 0..0);
    }

    #[test]
    fn day_axis_labels() {
        let s = scale();
        let (top, bottom) = axis(&s, d(2026, 11, 2), d(2026, 11, 16), Zoom::Day);
        assert_eq!(bottom.len(), 14);
        assert_eq!(bottom[0].label, "2");
        assert_eq!(bottom[0].x1, 32.0);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].label, "W45 Nov 2");
        assert_eq!(top[1].label, "W46 Nov 9");
        assert_eq!(top[1].x0, 7.0 * 32.0);
    }

    #[test]
    fn week_and_month_axis_labels() {
        let s = TimeScale {
            origin: d(2026, 11, 2),
            px_per_day: 12.0,
        };
        let (top, bottom) = axis(&s, d(2026, 11, 2), d(2027, 1, 11), Zoom::Week);
        assert_eq!(top[0].label, "Nov 2026");
        assert_eq!(top[2].label, "Jan 2027");
        assert_eq!(bottom[0].label, "W45");
        // 2026 has 53 ISO weeks: Mon 28 Dec 2026 is W53.
        assert!(bottom.iter().any(|t| t.label == "W53"));
        let (years, months) = axis(&s, d(2026, 11, 2), d(2027, 3, 1), Zoom::Month);
        assert_eq!(years.len(), 2);
        assert_eq!(months[0].label, "Nov");
        assert_eq!(months.len(), 4);
    }

    #[test]
    fn chart_range_pads_to_monday() {
        let model = GanttModel {
            rows: fixture_a(),
            ..GanttModel::default()
        };
        let (start, end) = chart_range(&model, d(2026, 11, 5));
        assert_eq!(start, d(2026, 10, 26));
        assert_eq!(end, d(2026, 12, 9));
        let (s2, e2) = chart_range(&GanttModel::default(), d(2026, 11, 5));
        assert_eq!(s2, d(2026, 10, 26));
        assert_eq!(e2, d(2026, 11, 27));
    }

    #[test]
    fn collapse_hides_descendants_only() {
        let rows = vec![
            Row::summary(1, "E1", "Epic", d(2026, 11, 2), d(2026, 11, 9)),
            Row::task(2, "S", "Story", d(2026, 11, 2), d(2026, 11, 4)).depth(1),
            Row::task(3, "T", "Sub", d(2026, 11, 2), d(2026, 11, 3)).depth(2),
            Row::task(4, "S2", "Story 2", d(2026, 11, 5), d(2026, 11, 9))
                .depth(1)
                .critical(true),
            Row::task(5, "X", "Other", d(2026, 11, 2), d(2026, 11, 3)),
        ];
        let none = BTreeSet::new();
        assert_eq!(display_rows(&rows, &none, false), vec![0, 1, 2, 3, 4]);
        let story = BTreeSet::from([2]);
        assert_eq!(display_rows(&rows, &story, false), vec![0, 1, 3, 4]);
        let epic = BTreeSet::from([1]);
        assert_eq!(display_rows(&rows, &epic, false), vec![0, 4]);
        // Collapsing a leaf does nothing.
        let leaf = BTreeSet::from([5]);
        assert_eq!(display_rows(&rows, &leaf, false), vec![0, 1, 2, 3, 4]);
        assert_eq!(display_rows(&rows, &none, true), vec![0, 3]);
        assert!(has_children(&rows, 0) && has_children(&rows, 1));
        assert!(!has_children(&rows, 2) && !has_children(&rows, 4));
        assert_eq!(parent_of(&rows, 2), Some(1));
        assert_eq!(parent_of(&rows, 3), Some(0));
        assert_eq!(parent_of(&rows, 4), None);
    }

    #[test]
    fn zoom_presets_round_trip() {
        for z in [Zoom::Day, Zoom::Week, Zoom::Month] {
            assert_eq!(Zoom::from_px_per_day(z.px_per_day()), z);
        }
    }
}
