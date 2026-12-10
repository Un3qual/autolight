use super::*;
#[test]
fn moving_before_zero_wraps_by_a_whole_bar_and_keeps_the_grab_offset() {
    let grid = BeatGrid::new(120.0, 0.0, 100.0).unwrap();
    let mut drag = GridDrag::new(grid, 8, 4.03, false);
    let moved = drag.preview(4.025, 100.0).unwrap();
    assert!((moved.first_beat - 1.995).abs() < 1e-9);
    assert!((drag.selected_seconds - 3.995).abs() < 1e-9);
    assert_eq!(moved.bpm, 120.0);
}
#[test]
fn stretch_keeps_previous_bar_and_grab_offset_and_cannot_cross_anchor() {
    let grid = BeatGrid::new(120.0, 2.0, 100.0).unwrap();
    let mut drag = GridDrag::new(grid, 8, 6.03, true);
    let moved = drag.preview(7.03, 100.0).unwrap();
    assert!((moved.bpm - 80.0).abs() < 1e-9);
    assert!((moved.first_beat - 1.0).abs() < 1e-9);
    assert!((drag.selected_seconds - 7.0).abs() < 1e-9);
    assert!(drag.preview(1.0, 100.0).is_none());
    assert_eq!(drag.preview(4.04, 100.0).unwrap().bpm, 400.0);
    assert_eq!(drag.preview(99.0, 100.0).unwrap().bpm, 20.0);
    assert!(drag.preview(f64::NAN, 100.0).is_none());
}
#[test]
fn local_stretch_rephases_inner_beats_negative_indices_and_late_bars() {
    // 120 BPM, bars every two seconds, with the phase reference at 2s.
    for (index, from, to, bpm, first, anchor) in [
        (9, 6.5, 7.0, 60.0, 2.0, 6.0),
        (-2, 1.0, 1.5, 80.0, 3.0, 0.0),
        (0, 2.0, 3.0, 80.0, 3.0, 0.0),
        (1000, 502.0, 503.0, 80.0, 2.0, 500.0),
    ] {
        let mut drag = GridDrag::new(
            BeatGrid::new(120.0, 2.0, 1000.0).unwrap(),
            index,
            from,
            true,
        );
        let moved = drag.preview(to, 1000.0).unwrap();
        assert!(
            (moved.bpm - bpm).abs() < 1e-9,
            "index {index}: {} BPM",
            moved.bpm
        );
        assert!(
            (moved.first_beat - first).abs() < 1e-9,
            "index {index}: phase {}",
            moved.first_beat
        );
        assert!((drag.selected_seconds - to).abs() < 1e-9);
        assert!(
            moved
                .visible(anchor, 100.0, 10.0, 1000.0)
                .iter()
                .any(|tick| (tick.seconds - anchor).abs() < 1e-9 && tick.index.rem_euclid(4) == 0)
        );
    }
    let mut at_zero = GridDrag::new(BeatGrid::new(120.0, 0.0, 100.0).unwrap(), 0, 0.0, true);
    let moved = at_zero.preview(1.0, 100.0).unwrap();
    assert!((moved.bpm - 80.0).abs() < 1e-9);
    assert!((moved.first_beat - 1.0).abs() < 1e-9);
}
#[test]
fn hit_only_selects_visible_ticks_at_the_current_zoom() {
    let grid = BeatGrid::new(120.0, 2.0, 100.0).unwrap();
    let view = Viewport::new(100.0, 1000.0);
    assert_eq!(hit(grid, view, 20.0, 1000.0), Some(0));
    // Beat 2 at 2.5 seconds is decimated at this zoom; it is not a drag target.
    assert_eq!(hit(grid, view, 25.1, 1000.0), Some(2));
    assert!(hit(grid, view, 35.01, 1000.0).is_some());
    assert!(hit(grid, view, f64::NAN, 1000.0).is_none());
}
#[test]
fn local_stretch_keeps_virtual_bar_for_clips_shorter_than_a_bar() {
    let mut drag = GridDrag::new(BeatGrid::new(120.0, 0.6, 0.75).unwrap(), -1, 0.1, true);
    let moved = drag.preview(0.4, 0.75).unwrap();
    assert!((moved.bpm - 100.0).abs() < 1e-9);
    assert!((moved.first_beat - 1.0).abs() < 1e-9);
    assert!((drag.stretch_anchor().unwrap() + 1.4).abs() < 1e-9);
    let ticks = moved.visible(0.0, 1000.0, 750.0, 0.75);
    assert_eq!(ticks.len(), 1);
    assert!((ticks[0].seconds - 0.4).abs() < 1e-9);
    assert_eq!(ticks[0].index, -1);
    // A mode switch must recover the selected beat's wrapped index.
    drag.set_stretch(false, moved);
    let aligned = drag.preview(0.45, 0.75).unwrap();
    assert!((aligned.first_beat - 1.05).abs() < 1e-9);
    assert_eq!(aligned.bpm, moved.bpm);
}
