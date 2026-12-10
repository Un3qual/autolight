use super::*;
#[test]
fn coalesced_input_has_one_latency_sample_per_paint() {
    let mut metrics = Metrics {
        enabled: true,
        ..Default::default()
    };
    metrics.input(Duration::ZERO);
    metrics.input(Duration::ZERO);
    metrics.paint(Duration::from_micros(100));
    assert_eq!(metrics.handlers.0.len(), 2);
    assert_eq!(metrics.input_to_paint.0.len(), 1);
    metrics.paint(Duration::from_micros(100));
    assert_eq!(metrics.input_to_paint.0.len(), 1);
}

#[test]
fn samples_are_bounded_and_percentiles_use_latest_window() {
    let mut samples = Samples::default();
    for value in 0..CAPACITY + 100 {
        samples.push(Duration::from_micros(value as u64));
    }
    assert_eq!(samples.0.len(), CAPACITY);
    assert!(samples.percentile(95.0) > 3.9 && samples.percentile(99.0) < 4.2);
}

#[cfg(feature = "profile")]
#[test]
fn frame_collection_keeps_console_cohorts_across_dashboard_pause_and_reset() {
    use gpui_kit::profiler::{FrameEvent, FrameTiming};
    let mut metrics = Metrics::default();
    let main = gpui_kit::WindowId::from(1);
    let other = gpui_kit::WindowId::from(2);
    metrics.capture.start();
    let start = Instant::now();
    metrics.navigation_start = Some(start);
    let frame = |window_id, offset| {
        FrameEvent::Draw(FrameTiming {
            window_id,
            dirty_at: None,
            invalidations: 1,
            draw_start: start + Duration::from_millis(offset),
            draw_end: start + Duration::from_millis(offset + 1),
        })
    };
    metrics.record_frame(main, frame(main, 1));
    metrics.record_frame(main, frame(other, 2));
    assert_eq!(metrics.navigation_draws.0.len(), 1);
    assert_eq!(metrics.capture.series["Main draw ms"].len(), 1);
    assert_eq!(metrics.fps(start + Duration::from_millis(3)), Some(1.0));
    metrics.capture.pause(true);
    metrics.record_frame(main, frame(main, 3));
    assert_eq!(metrics.navigation_draws.0.len(), 2);
    assert_eq!(metrics.capture.series["Main draw ms"].len(), 1);
    metrics.capture.reset();
    metrics.capture.pause(false);
    // A pre-reset frame must not leak into the fresh dashboard or FPS count.
    metrics.record_frame(
        main,
        FrameEvent::Draw(FrameTiming {
            window_id: main,
            dirty_at: None,
            invalidations: 1,
            draw_start: start - Duration::from_millis(2),
            draw_end: start,
        }),
    );
    assert!(metrics.capture.series.is_empty());
    assert_eq!(metrics.navigation_draws.0.len(), 2);
    metrics.record_frame(main, frame(main, 4));
    assert_eq!(metrics.navigation_draws.0.len(), 3);
}
