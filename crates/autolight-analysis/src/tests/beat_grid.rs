use super::*;
#[test]
fn offset_grid_snaps_to_audio_frames_and_source_boundaries() {
    let grid = BeatGrid::new(120.0, 2.125, 10.0).unwrap();
    for (frame, want) in [(0, 0), (90, 125), (350, 125), (9900, 10000)] {
        assert_eq!(grid.snap_frame(frame, 1000, 10000), want);
    }
    let grid = BeatGrid::new(123.45, 0.123, 1800.0).unwrap();
    assert_eq!(grid.snap_frame(79350000, 44100, 79380000), 79353274);
}
#[test]
fn invalid_grid_parameters_are_rejected() {
    for (bpm, phase, duration) in [
        (0.0, 0.0, 10.0),
        (f64::NAN, 0.0, 10.0),
        (401.0, 0.0, 10.0),
        (120.0, -1.0, 10.0),
        (120.0, 11.0, 10.0),
        (120.0, f64::INFINITY, 10.0),
        (120.0, 0.0, 0.0),
    ] {
        assert!(BeatGrid::new(bpm, phase, duration).is_err());
    }
}
#[test]
fn short_clip_can_reference_a_bar_outside_audio() {
    assert!(BeatGrid::new(100.0, 1.0, 0.75).is_ok());
    assert!(BeatGrid::new(100.0, 2.4, 0.75).is_ok());
    assert!(BeatGrid::new(100.0, 2.4001, 0.75).is_err());
    assert!(BeatGrid::new(100.0, -0.1, 0.75).is_err());
}
#[test]
fn visible_beats_are_bounded_and_remain_aligned_when_decimated() {
    let grid = BeatGrid::new(120.0, 0.125, 1800.0).unwrap();
    let ticks = grid.visible(0.0, 1.0, 1000.0, 1800.0);
    assert!(ticks.len() <= 130);
    assert!(
        ticks
            .iter()
            .all(|t| ((t.seconds - 0.125) / 0.5).fract().abs() < 1e-9)
    );
    let close = grid.visible(2.0, 200.0, 400.0, 1800.0);
    assert_eq!(
        close.iter().map(|t| t.seconds).collect::<Vec<_>>(),
        [2.125, 2.625, 3.125, 3.625]
    );
    assert!(grid.visible(0.0, 1.0, f64::INFINITY, 1800.0).is_empty());
}
#[test]
fn collapsed_ranges_get_a_neighbor_without_leaving_audio() {
    let grid = BeatGrid::new(120.0, 0.0, 3.0).unwrap();
    assert_eq!(grid.neighbor_frame(100, true, 100, 300), 150);
    assert_eq!(grid.neighbor_frame(300, false, 100, 300), 250);
    assert_eq!(grid.neighbor_frame(0, false, 100, 300), 0);
}
#[test]
fn taps_estimate_tempo_without_wall_clock_and_reset_after_pauses() {
    let mut taps = TapTempo::default();
    assert_eq!(taps.tap(10.0), None);
    assert_eq!(taps.tap(10.5), Some(120.0));
    assert!((taps.tap(11.01).unwrap() - 118.81188118811879).abs() < 1e-9);
    assert_eq!(taps.tap(20.0), None);
    assert_eq!(taps.tap(20.25), Some(240.0));
    assert_eq!(taps.tap(20.25), None);
    assert_eq!(taps.tap(f64::NAN), None);
    assert_eq!(taps.tap(30.0), None);
}
