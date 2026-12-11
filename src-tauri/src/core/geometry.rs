//! Fraction-based target geometry.
//!
//! A [`Rect`] lives in a single top-left-origin, absolute coordinate space (points on
//! macOS, physical pixels on Windows — the per-OS shim converts into this space). Targets
//! are expressed as fractions `(x, y, w, h)` of a display's work area, each in `0.0..=1.0`,
//! so screen size, DPI, and origin never enter the math (idea.md §5.3).

use serde::{Deserialize, Serialize};

use crate::core::actions::Action;

/// A rectangle in a top-left-origin, fraction-friendly absolute space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    /// The empty rectangle at the origin.
    #[allow(dead_code)] // used by the non-macOS stub today; by default-frame helpers soon.
    pub const ZERO: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    };

    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Rect { x, y, w, h }
    }

    /// Center point `(x, y)`.
    fn center(self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// Whether the point `(px, py)` lies inside this rectangle (half-open on the far edges).
    fn contains(self, px: f64, py: f64) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    /// Whether every edge of `self` and `other` matches within [`MATCH_TOLERANCE`]. `set_frame`
    /// results aren't exact — rounding, and terminals / min-size windows clamp — so window
    /// frames are compared with a few points of give (the snap state machine's "still where we
    /// put it" test in §7, and the "did the window move at all?" no-op check in §4).
    pub fn approx_eq(self, other: Rect) -> bool {
        (self.x - other.x).abs() <= MATCH_TOLERANCE
            && (self.y - other.y).abs() <= MATCH_TOLERANCE
            && (self.w - other.w).abs() <= MATCH_TOLERANCE
            && (self.h - other.h).abs() <= MATCH_TOLERANCE
    }
}

/// Slack (points) for "these two frames are the same". `set_frame` isn't exact — rounding, and
/// terminals / min-size windows clamp — so frames are matched with a few points of give.
pub const MATCH_TOLERANCE: f64 = 5.0;

/// Turn a `(x, y, w, h)` fraction of `work` (each component in `0.0..=1.0`) into an
/// absolute [`Rect`] inside that work area. The work area's origin is carried through, so a
/// display at a negative offset (a monitor left of / above the primary) works unchanged.
pub fn fraction_to_rect(work: Rect, fraction: (f64, f64, f64, f64)) -> Rect {
    let (fx, fy, fw, fh) = fraction;
    Rect {
        x: work.x + fx * work.w,
        y: work.y + fy * work.h,
        w: fw * work.w,
        h: fh * work.h,
    }
}

/// Area of the overlap between two rectangles (0 if they don't overlap).
fn overlap_area(a: Rect, b: Rect) -> f64 {
    let x = ((a.x + a.w).min(b.x + b.w) - a.x.max(b.x)).max(0.0);
    let y = ((a.y + a.h).min(b.y + b.h) - a.y.max(b.y)).max(0.0);
    x * y
}

/// Pick the work area of the display a window is on (idea.md §5.3). The chosen display is the
/// one whose work area has the **largest overlap** with `window`. Ties — and windows that
/// overlap nothing (offscreen) — break toward the display that contains the window's center,
/// then toward the first display. With no displays it returns `window` unchanged (degenerate;
/// there is always at least one real display).
///
/// Screen size, DPI, and negative origins never enter this: it is pure rectangle math, so a
/// window on a secondary monitor at a negative offset selects that monitor correctly.
pub fn display_for(window: Rect, displays: &[Rect]) -> Rect {
    if displays.is_empty() {
        return window;
    }
    let (cx, cy) = window.center();
    // Rank each display by (overlap area, then whether it contains the window center). The
    // higher pair wins; a strict `>` keeps the first-listed display on a full tie.
    let score = |d: Rect| (overlap_area(window, d), d.contains(cx, cy));
    let mut best = 0;
    let mut best_score = score(displays[0]);
    for (i, &d) in displays.iter().enumerate().skip(1) {
        let s = score(d);
        if s > best_score {
            best = i;
            best_score = s;
        }
    }
    displays[best]
}

/// User-tunable sizing factors (idea.md §4). Formerly module constants; issue 020 turned them
/// into persisted settings the dispatcher threads into [`target_for_with`]. All are fractions of
/// the work area, so they stay screen-size / DPI independent like the rest of the geometry.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tunables {
    /// Almost Maximize fills this fraction of the work area, centered.
    pub almost_maximize_factor: f64,
    /// Smaller/Larger add or remove this fraction of the work area per press.
    pub resize_step: f64,
    /// Smaller floor: the window won't shrink below this fraction of the work area.
    pub min_size: f64,
}

impl Tunables {
    /// The built-in defaults (the pre-020 constant values). Also the base for partial config.
    pub const DEFAULT: Tunables = Tunables {
        almost_maximize_factor: 0.9,
        resize_step: 0.05,
        min_size: 0.2,
    };
}

impl Default for Tunables {
    fn default() -> Self {
        Tunables::DEFAULT
    }
}

/// Resize `win` by `dw`/`dh` (added to width/height) keeping its center fixed, then clamp into
/// `work`: size floored at `min_w`/`min_h` and capped at the work area, origin kept on-screen.
fn resize_around_center(win: Rect, work: Rect, dw: f64, dh: f64, min_w: f64, min_h: f64) -> Rect {
    let w = (win.w + dw).clamp(min_w.min(work.w), work.w);
    let h = (win.h + dh).clamp(min_h.min(work.h), work.h);
    let (cx, cy) = win.center();
    let x = (cx - w / 2.0).clamp(work.x, work.x + work.w - w);
    let y = (cy - h / 2.0).clamp(work.y, work.y + work.h - h);
    Rect::new(x, y, w, h)
}

/// Move `win` to the display adjacent to its current one (whose work area is `src`), preserving
/// its relative rect. Displays are ordered left→right by work-area origin (x, then y); `forward`
/// picks the next, else the previous, wrapping around. `None` with fewer than two displays.
fn display_move(win: Rect, src: Rect, displays: &[Rect], forward: bool) -> Option<Rect> {
    if displays.len() < 2 {
        return None;
    }
    let mut order = displays.to_vec();
    order.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let idx = order
        .iter()
        .position(|d| (d.x - src.x).abs() < 1.0 && (d.y - src.y).abs() < 1.0)?;
    let n = order.len();
    let dst = if forward {
        order[(idx + 1) % n]
    } else {
        order[(idx + n - 1) % n]
    };
    // Transfer the window's fractional rect from src to dst, then clamp into dst.
    let frac = (
        (win.x - src.x) / src.w,
        (win.y - src.y) / src.h,
        win.w / src.w,
        win.h / src.h,
    );
    let mut out = fraction_to_rect(dst, frac);
    out.w = out.w.min(dst.w);
    out.h = out.h.min(dst.h);
    out.x = out.x.clamp(dst.x, dst.x + dst.w - out.w);
    out.y = out.y.clamp(dst.y, dst.y + dst.h - out.h);
    Some(out)
}

/// A slice of `work` along its longer side, `start` and `len` being fractions of that side: a
/// full-height column on a landscape (or square) display, a full-width row on a portrait one.
fn long_axis_slice(work: Rect, start: f64, len: f64) -> Rect {
    if work.h > work.w {
        fraction_to_rect(work, (0.0, start, 1.0, len))
    } else {
        fraction_to_rect(work, (start, 0.0, len, 1.0))
    }
}

/// The geometry table: the absolute target rect for `action` at cycle `step`, for a window
/// currently at `current` on the display with work area `work` (`displays` carries all display
/// work areas, for cross-display moves). `tunables` supplies the user-configurable sizing factors
/// (Almost Maximize / Smaller / Larger). `None` means the action produced no move (e.g. a
/// display move with a single display). Every action has an arm; Restore is handled upstream.
pub fn target_for_with(
    action: Action,
    step: usize,
    current: Rect,
    work: Rect,
    displays: &[Rect],
    tunables: Tunables,
) -> Option<Rect> {
    use Action::*;
    match action {
        // Halves cycle ½ → ⅔ → ⅓ (issue 005); `step` selects the size.
        LeftHalf | RightHalf | TopHalf | BottomHalf => {
            let cycle = action.as_half().unwrap().cycle();
            Some(fraction_to_rect(work, cycle[step % cycle.len()]))
        }
        // Center Half — centered half-width, full-height column (issue 007).
        CenterHalf => Some(fraction_to_rect(work, (0.25, 0.0, 0.5, 1.0))),
        // Thirds — columns on a landscape display, rows on a portrait one (issue 008). As in
        // Rectangle, repeating First Third steps first → center → last, and repeating Last Third
        // steps the other way.
        FirstThird => Some(long_axis_slice(work, (step % 3) as f64 / 3.0, 1.0 / 3.0)),
        CenterThird => Some(long_axis_slice(work, 1.0 / 3.0, 1.0 / 3.0)),
        LastThird => Some(long_axis_slice(work, (2 - step % 3) as f64 / 3.0, 1.0 / 3.0)),
        // Two-thirds — same orientation rule, anchored to the first or last edge (issue 009).
        FirstTwoThirds => Some(long_axis_slice(work, 0.0, 2.0 / 3.0)),
        CenterTwoThirds => Some(long_axis_slice(work, 1.0 / 6.0, 2.0 / 3.0)),
        LastTwoThirds => Some(long_axis_slice(work, 1.0 / 3.0, 2.0 / 3.0)),
        // Corners — quarter cells, half width × half height (issue 010).
        TopLeft => Some(fraction_to_rect(work, (0.0, 0.0, 0.5, 0.5))),
        TopRight => Some(fraction_to_rect(work, (0.5, 0.0, 0.5, 0.5))),
        BottomLeft => Some(fraction_to_rect(work, (0.0, 0.5, 0.5, 0.5))),
        BottomRight => Some(fraction_to_rect(work, (0.5, 0.5, 0.5, 0.5))),
        // Maximize — fill the work area, not native fullscreen (issue 011).
        Maximize => Some(fraction_to_rect(work, (0.0, 0.0, 1.0, 1.0))),
        // Almost Maximize — centered, filling `almost_maximize_factor` of the work area (012).
        AlmostMaximize => {
            let f = tunables.almost_maximize_factor;
            Some(fraction_to_rect(work, ((1.0 - f) / 2.0, (1.0 - f) / 2.0, f, f)))
        }
        // Maximize Height — full work-area height, current width + x kept (issue 013). Setting
        // y/h to the work area's own values inherently clamps a vertically-offscreen window.
        MaximizeHeight => Some(Rect::new(current.x, work.y, current.w, work.h)),
        // Center — keep the current size, center in the work area; the max(…, 0) clamps a
        // window bigger than the work area to the top/left edge, not off-screen (issue 014).
        Center => {
            let x = work.x + ((work.w - current.w) / 2.0).max(0.0);
            let y = work.y + ((work.h - current.h) / 2.0).max(0.0);
            Some(Rect::new(x, y, current.w, current.h))
        }
        // Smaller / Larger — resize by `resize_step` of the work area around the window's center,
        // capped at the work area and floored at `min_size` of it (issue 015).
        Larger | Smaller => {
            let sign = if matches!(action, Larger) { 1.0 } else { -1.0 };
            let (dw, dh) = (sign * tunables.resize_step * work.w, sign * tunables.resize_step * work.h);
            let (min_w, min_h) = (tunables.min_size * work.w, tunables.min_size * work.h);
            Some(resize_around_center(current, work, dw, dh, min_w, min_h))
        }
        // Move to Edge — slide flush to an edge, no resize; other axis unchanged (issue 016).
        MoveLeft => Some(Rect::new(work.x, current.y, current.w, current.h)),
        MoveRight => Some(Rect::new(work.x + work.w - current.w, current.y, current.w, current.h)),
        MoveUp => Some(Rect::new(current.x, work.y, current.w, current.h)),
        MoveDown => Some(Rect::new(current.x, work.y + work.h - current.h, current.w, current.h)),
        // Fourths — full-height quarter-width columns (issue 017).
        FirstFourth => Some(fraction_to_rect(work, (0.0, 0.0, 0.25, 1.0))),
        SecondFourth => Some(fraction_to_rect(work, (0.25, 0.0, 0.25, 1.0))),
        ThirdFourth => Some(fraction_to_rect(work, (0.5, 0.0, 0.25, 1.0))),
        LastFourth => Some(fraction_to_rect(work, (0.75, 0.0, 0.25, 1.0))),
        // Sixths — 3-across × 2-down grid, each cell ⅓ wide × ½ tall (issue 018).
        SixthTopLeft => Some(fraction_to_rect(work, (0.0, 0.0, 1.0 / 3.0, 0.5))),
        SixthTopCenter => Some(fraction_to_rect(work, (1.0 / 3.0, 0.0, 1.0 / 3.0, 0.5))),
        SixthTopRight => Some(fraction_to_rect(work, (2.0 / 3.0, 0.0, 1.0 / 3.0, 0.5))),
        SixthBottomLeft => Some(fraction_to_rect(work, (0.0, 0.5, 1.0 / 3.0, 0.5))),
        SixthBottomCenter => Some(fraction_to_rect(work, (1.0 / 3.0, 0.5, 1.0 / 3.0, 0.5))),
        SixthBottomRight => Some(fraction_to_rect(work, (2.0 / 3.0, 0.5, 1.0 / 3.0, 0.5))),
        // Next / Previous Display — move to the adjacent display, keeping the relative rect (019).
        NextDisplay | PreviousDisplay => {
            display_move(current, work, displays, matches!(action, NextDisplay))
        }
        // Restore has no table geometry — the dispatcher handles it directly.
        Restore => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::actions::Action;

    /// Default-tunables geometry — the entry point the assertions below use. Production threads
    /// live [`Tunables`] via [`target_for_with`]; these tests pin the default behavior.
    fn target_for(
        action: Action,
        step: usize,
        current: Rect,
        work: Rect,
        displays: &[Rect],
    ) -> Option<Rect> {
        target_for_with(action, step, current, work, displays, Tunables::DEFAULT)
    }

    #[test]
    fn left_half_at_origin() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        assert_eq!(
            fraction_to_rect(work, (0.0, 0.0, 0.5, 1.0)),
            Rect::new(0.0, 0.0, 500.0, 800.0)
        );
    }

    #[test]
    fn bottom_half_at_origin() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        assert_eq!(
            fraction_to_rect(work, (0.0, 0.5, 1.0, 0.5)),
            Rect::new(0.0, 400.0, 1000.0, 400.0)
        );
    }

    #[test]
    fn right_half_on_display_at_negative_origin() {
        // Mirrors the dev multi-monitor setup: a secondary display left of / above the
        // primary sits at a negative origin. The offset must carry through the math.
        let work = Rect::new(-1440.0, -100.0, 1440.0, 900.0);
        assert_eq!(
            fraction_to_rect(work, (0.5, 0.0, 0.5, 1.0)),
            Rect::new(-720.0, -100.0, 720.0, 900.0)
        );
    }

    #[test]
    fn quarter_carries_offset() {
        let work = Rect::new(200.0, 300.0, 1600.0, 1000.0);
        assert_eq!(
            fraction_to_rect(work, (0.5, 0.5, 0.5, 0.5)),
            Rect::new(1000.0, 800.0, 800.0, 500.0)
        );
    }

    // Two side-by-side 1000×800 displays: primary at origin, secondary to its right.
    const PRIMARY: Rect = Rect { x: 0.0, y: 0.0, w: 1000.0, h: 800.0 };
    const RIGHT: Rect = Rect { x: 1000.0, y: 0.0, w: 1000.0, h: 800.0 };

    #[test]
    fn display_for_window_fully_on_one() {
        let win = Rect::new(100.0, 100.0, 200.0, 200.0); // entirely inside PRIMARY
        assert_eq!(display_for(win, &[PRIMARY, RIGHT]), PRIMARY);
    }

    #[test]
    fn display_for_straddle_majority_wins() {
        // 800..1400: 200px in PRIMARY, 400px in RIGHT → RIGHT has the majority overlap.
        let win = Rect::new(800.0, 100.0, 600.0, 200.0);
        assert_eq!(display_for(win, &[PRIMARY, RIGHT]), RIGHT);
    }

    #[test]
    fn display_for_equal_overlap_breaks_to_center() {
        // 900..1100: 100px each side (equal overlap); center x=1000 is inside RIGHT
        // (half-open: 1000 is not in PRIMARY, is in RIGHT) → RIGHT wins the tie.
        let win = Rect::new(900.0, 100.0, 200.0, 200.0);
        assert_eq!(display_for(win, &[PRIMARY, RIGHT]), RIGHT);
    }

    #[test]
    fn display_for_offscreen_falls_back_to_first() {
        // Entirely left of both displays: no overlap, center in neither → first listed.
        let win = Rect::new(-500.0, 100.0, 200.0, 200.0);
        assert_eq!(display_for(win, &[PRIMARY, RIGHT]), PRIMARY);
    }

    #[test]
    fn display_for_selects_negative_origin_secondary() {
        // Secondary monitor to the LEFT at a negative origin (the dev setup); a window on it
        // must select it, not the primary.
        let secondary = Rect::new(-1440.0, 0.0, 1440.0, 900.0);
        let primary = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let win = Rect::new(-1000.0, 100.0, 300.0, 300.0);
        assert_eq!(display_for(win, &[primary, secondary]), secondary);
    }

    #[test]
    fn target_for_center_half() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        assert_eq!(
            target_for(Action::CenterHalf, 0, Rect::ZERO, work, &[]),
            Some(Rect::new(250.0, 0.0, 500.0, 800.0))
        );
    }

    #[test]
    fn target_for_left_half_cycles_with_step() {
        let work = Rect::new(0.0, 0.0, 1200.0, 800.0);
        let at = |step| target_for(Action::LeftHalf, step, Rect::ZERO, work, &[]);
        assert_eq!(at(0), Some(Rect::new(0.0, 0.0, 600.0, 800.0))); // ½
        assert_eq!(at(1), Some(Rect::new(0.0, 0.0, 800.0, 800.0))); // ⅔
        assert_eq!(at(2), Some(Rect::new(0.0, 0.0, 400.0, 800.0))); // ⅓
    }

    #[test]
    fn target_for_almost_maximize_is_centered() {
        // Default factor 0.9 → 5% margins; general form ((1-f)/2,(1-f)/2,f,f). Compared with
        // tolerance because 0.9 is not exactly representable in f64.
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let got = target_for(Action::AlmostMaximize, 0, Rect::ZERO, work, &[]).unwrap();
        assert!((got.x - 50.0).abs() < 1e-6, "x={}", got.x);
        assert!((got.y - 40.0).abs() < 1e-6, "y={}", got.y);
        assert!((got.w - 900.0).abs() < 1e-6, "w={}", got.w);
        assert!((got.h - 720.0).abs() < 1e-6, "h={}", got.h);
    }

    #[test]
    fn target_for_thirds_tile_full_width() {
        let work = Rect::new(0.0, 0.0, 900.0, 600.0);
        let f = |a| target_for(a, 0, Rect::ZERO, work, &[]).unwrap();
        assert_eq!(f(Action::FirstThird), Rect::new(0.0, 0.0, 300.0, 600.0));
        assert_eq!(f(Action::CenterThird), Rect::new(300.0, 0.0, 300.0, 600.0));
        assert_eq!(f(Action::LastThird), Rect::new(600.0, 0.0, 300.0, 600.0));
    }

    #[test]
    fn repeating_first_or_last_third_walks_across_the_thirds() {
        let work = Rect::new(0.0, 0.0, 900.0, 600.0);
        let xs = |a: Action| -> Vec<f64> {
            (0..=a.cycle_len())
                .map(|step| {
                    let step = step % a.cycle_len();
                    target_for(a, step, Rect::ZERO, work, &[]).unwrap().x
                })
                .collect()
        };
        assert_eq!(xs(Action::FirstThird), vec![0.0, 300.0, 600.0, 0.0]);
        assert_eq!(xs(Action::LastThird), vec![600.0, 300.0, 0.0, 600.0]);
        // Center Third stays put.
        assert_eq!(xs(Action::CenterThird), vec![300.0, 300.0]);
    }

    #[test]
    fn target_for_two_thirds() {
        let work = Rect::new(0.0, 0.0, 900.0, 600.0);
        let f = |a| target_for(a, 0, Rect::ZERO, work, &[]).unwrap();
        assert_eq!(f(Action::FirstTwoThirds), Rect::new(0.0, 0.0, 600.0, 600.0));
        assert_eq!(f(Action::CenterTwoThirds), Rect::new(150.0, 0.0, 600.0, 600.0));
        assert_eq!(f(Action::LastTwoThirds), Rect::new(300.0, 0.0, 600.0, 600.0));
    }

    #[test]
    fn target_for_thirds_stack_vertically_on_portrait() {
        // A rotated display to the left of the primary, so the offset is checked too.
        let work = Rect::new(-600.0, 100.0, 600.0, 900.0);
        let f = |a| target_for(a, 0, Rect::ZERO, work, &[]).unwrap();
        let row = |y, h| Rect::new(-600.0, y, 600.0, h);
        assert_eq!(f(Action::FirstThird), row(100.0, 300.0));
        assert_eq!(f(Action::CenterThird), row(400.0, 300.0));
        assert_eq!(f(Action::LastThird), row(700.0, 300.0));
        assert_eq!(f(Action::FirstTwoThirds), row(100.0, 600.0));
        assert_eq!(f(Action::CenterTwoThirds), row(250.0, 600.0));
        assert_eq!(f(Action::LastTwoThirds), row(400.0, 600.0));
    }

    #[test]
    fn target_for_corners_tile_work_area() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let f = |a| target_for(a, 0, Rect::ZERO, work, &[]).unwrap();
        assert_eq!(f(Action::TopLeft), Rect::new(0.0, 0.0, 500.0, 400.0));
        assert_eq!(f(Action::TopRight), Rect::new(500.0, 0.0, 500.0, 400.0));
        assert_eq!(f(Action::BottomLeft), Rect::new(0.0, 400.0, 500.0, 400.0));
        assert_eq!(f(Action::BottomRight), Rect::new(500.0, 400.0, 500.0, 400.0));
    }

    #[test]
    fn target_for_maximize_fills_work_area() {
        let work = Rect::new(100.0, 50.0, 1000.0, 800.0);
        assert_eq!(target_for(Action::Maximize, 0, Rect::ZERO, work, &[]), Some(work));
    }

    #[test]
    fn target_for_maximize_height_keeps_width_and_x() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let win = Rect::new(120.0, 300.0, 350.0, 200.0);
        // Full height, top of work area; width and x unchanged.
        assert_eq!(
            target_for(Action::MaximizeHeight, 0, win, work, &[]),
            Some(Rect::new(120.0, 0.0, 350.0, 800.0))
        );
    }

    #[test]
    fn target_for_center_keeps_size_and_centers() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let win = Rect::new(0.0, 0.0, 400.0, 200.0);
        assert_eq!(
            target_for(Action::Center, 0, win, work, &[]),
            Some(Rect::new(300.0, 300.0, 400.0, 200.0))
        );
    }

    #[test]
    fn target_for_center_clamps_oversized_window() {
        let work = Rect::new(10.0, 20.0, 500.0, 400.0);
        let win = Rect::new(0.0, 0.0, 800.0, 300.0); // wider than the work area
        // x clamps to work.x; y centers: 20 + (400-300)/2 = 70.
        assert_eq!(
            target_for(Action::Center, 0, win, work, &[]),
            Some(Rect::new(10.0, 70.0, 800.0, 300.0))
        );
    }

    #[test]
    fn target_for_larger_grows_around_center() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let win = Rect::new(300.0, 250.0, 400.0, 300.0); // center (500, 400)
        let got = target_for(Action::Larger, 0, win, work, &[]).unwrap();
        // +5%: 450×340, re-centered on (500,400) → x=275, y=230.
        assert!((got.w - 450.0).abs() < 1e-6, "w={}", got.w);
        assert!((got.h - 340.0).abs() < 1e-6, "h={}", got.h);
        assert!((got.x - 275.0).abs() < 1e-6, "x={}", got.x);
        assert!((got.y - 230.0).abs() < 1e-6, "y={}", got.y);
    }

    #[test]
    fn target_for_larger_caps_at_work_area() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let win = Rect::new(10.0, 10.0, 990.0, 790.0);
        let got = target_for(Action::Larger, 0, win, work, &[]).unwrap();
        assert!((got.w - 1000.0).abs() < 1e-6);
        assert!((got.h - 800.0).abs() < 1e-6);
        assert!(got.x >= -1e-6 && got.x + got.w <= 1000.0 + 1e-6);
    }

    #[test]
    fn target_for_smaller_floors_at_minimum() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0); // 20% floor → 200×160
        let win = Rect::new(400.0, 300.0, 210.0, 170.0);
        let got = target_for(Action::Smaller, 0, win, work, &[]).unwrap();
        assert!((got.w - 200.0).abs() < 1e-6, "w={}", got.w);
        assert!((got.h - 160.0).abs() < 1e-6, "h={}", got.h);
    }

    #[test]
    fn repeated_larger_converges_to_cap_without_runaway() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let mut win = Rect::new(400.0, 300.0, 200.0, 200.0);
        for _ in 0..40 {
            win = target_for(Action::Larger, 0, win, work, &[]).unwrap();
        }
        assert!((win.w - 1000.0).abs() < 1e-6);
        assert!((win.h - 800.0).abs() < 1e-6);
        assert!(win.x >= -1e-6 && win.x + win.w <= 1000.0 + 1e-6);
    }

    #[test]
    fn target_for_move_to_edge_keeps_size() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let win = Rect::new(300.0, 200.0, 250.0, 150.0);
        let f = |a| target_for(a, 0, win, work, &[]).unwrap();
        assert_eq!(f(Action::MoveLeft), Rect::new(0.0, 200.0, 250.0, 150.0));
        assert_eq!(f(Action::MoveRight), Rect::new(750.0, 200.0, 250.0, 150.0));
        assert_eq!(f(Action::MoveUp), Rect::new(300.0, 0.0, 250.0, 150.0));
        assert_eq!(f(Action::MoveDown), Rect::new(300.0, 650.0, 250.0, 150.0));
    }

    #[test]
    fn target_for_fourths_tile_width() {
        let work = Rect::new(0.0, 0.0, 800.0, 600.0);
        let f = |a| target_for(a, 0, Rect::ZERO, work, &[]).unwrap();
        assert_eq!(f(Action::FirstFourth), Rect::new(0.0, 0.0, 200.0, 600.0));
        assert_eq!(f(Action::SecondFourth), Rect::new(200.0, 0.0, 200.0, 600.0));
        assert_eq!(f(Action::ThirdFourth), Rect::new(400.0, 0.0, 200.0, 600.0));
        assert_eq!(f(Action::LastFourth), Rect::new(600.0, 0.0, 200.0, 600.0));
    }

    #[test]
    fn target_for_sixths_tile_work_area() {
        let work = Rect::new(0.0, 0.0, 900.0, 800.0);
        let f = |a| target_for(a, 0, Rect::ZERO, work, &[]).unwrap();
        assert_eq!(f(Action::SixthTopLeft), Rect::new(0.0, 0.0, 300.0, 400.0));
        assert_eq!(f(Action::SixthTopCenter), Rect::new(300.0, 0.0, 300.0, 400.0));
        assert_eq!(f(Action::SixthTopRight), Rect::new(600.0, 0.0, 300.0, 400.0));
        assert_eq!(f(Action::SixthBottomLeft), Rect::new(0.0, 400.0, 300.0, 400.0));
        assert_eq!(f(Action::SixthBottomCenter), Rect::new(300.0, 400.0, 300.0, 400.0));
        assert_eq!(f(Action::SixthBottomRight), Rect::new(600.0, 400.0, 300.0, 400.0));
    }

    #[test]
    fn target_for_next_display_transfers_relative_rect() {
        let primary = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let secondary = Rect::new(1000.0, 0.0, 600.0, 800.0); // narrower
        let win = Rect::new(0.0, 0.0, 500.0, 800.0); // left half of primary
        let got = target_for(Action::NextDisplay, 0, win, primary, &[primary, secondary]).unwrap();
        // Same relative rect (left half) on the secondary: x=1000, w=300 (half of 600).
        assert!((got.x - 1000.0).abs() < 1e-6, "x={}", got.x);
        assert!((got.w - 300.0).abs() < 1e-6, "w={}", got.w);
        assert!((got.h - 800.0).abs() < 1e-6);
    }

    #[test]
    fn tunables_default_matches_builtin_values() {
        assert_eq!(Tunables::default(), Tunables::DEFAULT);
        assert_eq!(Tunables::DEFAULT.almost_maximize_factor, 0.9);
        assert_eq!(Tunables::DEFAULT.resize_step, 0.05);
        assert_eq!(Tunables::DEFAULT.min_size, 0.2);
    }

    #[test]
    fn target_for_with_honors_almost_maximize_factor() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let tunables = Tunables { almost_maximize_factor: 0.8, ..Tunables::DEFAULT };
        let got = target_for_with(Action::AlmostMaximize, 0, Rect::ZERO, work, &[], tunables).unwrap();
        // 0.8 → 10% margins: x=100, y=80, w=800, h=640.
        assert!((got.x - 100.0).abs() < 1e-6, "x={}", got.x);
        assert!((got.y - 80.0).abs() < 1e-6, "y={}", got.y);
        assert!((got.w - 800.0).abs() < 1e-6, "w={}", got.w);
        assert!((got.h - 640.0).abs() < 1e-6, "h={}", got.h);
    }

    #[test]
    fn target_for_with_honors_resize_step_and_min_size() {
        let work = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let win = Rect::new(300.0, 250.0, 400.0, 300.0); // center (500, 400)
        // A bigger step grows more per press.
        let bigger = Tunables { resize_step: 0.10, ..Tunables::DEFAULT };
        let got = target_for_with(Action::Larger, 0, win, work, &[], bigger).unwrap();
        assert!((got.w - 500.0).abs() < 1e-6, "w={}", got.w); // +10% of 1000
        assert!((got.h - 380.0).abs() < 1e-6, "h={}", got.h); // +10% of 800
        // A higher floor stops Smaller sooner.
        let floored = Tunables { min_size: 0.4, ..Tunables::DEFAULT };
        let small = target_for_with(Action::Smaller, 0, Rect::new(400.0, 300.0, 410.0, 330.0), work, &[], floored).unwrap();
        assert!((small.w - 400.0).abs() < 1e-6, "w={}", small.w); // floored at 40% of 1000
        assert!((small.h - 320.0).abs() < 1e-6, "h={}", small.h); // floored at 40% of 800
    }

    #[test]
    fn target_for_display_move_wraps_and_single_is_noop() {
        let a = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let b = Rect::new(1000.0, 0.0, 1000.0, 800.0);
        let win = Rect::new(0.0, 0.0, 500.0, 800.0);
        // From the last display, Next wraps to the first.
        let got = target_for(Action::NextDisplay, 0, win, b, &[a, b]).unwrap();
        assert!((got.x - 0.0).abs() < 1e-6);
        // Single display → graceful no-op (None).
        assert_eq!(target_for(Action::NextDisplay, 0, win, a, &[a]), None);
    }
}
