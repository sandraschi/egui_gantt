# AGENTS.md - egui_gantt

Standalone egui Gantt widget, intended for crates.io. Design source: `taskcraft/docs/PM_SPEC.md` sections 5 and 6 (layout, data contract, publishing). Fleet rules: `mcp-central-docs/standards/RUST_ARTCRAFT_STANDARD.md`.

## Rules

- Depends on `egui` and `chrono` only (`eframe` as a dev-dependency for the example). Nothing fleet-specific: no craft-biz, no theme crate. Colours come in through `GanttStyle`; fleet apps wrap it in `craft-biz-ui::gantt`.
- The widget never schedules and never touches a store. It draws a `GanttModel` and returns `GanttEvent`s.
- Pure geometry lives in `layout.rs` and is unit-tested. Painting code in `widget.rs` stays thin.
- Zero-panic: unwrap, expect, panic, todo and unimplemented are denied by `[lints]`; `unsafe_code` is forbidden.
- High contrast is tested (`style.rs`): text 7:1 on every background in both styles, graphics 3:1. New colours must pass.
- Ctrl+wheel belongs to the host app's UI zoom. The time axis zooms with Alt+wheel and the zoom presets.
- Pin `egui` to one minor version. Moving to a new egui minor is a new minor release of this crate.

## Repo hygiene

- Line endings: LF only (`.gitattributes` enforces it).
- Single trunk: work on `main`. No agent branches, no leftover WIP.
- No em dash characters anywhere (code, docs, commit messages). Use a hyphen.
- No `*.bak`, `target/`, `shots/` or binaries in git.

## Gates (all must pass before commit)

1. `cargo clippy --all-targets --all-features -- -D warnings`
2. `cargo test --all-targets`
3. `cargo fmt --all --check`
4. Look at it: `EGUI_GANTT_SCREENSHOT=shots/x.bmp cargo run --example basic` (see the example's header for the other variables) after any painting change
5. `CHANGELOG.md` line added
