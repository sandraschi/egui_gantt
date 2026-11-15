# egui_gantt

Interactive Gantt chart widget for [egui](https://github.com/emilk/egui) 0.37.

![Critical path, baseline and progress](docs/critical-path.png)

![Austrian calendar over Christmas 2026 with a company closure](docs/calendar.png)

## What it does

- **Working-day calendar.** Weekends are shaded, public holidays and company closures are hatched differently, and holiday names show in tooltips. `Calendar::finish_for`, `next_working_day` and `working_days` do the date arithmetic for callers.
- **Rows.** Task bars with a progress fill, milestones (diamonds), summary brackets for epics, tree indentation.
- **Dependencies.** Finish-to-start, start-to-start and finish-to-finish arrows, routed orthogonally, with lag labels.
- **Critical path.** Critical bars get a thick outline and critical arrows are thicker, so the path does not depend on colour alone.
- **Baseline.** Thin ghost bars under the live bars show the saved plan, so slip is visible at a glance.
- **Layout.**
  - Sticky task pane: key, title, working days, percent done.
  - Two-row time axis: weeks over days, months over ISO weeks, or years over months.
  - Today line.
- **Interaction.**
  - Click selects and double-click opens, both reported as events. Tooltips on bars.
  - Wheel scrolls rows, Shift+wheel scrolls time, Alt+wheel zooms time around the pointer. Ctrl+wheel is left alone so the host app's UI zoom keeps working.
- **Scales.** Only visible rows, days and arrows are drawn.
- **Contrast.** The built-in light and dark styles are tested for 7:1 text contrast and 3:1 graphics contrast.

The widget does not schedule. Give it dates from your scheduler, database or hand, and read events back.

## Use

```toml
[dependencies]
egui_gantt = { git = "https://github.com/sandraschi/egui_gantt" }
```

```rust
use chrono::NaiveDate;
use egui_gantt::{Gantt, GanttEvent, GanttModel, GanttState, Link, Row};

fn show(ui: &mut egui::Ui, state: &mut GanttState) {
    let d = |m, day| NaiveDate::from_ymd_opt(2026, m, day).unwrap_or_default();
    let model = GanttModel {
        rows: vec![
            Row::task(1, "A", "Design", d(11, 2), d(11, 4)).critical(true).progress(1.0),
            Row::task(2, "B", "Build", d(11, 5), d(11, 10)).critical(true),
            Row::milestone(3, "M1", "Release", d(11, 11)),
        ],
        links: vec![Link::fs(1, 2).critical(true), Link::fs(2, 3)],
        ..GanttModel::default()
    };
    for event in Gantt::new(&model).show(ui, state).events {
        if let GanttEvent::Opened(id) = event {
            println!("open row {id}");
        }
    }
}
```

Keep one `GanttState` per chart across frames (zoom, scroll, selection). Use `GanttStyle` to match your own theme.

## Demo

```
cargo run --example basic
```

It shows the two test schedules from the taskcraft spec:
- **Fixture A:** a five-task network with a critical path, a summary, a milestone and a baseline. "Slip C by 2 days" shows the knock-on delay against the baseline.
- **Fixture C:** Christmas 2026 on an Austrian calendar, with an optional office closure on 24 December.

## Status

0.1, not on crates.io yet. Next: dragging bars to move and resize them, dragging to create links, keyboard navigation, a resizable task pane, a collapsible tree, and headless tests with simulated input. The plan is to publish after the first real use in taskcraft.

egui changes its API in most minor releases. Each release of this crate targets one egui minor version (currently 0.37).

## License

MIT OR Apache-2.0.
