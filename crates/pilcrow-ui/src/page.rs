//! Page geometry: a measured column, horizontally centered under a fixed head.
//!
//! The column width itself is measured by the editor in the face it actually
//! paints. This module owns the surrounding arithmetic so the caret, clicks
//! and chrome all agree on where the page is.

use crate::typography::HEAD;

/// Minimum horizontal gutter on each side when the window is wide enough for
/// the full measured column.
const WIDE_MIN_MARGIN: f32 = 72.0;

/// Minimum and maximum window-width multipliers when scaling text with the
/// window. Leaves headroom for manual `0.875..=1.375` stops inside
/// `style::look_scaled`'s `0.75..=1.75` clamp.
pub const WINDOW_SCALE_MIN: f32 = 0.90;
pub const WINDOW_SCALE_MAX: f32 = 1.25;
/// Window width (pt) at or below which the multiplier clamps to [`WINDOW_SCALE_MIN`].
pub const WINDOW_SCALE_MIN_WIDTH: f32 = 800.0;
/// Window width (pt) where the multiplier equals `1.0` (matches the default window width).
pub const WINDOW_SCALE_BASE_WIDTH: f32 = 1000.0;
/// Window width (pt) at or above which the multiplier clamps to [`WINDOW_SCALE_MAX`].
pub const WINDOW_SCALE_MAX_WIDTH: f32 = 1500.0;

/// Smooth window-width multiplier: linearly interpolates from
/// [`WINDOW_SCALE_MIN`] (`0.90`) at `<= 800 pt`, through `1.0` at `1000 pt`,
/// to [`WINDOW_SCALE_MAX`] (`1.25`) at `>= 1500 pt`.
pub fn window_scale_for(window_width: f32) -> f32 {
    if !window_width.is_finite() {
        return 1.0;
    }
    let t = ((window_width - WINDOW_SCALE_MIN_WIDTH)
        / (WINDOW_SCALE_MAX_WIDTH - WINDOW_SCALE_MIN_WIDTH))
        .clamp(0.0, 1.0);
    WINDOW_SCALE_MIN + (WINDOW_SCALE_MAX - WINDOW_SCALE_MIN) * t
}

/// Effective text scale combining the reader's manual stop with the optional
/// window-width multiplier, clamped to `0.75..=1.75`.
pub fn effective_scale_for(manual_scale: f32, window_width: f32, auto_scale: bool) -> f32 {
    let manual = if manual_scale.is_finite() {
        manual_scale.clamp(0.75, 1.75)
    } else {
        1.0
    };
    let factor = if auto_scale {
        window_scale_for(window_width)
    } else {
        1.0
    };
    (manual * factor).clamp(0.75, 1.75)
}

/// The placed page within a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    /// Empty space above the first line.
    pub head: f32,
    /// Space between the window's left edge and the column.
    pub margin: f32,
    /// The measured text column.
    pub column: f32,
}

/// The horizontal margin that centers `column` in `window_width`, floored at
/// [`WIDE_MIN_MARGIN`] so a narrow window keeps a readable gutter.
pub fn margin_for(window_width: f32, column: f32) -> f32 {
    ((window_width - column) * 0.5).max(WIDE_MIN_MARGIN)
}

/// Place a measured column centered in a window.
pub fn page_for(window_width: f32, column: f32) -> Page {
    Page {
        head: HEAD,
        margin: margin_for(window_width, column),
        column,
    }
}

/// The true space to the right of the column. This can be negative when the
/// window is narrower than the page; check [`fits`] rather than hiding the
/// overflow behind a floor.
pub fn right_for(window_width: f32, page: Page) -> f32 {
    window_width - page.margin - page.column
}

/// The smallest window width that centers the full measured column with
/// [`WIDE_MIN_MARGIN`] on each side while keeping the plan's 720 pt minimum.
pub fn min_width_for(column: f32) -> f32 {
    (column + WIDE_MIN_MARGIN * 2.0).max(720.0)
}

/// Whether the page has a real right gutter in this window.
pub fn fits(window_width: f32, page: Page) -> bool {
    right_for(window_width, page) >= 24.0
}

/// Place a column centered inside `window_width`: preserves [`page_for`]
/// whenever both side gutters meet [`WIDE_MIN_MARGIN`], and narrows margins
/// and column symmetrically on split-screen widths so prose stays centered
/// without clipping past either edge.
pub fn responsive_page_for(window_width: f32, desired_column: f32) -> Page {
    let min_margin = (window_width * 0.08).clamp(24.0, WIDE_MIN_MARGIN);
    let column = (window_width - min_margin * 2.0)
        .max(120.0)
        .min(desired_column);
    let margin = ((window_width - column) * 0.5).max(0.0);
    Page {
        head: HEAD,
        margin,
        column,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 66 IBM Plex Mono `x`s at 16 px is about 634 points (0.6 em advance).
    /// The exact value comes from the text system in the editor; this is
    /// only a stable stand-in here.
    const COLUMN: f32 = 633.6;

    #[test]
    fn page_geometry_is_stable_across_widths() {
        for width in [720.0, 800.0, 1000.0, 1600.0] {
            let page = page_for(width, COLUMN);
            assert_eq!(page.head, 64.0, "head changed at {width}");
            assert_eq!(page.column, COLUMN, "column changed at {width}");
            assert!(
                page.margin >= WIDE_MIN_MARGIN,
                "margin {} fell below floor at {width}",
                page.margin
            );
            assert!(page.column > 0.0, "empty column at {width}");
            if width >= min_width_for(COLUMN) {
                assert!(
                    fits(width, page),
                    "right gutter collapsed at legal width {width}"
                );
                assert!(
                    (page.margin - right_for(width, page)).abs() < 1e-3,
                    "column was not centered at {width}: left={}, right={}",
                    page.margin,
                    right_for(width, page)
                );
            }
            if width == 720.0 {
                assert!(
                    !fits(width, page),
                    "the known-overflowing 720 pt window was reported as fitting"
                );
            }
        }
    }

    #[test]
    fn minimum_width_leaves_a_real_gutter() {
        let min = min_width_for(COLUMN);
        let page = page_for(min, COLUMN);
        assert!(fits(min, page));
        assert!(right_for(min, page) >= WIDE_MIN_MARGIN - 1e-3);
        assert!((page.margin - right_for(min, page)).abs() < 1e-3);
    }

    #[test]
    fn margin_centers_column_with_a_floor() {
        assert_eq!(margin_for(0.0, COLUMN), WIDE_MIN_MARGIN);
        assert_eq!(margin_for(720.0, COLUMN), WIDE_MIN_MARGIN);
        assert!((margin_for(1000.0, COLUMN) - (1000.0 - COLUMN) * 0.5).abs() < 1e-3);
        assert!((margin_for(1280.0, COLUMN) - (1280.0 - COLUMN) * 0.5).abs() < 1e-3);
        assert!((margin_for(1600.0, COLUMN) - (1600.0 - COLUMN) * 0.5).abs() < 1e-3);
        assert!((margin_for(4000.0, COLUMN) - (4000.0 - COLUMN) * 0.5).abs() < 1e-3);
        assert!(margin_for(800.0, COLUMN) < margin_for(1000.0, COLUMN));
    }

    #[test]
    fn a_wide_window_centers_the_column_without_stretching_it() {
        let narrow = page_for(1000.0, COLUMN);
        let wide = page_for(1600.0, COLUMN);
        let ultra = page_for(2560.0, COLUMN);
        assert_eq!(narrow.column, COLUMN);
        assert_eq!(wide.column, COLUMN);
        assert_eq!(ultra.column, COLUMN);
        assert!(wide.margin > narrow.margin);
        assert!(ultra.margin > wide.margin);
        for (width, page) in [(1000.0, narrow), (1600.0, wide), (2560.0, ultra)] {
            assert!(
                (page.margin - right_for(width, page)).abs() < 1e-3,
                "column drifted off center at {width}: left={}, right={}",
                page.margin,
                right_for(width, page)
            );
        }
    }

    #[test]
    fn responsive_page_centers_across_narrow_transition_and_wide_widths() {
        for width in [900.0, 1000.0, 1280.0, 1600.0, 2560.0] {
            assert_eq!(responsive_page_for(width, COLUMN), page_for(width, COLUMN));
        }

        for width in [
            460.0, 560.0, 600.0, 720.0, 740.0, 760.0, 800.0, 1000.0, 1280.0, 1600.0,
        ] {
            let page = responsive_page_for(width, COLUMN);
            assert!(page.column <= COLUMN);
            assert!(
                page.margin + page.column < width,
                "column overflowed width {width}: {page:?}"
            );
            assert!(right_for(width, page) >= 24.0);
            assert!(
                (page.margin - right_for(width, page)).abs() < 1e-3,
                "column was not centered at {width}: left={}, right={}",
                page.margin,
                right_for(width, page)
            );
        }
    }

    #[test]
    fn window_scale_ramps_smoothly_and_clamps() {
        assert_eq!(window_scale_for(f32::NAN), 1.0);
        assert_eq!(window_scale_for(560.0), WINDOW_SCALE_MIN);
        assert_eq!(window_scale_for(800.0), WINDOW_SCALE_MIN);
        assert!((window_scale_for(1000.0) - 1.0).abs() < 1e-6);
        assert!((window_scale_for(1280.0) - 1.14).abs() < 1e-5);
        assert_eq!(window_scale_for(1500.0), WINDOW_SCALE_MAX);
        assert_eq!(window_scale_for(2560.0), WINDOW_SCALE_MAX);
        assert!(window_scale_for(800.0) < window_scale_for(1000.0));
        assert!(window_scale_for(1000.0) < window_scale_for(1280.0));
        assert!(window_scale_for(1280.0) < window_scale_for(1500.0));
    }

    #[test]
    fn effective_scale_combines_manual_and_window_predictably() {
        // Off: exact manual scale at every width.
        for width in [560.0, 1000.0, 1280.0, 2560.0] {
            assert_eq!(effective_scale_for(1.125, width, false), 1.125);
            assert_eq!(effective_scale_for(0.875, width, false), 0.875);
        }
        // On: multiplies manual stop by window factor.
        assert!((effective_scale_for(1.0, 1000.0, true) - 1.0).abs() < 1e-6);
        assert!((effective_scale_for(1.0, 1280.0, true) - 1.14).abs() < 1e-5);
        assert!((effective_scale_for(1.125, 1280.0, true) - 1.125 * 1.14).abs() < 1e-5);
        // All five manual stops fit inside `0.75..=1.75` without clipping.
        assert!(effective_scale_for(0.875, 560.0, true) > 0.75);
        assert!(effective_scale_for(1.375, 2560.0, true) < 1.75);
        // Invalid inputs fall back safely.
        assert_eq!(effective_scale_for(f32::NAN, 1280.0, false), 1.0);
        assert_eq!(effective_scale_for(5.0, 2560.0, true), 1.75);
        assert_eq!(effective_scale_for(0.1, 560.0, true), 0.75);
    }
}
