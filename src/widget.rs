//! The egui widget: draws a [`GanttModel`] and reports what the user did.
//!
//! Layout: a sticky header (two axis rows) on top, a sticky task pane on the
//! left, and the scrolling chart body. Only visible rows, days and links are
//! drawn.

use crate::calendar::DayKind;
use crate::layout::{self, arrowhead, Geometry, TimeScale, Zoom};
use crate::model::{GanttModel, LinkKind, Row, RowId, RowKind};
use crate::style::GanttStyle;
use chrono::{Days, NaiveDate};
use egui::{
    Align2, CornerRadius, FontId, IdSalt, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind,
    Ui, Vec2,
};
use std::collections::HashMap;

/// Height of the two-row time axis.
pub const HEADER_HEIGHT: f32 = 44.0;
/// Smallest zoom (pixels per day).
pub const MIN_PX_PER_DAY: f32 = 2.0;
/// Largest zoom (pixels per day).
pub const MAX_PX_PER_DAY: f32 = 64.0;
/// Narrowest task pane that still shows the duration and percent columns.
const COLUMNS_MIN_WIDTH: f32 = 240.0;
const INDENT: f32 = 14.0;
/// Gap between a bar's end and its label: past the arrow stub.
const LABEL_GAP: f32 = layout::LINK_STUB + 6.0;

/// What the user did this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GanttEvent {
    /// A row was clicked (in the pane or the chart).
    Selected(RowId),
    /// A row was double-clicked.
    Opened(RowId),
}

/// Widget state that lives across frames. Owned by the caller.
#[derive(Clone, Debug, PartialEq)]
pub struct GanttState {
    /// Current zoom.
    pub px_per_day: f32,
    /// Width of the task pane.
    pub left_width: f32,
    /// Selected row, highlighted in pane and chart.
    pub selected: Option<RowId>,
    scroll: Vec2,
    pending_offset: Option<Vec2>,
    view_rect: Option<Rect>,
}

impl Default for GanttState {
    fn default() -> Self {
        Self {
            px_per_day: Zoom::Day.px_per_day(),
            left_width: 300.0,
            selected: None,
            scroll: Vec2::ZERO,
            pending_offset: None,
            view_rect: None,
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

    /// Scroll offset of the chart (x in chart space, y in rows space).
    #[must_use]
    pub fn scroll(&self) -> Vec2 {
        self.scroll
    }

    /// Screen rectangle the widget used last frame.
    #[must_use]
    pub fn view_rect(&self) -> Option<Rect> {
        self.view_rect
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

    /// Draw the chart and collect events.
    ///
    /// Input: plain wheel scrolls rows, Shift+wheel scrolls time, Alt+wheel
    /// zooms the time axis around the pointer. Ctrl+wheel is left alone so
    /// the host app's UI zoom keeps working.
    pub fn show(self, ui: &mut Ui, state: &mut GanttState) -> GanttResponse {
        let style = self
            .style
            .cloned()
            .unwrap_or_else(|| GanttStyle::from_visuals(ui.visuals()));
        let model = self.model;
        let today = model
            .today
            .unwrap_or_else(|| chrono::Local::now().date_naive());

        let display: Vec<usize> = (0..model.rows.len())
            .filter(|&i| {
                !self.critical_only
                    || model.rows[i].critical
                    || model.rows[i].kind == RowKind::Summary
            })
            .collect();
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
        let left = state.left_width;
        let days = (end - origin).num_days().max(1) as f32;
        let content = Vec2::new(
            left + days * scale.px_per_day,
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
        let selected = state.selected;
        let out = area.show_viewport(ui, |ui, viewport| {
            let (rect, response) = ui.allocate_exact_size(content, Sense::click());
            let o = rect.min;
            let view = Rect::from_min_max(o + viewport.min.to_vec2(), o + viewport.max.to_vec2());
            let ctx = Frame {
                model,
                style: &style,
                scale,
                geo,
                left,
                display: &display,
                pos_of: &pos_of,
                selected,
                view,
                chart_origin: Pos2::new(o.x + left, o.y + HEADER_HEIGHT),
            };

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

            ctx.paint_body(
                ui,
                rows.clone(),
                first_day,
                last_day,
                self.show_baseline,
                today,
            );
            ctx.paint_pane(ui, rows.clone());
            ctx.paint_header(ui, first_day, last_day, today);
            ctx.paint_corner(ui);

            // Pointer: which row, which bar.
            let mut bar_hit = None;
            if let Some(p) = response.hover_pos() {
                if p.y >= view.top() + HEADER_HEIGHT {
                    let row_pos = ((p.y - ctx.chart_origin.y) / geo.row_height).floor();
                    if row_pos >= 0.0 && (row_pos as usize) < display.len() {
                        let rp = row_pos as usize;
                        let row = &model.rows[display[rp]];
                        hovered = Some(row.id);
                        if p.x >= view.left() + left {
                            let bar = geo
                                .bar_rect(&scale, rp, row)
                                .translate(ctx.chart_origin.to_vec2())
                                .expand(3.0);
                            if bar.contains(p) {
                                bar_hit = Some(display[rp]);
                            }
                        }
                    }
                }
            }
            if response.clicked() {
                if let Some(id) = hovered {
                    events.push(GanttEvent::Selected(id));
                }
            }
            if response.double_clicked() {
                if let Some(id) = hovered {
                    events.push(GanttEvent::Opened(id));
                }
            }
            match bar_hit {
                Some(i) => {
                    let row = &model.rows[i];
                    response.on_hover_ui_at_pointer(|ui| row_tooltip(ui, model, row))
                }
                None => response,
            }
        });

        for e in &events {
            if let GanttEvent::Selected(id) = e {
                state.selected = Some(*id);
            }
        }
        state.scroll = out.state.clamped_offset();
        state.view_rect = Some(out.inner_rect);
        GanttResponse {
            response: out.inner,
            events,
            hovered,
        }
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

/// Everything one frame of drawing needs.
struct Frame<'m> {
    model: &'m GanttModel,
    style: &'m GanttStyle,
    scale: TimeScale,
    geo: Geometry,
    left: f32,
    display: &'m [usize],
    pos_of: &'m HashMap<RowId, usize>,
    selected: Option<RowId>,
    /// Visible part of the content, in screen space.
    view: Rect,
    /// Screen position of chart-space (0, 0).
    chart_origin: Pos2,
}

impl Frame<'_> {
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

    fn row_bg(&self, pos: usize, row: &Row) -> Option<egui::Color32> {
        if Some(row.id) == self.selected {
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
    ) {
        let body = self.body_rect();
        let p = ui.painter_at(body);
        let s = self.style;
        p.rect_filled(body, CornerRadius::ZERO, s.background);

        for pos in rows.clone() {
            let row = &self.model.rows[self.display[pos]];
            if let Some(c) = self.row_bg(pos, row) {
                let y = self.row_y(pos);
                p.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(body.left(), y),
                        Pos2::new(body.right(), y + self.geo.row_height),
                    ),
                    CornerRadius::ZERO,
                    c,
                );
            }
        }

        self.paint_days(&p, body, first, last);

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
            let from = &self.model.rows[self.display[pf]];
            let to = &self.model.rows[self.display[pt]];
            let path: Vec<Pos2> = self
                .geo
                .link_path(&self.scale, pf, from, pt, to, link.kind)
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
            let row = &self.model.rows[self.display[pos]];
            let label_x;
            match row.kind {
                RowKind::Task => {
                    let r = self.geo.bar_rect(&self.scale, pos, row).translate(off);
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
                    let r = self.geo.bar_rect(&self.scale, pos, row).translate(off);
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
            // Label with a backing so it stays readable over hatching,
            // grid lines and arrows.
            let galley = p.layout_no_wrap(
                row.label.clone(),
                FontId::proportional(s.label_size - 1.0),
                s.text,
            );
            let at = Align2::LEFT_CENTER.anchor_size(
                Pos2::new(label_x, self.chart_origin.y + self.geo.bar_center_y(pos)),
                galley.size(),
            );
            p.rect_filled(
                at.expand2(Vec2::new(3.0, 1.0)),
                CornerRadius::same(2),
                s.background.gamma_multiply(0.9),
            );
            p.galley(at.min, galley, s.text);
        }
    }

    fn paint_pane(&self, ui: &Ui, rows: std::ops::Range<usize>) {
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
            let row = &self.model.rows[self.display[pos]];
            let y = self.row_y(pos);
            let band = Rect::from_min_max(
                Pos2::new(pane.left(), y),
                Pos2::new(pane.right(), y + self.geo.row_height),
            );
            if let Some(c) = self.row_bg(pos, row) {
                p.rect_filled(band, CornerRadius::ZERO, c);
            }
            if Some(row.id) == self.selected {
                p.rect_stroke(
                    band,
                    CornerRadius::ZERO,
                    Stroke::new(1.5, s.selection_stroke),
                    StrokeKind::Inside,
                );
            }
            let cy = band.center().y;
            let text_clip = Rect::from_min_max(
                Pos2::new(pane.left(), band.top()),
                Pos2::new(label_right, band.bottom()),
            )
            .intersect(pane);
            let tp = p.with_clip_rect(text_clip);
            let mut x = pane.left() + 8.0 + f32::from(row.depth) * INDENT;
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
            Pos2::new(corner.left() + 8.0, cy),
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
    use crate::model::{Link, Row};

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap_or_default()
    }

    fn model() -> GanttModel {
        GanttModel {
            rows: vec![
                Row::summary(10, "BC-1", "Launch", d(2026, 11, 2), d(2026, 11, 17)),
                Row::task(1, "BC-2", "Design", d(2026, 11, 2), d(2026, 11, 4))
                    .depth(1)
                    .progress(1.0)
                    .critical(true),
                Row::task(2, "BC-3", "Docs", d(2026, 11, 5), d(2026, 11, 6)).depth(1),
                Row::milestone(3, "M1", "Release", d(2026, 11, 17)).depth(1),
            ],
            links: vec![Link::fs(1, 2), Link::fs(2, 3).lag(2), Link::fs(1, 99)],
            today: Some(d(2026, 11, 5)),
            ..GanttModel::default()
        }
    }

    fn run_frames(model: &GanttModel, state: &mut GanttState, frames: usize, critical_only: bool) {
        let ctx = egui::Context::default();
        for _ in 0..frames {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0))),
                ..Default::default()
            };
            let mut full = ctx.run_ui(raw, |ui| {
                let out = Gantt::new(model)
                    .critical_only(critical_only)
                    .show(ui, state);
                assert!(out.events.is_empty());
            });
            // No renderer in tests: acknowledge the font atlas upload.
            full.textures_delta.clear();
            assert!(!full.shapes.is_empty());
        }
    }

    #[test]
    fn renders_headless_in_both_styles_and_all_zooms() {
        let m = model();
        for zoom in [Zoom::Day, Zoom::Week, Zoom::Month] {
            let mut state = GanttState::default();
            state.set_zoom(zoom);
            run_frames(&m, &mut state, 3, false);
            assert!(state.view_rect().is_some());
            assert_eq!(state.zoom(), zoom);
        }
        let mut state = GanttState::default();
        run_frames(&m, &mut state, 2, true);
    }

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
    fn empty_model_renders() {
        let mut state = GanttState::default();
        run_frames(&GanttModel::default(), &mut state, 2, false);
    }
}
