use super::*;

#[test]
fn follow_preserves_zoom_and_keeps_the_audio_position_visible() {
    let mut view = Viewport::new(100.0, 1000.0);
    view.zoom(10.0, 0.0, 1000.0);
    view.follow(9.0, 1000.0);
    assert_eq!(view.start_seconds, 1.0);
    assert_eq!(view.pixels_per_second, 100.0);
    view.follow(99.0, 1000.0);
    assert_eq!(view.start_seconds, 90.0);
    view.follow(1.0, 1000.0);
    assert_eq!(view.start_seconds, 0.0);
    view.follow(f64::NAN, 1000.0);
    assert_eq!(view.start_seconds, 0.0);
}

#[test]
fn zoom_keeps_the_time_beneath_the_pointer() {
    let mut view = Viewport::new(100.0, 1000.0);
    view.zoom(2.0, 500.0, 1000.0);
    assert_eq!(view.time_at_x(500.0), 50.0);
    assert_eq!(view.start_seconds, 25.0);
    assert_eq!(view.pixels_per_second, 20.0);
}

#[test]
fn pan_clamps_at_both_source_edges() {
    let mut view = Viewport::new(100.0, 1000.0);
    view.zoom(2.0, 0.0, 1000.0);
    view.pan(10000.0, 1000.0);
    assert_eq!(view.start_seconds, 50.0);
    view.pan(-10000.0, 1000.0);
    assert_eq!(view.start_seconds, 0.0);
}

#[test]
fn preview_clamps_outside_the_timeline() {
    let view = Viewport::new(100.0, 1000.0);
    assert_eq!(view.time_at_x(-100.0), 0.0);
    assert_eq!(view.time_at_x(10000.0), 100.0);
}

#[test]
fn invalid_input_and_zero_width_keep_finite_state() {
    let mut view = Viewport::new(f64::NAN, 0.0);
    view.pan(f64::INFINITY, 0.0);
    view.zoom(f64::NAN, f64::INFINITY, 0.0);
    assert!(view.duration_seconds.is_finite());
    assert!(view.start_seconds.is_finite());
    assert!(view.pixels_per_second.is_finite() && view.pixels_per_second > 0.0);
    assert_eq!(view.time_at_x(f64::NAN), 0.0);
}
