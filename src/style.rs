//! Colours and fonts. The widget takes a [`GanttStyle`] instead of reading a
//! host theme, so any app can map its own theme onto it.
//!
//! The built-in light and dark styles are high contrast: body text is never
//! light grey on white, and critical items are marked by outline thickness
//! as well as colour.

use egui::{Color32, Visuals};

/// All colours and sizes the widget uses.
#[derive(Clone, Debug, PartialEq)]
pub struct GanttStyle {
    /// Chart background.
    pub background: Color32,
    /// Background of every other row.
    pub row_alt: Color32,
    /// Header and left-pane header background.
    pub header_background: Color32,
    /// Grid and separator lines.
    pub grid: Color32,
    /// Main text.
    pub text: Color32,
    /// Secondary text (keys, axis sub-labels). Still high contrast.
    pub text_weak: Color32,
    /// Task bar fill.
    pub bar: Color32,
    /// Done part of a task bar.
    pub bar_progress: Color32,
    /// Task bar outline.
    pub bar_border: Color32,
    /// Critical outline, critical arrows, critical milestones.
    pub critical: Color32,
    /// Milestone fill.
    pub milestone: Color32,
    /// Summary bracket fill.
    pub summary: Color32,
    /// Baseline ghost bar.
    pub baseline: Color32,
    /// Weekend column tint.
    pub weekend: Color32,
    /// Holiday column tint.
    pub holiday: Color32,
    /// Holiday hatch lines.
    pub holiday_hatch: Color32,
    /// Closure column tint.
    pub closure: Color32,
    /// Closure hatch lines.
    pub closure_hatch: Color32,
    /// Today line.
    pub today: Color32,
    /// Normal dependency arrows.
    pub link: Color32,
    /// Selected row background.
    pub selection: Color32,
    /// Selected row edge.
    pub selection_stroke: Color32,
    /// Row label font size.
    pub label_size: f32,
    /// Axis font size.
    pub axis_size: f32,
}

impl GanttStyle {
    /// High-contrast light style.
    #[must_use]
    pub fn light() -> Self {
        Self {
            background: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            row_alt: Color32::from_rgb(0xF3, 0xF5, 0xF8),
            header_background: Color32::from_rgb(0xE9, 0xED, 0xF1),
            grid: Color32::from_rgb(0xC9, 0xCF, 0xD6),
            text: Color32::from_rgb(0x10, 0x13, 0x17),
            text_weak: Color32::from_rgb(0x36, 0x3F, 0x49),
            bar: Color32::from_rgb(0x4A, 0x86, 0xE8),
            bar_progress: Color32::from_rgb(0x16, 0x3F, 0x86),
            bar_border: Color32::from_rgb(0x16, 0x3F, 0x86),
            critical: Color32::from_rgb(0xC0, 0x14, 0x1A),
            milestone: Color32::from_rgb(0x10, 0x13, 0x17),
            summary: Color32::from_rgb(0x10, 0x13, 0x17),
            baseline: Color32::from_rgb(0x7C, 0x86, 0x91),
            weekend: Color32::from_rgb(0xE6, 0xEA, 0xEF),
            holiday: Color32::from_rgb(0xF6, 0xE6, 0xC8),
            holiday_hatch: Color32::from_rgb(0xA8, 0x7A, 0x2C),
            closure: Color32::from_rgb(0xEC, 0xDB, 0xF2),
            closure_hatch: Color32::from_rgb(0x82, 0x45, 0xA0),
            today: Color32::from_rgb(0xD1, 0x1A, 0x2A),
            link: Color32::from_rgb(0x24, 0x2A, 0x31),
            selection: Color32::from_rgb(0xFF, 0xE7, 0x9A),
            selection_stroke: Color32::from_rgb(0x9A, 0x6C, 0x00),
            label_size: 13.0,
            axis_size: 11.5,
        }
    }

    /// High-contrast dark style.
    #[must_use]
    pub fn dark() -> Self {
        Self {
            background: Color32::from_rgb(0x15, 0x18, 0x1C),
            row_alt: Color32::from_rgb(0x1C, 0x20, 0x25),
            header_background: Color32::from_rgb(0x22, 0x27, 0x2D),
            grid: Color32::from_rgb(0x36, 0x3D, 0x45),
            text: Color32::from_rgb(0xF3, 0xF5, 0xF7),
            text_weak: Color32::from_rgb(0xC6, 0xCD, 0xD5),
            bar: Color32::from_rgb(0x3E, 0x7B, 0xE0),
            bar_progress: Color32::from_rgb(0xA6, 0xC8, 0xFF),
            bar_border: Color32::from_rgb(0xA6, 0xC8, 0xFF),
            critical: Color32::from_rgb(0xFF, 0x5C, 0x61),
            milestone: Color32::from_rgb(0xF3, 0xF5, 0xF7),
            summary: Color32::from_rgb(0xF3, 0xF5, 0xF7),
            baseline: Color32::from_rgb(0x74, 0x7E, 0x89),
            weekend: Color32::from_rgb(0x24, 0x29, 0x2F),
            holiday: Color32::from_rgb(0x3B, 0x31, 0x1F),
            holiday_hatch: Color32::from_rgb(0xD0, 0xA5, 0x58),
            closure: Color32::from_rgb(0x35, 0x27, 0x3D),
            closure_hatch: Color32::from_rgb(0xC0, 0x8E, 0xDA),
            today: Color32::from_rgb(0xFF, 0x4D, 0x5A),
            link: Color32::from_rgb(0xC6, 0xCD, 0xD5),
            selection: Color32::from_rgb(0x3D, 0x33, 0x0C),
            selection_stroke: Color32::from_rgb(0xFF, 0xD3, 0x4D),
            label_size: 13.0,
            axis_size: 11.5,
        }
    }

    /// Light or dark depending on the egui visuals.
    #[must_use]
    pub fn from_visuals(visuals: &Visuals) -> Self {
        if visuals.dark_mode {
            Self::dark()
        } else {
            Self::light()
        }
    }
}

impl Default for GanttStyle {
    fn default() -> Self {
        Self::light()
    }
}

/// WCAG relative luminance of an sRGB colour (alpha ignored).
#[must_use]
pub fn relative_luminance(c: Color32) -> f32 {
    fn channel(v: u8) -> f32 {
        let s = f32::from(v) / 255.0;
        if s <= 0.039_28 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

/// WCAG contrast ratio between two colours (1.0 to 21.0).
#[must_use]
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every place text is drawn, in both styles, must reach WCAG AAA for
    /// body text (7:1).
    #[test]
    fn text_contrast_is_high_in_both_styles() {
        for s in [GanttStyle::light(), GanttStyle::dark()] {
            for bg in [
                s.background,
                s.row_alt,
                s.header_background,
                s.weekend,
                s.holiday,
                s.closure,
                s.selection,
            ] {
                assert!(contrast_ratio(s.text, bg) >= 7.0, "text on {bg:?}");
                assert!(
                    contrast_ratio(s.text_weak, bg) >= 7.0,
                    "weak text on {bg:?}"
                );
            }
        }
    }

    /// Bars, arrows and markers must stand out from every background they
    /// can sit on (WCAG 1.4.11 non-text contrast, 3:1).
    #[test]
    fn graphics_contrast_is_at_least_three() {
        for s in [GanttStyle::light(), GanttStyle::dark()] {
            for bg in [s.background, s.row_alt, s.weekend, s.holiday, s.closure] {
                for fg in [s.bar_border, s.critical, s.milestone, s.today, s.link] {
                    assert!(contrast_ratio(fg, bg) >= 3.0, "{fg:?} on {bg:?}");
                }
            }
        }
    }

    #[test]
    fn contrast_ratio_extremes() {
        assert!((contrast_ratio(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.05);
        assert!((contrast_ratio(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 0.001);
    }
}
