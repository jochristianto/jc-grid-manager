//! The snap state machine (idea.md §7) — pure logic, no window I/O.
//!
//! Repeating a directional shortcut cycles through sizes (½ → ⅔ → ⅓). The app remembers the
//! frame it last set (to tell "still where we put it") and a restore baseline (the frame
//! before the run began, for Restore). Invalidation is automatic: if the window's current
//! frame no longer matches what we set, the next press is a fresh grab — no OS move/resize
//! listeners. The geometry itself lives in [`crate::core::geometry::target_for`]; this module
//! only decides the cycle step and the baseline. Unit-testable with no real windows (§10).

use crate::core::actions::Action;
use crate::core::geometry::Rect;

/// One remembered snap run (§7). Single record for now; a small MRU list is a later upgrade.
#[derive(Debug, Clone, Copy)]
struct SnapRecord {
    /// `None` for a snap no action matches, which only Restore can follow up.
    action: Option<Action>,
    /// Index into the action's cycle table.
    step: usize,
    /// The frame we actually set, re-read after `set_frame`.
    last_set: Rect,
    /// The frame before this run's first snap — what Restore returns to.
    baseline: Rect,
    /// Work area of the display this run is on; identifies the display for the same-display check.
    work_area: Rect,
}

/// Remembers the current snap run so repeats cycle and Restore can undo. Pure.
#[derive(Debug, Default)]
pub struct SnapState {
    record: Option<SnapRecord>,
}

impl SnapState {
    pub fn new() -> Self {
        SnapState { record: None }
    }

    /// Advance the state machine for one press of `action` on a window at `current_frame`, on
    /// the display with work area `work_area`, and return the target frame.
    ///
    /// Decides the cycle step (continue vs fresh grab), then asks `target` to compute the rect
    /// for that step — geometry stays in the caller so this stays pure. `cycle_len` is how many
    /// steps the action has (1 for non-cycling). `target` returning `None` (geometry not
    /// implemented) leaves the record untouched and returns `None`. Call
    /// [`record_result`](Self::record_result) after `set_frame`.
    ///
    /// Continues only if the last run was the same action, on the same display, with the window
    /// still where we last put it; otherwise it's a fresh grab (step 0, new restore baseline).
    pub fn next_target(
        &mut self,
        action: Action,
        current_frame: Rect,
        work_area: Rect,
        cycle_len: usize,
        target: impl FnOnce(usize) -> Option<Rect>,
    ) -> Option<Rect> {
        let continues = self.record.is_some_and(|r| {
            r.action == Some(action)
                && r.work_area.approx_eq(work_area)
                && r.last_set.approx_eq(current_frame)
        });

        let (step, baseline) = match self.record {
            Some(r) if continues => ((r.step + 1) % cycle_len.max(1), r.baseline),
            // Fresh grab: this pre-snap frame becomes the restore baseline.
            _ => (0, current_frame),
        };

        let target = target(step)?; // geometry not implemented → record untouched
        self.record = Some(SnapRecord {
            action: Some(action),
            step,
            last_set: target, // provisional until record_result stores the re-read frame
            baseline,
            work_area,
        });
        Some(target)
    }

    /// Start a run from a snap that didn't come from a key press (a window dropped on an edge):
    /// the window is now at `landed`, and was at `baseline` before.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn record_snap(
        &mut self,
        action: Option<Action>,
        baseline: Rect,
        work_area: Rect,
        landed: Rect,
    ) {
        self.record = Some(SnapRecord {
            action,
            step: 0,
            last_set: landed,
            baseline,
            work_area,
        });
    }

    /// Store the frame the window actually landed at (re-read after `set_frame`), so the next
    /// press compares against reality — terminals / min-size windows don't land exactly.
    pub fn record_result(&mut self, actual_frame: Rect) {
        if let Some(r) = &mut self.record {
            r.last_set = actual_frame;
        }
    }

    /// The restore baseline for the current run, if any (what Restore returns the window to).
    pub fn baseline(&self) -> Option<Rect> {
        self.record.map(|r| r.baseline)
    }

    /// Forget the current run (Restore calls this after returning to the baseline).
    pub fn clear(&mut self) {
        self.record = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::actions::Half;
    use crate::core::geometry::fraction_to_rect;

    const WORK: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1000.0,
        h: 800.0,
    };

    /// Apply a directional half through the state machine (cycle_len 3) against `work`.
    fn apply(s: &mut SnapState, action: Action, half: Half, current: Rect, work: Rect) -> Rect {
        s.next_target(action, current, work, 3, |step| {
            Some(fraction_to_rect(work, half.cycle()[step % 3]))
        })
        .expect("half geometry is always Some")
    }

    #[test]
    fn fresh_grab_captures_baseline_at_step_zero() {
        let mut s = SnapState::new();
        let start = Rect::new(123.0, 45.0, 640.0, 480.0);
        let target = apply(&mut s, Action::LeftHalf, Half::Left, start, WORK);
        assert_eq!(target, fraction_to_rect(WORK, Half::Left.cycle()[0])); // ½
        assert_eq!(s.baseline(), Some(start));
    }

    #[test]
    fn repeat_same_action_cycles_and_keeps_baseline() {
        let mut s = SnapState::new();
        let start = Rect::new(10.0, 10.0, 300.0, 300.0);
        let t0 = apply(&mut s, Action::LeftHalf, Half::Left, start, WORK);
        s.record_result(t0);
        let t1 = apply(&mut s, Action::LeftHalf, Half::Left, t0, WORK);
        assert_eq!(t1, fraction_to_rect(WORK, Half::Left.cycle()[1])); // ⅔
        s.record_result(t1);
        let t2 = apply(&mut s, Action::LeftHalf, Half::Left, t1, WORK);
        assert_eq!(t2, fraction_to_rect(WORK, Half::Left.cycle()[2])); // ⅓
        s.record_result(t2);
        let t3 = apply(&mut s, Action::LeftHalf, Half::Left, t2, WORK);
        assert_eq!(t3, fraction_to_rect(WORK, Half::Left.cycle()[0])); // wraps to ½
        assert_eq!(s.baseline(), Some(start)); // baseline unchanged across the run
    }

    #[test]
    fn small_drift_within_tolerance_still_continues() {
        let mut s = SnapState::new();
        let t0 = apply(&mut s, Action::LeftHalf, Half::Left, Rect::new(0.0, 0.0, 300.0, 300.0), WORK);
        s.record_result(t0);
        // Next press: the window is a few px off what we set (rounding) but within tolerance.
        let slightly_off = Rect::new(t0.x + 3.0, t0.y - 2.0, t0.w + 1.0, t0.h - 1.0);
        let t1 = apply(&mut s, Action::LeftHalf, Half::Left, slightly_off, WORK);
        assert_eq!(t1, fraction_to_rect(WORK, Half::Left.cycle()[1])); // advanced, not reset
    }

    #[test]
    fn user_moved_window_resets_to_fresh() {
        let mut s = SnapState::new();
        let t0 = apply(&mut s, Action::LeftHalf, Half::Left, Rect::new(0.0, 0.0, 300.0, 300.0), WORK);
        s.record_result(t0);
        // Current frame no longer matches what we set (dragged beyond tolerance) → fresh.
        let dragged = Rect::new(500.0, 400.0, 300.0, 300.0);
        let t1 = apply(&mut s, Action::LeftHalf, Half::Left, dragged, WORK);
        assert_eq!(t1, fraction_to_rect(WORK, Half::Left.cycle()[0])); // back to ½
        assert_eq!(s.baseline(), Some(dragged)); // new baseline captured
    }

    #[test]
    fn different_action_resets_to_fresh() {
        let mut s = SnapState::new();
        let t0 = apply(&mut s, Action::LeftHalf, Half::Left, Rect::new(0.0, 0.0, 300.0, 300.0), WORK);
        s.record_result(t0);
        // Same frame, different action → fresh grab at the new action's step 0.
        let t1 = apply(&mut s, Action::RightHalf, Half::Right, t0, WORK);
        assert_eq!(t1, fraction_to_rect(WORK, Half::Right.cycle()[0]));
    }

    #[test]
    fn different_display_resets_to_fresh() {
        let mut s = SnapState::new();
        let t0 = apply(&mut s, Action::LeftHalf, Half::Left, Rect::new(0.0, 0.0, 300.0, 300.0), WORK);
        s.record_result(t0);
        // Same action + frame, but a different display (work area) → fresh grab.
        let other = Rect::new(-1440.0, 0.0, 1440.0, 900.0);
        let t1 = apply(&mut s, Action::LeftHalf, Half::Left, t0, other);
        assert_eq!(t1, fraction_to_rect(other, Half::Left.cycle()[0]));
    }

    #[test]
    fn unimplemented_geometry_leaves_record_untouched() {
        let mut s = SnapState::new();
        let start = Rect::new(7.0, 8.0, 200.0, 200.0);
        apply(&mut s, Action::LeftHalf, Half::Left, start, WORK);
        // A press whose geometry returns None must not disturb the current run.
        let none = s.next_target(Action::Maximize, start, WORK, 1, |_| None);
        assert_eq!(none, None);
        assert_eq!(s.baseline(), Some(start)); // unchanged
    }

    #[test]
    fn a_dropped_window_cycles_and_restores_like_a_pressed_one() {
        let mut s = SnapState::new();
        let before = Rect::new(40.0, 50.0, 300.0, 200.0);
        let half = fraction_to_rect(WORK, Half::Left.cycle()[0]);
        s.record_snap(Some(Action::LeftHalf), before, WORK, half);
        assert_eq!(s.baseline(), Some(before));
        let next = apply(&mut s, Action::LeftHalf, Half::Left, half, WORK);
        assert_eq!(next, fraction_to_rect(WORK, Half::Left.cycle()[1]));
        assert_eq!(s.baseline(), Some(before));
    }

    #[test]
    fn a_dropped_window_with_no_action_can_still_be_restored() {
        let mut s = SnapState::new();
        let before = Rect::new(40.0, 50.0, 300.0, 200.0);
        let cell = Rect::new(0.0, 0.0, 500.0, 266.0);
        s.record_snap(None, before, WORK, cell);
        assert_eq!(s.baseline(), Some(before));
        // A key press afterwards is a fresh grab, not a cycle.
        let next = apply(&mut s, Action::LeftHalf, Half::Left, cell, WORK);
        assert_eq!(next, fraction_to_rect(WORK, Half::Left.cycle()[0]));
    }

    #[test]
    fn restore_reads_baseline_then_clears() {
        let mut s = SnapState::new();
        let pre_snap = Rect::new(5.0, 5.0, 100.0, 100.0);
        apply(&mut s, Action::LeftHalf, Half::Left, pre_snap, WORK);
        // The Restore transition: read the pre-snap baseline, then clear the run.
        assert_eq!(s.baseline(), Some(pre_snap));
        s.clear();
        assert_eq!(s.baseline(), None);
    }
}
