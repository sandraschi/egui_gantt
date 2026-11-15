//! What the widget shows. The widget never computes a schedule: the caller
//! hands it dates (from a scheduler, a database, or by hand).

use crate::calendar::Calendar;
use chrono::NaiveDate;
use std::collections::HashSet;

/// Stable identifier of a row, chosen by the caller (e.g. a database id).
pub type RowId = u64;

/// How a row is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// A bar from `start` to `finish`.
    Task,
    /// A diamond on `start` (`finish` is ignored).
    Milestone,
    /// A summary bracket over its children (e.g. an epic).
    Summary,
}

/// One line of the chart.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Caller's id; used in links, baselines and events.
    pub id: RowId,
    /// Short key shown in the left pane, e.g. `BC-12`. May be empty.
    pub key: String,
    /// Title.
    pub label: String,
    /// Tree depth for indentation (0 = top level).
    pub depth: u8,
    /// Bar, milestone or summary.
    pub kind: RowKind,
    /// First day (inclusive).
    pub start: NaiveDate,
    /// Last day (inclusive). For milestones equal to `start`.
    pub finish: NaiveDate,
    /// Done fraction, 0.0 to 1.0. Values outside are clamped when drawn.
    pub progress: f32,
    /// On the critical path. Drawn with a thick outline, not by colour alone.
    pub critical: bool,
    /// Extra tooltip text (e.g. assignee, float). May be empty.
    pub detail: String,
}

impl Row {
    /// A task bar.
    #[must_use]
    pub fn task(
        id: RowId,
        key: impl Into<String>,
        label: impl Into<String>,
        start: NaiveDate,
        finish: NaiveDate,
    ) -> Self {
        Self {
            id,
            key: key.into(),
            label: label.into(),
            depth: 0,
            kind: RowKind::Task,
            start,
            finish,
            progress: 0.0,
            critical: false,
            detail: String::new(),
        }
    }

    /// A milestone on one date.
    #[must_use]
    pub fn milestone(
        id: RowId,
        key: impl Into<String>,
        label: impl Into<String>,
        date: NaiveDate,
    ) -> Self {
        Self {
            kind: RowKind::Milestone,
            ..Self::task(id, key, label, date, date)
        }
    }

    /// A summary bracket.
    #[must_use]
    pub fn summary(
        id: RowId,
        key: impl Into<String>,
        label: impl Into<String>,
        start: NaiveDate,
        finish: NaiveDate,
    ) -> Self {
        Self {
            kind: RowKind::Summary,
            ..Self::task(id, key, label, start, finish)
        }
    }

    /// Set the tree depth.
    #[must_use]
    pub fn depth(mut self, depth: u8) -> Self {
        self.depth = depth;
        self
    }

    /// Set the done fraction.
    #[must_use]
    pub fn progress(mut self, progress: f32) -> Self {
        self.progress = progress;
        self
    }

    /// Mark as critical.
    #[must_use]
    pub fn critical(mut self, critical: bool) -> Self {
        self.critical = critical;
        self
    }

    /// Set the tooltip detail line.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    /// The last day as drawn: never before `start`, and equal to `start`
    /// for milestones.
    #[must_use]
    pub fn drawn_finish(&self) -> NaiveDate {
        if self.kind == RowKind::Milestone || self.finish < self.start {
            self.start
        } else {
            self.finish
        }
    }
}

/// Dependency type between two rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// Successor starts after the predecessor finishes.
    FinishToStart,
    /// Successor starts with the predecessor.
    StartToStart,
    /// Successor finishes with the predecessor.
    FinishToFinish,
}

/// An arrow from one row to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// Predecessor row.
    pub from: RowId,
    /// Successor row.
    pub to: RowId,
    /// Dependency type.
    pub kind: LinkKind,
    /// Lag in working days (shown as a label when not 0).
    pub lag_days: i32,
    /// On the critical path.
    pub critical: bool,
}

impl Link {
    /// Finish-to-start link without lag.
    #[must_use]
    pub fn fs(from: RowId, to: RowId) -> Self {
        Self {
            from,
            to,
            kind: LinkKind::FinishToStart,
            lag_days: 0,
            critical: false,
        }
    }

    /// Link of any kind without lag.
    #[must_use]
    pub fn new(from: RowId, to: RowId, kind: LinkKind) -> Self {
        Self {
            kind,
            ..Self::fs(from, to)
        }
    }

    /// Set the lag.
    #[must_use]
    pub fn lag(mut self, days: i32) -> Self {
        self.lag_days = days;
        self
    }

    /// Mark as critical.
    #[must_use]
    pub fn critical(mut self, critical: bool) -> Self {
        self.critical = critical;
        self
    }
}

/// A saved plan for one row, drawn as a thin ghost bar under the live bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaselineBar {
    /// Row this belongs to.
    pub row: RowId,
    /// Planned first day.
    pub start: NaiveDate,
    /// Planned last day (inclusive).
    pub finish: NaiveDate,
}

/// Everything the widget draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GanttModel {
    /// Rows in display order (parents before children).
    pub rows: Vec<Row>,
    /// Dependency arrows.
    pub links: Vec<Link>,
    /// Working calendar used for shading and the duration column.
    pub calendar: Calendar,
    /// Optional baseline bars.
    pub baseline: Vec<BaselineBar>,
    /// Date of the today line. `None` uses the local clock.
    pub today: Option<NaiveDate>,
}

/// A problem found by [`GanttModel::validate`]. The widget still draws a
/// model with problems (rows are clamped, bad links skipped).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelIssue {
    /// Two rows share an id.
    DuplicateRowId(RowId),
    /// A task or summary finishes before it starts.
    FinishBeforeStart(RowId),
    /// A link names a row that does not exist.
    UnknownLinkEndpoint {
        /// Predecessor id as given.
        from: RowId,
        /// Successor id as given.
        to: RowId,
    },
    /// A link from a row to itself.
    SelfLink(RowId),
    /// A baseline names a row that does not exist.
    UnknownBaselineRow(RowId),
}

impl GanttModel {
    /// Earliest and latest drawn day over rows and baseline.
    #[must_use]
    pub fn date_range(&self) -> Option<(NaiveDate, NaiveDate)> {
        let rows = self.rows.iter().map(|r| (r.start, r.drawn_finish()));
        let base = self
            .baseline
            .iter()
            .map(|b| (b.start, b.finish.max(b.start)));
        rows.chain(base)
            .fold(None, |acc: Option<(NaiveDate, NaiveDate)>, (s, f)| {
                Some(match acc {
                    None => (s, f),
                    Some((lo, hi)) => (lo.min(s), hi.max(f)),
                })
            })
    }

    /// Display index of a row id.
    #[must_use]
    pub fn index_of(&self, id: RowId) -> Option<usize> {
        self.rows.iter().position(|r| r.id == id)
    }

    /// List problems. An empty list means the model is consistent.
    #[must_use]
    pub fn validate(&self) -> Vec<ModelIssue> {
        let mut issues = Vec::new();
        let mut seen = HashSet::new();
        for r in &self.rows {
            if !seen.insert(r.id) {
                issues.push(ModelIssue::DuplicateRowId(r.id));
            }
            if r.kind != RowKind::Milestone && r.finish < r.start {
                issues.push(ModelIssue::FinishBeforeStart(r.id));
            }
        }
        for l in &self.links {
            if l.from == l.to {
                issues.push(ModelIssue::SelfLink(l.from));
            } else if !seen.contains(&l.from) || !seen.contains(&l.to) {
                issues.push(ModelIssue::UnknownLinkEndpoint {
                    from: l.from,
                    to: l.to,
                });
            }
        }
        for b in &self.baseline {
            if !seen.contains(&b.row) {
                issues.push(ModelIssue::UnknownBaselineRow(b.row));
            }
        }
        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap_or_default()
    }

    #[test]
    fn validate_finds_each_issue() {
        let model = GanttModel {
            rows: vec![
                Row::task(1, "A", "a", d(2026, 11, 2), d(2026, 11, 4)),
                Row::task(1, "B", "dup", d(2026, 11, 2), d(2026, 11, 4)),
                Row::task(2, "C", "backwards", d(2026, 11, 5), d(2026, 11, 3)),
            ],
            links: vec![Link::fs(1, 9), Link::fs(2, 2)],
            baseline: vec![BaselineBar {
                row: 7,
                start: d(2026, 11, 2),
                finish: d(2026, 11, 3),
            }],
            ..GanttModel::default()
        };
        let issues = model.validate();
        assert!(issues.contains(&ModelIssue::DuplicateRowId(1)));
        assert!(issues.contains(&ModelIssue::FinishBeforeStart(2)));
        assert!(issues.contains(&ModelIssue::UnknownLinkEndpoint { from: 1, to: 9 }));
        assert!(issues.contains(&ModelIssue::SelfLink(2)));
        assert!(issues.contains(&ModelIssue::UnknownBaselineRow(7)));
    }

    #[test]
    fn range_and_drawn_finish() {
        let model = GanttModel {
            rows: vec![
                Row::task(1, "A", "a", d(2026, 11, 5), d(2026, 11, 9)),
                Row::milestone(2, "M", "m", d(2026, 11, 20)),
                Row::task(3, "B", "backwards", d(2026, 11, 3), d(2026, 11, 1)),
            ],
            ..GanttModel::default()
        };
        assert_eq!(model.date_range(), Some((d(2026, 11, 3), d(2026, 11, 20))));
        assert_eq!(model.rows[2].drawn_finish(), d(2026, 11, 3));
        assert_eq!(model.index_of(2), Some(1));
        assert_eq!(GanttModel::default().date_range(), None);
    }
}
