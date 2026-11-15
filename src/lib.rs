//! # egui_gantt
//!
//! An interactive Gantt chart widget for [egui](https://github.com/emilk/egui).
//!
//! - Working-day calendar: weekends, holidays and closures are shaded and
//!   hatched; durations count working days.
//! - Task bars with progress, milestones, summary brackets.
//! - Finish-to-start, start-to-start and finish-to-finish arrows with lag.
//! - Critical items marked by a thick outline (not by colour alone).
//! - Baseline ghost bars, today line, sticky task pane and two-row time axis.
//! - Drag bars to move them, drag the right end to resize, drag the round
//!   handle onto another row to link, drag the pane edge, collapse the tree.
//!   Moves snap to working days and report which links they would break.
//! - Keyboard: arrows to select and collapse, Enter to open, Alt+arrows to
//!   move, Alt+Shift+arrows to change the duration.
//! - Only visible rows, days and links are drawn.
//!
//! The widget does not schedule and never changes the model. Give it dates
//! (from your scheduler or data) in a [`GanttModel`], keep a [`GanttState`]
//! across frames, read [`GanttEvent`]s back and apply the ones you accept.
//!
//! ```no_run
//! use chrono::NaiveDate;
//! use egui_gantt::{Gantt, GanttModel, GanttState, Link, Row};
//!
//! fn ui(ui: &mut egui::Ui, state: &mut GanttState) {
//!     let d = |m, day| NaiveDate::from_ymd_opt(2026, m, day).unwrap_or_default();
//!     let model = GanttModel {
//!         rows: vec![
//!             Row::task(1, "A", "Design", d(11, 2), d(11, 4)).critical(true),
//!             Row::task(2, "B", "Build", d(11, 5), d(11, 10)),
//!             Row::milestone(3, "M1", "Release", d(11, 11)),
//!         ],
//!         links: vec![Link::fs(1, 2), Link::fs(2, 3)],
//!         ..GanttModel::default()
//!     };
//!     let out = Gantt::new(&model).show(ui, state);
//!     for event in out.events {
//!         println!("{event:?}");
//!     }
//! }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod calendar;
pub mod edit;
pub mod layout;
pub mod model;
pub mod style;
pub mod widget;

pub use calendar::{Calendar, DayKind};
pub use layout::{Geometry, TimeScale, Zoom};
pub use model::{BaselineBar, GanttModel, Link, LinkKind, ModelIssue, Row, RowId, RowKind};
pub use style::GanttStyle;
pub use widget::{Gantt, GanttEvent, GanttResponse, GanttState};
