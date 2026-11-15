//! Demo window: the two schedules from the taskcraft PM_SPEC fixtures.
//!
//! - Fixture A: a five-task network with a critical path, a milestone, a
//!   summary row and a baseline (toggle "Slip C" to see C take two days
//!   longer and push D, E and the milestone).
//! - Fixture C: Christmas 2026 on an Austrian calendar, with an optional
//!   company closure on 24 December.
//!
//! Run: `cargo run --example basic`
//!
//! Screenshot mode (used for the README and visual checks): set
//! `EGUI_GANTT_SCREENSHOT=<file.bmp>`, optionally `EGUI_GANTT_FIXTURE=c`,
//! `EGUI_GANTT_DARK=1`, `EGUI_GANTT_ZOOM=week|month`, `EGUI_GANTT_SELECT=<id>`
//! and `EGUI_GANTT_COLLAPSE=<id>`. The window saves one frame as a 24-bit BMP
//! and exits.
//!
//! Edits are applied as proposed (a real app would reschedule first).

use chrono::NaiveDate;
use egui_gantt::{
    BaselineBar, Calendar, Gantt, GanttEvent, GanttModel, GanttState, GanttStyle, Link, LinkKind,
    Row, Zoom,
};

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap_or_default()
}

/// Fixture A on a Mon-Fri calendar from Mon 2 Nov 2026. `slip` makes C six
/// working days instead of four; the dates below are what a scheduler would
/// produce (the widget itself never schedules).
fn fixture_a(slip: bool) -> GanttModel {
    let (c_end, d_start, d_end, e_start, e_end) = if slip {
        (
            d(2026, 11, 12),
            d(2026, 11, 13),
            d(2026, 11, 16),
            d(2026, 11, 17),
            d(2026, 11, 19),
        )
    } else {
        (
            d(2026, 11, 10),
            d(2026, 11, 11),
            d(2026, 11, 12),
            d(2026, 11, 13),
            d(2026, 11, 17),
        )
    };
    let baseline = vec![
        bl(2, d(2026, 11, 2), d(2026, 11, 4)),
        bl(3, d(2026, 11, 5), d(2026, 11, 6)),
        bl(4, d(2026, 11, 5), d(2026, 11, 10)),
        bl(5, d(2026, 11, 11), d(2026, 11, 12)),
        bl(6, d(2026, 11, 13), d(2026, 11, 17)),
        bl(7, d(2026, 11, 17), d(2026, 11, 17)),
    ];
    GanttModel {
        rows: vec![
            Row::summary(1, "BC-1", "Launch", d(2026, 11, 2), e_end).critical(true),
            Row::task(2, "BC-2", "A  Design", d(2026, 11, 2), d(2026, 11, 4))
                .depth(1)
                .progress(1.0)
                .critical(true)
                .detail("Float 0"),
            Row::task(3, "BC-3", "B  Docs", d(2026, 11, 5), d(2026, 11, 6))
                .depth(1)
                .progress(0.5)
                .detail("Float 2 days"),
            Row::task(4, "BC-4", "C  Build API", d(2026, 11, 5), c_end)
                .depth(1)
                .progress(0.3)
                .critical(true)
                .detail("Float 0"),
            Row::task(5, "BC-5", "D  Integrate", d_start, d_end)
                .depth(1)
                .critical(true),
            Row::task(6, "BC-6", "E  Release prep", e_start, e_end)
                .depth(1)
                .critical(true),
            Row::milestone(7, "M1", "Release", e_end)
                .depth(1)
                .critical(true),
        ],
        links: vec![
            Link::fs(2, 3),
            Link::fs(2, 4).critical(true),
            Link::fs(3, 5),
            Link::fs(4, 5).critical(true),
            Link::fs(5, 6).critical(true),
            Link::new(6, 7, LinkKind::FinishToFinish).critical(true),
        ],
        calendar: Calendar::new(),
        baseline,
        today: Some(d(2026, 11, 6)),
    }
}

fn bl(row: u64, start: NaiveDate, finish: NaiveDate) -> BaselineBar {
    BaselineBar { row, start, finish }
}

/// Fixture C: A 3 days from Wed 23 Dec, B 2 days after A, C 1 day after B.
fn fixture_c(closure: bool) -> GanttModel {
    let mut calendar = Calendar::new()
        .with_holiday(d(2026, 12, 8), "Mariae Empfaengnis")
        .with_holiday(d(2026, 12, 25), "Christtag")
        .with_holiday(d(2026, 12, 26), "Stefanitag")
        .with_holiday(d(2027, 1, 1), "Neujahr")
        .with_holiday(d(2027, 1, 6), "Heilige Drei Koenige");
    if closure {
        calendar.add_closure(d(2026, 12, 24), "Office closed");
    }
    // Dates computed with the calendar, as a scheduler would.
    let a_start = d(2026, 12, 23);
    let a_end = calendar.finish_for(a_start, 3).unwrap_or(a_start);
    let b_start = calendar
        .next_working_day(a_end.succ_opt().unwrap_or(a_end))
        .unwrap_or(a_end);
    let b_end = calendar.finish_for(b_start, 2).unwrap_or(b_start);
    let c_start = calendar
        .next_working_day(b_end.succ_opt().unwrap_or(b_end))
        .unwrap_or(b_end);
    let c_end = calendar.finish_for(c_start, 1).unwrap_or(c_start);
    GanttModel {
        rows: vec![
            Row::task(1, "XM-1", "A  Year-end close", a_start, a_end).critical(true),
            Row::task(2, "XM-2", "B  Inventory count", b_start, b_end).critical(true),
            Row::task(3, "XM-3", "C  Report", c_start, c_end).critical(true),
            Row::milestone(4, "XM-4", "Books closed", c_end).critical(true),
        ],
        links: vec![
            Link::fs(1, 2).critical(true),
            Link::fs(2, 3).critical(true),
            Link::new(3, 4, LinkKind::FinishToFinish).critical(true),
        ],
        calendar,
        baseline: Vec::new(),
        today: Some(d(2026, 12, 22)),
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Fixture {
    A,
    C,
}

struct Demo {
    fixture: Fixture,
    slip: bool,
    closure: bool,
    baseline: bool,
    critical_only: bool,
    dark: bool,
    state: GanttState,
    last_event: String,
    screenshot: Option<String>,
    frames: u32,
    model: GanttModel,
    built_for: Option<(Fixture, bool, bool)>,
}

impl Demo {
    /// Rebuild the fixture when a toggle changes; otherwise keep the user's
    /// edits.
    fn refresh_model(&mut self) {
        let key = (self.fixture, self.slip, self.closure);
        if self.built_for != Some(key) {
            self.model = match self.fixture {
                Fixture::A => fixture_a(self.slip),
                Fixture::C => fixture_c(self.closure),
            };
            self.built_for = Some(key);
        }
    }

    /// Apply an edit the way a host app would. A real app would re-run its
    /// scheduler here; the demo just takes the proposed dates.
    fn apply(&mut self, event: GanttEvent) {
        let note = |v: &Vec<usize>| {
            if v.is_empty() {
                String::new()
            } else {
                format!(" (breaks {} link(s), drawn red while dragging)", v.len())
            }
        };
        self.last_event = match event {
            GanttEvent::Selected(id) => format!("Selected row {id}"),
            GanttEvent::Opened(id) => format!("Opened row {id}"),
            GanttEvent::Moved {
                id,
                start,
                finish,
                violations,
            } => {
                if let Some(r) = self.model.rows.iter_mut().find(|r| r.id == id) {
                    r.start = start;
                    r.finish = finish;
                }
                format!("Moved row {id} to {start} - {finish}{}", note(&violations))
            }
            GanttEvent::Resized {
                id,
                finish,
                violations,
            } => {
                if let Some(r) = self.model.rows.iter_mut().find(|r| r.id == id) {
                    r.finish = finish;
                }
                format!("Row {id} now ends {finish}{}", note(&violations))
            }
            GanttEvent::Linked { from, to, kind } => {
                let exists = self
                    .model
                    .links
                    .iter()
                    .any(|l| l.from == from && l.to == to);
                if !exists {
                    self.model.links.push(Link::new(from, to, kind));
                }
                format!("Linked {from} -> {to}")
            }
        };
    }
}

impl eframe::App for Demo {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.set_visuals(if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        egui::Panel::top("controls").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.fixture, Fixture::A, "Fixture A (CPM)");
                ui.selectable_value(&mut self.fixture, Fixture::C, "Fixture C (Christmas)");
                ui.separator();
                for (z, name) in [
                    (Zoom::Day, "Day"),
                    (Zoom::Week, "Week"),
                    (Zoom::Month, "Month"),
                ] {
                    if ui.selectable_label(self.state.zoom() == z, name).clicked() {
                        self.state.set_zoom(z);
                    }
                }
                ui.separator();
                match self.fixture {
                    Fixture::A => {
                        ui.checkbox(&mut self.slip, "Slip C by 2 days");
                        ui.checkbox(&mut self.baseline, "Baseline");
                    }
                    Fixture::C => {
                        ui.checkbox(&mut self.closure, "Close office on 24 Dec");
                    }
                }
                ui.checkbox(&mut self.critical_only, "Critical only");
                ui.checkbox(&mut self.dark, "Dark");
            });
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.label(format!(
                "Drag bars, ends or the round handle. Alt+wheel zooms time, Ctrl+wheel zooms the UI.   {}",
                self.last_event
            ));
        });
        self.refresh_model();
        let style = if self.dark {
            GanttStyle::dark()
        } else {
            GanttStyle::light()
        };
        let events = egui::CentralPanel::default()
            .show(ui, |ui| {
                Gantt::new(&self.model)
                    .style(&style)
                    .show_baseline(self.baseline)
                    .critical_only(self.critical_only)
                    .show(ui, &mut self.state)
                    .events
            })
            .inner;
        for e in events {
            self.apply(e);
        }
        self.frames += 1;
        if self.frames == 6 {
            if let Some(path) = self.screenshot.take() {
                ctx.request_screenshot(move |image| {
                    let code = match write_bmp(&path, &image) {
                        Ok(()) => 0,
                        Err(e) => {
                            eprintln!("screenshot failed: {e}");
                            1
                        }
                    };
                    std::process::exit(code);
                });
            }
        }
        if self.frames < 10 {
            ctx.request_repaint();
        }
    }
}

/// 24-bit bottom-up BMP, no dependencies.
fn write_bmp(path: &str, image: &egui::ColorImage) -> std::io::Result<()> {
    let [w, h] = image.size;
    let row = (w * 3).div_ceil(4) * 4;
    let data = row * h;
    let mut out = Vec::with_capacity(54 + data);
    out.extend_from_slice(b"BM");
    for v in [(54 + data) as u32, 0, 54, 40] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    for v in [0u32, data as u32, 2835, 2835, 0, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for y in (0..h).rev() {
        let start = out.len();
        for x in 0..w {
            let c = image.pixels.get(y * w + x).copied().unwrap_or_default();
            out.extend_from_slice(&[c.b(), c.g(), c.r()]);
        }
        out.resize(start + row, 0);
    }
    std::fs::write(path, out)
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 640.0])
            .with_title("egui_gantt demo"),
        ..Default::default()
    };
    eframe::run_native(
        "egui_gantt demo",
        options,
        Box::new(|_cc| {
            let env = |k: &str| std::env::var(k).unwrap_or_default();
            let mut state = GanttState::default();
            match env("EGUI_GANTT_ZOOM").as_str() {
                "week" => state.set_zoom(Zoom::Week),
                "month" => state.set_zoom(Zoom::Month),
                _ => {}
            }
            let shot = env("EGUI_GANTT_SCREENSHOT");
            state.selected = env("EGUI_GANTT_SELECT").parse().ok();
            if let Ok(id) = env("EGUI_GANTT_COLLAPSE").parse() {
                state.collapsed.insert(id);
            }
            Ok(Box::new(Demo {
                fixture: if env("EGUI_GANTT_FIXTURE") == "c" {
                    Fixture::C
                } else {
                    Fixture::A
                },
                slip: env("EGUI_GANTT_SLIP") == "1",
                closure: env("EGUI_GANTT_CLOSURE") == "1",
                baseline: true,
                critical_only: false,
                dark: env("EGUI_GANTT_DARK") == "1",
                state,
                last_event: String::new(),
                screenshot: (!shot.is_empty()).then_some(shot),
                frames: 0,
                model: GanttModel::default(),
                built_for: None,
            }))
        }),
    )
}
