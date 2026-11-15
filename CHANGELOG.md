# Changelog

## Unreleased

### Added
- `Calendar`: weekends, holidays, closures, extra working days; `next_working_day`, `finish_for`, `working_days`; bounded scans.
- `GanttModel`, `Row` (task, milestone, summary), `Link` (finish-to-start, start-to-start, finish-to-finish, lag, critical), `BaselineBar`, `validate()`.
- `layout`: time scale, bar and milestone geometry, orthogonal arrow routing with arrowheads, two-row axis ticks for day, week and month zoom, visible-row culling, chart range.
- `GanttStyle`: high-contrast light and dark styles, tested for 7:1 text and 3:1 graphics contrast.
- `Gantt` widget: sticky task pane (key, title, working days, percent done) and two-row axis, shaded and hatched non-working days, bars with progress, milestones, summary brackets, arrows with lag labels, critical outlines, baseline ghost bars, today line, tooltips, selection, `Selected` / `Opened` events, Alt+wheel zoom around the pointer, viewport culling.
- `examples/basic.rs`: the PM_SPEC fixtures A (critical path, slip, baseline) and C (Christmas 2026 Austrian calendar with an optional closure), plus a screenshot mode.

- Editing: drag to move (snaps to working days, keeps working-day duration), drag the right end to resize, drag the link handle onto a row to link, live ghost preview that turns red when links would break, Esc cancels. Events `Moved`, `Resized`, `Linked` carry the proposed dates and the indices of broken links. `Gantt::editable(false)` for read-only charts.
- `edit` module: `moved`, `nudged`, `resized`, `nudged_finish`, `violations` (FS/SS/FF with working-day lag).
- `Calendar::prev_working_day`, `Calendar::shift_working_days`.
- Collapsible tree (`GanttState::collapsed`, triangles in the pane), resizable task pane (drag its edge, 160 to 640 px).
- Keyboard: Up/Down/Home/End select, Left/Right collapse, expand or go to the parent, Enter opens, Alt+Left/Right move by a working day, Alt+Shift+Left/Right change the duration, with the selection scrolled into view.
- Link handles and resize grip on the hovered and selected row; cursors per action; focus ring.
- `tests/interaction.rs`: 10 headless tests feeding pointer and key events through egui.
- Example applies edits as proposed and has `EGUI_GANTT_SELECT` / `EGUI_GANTT_COLLAPSE` for screenshots.

### Fixed
- Enter on the focused chart no longer also counts as a click (egui turns Enter into a click on focused widgets).
- The selected row's band is no longer broken by weekend shading.
- Bar labels sit past the link handle.

### Not yet
- Auto-scroll while dragging near an edge, multi-select drag, touch gestures, localised axis labels.
