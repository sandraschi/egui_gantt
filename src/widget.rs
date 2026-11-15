//! The egui widget: draws a [`GanttModel`] and reports what the user did.
//!
//! Layout: a sticky header (two axis rows) on top, a sticky task pane on the
//! left, and the scrolling chart body. Only visible rows, days and links are
//! drawn.
//!
//! The widget never changes the model. Drags and keys produce events with
//! proposed dates; the caller applies them (or not) and passes the updated
//! model next frame.

use crate::calendar::DayKind;
use crate::edit;
use crate::layout::{self, arrowhead, Geometry, TimeScale, Zoom};
use crate::model::{GanttModel, LinkKind, Row, RowId, RowKind};
use crate::style::GanttStyle;
use chrono::{Days, NaiveDate};
use egui::{
    Align2, CornerRadius, CursorIcon, EventFilter, FontId, IdSalt, Key, Modifiers, Painter, Pos2,
    Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};
use std::collections::{BTreeSet, HashMap};

/// Height of the two-row time axis.
pub const HEADER_HEIGHT: f32 = 44.0;
/// Smallest zoom (pixels per day).
pub const MIN_PX_PER_DAY: f32 = 2.0;
/// Largest zoom (pixels per day).
pub const MAX_PX_PER_DAY: f32 = 64.0;
/// Narrowest and widest task pane when dragging its edge.
pub const PANE_WIDTH_RANGE: (f32, f32) = (160.0, 640.0);
/// Narrowest task pane that still shows the duration and percent columns.
const COLUMNS_MIN_WIDTH: f32 = 240.0;
/// Indent per tree level in the task pane.
pub const INDENT: f32 = 14.0;
/// Width reserved for the expand/collapse triangle in every pane row.
pub const TOGGLE_WIDTH: f32 = 14.0;
/// Left padding of the task pane.
pub const PANE_PAD: f32 = 8.0;
/// Gap between a bar's end and its label: past the arrow stub and the link
/// handle.
const LABEL_GAP: f32 = HANDLE_OFFSET + HANDLE_RADIUS + 6.0;
/// Width of the resize grip at a bar's right end.
pub const EDGE_GRIP: f32 = 6.0;
/// Distance of the link handle's centre from a bar's right end.
pub const HANDLE_OFFSET: f32 = 12.0;
/// Radius of the link handle.
pub const HANDLE_RADIUS: f32 = 5.0;
/// Half-width of the pane edge grip.
const PANE_GRIP: f32 = 4.0;

/// What the user did this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GanttEvent {
    /// A row was clicked, picked with the keyboard, or grabbed.
    Selected(RowId),
    /// A row was double-clicked or Enter was pressed on it.
    Opened(RowId),
    /// A bar was dragged or nudged (Alt+Left/Right). Dates are snapped to
    /// working days; a task keeps its number of working days.
    Moved {
        /// Row.
        id: RowId,
        /// Proposed first day.
        start: NaiveDate,
        /// Proposed last day.
        finish: NaiveDate,
        /// Indices into `GanttModel::links` this change would break.
        violations: Vec<usize>,
    },
    /// A bar's end was dragged or nudged (Alt+Shift+Left/Right).
    Resized {
        /// Row.
        id: RowId,
        /// Proposed last day.
        finish: NaiveDate,
        /// Indices into `GanttModel::links` this change would break.
        violations: Vec<usize>,
    },
    /// A link was drawn from one row's handle onto another row. The widget
    /// does not check for cycles; the caller's store should.
    Linked {
        /// Predecessor.
        from: RowId,
        /// Successor.
        to: RowId,
        /// Always finish-to-start for drawn links.
        kind: LinkKind,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragKind {
    Move,
    Resize,
    Link,
    Pane,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
    kind: DragKind,
    /// Model index of the dragged row (not used for pane drags).
    row: usize,
    press: Pos2,
    orig_left: f32,
}

/// Widget state that lives across frames. Owned by the caller.
#[derive(Clone, Debug, PartialEq)]
pub struct GanttState {
    /// Current zoom.
    pub px_per_day: f32,
    /// Width of the task pane (drag its right edge to change).
    pub left_width: f32,
    /// Selected row, highlighted in pane and chart.
    pub selected: Option<RowId>,
    /// Rows whose children are hidden.
    pub collapsed: BTreeSet<RowId>,
    scroll: Vec2,
    pending_offset: Option<Vec2>,
    view_rect: Option<Rect>,
    drag: Option<Drag>,
}

impl Default for GanttState {
    fn default() -> Self {
        Self {
            px_per_day: Zoom::Day.px_per_day(),
            left_width: 300.0,
            selected: None,
            collapsed: BTreeSet::new(),
            scroll: Vec2::ZERO,
            pending_offset: None,
            view_rect: None,
            drag: None,
        }
    }
}

impl GanttState {
    /// The preset that matches the current zoom.
    #[must_use]
    pub fn zoom(&self) -> Zoom {
        Zoom::from_px_per_day(self.px_per_day)
    }

    /// Jump to a preset, keeping the date at the left edge of the chart.
    pub fn set_zoom(&mut self, zoom: Zoom) {
        self.set_px_per_day(zoom.px_per_day());
    }

    /// Set the zoom, keeping the date at the left edge of the chart.
    pub fn set_px_per_day(&mut self, px_per_day: f32) {
        let new = px_per_day.clamp(MIN_PX_PER_DAY, MAX_PX_PER_DAY);
        let old = self.px_per_day.max(MIN_PX_PER_DAY);
        let x = self.scroll.x / old * new;
        self.px_per_day = new;
        self.pending_offset = Some(Vec2::new(x.max(0.0), self.scroll.y));
    }

    /// Collapse or expand a row.
    pub fn toggle_collapsed(&mut self, id: RowId) {
        if !self.collapsed.remove(&id) {
            self.collapsed.insert(id);
        }
    }

    /// Scroll offset of the content.
    #[must_use]
    pub fn scroll(&self) -> Vec2 {
        self.scroll
    }

    /// Screen rectangle the widget used last frame (excluding scroll bars).
    #[must_use]
    pub fn view_rect(&self) -> Option<Rect> {
        self.view_rect
    }

    /// True while a bar, link or the pane edge is being dragged.
    #[must_use]
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }
}

/// Result of [`Gantt::show`].
#[derive(Debug)]
pub struct GanttResponse {
    /// Response of the scrolled content area.
    pub response: egui::Response,
    /// Events this frame, in order.
    pub events: Vec<GanttEvent>,
    /// Row under the pointer, if any.
    pub hovered: Option<RowId>,
}

/// The widget. Build it every frame; keep a [`GanttState`] across frames.
///
/// ```no_run
/// # fn demo(ui: &mut egui::Ui, model: &egui_gantt::GanttModel, state: &mut egui_gantt::GanttState) {
/// let out = egui_gantt::Gantt::new(model).show(ui, state);
/// for event in out.events {
///     println!("{event:?}");
/// }
/// # }
/// ```
pub struct Gantt<'a> {
    model: &'a GanttModel,
    style: Option<&'a GanttStyle>,
    id_salt: IdSalt,
    geometry: Geometry,
    show_baseline: bool,
    critical_only: bool,
    editable: bool,
}

/// What is under a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Nothing,
    Header,
    PaneGrip,
    Toggle(usize),
    PaneRow(usize),
    Row(usize),
    Bar(usize),
    Edge(usize),
    Handle(usize),
}

impl Hit {
    /// Display position of the row involved, if any.
    fn row(self) -> Option<usize> {
        match self {
            Hit::Toggle(p)
            | Hit::PaneRow(p)
            | Hit::Row(p)
            | Hit::Bar(p)
            | Hit::Edge(p)
            | Hit::Handle(p) => Some(p),
            _ => None,
        }
    }
}

/// Live drag feedback.
#[derive(Clone, Debug, PartialEq)]
enum Preview {
    Dates {
        row: usize,
        start: NaiveDate,
        finish: NaiveDate,
        violations: Vec<usize>,
    },
    Link {
        from: usize,
        to: Option<usize>,
        pointer: Pos2,
    },
}

impl<'a> Gantt<'a> {
    /// A chart for `model`, styled from the current egui visuals.
    #[must_use]
    pub fn new(model: &'a GanttModel) -> Self {
        Self {
            model,
            style: None,
            id_salt: IdSalt::new("egui_gantt"),
            geometry: Geometry::default(),
            show_baseline: true,
            critical_only: false,
            editable: true,
        }
    }

    /// Use an explicit style instead of the light/dark default.
    #[must_use]
    pub fn style(mut self, style: &'a GanttStyle) -> Self {
        self.style = Some(style);
        self
    }

    /// Distinguish several charts in one window.
    #[must_use]
    pub fn id_salt(mut self, salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = IdSalt::new(salt);
        self
    }

    /// Row and bar sizes.
    #[must_use]
    pub fn geometry(mut self, geometry: Geometry) -> Self {
        self.geometry = geometry;
        self
    }

    /// Draw baseline ghost bars (default on).
    #[must_use]
    pub fn show_baseline(mut self, on: bool) -> Self {
        self.show_baseline = on;
        self
    }

    /// Show only critical rows (summaries stay for context).
    #[must_use]
    pub fn critical_only(mut self, on: bool) -> Self {
        self.critical_only = on;
        self
    }

    /// Allow moving, resizing and linking (default on). Read-only charts
    /// still select, open, collapse, scroll and zoom.
    #[must_use]
    pub fn editable(mut self, on: bool) -> Self {
        self.editable = on;
        self
    }

    /// Draw the chart, handle input and collect events.
    ///
    /// Mouse: click selects, double-click opens, drag a bar to move it, drag
    /// its right end to resize, drag the round handle onto another row to
    /// link, drag the pane edge to resize the pane, click a triangle to
    /// collapse. Esc cancels a drag.
    ///
    /// Wheel: plain scrolls rows, Shift scrolls time, Alt zooms time around
    /// the pointer. Ctrl+wheel is left alone so the host's UI zoom works.
    ///
    /// Keyboard (after clicking the chart): Up/Down select, Left/Right
    /// collapse, expand or go to the parent, Enter opens, Alt+Left/Right
    /// moves by one working day, Alt+Shift+Left/Right changes the duration.
    pub fn show(self, ui: &mut Ui, state: &mut GanttState) -> GanttResponse {
        let style = self
            .style
            .cloned()
            .unwrap_or_else(|| GanttStyle::from_visuals(ui.visuals()));
        let model = self.model;
        let today = model
            .today
            .unwrap_or_else(|| chrono::Local::now().date_naive());

        let display = layout::display_rows(&model.rows, &state.collapsed, self.critical_only);
        let pos_of: HashMap<RowId, usize> = display
            .iter()
            .enumerate()
            .map(|(p, &i)| (model.rows[i].id, p))
            .collect();

        let alt = handle_alt_zoom(ui, state);

        let (origin, end) = layout::chart_range(model, today);
        let scale = TimeScale {
            origin,
            px_per_day: state.px_per_day,
        };
        let geo = self.geometry;
        let days = (end - origin).num_days().max(1) as f32;
        let content = Vec2::new(
            state.left_width + days * scale.px_per_day,
            HEADER_HEIGHT + display.len() as f32 * geo.row_height,
        );

        let mut area = egui::ScrollArea::both()
            .id_salt((self.id_salt, "scroll"))
            .auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource {
                mouse_wheel: !alt,
                ..Default::default()
            });
        if let Some(off) = state.pending_offset.take() {
            area = area.scroll_offset(off);
        }

        let mut events = Vec::new();
        let mut hovered = None;
        let editable = self.editable;
        let show_baseline = self.show_baseline;
        let out = area.show_viewport(ui, |ui, viewport| {
            let (rect, response) = ui.allocate_exact_size(content, Sense::click_and_drag());
            let o = rect.min;
            let view = Rect::from_min_max(o + viewport.min.to_vec2(), o + viewport.max.to_vec2());
            let left = state.left_width;
            let frame = Frame {
                model,
                style: &style,
                scale,
                geo,
                left,
                display: &display,
                pos_of: &pos_of,
                view,
                chart_origin: Pos2::new(o.x + left, o.y + HEADER_HEIGHT),
            };

            // ---- input ------------------------------------------------
            let hover_hit = response
                .hover_pos()
                .map_or(Hit::Nothing, |p| frame.hit(p, editable));
            hovered = hover_hit.row().map(|p| model.rows[display[p]].id);

            if response.drag_started() {
                let press = ui
                    .input(|i| i.pointer.press_origin())
                    .or_else(|| response.interact_pointer_pos());
                if let Some(press) = press {
                    let h = frame.hit(press, editable);
                    let kind = match h {
                        Hit::Bar(_) => Some(DragKind::Move),
                        Hit::Edge(_) => Some(DragKind::Resize),
                        Hit::Handle(_) => Some(DragKind::Link),
                        Hit::PaneGrip => Some(DragKind::Pane),
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        let row = h.row().map_or(0, |p| display[p]);
                        state.drag = Some(Drag {
                            kind,
                            row,
                            press,
                            orig_left: left,
                        });
                        if kind != DragKind::Pane {
                            select(state, &mut events, model.rows[row].id);
                        }
                    }
                }
            }
            if state.drag.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
            {
                state.drag = None;
            }

            let pointer = ui.input(|i| i.pointer.latest_pos());
            let preview = match (state.drag, pointer) {
                (Some(drag), Some(p)) => frame.preview(drag, p, state),
                _ => None,
            };

            if response.drag_stopped() {
                if let Some(drag) = state.drag.take() {
                    finish_drag(drag, preview.as_ref(), model, &display, &mut events);
                }
            }

            // egui turns Enter/Space on a focused widget into a click; only
            // real pointer clicks select or toggle here.
            let pointer_click = ui.input(|i| i.pointer.any_click());
            if response.clicked() && pointer_click {
                response.request_focus();
                match hover_hit {
                    Hit::Toggle(p) => state.toggle_collapsed(model.rows[display[p]].id),
                    h => {
                        if let Some(p) = h.row() {
                            select(state, &mut events, model.rows[display[p]].id);
                        }
                    }
                }
            }
            if response.double_clicked() {
                if let Some(id) = hovered {
                    events.push(GanttEvent::Opened(id));
                }
            }
            if response.has_focus() && state.drag.is_none() {
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        response.id,
                        EventFilter {
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            ..Default::default()
                        },
                    );
                });
                handle_keys(
                    ui,
                    state,
                    model,
                    &display,
                    editable,
                    viewport,
                    geo,
                    &mut events,
                );
            }

            set_cursor(ui, state.drag, hover_hit, &frame);

            // ---- paint ------------------------------------------------
            let rows = geo.visible_rows(
                viewport.min.y,
                viewport.height() - HEADER_HEIGHT,
                display.len(),
            );
            let first_day = scale.date_at(viewport.min.x).unwrap_or(origin).max(origin);
            let last_day = scale
                .date_at(viewport.max.x - left)
                .and_then(|d| d.checked_add_days(Days::new(1)))
                .unwrap_or(end)
                .min(end);
            let selected_pos = state.selected.and_then(|id| pos_of.get(&id).copied());
            let hovered_pos = hover_hit.row();

            frame.paint_body(
                ui,
                rows.clone(),
                first_day,
                last_day,
                show_baseline,
                today,
                selected_pos,
            );
            if editable && state.drag.is_none() {
                frame.paint_handles(ui, rows.clone(), [hovered_pos, selected_pos]);
            }
            if let Some(p) = &preview {
                frame.paint_preview(ui, p);
            }
            frame.paint_pane(ui, rows, &state.collapsed, selected_pos);
            frame.paint_header(ui, first_day, last_day, today);
            frame.paint_corner(ui);
            if response.has_focus() {
                ui.painter_at(view).rect_stroke(
                    view.shrink(1.0),
                    CornerRadius::ZERO,
                    Stroke::new(1.5, style.selection_stroke),
                    StrokeKind::Inside,
                );
            }

            match (hover_hit, state.drag) {
                (Hit::Bar(p) | Hit::Edge(p), None) => {
                    let row = &model.rows[display[p]];
                    response.on_hover_ui_at_pointer(|ui| row_tooltip(ui, model, row))
                }
                _ => response,
            }
        });

        state.scroll = out.state.clamped_offset();
        state.view_rect = Some(out.inner_rect);
        GanttResponse {
            response: out.inner,
            events,
            hovered,
        }
    }
}

fn select(state: &mut GanttState, events: &mut Vec<GanttEvent>, id: RowId) {
    if state.selected != Some(id) {
        state.selected = Some(id);
    }
    events.push(GanttEvent::Selected(id));
}

fn finish_drag(
    drag: Drag,
    preview: Option<&Preview>,
    model: &GanttModel,
    display: &[usize],
    events: &mut Vec<GanttEvent>,
) {
    let Some(row) = model.rows.get(drag.row) else {
        return;
    };
    match (drag.kind, preview) {
        (
            DragKind::Move,
            Some(Preview::Dates {
                start,
                finish,
                violations,
                ..
            }),
        ) => {
            if *start != row.start || *finish != row.drawn_finish() {
                events.push(GanttEvent::Moved {
                    id: row.id,
                    start: *start,
                    finish: *finish,
                    violations: violations.clone(),
                });
            }
        }
        (
            DragKind::Resize,
            Some(Preview::Dates {
                finish, violations, ..
            }),
        ) => {
            if *finish != row.drawn_finish() {
                events.push(GanttEvent::Resized {
                    id: row.id,
                    finish: *finish,
                    violations: violations.clone(),
                });
            }
        }
        (DragKind::Link, Some(Preview::Link { to: Some(to), .. })) => {
            if let Some(&i) = display.get(*to) {
                let target = &model.rows[i];
                if target.id != row.id {
                    events.push(GanttEvent::Linked {
                        from: row.id,
                        to: target.id,
                        kind: LinkKind::FinishToStart,
                    });
                }
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_keys(
    ui: &mut Ui,
    state: &mut GanttState,
    model: &GanttModel,
    display: &[usize],
    editable: bool,
    viewport: Rect,
    geo: Geometry,
    events: &mut Vec<GanttEvent>,
) {
    let alt_shift = Modifiers::ALT | Modifiers::SHIFT;
    let pressed = |ui: &mut Ui, m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
    let current = state
        .selected
        .and_then(|id| display.iter().position(|&i| model.rows[i].id == id));

    // Editing keys first: Alt+Shift before Alt, so Alt does not swallow them.
    if editable {
        if let Some(pos) = current {
            let row = &model.rows[display[pos]];
            let cal = &model.calendar;
            for (dir, key) in [(1, Key::ArrowRight), (-1, Key::ArrowLeft)] {
                if pressed(ui, alt_shift, key) {
                    if let Some(finish) = edit::nudged_finish(cal, row, dir) {
                        events.push(GanttEvent::Resized {
                            id: row.id,
                            finish,
                            violations: edit::violations(model, row.id, row.start, finish),
                        });
                    }
                    return;
                }
                if pressed(ui, Modifiers::ALT, key) {
                    if let Some((start, finish)) = edit::nudged(cal, row, dir) {
                        events.push(GanttEvent::Moved {
                            id: row.id,
                            start,
                            finish,
                            violations: edit::violations(model, row.id, start, finish),
                        });
                    }
                    return;
                }
            }
        }
    }

    let n = display.len();
    if n == 0 {
        return;
    }
    let mut target = None;
    if pressed(ui, Modifiers::NONE, Key::ArrowDown) {
        target = Some(current.map_or(0, |p| (p + 1).min(n - 1)));
    } else if pressed(ui, Modifiers::NONE, Key::ArrowUp) {
        target = Some(current.map_or(0, |p| p.saturating_sub(1)));
    } else if pressed(ui, Modifiers::NONE, Key::Home) {
        target = Some(0);
    } else if pressed(ui, Modifiers::NONE, Key::End) {
        target = Some(n - 1);
    } else if let Some(pos) = current {
        let i = display[pos];
        let id = model.rows[i].id;
        let parent_ok = layout::has_children(&model.rows, i);
        if pressed(ui, Modifiers::NONE, Key::ArrowLeft) {
            if parent_ok && !state.collapsed.contains(&id) {
                state.collapsed.insert(id);
            } else if let Some(parent) = layout::parent_of(&model.rows, i) {
                target = display.iter().position(|&j| j == parent);
            }
        } else if pressed(ui, Modifiers::NONE, Key::ArrowRight) {
            if parent_ok {
                state.collapsed.remove(&id);
            }
        } else if pressed(ui, Modifiers::NONE, Key::Enter) {
            events.push(GanttEvent::Opened(id));
        }
    }

    if let Some(pos) = target {
        select(state, events, model.rows[display[pos]].id);
        // Keep the selection in view.
        let top = geo.row_top(pos);
        let visible = viewport.height() - HEADER_HEIGHT;
        let mut y = viewport.min.y;
        if top < y {
            y = top;
        } else if top + geo.row_height > y + visible {
            y = top + geo.row_height - visible;
        }
        if (y - viewport.min.y).abs() > f32::EPSILON {
            state.pending_offset = Some(Vec2::new(viewport.min.x, y.max(0.0)));
        }
    }
}

fn set_cursor(ui: &Ui, drag: Option<Drag>, hover: Hit, frame: &Frame<'_>) {
    let icon = match drag.map(|d| d.kind) {
        Some(DragKind::Move) => Some(CursorIcon::Grabbing),
        Some(DragKind::Resize) => Some(CursorIcon::ResizeHorizontal),
        Some(DragKind::Link) => Some(CursorIcon::Crosshair),
        Some(DragKind::Pane) => Some(CursorIcon::ResizeColumn),
        None => match hover {
            Hit::Bar(p) if edit::movable(frame.row_at(p)) => Some(CursorIcon::Grab),
            Hit::Edge(_) => Some(CursorIcon::ResizeHorizontal),
            Hit::Handle(_) => Some(CursorIcon::Crosshair),
            Hit::PaneGrip => Some(CursorIcon::ResizeColumn),
            Hit::Toggle(_) => Some(CursorIcon::PointingHand),
            _ => None,
        },
    };
    if let Some(icon) = icon {
        ui.ctx().set_cursor_icon(icon);
    }
}

/// Alt+wheel over last frame's area zooms around the pointer. Returns true
/// while Alt is held, so the scroll area ignores the wheel.
fn handle_alt_zoom(ui: &mut Ui, state: &mut GanttState) -> bool {
    let (alt, wheel, hover) = ui.input(|i| {
        (
            i.modifiers.alt,
            i.smooth_scroll_delta,
            i.pointer.hover_pos(),
        )
    });
    if !alt {
        return false;
    }
    let delta = if wheel.y != 0.0 { wheel.y } else { wheel.x };
    if let (Some(view), Some(p)) = (state.view_rect, hover) {
        if view.contains(p) && delta != 0.0 {
            let old = state.px_per_day.max(MIN_PX_PER_DAY);
            let new = (old * (1.0 + delta * 0.002)).clamp(MIN_PX_PER_DAY, MAX_PX_PER_DAY);
            let rel = (p.x - view.left() - state.left_width).max(0.0);
            let day = (state.scroll.x + rel) / old;
            state.px_per_day = new;
            state.pending_offset = Some(Vec2::new((day * new - rel).max(0.0), state.scroll.y));
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
    }
    true
}

fn row_tooltip(ui: &mut Ui, model: &GanttModel, row: &Row) {
    let title = if row.key.is_empty() {
        row.label.clone()
    } else {
        format!("{}  {}", row.key, row.label)
    };
    ui.strong(title);
    match row.kind {
        RowKind::Milestone => {
            ui.label(format!("Milestone {}", row.start));
        }
        _ => {
            let finish = row.drawn_finish();
            ui.label(format!("{} to {}", row.start, finish));
            ui.label(format!(
                "{} working days",
                model.calendar.working_days(row.start, finish)
            ));
            ui.label(format!(
                "{:.0} % done",
                row.progress.clamp(0.0, 1.0) * 100.0
            ));
        }
    }
    if row.critical {
        ui.label("On the critical path");
    }
    if !row.detail.is_empty() {
        ui.label(&row.detail);
    }
}

/// Everything one frame of drawing and hit testing needs.
struct Frame<'m> {
    model: &'m GanttModel,
    style: &'m GanttStyle,
    scale: TimeScale,
    geo: Geometry,
    left: f32,
    display: &'m [usize],
    pos_of: &'m HashMap<RowId, usize>,
    /// Visible part of the content, in screen space.
    view: Rect,
    /// Screen position of chart-space (0, 0).
    chart_origin: Pos2,
}

impl Frame<'_> {
    fn row_at(&self, pos: usize) -> &Row {
        &self.model.rows[self.display[pos]]
    }

    fn body_rect(&self) -> Rect {
        Rect::from_min_max(
            Pos2::new(
                self.view.left() + self.left,
                self.view.top() + HEADER_HEIGHT,
            ),
            self.view.max,
        )
    }

    fn x(&self, date: NaiveDate) -> f32 {
        self.chart_origin.x + self.scale.x_of(date)
    }

    fn row_y(&self, pos: usize) -> f32 {
        self.chart_origin.y + self.geo.row_top(pos)
    }

    fn bar_screen(&self, pos: usize) -> Rect {
        self.geo
            .bar_rect(&self.scale, pos, self.row_at(pos))
            .translate(self.chart_origin.to_vec2())
    }

    /// Centre of the link handle of a row (tasks and milestones).
    fn handle_center(&self, pos: usize) -> Pos2 {
        let row = self.row_at(pos);
        let r = self.bar_screen(pos);
        let x = match row.kind {
            RowKind::Milestone => r.right() + HANDLE_OFFSET - 4.0,
            _ => r.right() + HANDLE_OFFSET,
        };
        Pos2::new(x, r.center().y)
    }

    fn hit(&self, p: Pos2, editable: bool) -> Hit {
        if !self.view.contains(p) {
            return Hit::Nothing;
        }
        if p.y < self.view.top() + HEADER_HEIGHT {
            return Hit::Header;
        }
        let pane_edge = self.view.left() + self.left;
        if (p.x - pane_edge).abs() <= PANE_GRIP {
            return Hit::PaneGrip;
        }
        let rel = (p.y - self.chart_origin.y) / self.geo.row_height;
        if rel < 0.0 || rel as usize >= self.display.len() {
            return Hit::Nothing;
        }
        let pos = rel as usize;
        let row = self.row_at(pos);
        if p.x < pane_edge {
            let tx = self.view.left() + PANE_PAD + f32::from(row.depth) * INDENT;
            if layout::has_children(&self.model.rows, self.display[pos])
                && p.x >= tx
                && p.x < tx + TOGGLE_WIDTH
            {
                return Hit::Toggle(pos);
            }
            return Hit::PaneRow(pos);
        }
        if !editable || !edit::movable(row) {
            return Hit::Row(pos);
        }
        let bar = self.bar_screen(pos);
        if self.handle_center(pos).distance(p) <= HANDLE_RADIUS + 2.0 {
            return Hit::Handle(pos);
        }
        if edit::resizable(row)
            && p.x >= bar.right() - EDGE_GRIP
            && p.x <= bar.right() + 2.0
            && bar.expand(3.0).contains(p)
        {
            return Hit::Edge(pos);
        }
        if bar.expand(2.0).contains(p) {
            return Hit::Bar(pos);
        }
        Hit::Row(pos)
    }

    fn preview(&self, drag: Drag, p: Pos2, state: &mut GanttState) -> Option<Preview> {
        let model = self.model;
        let row = model.rows.get(drag.row)?;
        let cal = &model.calendar;
        match drag.kind {
            DragKind::Move => {
                let delta = ((p.x - drag.press.x) / self.scale.px_per_day).round() as i64;
                let (start, finish) = edit::moved(cal, row, delta)?;
                Some(Preview::Dates {
                    row: drag.row,
                    start,
                    finish,
                    violations: edit::violations(model, row.id, start, finish),
                })
            }
            DragKind::Resize => {
                let target = self.scale.date_at(p.x - self.chart_origin.x)?;
                let finish = edit::resized(cal, row, target)?;
                Some(Preview::Dates {
                    row: drag.row,
                    start: row.start,
                    finish,
                    violations: edit::violations(model, row.id, row.start, finish),
                })
            }
            DragKind::Link => {
                let to = match self.hit(p, true) {
                    h @ (Hit::Row(_)
                    | Hit::Bar(_)
                    | Hit::Edge(_)
                    | Hit::Handle(_)
                    | Hit::PaneRow(_)
                    | Hit::Toggle(_)) => h.row().filter(|&t| self.display[t] != drag.row),
                    _ => None,
                };
                Some(Preview::Link {
                    from: drag.row,
                    to,
                    pointer: p,
                })
            }
            DragKind::Pane => {
                let (lo, hi) = PANE_WIDTH_RANGE;
                state.left_width = (drag.orig_left + p.x - drag.press.x).clamp(lo, hi);
                None
            }
        }
    }

    fn row_bg(&self, pos: usize, selected: Option<usize>) -> Option<egui::Color32> {
        if Some(pos) == selected {
            Some(self.style.selection)
        } else if pos % 2 == 1 {
            Some(self.style.row_alt)
        } else {
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_body(
        &self,
        ui: &Ui,
        rows: std::ops::Range<usize>,
        first: NaiveDate,
        last: NaiveDate,
        show_baseline: bool,
        today: NaiveDate,
        selected: Option<usize>,
    ) {
        let body = self.body_rect();
        let p = ui.painter_at(body);
        let s = self.style;
        p.rect_filled(body, CornerRadius::ZERO, s.background);

        let band = |pos: usize| {
            let y = self.row_y(pos);
            Rect::from_min_max(
                Pos2::new(body.left(), y),
                Pos2::new(body.right(), y + self.geo.row_height),
            )
        };
        for pos in rows.clone() {
            if Some(pos) != selected {
                if let Some(c) = self.row_bg(pos, selected) {
                    p.rect_filled(band(pos), CornerRadius::ZERO, c);
                }
            }
        }

        self.paint_days(&p, body, first, last);

        // The selected row stays one unbroken band across weekends.
        if let Some(pos) = selected.filter(|s| rows.contains(s)) {
            p.rect_filled(band(pos), CornerRadius::ZERO, s.selection);
        }

        let zoom = Zoom::from_px_per_day(self.scale.px_per_day);
        let (_, bottom) = layout::axis(&self.scale, first, last, zoom);
        for t in &bottom {
            p.vline(
                self.chart_origin.x + t.x0,
                body.y_range(),
                Stroke::new(1.0, s.grid),
            );
        }

        // Today line behind bars and arrows, so it never hides them.
        let tx = self.x(today) + self.scale.px_per_day / 2.0;
        p.vline(tx, body.y_range(), Stroke::new(2.0, s.today));

        if show_baseline {
            self.paint_baseline(&p, rows.clone());
        }
        self.paint_links(&p, rows.clone());
        self.paint_bars(&p, rows);
    }

    fn paint_days(&self, p: &Painter, body: Rect, first: NaiveDate, last: NaiveDate) {
        let s = self.style;
        let ppd = self.scale.px_per_day;
        let mut d = first;
        while d < last {
            let kind = self.model.calendar.day_kind(d);
            if kind.is_off() {
                let col = Rect::from_min_max(
                    Pos2::new(self.x(d), body.top()),
                    Pos2::new(self.x(d) + ppd, body.bottom()),
                );
                let (tint, hatch) = match kind {
                    DayKind::Weekend => (s.weekend, None),
                    DayKind::Holiday => (s.holiday, Some((s.holiday_hatch, 1.0))),
                    DayKind::Closure => (s.closure, Some((s.closure_hatch, -1.0))),
                    DayKind::Working => (s.background, None),
                };
                p.rect_filled(col, CornerRadius::ZERO, tint);
                if let (Some((color, dir)), true) = (hatch, ppd >= 10.0) {
                    hatch_rect(p, col.intersect(body), color, dir);
                }
            }
            match d.succ_opt() {
                Some(n) => d = n,
                None => break,
            }
        }
    }

    fn paint_baseline(&self, p: &Painter, rows: std::ops::Range<usize>) {
        for b in &self.model.baseline {
            let Some(&pos) = self.pos_of.get(&b.row) else {
                continue;
            };
            if !rows.contains(&pos) {
                continue;
            }
            let y = self.row_y(pos) + self.geo.row_height - 6.0;
            let r = Rect::from_min_max(
                Pos2::new(self.x(b.start), y),
                Pos2::new(
                    self.x(b.finish.max(b.start)) + self.scale.px_per_day,
                    y + 3.0,
                ),
            );
            p.rect_filled(r, CornerRadius::same(1), self.style.baseline);
        }
    }

    fn paint_links(&self, p: &Painter, rows: std::ops::Range<usize>) {
        let s = self.style;
        let off = self.chart_origin.to_vec2();
        for link in &self.model.links {
            let (Some(&pf), Some(&pt)) = (self.pos_of.get(&link.from), self.pos_of.get(&link.to))
            else {
                continue;
            };
            if link.from == link.to || pf.max(pt) < rows.start || pf.min(pt) >= rows.end {
                continue;
            }
            let path: Vec<Pos2> = self
                .geo
                .link_path(
                    &self.scale,
                    pf,
                    self.row_at(pf),
                    pt,
                    self.row_at(pt),
                    link.kind,
                )
                .into_iter()
                .map(|q| q + off)
                .collect();
            let (color, width) = if link.critical {
                (s.critical, 2.0)
            } else {
                (s.link, 1.25)
            };
            if let Some(head) = arrowhead(&path) {
                p.line(path.clone(), Stroke::new(width, color));
                p.add(Shape::convex_polygon(head.to_vec(), color, Stroke::NONE));
            }
            if link.lag_days != 0 && path.len() >= 2 {
                let label_at = match link.kind {
                    LinkKind::FinishToStart => path[1],
                    _ => path[path.len() - 2],
                };
                p.text(
                    label_at + Vec2::new(3.0, -2.0),
                    Align2::LEFT_BOTTOM,
                    format!("{:+}d", link.lag_days),
                    FontId::proportional(s.axis_size),
                    color,
                );
            }
        }
    }

    fn paint_bars(&self, p: &Painter, rows: std::ops::Range<usize>) {
        let s = self.style;
        let off = self.chart_origin.to_vec2();
        for pos in rows {
            let row = self.row_at(pos);
            let label_x;
            match row.kind {
                RowKind::Task => {
                    let r = self.bar_screen(pos);
                    p.rect_filled(r, CornerRadius::same(3), s.bar);
                    let done = row.progress.clamp(0.0, 1.0);
                    if done > 0.0 {
                        let pr = Rect::from_min_max(
                            r.min,
                            Pos2::new(r.left() + r.width() * done, r.bottom()),
                        );
                        p.rect_filled(pr, CornerRadius::same(3), s.bar_progress);
                    }
                    p.rect_stroke(
                        r,
                        CornerRadius::same(3),
                        Stroke::new(1.0, s.bar_border),
                        StrokeKind::Inside,
                    );
                    if row.critical {
                        p.rect_stroke(
                            r,
                            CornerRadius::same(3),
                            Stroke::new(2.5, s.critical),
                            StrokeKind::Outside,
                        );
                    }
                    label_x = r.right() + LABEL_GAP;
                }
                RowKind::Summary => {
                    let r = self.bar_screen(pos);
                    let color = if row.critical { s.critical } else { s.summary };
                    p.rect_filled(r, CornerRadius::ZERO, color);
                    for x in [r.left(), r.right()] {
                        let dir = if x == r.left() { 1.0 } else { -1.0 };
                        p.add(Shape::convex_polygon(
                            vec![
                                Pos2::new(x, r.top()),
                                Pos2::new(x + dir * 6.0, r.bottom()),
                                Pos2::new(x, r.bottom() + 5.0),
                            ],
                            color,
                            Stroke::NONE,
                        ));
                    }
                    label_x = r.right() + LABEL_GAP;
                }
                RowKind::Milestone => {
                    let pts: Vec<Pos2> = self
                        .geo
                        .milestone_diamond(&self.scale, pos, row)
                        .iter()
                        .map(|q| *q + off)
                        .collect();
                    let (fill, outline) = if row.critical {
                        (s.critical, Stroke::new(2.0, s.critical))
                    } else {
                        (s.milestone, Stroke::new(1.0, s.milestone))
                    };
                    // Clear of arrows that arrive at the end of the day.
                    label_x = pts[1].x.max(off.x + self.scale.x_after(row.start)) + LABEL_GAP;
                    p.add(Shape::convex_polygon(pts, fill, outline));
                }
            }
            self.paint_label(
                p,
                Pos2::new(label_x, self.chart_origin.y + self.geo.bar_center_y(pos)),
                &row.label,
            );
        }
    }

    /// Text with a backing so it stays readable over hatching, grid lines
    /// and arrows.
    fn paint_label(&self, p: &Painter, left_center: Pos2, text: &str) {
        let s = self.style;
        let galley = p.layout_no_wrap(
            text.to_owned(),
            FontId::proportional(s.label_size - 1.0),
            s.text,
        );
        let at = Align2::LEFT_CENTER.anchor_size(left_center, galley.size());
        p.rect_filled(
            at.expand2(Vec2::new(3.0, 1.0)),
            CornerRadius::same(2),
            s.background.gamma_multiply(0.9),
        );
        p.galley(at.min, galley, s.text);
    }

    /// Link handles on the hovered and selected rows.
    fn paint_handles(&self, ui: &Ui, rows: std::ops::Range<usize>, show: [Option<usize>; 2]) {
        let p = ui.painter_at(self.body_rect());
        let s = self.style;
        for pos in show.into_iter().flatten() {
            if !rows.contains(&pos) || !edit::movable(self.row_at(pos)) {
                continue;
            }
            let c = self.handle_center(pos);
            p.circle_filled(c, HANDLE_RADIUS, s.background);
            p.circle_stroke(c, HANDLE_RADIUS, Stroke::new(1.5, s.link));
            if edit::resizable(self.row_at(pos)) {
                let r = self.bar_screen(pos);
                let gx = r.right() - EDGE_GRIP / 2.0;
                p.vline(
                    gx,
                    (r.top() + 3.0)..=(r.bottom() - 3.0),
                    Stroke::new(1.5, s.background),
                );
            }
        }
    }

    fn paint_preview(&self, ui: &Ui, preview: &Preview) {
        let p = ui.painter_at(self.body_rect());
        let s = self.style;
        match preview {
            Preview::Dates {
                row,
                start,
                finish,
                violations,
            } => {
                let Some(pos) = self.display.iter().position(|i| i == row) else {
                    return;
                };
                let color = if violations.is_empty() {
                    s.selection_stroke
                } else {
                    s.critical
                };
                let cy = self.chart_origin.y + self.geo.bar_center_y(pos);
                let h = self.geo.bar_height / 2.0 + 1.0;
                let ghost = Rect::from_min_max(
                    Pos2::new(self.x(*start), cy - h),
                    Pos2::new(self.x(*finish) + self.scale.px_per_day, cy + h),
                );
                p.rect_filled(ghost, CornerRadius::same(3), s.bar.gamma_multiply(0.35));
                p.rect_stroke(
                    ghost,
                    CornerRadius::same(3),
                    Stroke::new(2.0, color),
                    StrokeKind::Outside,
                );
                let days = self.model.calendar.working_days(*start, *finish);
                let mut text = format!("{start} to {finish}, {days} d");
                if !violations.is_empty() {
                    text.push_str(&format!(", breaks {} link(s)", violations.len()));
                }
                self.paint_label(&p, Pos2::new(ghost.left(), ghost.top() - 10.0), &text);
            }
            Preview::Link { from, to, pointer } => {
                let Some(fp) = self.display.iter().position(|i| i == from) else {
                    return;
                };
                let a = self.handle_center(fp);
                for seg in Shape::dashed_line(&[a, *pointer], Stroke::new(1.5, s.link), 6.0, 4.0) {
                    p.add(seg);
                }
                p.circle_filled(a, HANDLE_RADIUS, s.link);
                if let Some(t) = to {
                    let r = self.bar_screen(*t).expand(3.0);
                    p.rect_stroke(
                        r,
                        CornerRadius::same(4),
                        Stroke::new(2.0, s.selection_stroke),
                        StrokeKind::Outside,
                    );
                }
            }
        }
    }

    fn paint_pane(
        &self,
        ui: &Ui,
        rows: std::ops::Range<usize>,
        collapsed: &BTreeSet<RowId>,
        selected: Option<usize>,
    ) {
        let s = self.style;
        let pane = Rect::from_min_max(
            Pos2::new(self.view.left(), self.view.top() + HEADER_HEIGHT),
            Pos2::new(self.view.left() + self.left, self.view.bottom()),
        );
        let p = ui.painter_at(pane);
        p.rect_filled(pane, CornerRadius::ZERO, s.background);
        let columns = self.left >= COLUMNS_MIN_WIDTH;
        let label_right = if columns {
            pane.right() - 100.0
        } else {
            pane.right() - 8.0
        };
        for pos in rows {
            let i = self.display[pos];
            let row = &self.model.rows[i];
            let y = self.row_y(pos);
            let band = Rect::from_min_max(
                Pos2::new(pane.left(), y),
                Pos2::new(pane.right(), y + self.geo.row_height),
            );
            if let Some(c) = self.row_bg(pos, selected) {
                p.rect_filled(band, CornerRadius::ZERO, c);
            }
            if Some(pos) == selected {
                p.rect_stroke(
                    band,
                    CornerRadius::ZERO,
                    Stroke::new(1.5, s.selection_stroke),
                    StrokeKind::Inside,
                );
            }
            let cy = band.center().y;
            let tx = pane.left() + PANE_PAD + f32::from(row.depth) * INDENT;
            if layout::has_children(&self.model.rows, i) {
                let c = Pos2::new(tx + TOGGLE_WIDTH / 2.0, cy);
                let pts = if collapsed.contains(&row.id) {
                    vec![
                        c + Vec2::new(-3.0, -5.0),
                        c + Vec2::new(4.0, 0.0),
                        c + Vec2::new(-3.0, 5.0),
                    ]
                } else {
                    vec![
                        c + Vec2::new(-5.0, -3.0),
                        c + Vec2::new(5.0, -3.0),
                        c + Vec2::new(0.0, 4.0),
                    ]
                };
                p.add(Shape::convex_polygon(pts, s.text_weak, Stroke::NONE));
            }
            let text_clip = Rect::from_min_max(
                Pos2::new(pane.left(), band.top()),
                Pos2::new(label_right, band.bottom()),
            )
            .intersect(pane);
            let tp = p.with_clip_rect(text_clip);
            let mut x = tx + TOGGLE_WIDTH + 2.0;
            if !row.key.is_empty() {
                let r = tp.text(
                    Pos2::new(x, cy),
                    Align2::LEFT_CENTER,
                    &row.key,
                    FontId::monospace(s.label_size - 1.5),
                    s.text_weak,
                );
                x = r.right() + 8.0;
            }
            tp.text(
                Pos2::new(x, cy),
                Align2::LEFT_CENTER,
                &row.label,
                FontId::proportional(s.label_size),
                s.text,
            );
            if columns {
                let (dur, pct) = match row.kind {
                    RowKind::Milestone => ("0".to_string(), String::new()),
                    _ => (
                        self.model
                            .calendar
                            .working_days(row.start, row.drawn_finish())
                            .to_string(),
                        format!("{:.0}%", row.progress.clamp(0.0, 1.0) * 100.0),
                    ),
                };
                p.text(
                    Pos2::new(pane.right() - 56.0, cy),
                    Align2::RIGHT_CENTER,
                    dur,
                    FontId::proportional(s.label_size - 1.0),
                    s.text,
                );
                p.text(
                    Pos2::new(pane.right() - 8.0, cy),
                    Align2::RIGHT_CENTER,
                    pct,
                    FontId::proportional(s.label_size - 1.0),
                    s.text,
                );
            }
        }
        p.vline(pane.right() - 0.5, pane.y_range(), Stroke::new(1.0, s.grid));
    }

    fn paint_header(&self, ui: &Ui, first: NaiveDate, last: NaiveDate, today: NaiveDate) {
        let s = self.style;
        let hdr = Rect::from_min_max(
            Pos2::new(self.view.left() + self.left, self.view.top()),
            Pos2::new(self.view.right(), self.view.top() + HEADER_HEIGHT),
        );
        let p = ui.painter_at(hdr);
        p.rect_filled(hdr, CornerRadius::ZERO, s.header_background);
        let zoom = Zoom::from_px_per_day(self.scale.px_per_day);
        let (top, bottom) = layout::axis(&self.scale, first, last, zoom);
        let half = HEADER_HEIGHT / 2.0;
        for (ticks, y0, color) in [
            (&top, hdr.top(), s.text),
            (&bottom, hdr.top() + half, s.text_weak),
        ] {
            for t in ticks {
                let x0 = self.chart_origin.x + t.x0;
                let x1 = self.chart_origin.x + t.x1;
                p.vline(x0, y0..=y0 + half, Stroke::new(1.0, s.grid));
                if x1 - x0 < 14.0 {
                    continue;
                }
                let cell =
                    Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y0 + half)).intersect(hdr);
                if cell.width() <= 0.0 {
                    continue;
                }
                let lx = x0.max(hdr.left()) + 4.0;
                p.with_clip_rect(cell).text(
                    Pos2::new(lx, y0 + half / 2.0),
                    Align2::LEFT_CENTER,
                    &t.label,
                    FontId::proportional(s.axis_size),
                    color,
                );
            }
        }
        p.hline(hdr.x_range(), hdr.top() + half, Stroke::new(1.0, s.grid));
        p.hline(hdr.x_range(), hdr.bottom() - 0.5, Stroke::new(1.0, s.grid));
        let tx = self.x(today) + self.scale.px_per_day / 2.0;
        p.add(Shape::convex_polygon(
            vec![
                Pos2::new(tx - 5.0, hdr.bottom() - 7.0),
                Pos2::new(tx + 5.0, hdr.bottom() - 7.0),
                Pos2::new(tx, hdr.bottom()),
            ],
            s.today,
            Stroke::NONE,
        ));
    }

    fn paint_corner(&self, ui: &Ui) {
        let s = self.style;
        let corner = Rect::from_min_max(
            self.view.min,
            Pos2::new(
                self.view.left() + self.left,
                self.view.top() + HEADER_HEIGHT,
            ),
        );
        let p = ui.painter_at(corner);
        p.rect_filled(corner, CornerRadius::ZERO, s.header_background);
        let cy = corner.center().y;
        p.text(
            Pos2::new(corner.left() + PANE_PAD, cy),
            Align2::LEFT_CENTER,
            "Task",
            FontId::proportional(s.axis_size + 0.5),
            s.text,
        );
        if self.left >= COLUMNS_MIN_WIDTH {
            p.text(
                Pos2::new(corner.right() - 56.0, cy),
                Align2::RIGHT_CENTER,
                "Days",
                FontId::proportional(s.axis_size),
                s.text,
            );
            p.text(
                Pos2::new(corner.right() - 8.0, cy),
                Align2::RIGHT_CENTER,
                "Done",
                FontId::proportional(s.axis_size),
                s.text,
            );
        }
        p.hline(
            corner.x_range(),
            corner.bottom() - 0.5,
            Stroke::new(1.0, s.grid),
        );
        p.vline(
            corner.right() - 0.5,
            corner.y_range(),
            Stroke::new(1.0, s.grid),
        );
    }
}

/// Diagonal hatch lines over `r`. `dir` 1.0 leans right, -1.0 leans left.
fn hatch_rect(p: &Painter, r: Rect, color: egui::Color32, dir: f32) {
    if r.width() <= 0.0 || r.height() <= 0.0 {
        return;
    }
    let hp = p.with_clip_rect(r.intersect(p.clip_rect()));
    let step = 6.0;
    let h = r.height();
    let n = ((r.width() + h) / step).ceil() as usize + 1;
    for k in 0..n {
        let x = r.left() - h + k as f32 * step;
        let (a, b) = if dir > 0.0 {
            (Pos2::new(x, r.bottom()), Pos2::new(x + h, r.top()))
        } else {
            (Pos2::new(x, r.top()), Pos2::new(x + h, r.bottom()))
        };
        hp.line_segment([a, b], Stroke::new(1.0, color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_zoom_keeps_left_edge_date() {
        let mut state = GanttState {
            scroll: Vec2::new(320.0, 0.0),
            ..GanttState::default()
        };
        state.set_zoom(Zoom::Week);
        // 320 px at 32 px/day = day 10; at 12 px/day that is 120 px.
        assert_eq!(state.pending_offset, Some(Vec2::new(120.0, 0.0)));
        state.set_px_per_day(1000.0);
        assert_eq!(state.px_per_day, MAX_PX_PER_DAY);
    }

    #[test]
    fn toggle_collapsed_round_trips() {
        let mut state = GanttState::default();
        state.toggle_collapsed(4);
        assert!(state.collapsed.contains(&4));
        state.toggle_collapsed(4);
        assert!(state.collapsed.is_empty());
    }
}
