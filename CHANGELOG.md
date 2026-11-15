# Changelog

## Unreleased

### Added
- `Calendar`: weekends, holidays, closures, extra working days; `next_working_day`, `finish_for`, `working_days`; bounded scans.
- `GanttModel`, `Row` (task, milestone, summary), `Link` (finish-to-start, start-to-start, finish-to-finish, lag, critical), `BaselineBar`, `validate()`.
- `layout`: time scale, bar and milestone geometry, orthogonal arrow routing with arrowheads, two-row axis ticks for day, week and month zoom, visible-row culling, chart range.
- `GanttStyle`: high-contrast light and dark styles, tested for 7:1 text and 3:1 graphics contrast.
- `Gantt` widget: sticky task pane (key, title, working days, percent done) and two-row axis, shaded and hatched non-working days, bars with progress, milestones, summary brackets, arrows with lag labels, critical outlines, baseline ghost bars, today line, tooltips, selection, `Selected` / `Opened` events, Alt+wheel zoom around the pointer, viewport culling.
- `examples/basic.rs`: the PM_SPEC fixtures A (critical path, slip, baseline) and C (Christmas 2026 Austrian calendar with an optional closure), plus a screenshot mode.

### Not yet
- Drag to move or resize bars, drag to create links, keyboard navigation (next sitting).
- Resizable task pane, collapsible tree.
- Headless tests with simulated pointer input (`egui_kittest`).
