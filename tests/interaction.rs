//! Headless input tests: real egui frames fed with pointer and key events,
//! the same way an integration would. No window, no GPU.

use chrono::NaiveDate;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
use egui_gantt::layout::{chart_range, Geometry, TimeScale};
use egui_gantt::widget::{EDGE_GRIP, HANDLE_OFFSET, HEADER_HEIGHT, INDENT, PANE_PAD, TOGGLE_WIDTH};
use egui_gantt::{Gantt, GanttEvent, GanttModel, GanttState, Link, LinkKind, Row, Zoom};

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap_or_default()
}

/// Fixture A with a summary on top: rows 0 S, 1 A, 2 B, 3 C, 4 D, 5 M.
fn model() -> GanttModel {
    GanttModel {
        rows: vec![
            Row::summary(10, "S", "Launch", d(2026, 11, 2), d(2026, 11, 12)),
            Row::task(1, "A", "A", d(2026, 11, 2), d(2026, 11, 4)).depth(1),
            Row::task(2, "B", "B", d(2026, 11, 5), d(2026, 11, 6)).depth(1),
            Row::task(3, "C", "C", d(2026, 11, 5), d(2026, 11, 10)).depth(1),
            Row::task(4, "D", "D", d(2026, 11, 11), d(2026, 11, 12)).depth(1),
            Row::milestone(5, "M", "M", d(2026, 11, 12)).depth(1),
        ],
        links: vec![
            Link::fs(1, 2),
            Link::fs(1, 3),
            Link::fs(2, 4),
            Link::fs(3, 4),
            Link::new(4, 5, LinkKind::FinishToFinish),
        ],
        today: Some(d(2026, 11, 5)),
        ..GanttModel::default()
    }
}

struct Harness {
    ctx: egui::Context,
    model: GanttModel,
    state: GanttState,
    time: f64,
    events: Vec<GanttEvent>,
}

impl Harness {
    fn new() -> Self {
        let mut h = Self {
            ctx: egui::Context::default(),
            model: model(),
            state: GanttState::default(),
            time: 0.0,
            events: Vec::new(),
        };
        h.frame(vec![]);
        h.frame(vec![]);
        h
    }

    fn frame(&mut self, input: Vec<Event>) {
        self.time += 0.05;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 500.0))),
            time: Some(self.time),
            events: input,
            ..Default::default()
        };
        let (model, state, events) = (&self.model, &mut self.state, &mut self.events);
        let mut full = self.ctx.run_ui(raw, |ui| {
            let out = Gantt::new(model).show(ui, state);
            events.extend(out.events);
        });
        full.textures_delta.clear();
    }

    /// Screen position of chart-space (0, 0), valid while not scrolled.
    fn chart_origin(&self) -> Pos2 {
        let view = self.state.view_rect().unwrap_or(Rect::NOTHING);
        Pos2::new(
            view.left() + self.state.left_width,
            view.top() + HEADER_HEIGHT,
        )
    }

    fn scale(&self) -> TimeScale {
        let today = self.model.today.unwrap_or_default();
        TimeScale {
            origin: chart_range(&self.model, today).0,
            px_per_day: self.state.px_per_day,
        }
    }

    fn bar(&self, pos: usize) -> Rect {
        Geometry::default()
            .bar_rect(&self.scale(), pos, &self.model.rows[pos])
            .translate(self.chart_origin().to_vec2())
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        self.frame(vec![Event::PointerMoved(from.lerp(to, 0.5))]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.frame(vec![button(to, false)]);
        self.frame(vec![]);
    }

    fn click(&mut self, at: Pos2) {
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.frame(vec![]);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let ev = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
    }

    fn take(&mut self) -> Vec<GanttEvent> {
        std::mem::take(&mut self.events)
    }
}

#[test]
fn dragging_a_bar_moves_it_by_working_days() {
    let mut h = Harness::new();
    let b = h.bar(2);
    // Two days right: Thu 5 lands on Sat 7, snaps to Mon 9, keeps 2 days.
    let ppd = h.state.px_per_day;
    h.drag(b.center(), b.center() + Vec2::new(2.0 * ppd, 0.0));
    let ev = h.take();
    assert!(ev.contains(&GanttEvent::Selected(2)), "{ev:?}");
    assert!(
        ev.contains(&GanttEvent::Moved {
            id: 2,
            start: d(2026, 11, 9),
            finish: d(2026, 11, 10),
            violations: vec![],
        }),
        "{ev:?}"
    );
    assert!(!h.state.is_dragging());
}

#[test]
fn moving_into_a_successor_reports_the_broken_link() {
    let mut h = Harness::new();
    let c = h.bar(3);
    let ppd = h.state.px_per_day;
    // C one day later collides with D through link index 3.
    h.drag(c.center(), c.center() + Vec2::new(ppd, 0.0));
    let moved: Vec<_> = h
        .take()
        .into_iter()
        .filter(|e| matches!(e, GanttEvent::Moved { .. }))
        .collect();
    assert_eq!(
        moved,
        vec![GanttEvent::Moved {
            id: 3,
            start: d(2026, 11, 6),
            finish: d(2026, 11, 11),
            violations: vec![3],
        }]
    );
}

#[test]
fn dragging_the_right_end_resizes() {
    let mut h = Harness::new();
    let c = h.bar(3);
    let grab = Pos2::new(c.right() - EDGE_GRIP / 2.0, c.center().y);
    let ppd = h.state.px_per_day;
    // Drop on Thu 12: C finishes on 12 and breaks C -> D.
    h.drag(grab, grab + Vec2::new(2.0 * ppd, 0.0));
    let ev = h.take();
    assert!(
        ev.contains(&GanttEvent::Resized {
            id: 3,
            finish: d(2026, 11, 12),
            violations: vec![3],
        }),
        "{ev:?}"
    );
}

#[test]
fn dragging_the_handle_onto_a_row_links() {
    let mut h = Harness::new();
    let b = h.bar(2);
    let handle = Pos2::new(b.right() + HANDLE_OFFSET, b.center().y);
    let target = h.bar(5).center();
    h.drag(handle, target);
    let ev = h.take();
    assert!(
        ev.contains(&GanttEvent::Linked {
            from: 2,
            to: 5,
            kind: LinkKind::FinishToStart,
        }),
        "{ev:?}"
    );
}

#[test]
fn escape_cancels_a_drag() {
    let mut h = Harness::new();
    let b = h.bar(2);
    let to = b.center() + Vec2::new(3.0 * h.state.px_per_day, 0.0);
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.frame(vec![Event::PointerMoved(b.center())]);
    h.frame(vec![press(b.center(), true)]);
    h.frame(vec![Event::PointerMoved(to)]);
    assert!(h.state.is_dragging());
    h.key(Key::Escape, Modifiers::NONE);
    assert!(!h.state.is_dragging());
    h.frame(vec![press(to, false)]);
    h.frame(vec![]);
    assert!(!h
        .take()
        .iter()
        .any(|e| matches!(e, GanttEvent::Moved { .. })));
}

#[test]
fn pane_edge_drag_changes_width_within_limits() {
    let mut h = Harness::new();
    let view = h.state.view_rect().unwrap_or(Rect::NOTHING);
    let edge = Pos2::new(view.left() + h.state.left_width, view.top() + 120.0);
    h.drag(edge, edge + Vec2::new(80.0, 0.0));
    assert!(
        (h.state.left_width - 380.0).abs() < 0.5,
        "{}",
        h.state.left_width
    );
    let edge = Pos2::new(view.left() + h.state.left_width, view.top() + 120.0);
    h.drag(edge, edge - Vec2::new(900.0, 0.0));
    assert!((h.state.left_width - 160.0).abs() < 0.5);
}

#[test]
fn clicking_selects_and_the_triangle_collapses() {
    let mut h = Harness::new();
    let a = h.bar(1);
    h.click(Pos2::new(a.left() - 40.0, a.center().y));
    assert_eq!(h.take(), vec![GanttEvent::Selected(1)]);
    assert_eq!(h.state.selected, Some(1));

    let view = h.state.view_rect().unwrap_or(Rect::NOTHING);
    let row0 = h.chart_origin().y + 14.0;
    let toggle = Pos2::new(view.left() + PANE_PAD + TOGGLE_WIDTH / 2.0, row0);
    h.click(toggle);
    assert!(h.state.collapsed.contains(&10));
    assert!(h.take().is_empty(), "toggling does not select");
    // Children hidden: a click where row 1 was hits nothing.
    h.click(Pos2::new(
        view.left() + PANE_PAD + INDENT + 40.0,
        row0 + 28.0,
    ));
    assert!(h.take().is_empty());
}

#[test]
fn keyboard_selects_moves_and_resizes() {
    let mut h = Harness::new();
    let b = h.bar(2);
    h.click(Pos2::new(b.left() - 30.0, b.center().y));
    assert_eq!(h.take(), vec![GanttEvent::Selected(2)]);

    h.key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(h.take(), vec![GanttEvent::Selected(3)]);
    h.key(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(h.take(), vec![GanttEvent::Selected(2)]);

    h.key(Key::ArrowRight, Modifiers::ALT);
    assert_eq!(
        h.take(),
        vec![GanttEvent::Moved {
            id: 2,
            start: d(2026, 11, 6),
            finish: d(2026, 11, 9),
            violations: vec![],
        }]
    );
    h.key(Key::ArrowRight, Modifiers::ALT | Modifiers::SHIFT);
    assert_eq!(
        h.take(),
        vec![GanttEvent::Resized {
            id: 2,
            finish: d(2026, 11, 9),
            violations: vec![],
        }]
    );
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(h.take(), vec![GanttEvent::Opened(2)]);

    // Left on a leaf goes to the parent; Left on the parent collapses it.
    h.key(Key::ArrowLeft, Modifiers::NONE);
    assert_eq!(h.take(), vec![GanttEvent::Selected(10)]);
    h.key(Key::ArrowLeft, Modifiers::NONE);
    assert!(h.state.collapsed.contains(&10));
    h.key(Key::ArrowRight, Modifiers::NONE);
    assert!(!h.state.collapsed.contains(&10));
}

#[test]
fn read_only_chart_does_not_edit() {
    let mut h = Harness::new();
    let b = h.bar(2);
    let ppd = h.state.px_per_day;
    let (model, from, to) = (
        h.model.clone(),
        b.center(),
        b.center() + Vec2::new(2.0 * ppd, 0.0),
    );
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let mut events = Vec::new();
    for input in [
        vec![Event::PointerMoved(from)],
        vec![button(from, true)],
        vec![Event::PointerMoved(to)],
        vec![button(to, false)],
        vec![],
    ] {
        h.time += 0.05;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 500.0))),
            time: Some(h.time),
            events: input,
            ..Default::default()
        };
        let state = &mut h.state;
        let mut full = h.ctx.run_ui(raw, |ui| {
            events.extend(Gantt::new(&model).editable(false).show(ui, state).events);
        });
        full.textures_delta.clear();
    }
    assert!(
        !events.iter().any(|e| matches!(e, GanttEvent::Moved { .. })),
        "{events:?}"
    );
}

#[test]
fn renders_all_zooms_and_empty_model() {
    for zoom in [Zoom::Day, Zoom::Week, Zoom::Month] {
        let mut h = Harness::new();
        h.state.set_zoom(zoom);
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(h.state.zoom(), zoom);
    }
    let mut h = Harness::new();
    h.model = GanttModel::default();
    h.frame(vec![]);
    assert!(h.take().is_empty());
}
