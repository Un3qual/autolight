use crate::diagnostics::capture::*;
use std::time::{Duration, Instant};

#[test]
fn diagnostics_capture_records_queue_work_and_publication_separately() {
    let mut capture = Capture::default();
    capture.start();
    let start = Instant::now();
    let span = capture
        .begin("Energy", "Full", "energy-1", "Bass", "RMS", Some(300.0))
        .unwrap();
    span.started.set(start + Duration::from_millis(10)).unwrap();
    span.ended.set(start + Duration::from_millis(3010)).unwrap();
    capture.finish_at(
        span,
        Outcome::Published,
        start + Duration::from_millis(3020),
    );
    let run = capture.runs.back().unwrap();
    assert!((run.work_ms.unwrap() - 3000.0).abs() < 0.001);
    assert!((run.publish_ms.unwrap() - 10.0).abs() < 0.001);
    assert!((run.speed_x.unwrap() - 100.0).abs() < 0.001);
    assert!(run.queue_ms.unwrap() >= 9.0);
    assert!(capture.active.is_empty());
    assert_eq!(run.layer, "energy-1");
}
#[test]
fn diagnostics_capture_pause_reset_and_stale_runs_do_not_pollute_new_capture() {
    let mut capture = Capture::default();
    assert!(
        capture
            .begin("EQ", "Full", "eq", "EQ", "Bell", None)
            .is_none()
    );
    capture.start();
    let span = capture
        .begin("EQ", "Full", "eq", "EQ", "Bell", None)
        .unwrap();
    capture.pause(true);
    assert!(
        capture
            .begin("EQ", "Full", "eq", "EQ", "Bell", None)
            .is_none()
    );
    capture.finish(span, Outcome::Cancelled);
    assert!(capture.runs.is_empty());
    capture.pause(false);
    let span = capture
        .begin("Events", "Cached", "events", "Events", "Peaks", None)
        .unwrap();
    capture.reset();
    capture.finish(span, Outcome::Published);
    assert!(capture.runs.is_empty() && capture.active.is_empty());
}
#[test]
fn diagnostics_capture_histories_and_exports_are_bounded_and_finite() {
    let mut capture = Capture::default();
    capture.start();
    for _ in 0..HISTORY_LIMIT + 10 {
        let span = capture
            .begin(
                "Region Filter",
                "Cached",
                "regions",
                "Regions",
                "Inside",
                None,
            )
            .unwrap();
        Span::measure(Some(&span), || ());
        capture.finish(span, Outcome::Discarded);
        capture.event("Source changed");
    }
    assert_eq!(capture.runs.len(), HISTORY_LIMIT);
    assert_eq!(capture.events.len(), HISTORY_LIMIT);
    let json = serde_json::to_value(capture.snapshot()).unwrap();
    assert_eq!(json["runs"].as_array().unwrap().len(), HISTORY_LIMIT);
    assert_eq!(json["runs"][0]["outcome"], "Discarded");
}

#[test]
fn diagnostics_capture_pending_jobs_have_a_fixed_observation_budget() {
    let mut capture = Capture::default();
    capture.start();
    for _ in 0..HISTORY_LIMIT + 10 {
        capture
            .begin("Energy", "Full", "energy", "Energy", "RMS", None)
            .unwrap();
    }
    assert_eq!(capture.active.len(), HISTORY_LIMIT);
    assert_eq!(capture.snapshot().omitted_active, 10);
}

#[test]
fn diagnostics_capture_first_redraw_uses_only_frames_after_publication() {
    let mut capture = Capture::default();
    capture.start();
    let at = Instant::now();
    let span = capture
        .begin("Energy", "Full", "energy", "Energy", "RMS", None)
        .unwrap();
    let requested = Instant::now();
    capture.finish_at(
        span,
        Outcome::Published,
        requested + Duration::from_millis(10),
    );
    capture.frame(at, requested + Duration::from_millis(5));
    assert!(capture.runs.back().unwrap().redraw_ms.is_none());
    capture.frame(
        requested + Duration::from_millis(11),
        requested + Duration::from_millis(16),
    );
    assert!(capture.runs.back().unwrap().redraw_ms.unwrap() >= 16.0);
    let recorded = capture.runs.back().unwrap().redraw_ms;
    capture.frame(
        requested + Duration::from_millis(20),
        requested + Duration::from_millis(21),
    );
    assert_eq!(capture.runs.back().unwrap().redraw_ms, recorded);
}

#[test]
fn diagnostics_capture_render_intent_wait_is_part_of_queue_and_total() {
    let mut capture = Capture::default();
    capture.start();
    let requested = Instant::now();
    let mut span = capture
        .begin("EQ render", "Full", "eq-1", "EQ", "Low pass", None)
        .unwrap();
    capture.include_queue_wait(&mut span, requested);
    span.started
        .set(requested + Duration::from_millis(100))
        .unwrap();
    span.ended
        .set(requested + Duration::from_millis(120))
        .unwrap();
    capture.finish_at(
        span,
        Outcome::Published,
        requested + Duration::from_millis(125),
    );
    let run = capture.runs.back().unwrap();
    assert_eq!(run.queue_ms, Some(100.0));
    assert_eq!(run.work_ms, Some(20.0));
    assert_eq!(run.total_ms, 125.0);
}

#[test]
fn stem_diagnostics_distinguish_shared_and_cached_requests_without_inference_speed() {
    use autolight_models::stem_separation::RequestKind;
    for kind in [RequestKind::Shared, RequestKind::Cached] {
        let mut capture = Capture::default();
        capture.start();
        let mut span = capture
            .begin(
                "Stem separation",
                "Model",
                "stem",
                "Drums",
                "drums",
                Some(60.0),
            )
            .unwrap();
        let trace = capture.observe_stem(&mut span);
        trace.request(kind);
        Span::measure(Some(&span), || trace.runtime("fixture"));
        trace.finish();
        capture.finish(span, Outcome::Published);
        let r = capture.runs.back().unwrap();
        assert_eq!(r.stem.as_ref().unwrap().request, kind);
        assert!(r.mode.ends_with(&format!("{kind:?}")));
        assert!(r.speed_x.is_none());
        assert!(r.stem.as_ref().unwrap().stages_ms.is_empty());
    }
}

#[test]
fn stem_diagnostics_move_shared_wait_from_work_to_queue_and_show_live_phase() {
    use autolight_models::stem_separation::RequestKind;
    use autolight_models::stem_separation::Trace;
    let mut capture = Capture::default();
    capture.start();
    let mut span = capture
        .begin(
            "Stem separation",
            "Model",
            "stem",
            "Drums",
            "drums",
            Some(60.0),
        )
        .unwrap();
    let trace = capture.observe_stem(&mut span);
    trace.request(RequestKind::Shared);
    Span::measure(Some(&span), || {
        Trace::measure(Some(&trace), "Shared wait", || {
            std::thread::sleep(Duration::from_millis(1))
        })
    });
    let wall = (*span.ended.get().unwrap() - *span.started.get().unwrap()).as_secs_f64() * 1000.0;
    let wait = trace.snapshot().wait_ms();
    capture.finish(span, Outcome::Published);
    let run = capture.runs.back().unwrap();
    assert!((run.work_ms.unwrap() - (wall - wait).max(0.0)).abs() < 1e-6);
    assert!(run.queue_ms.unwrap() >= wait);
    let mut span = capture
        .begin(
            "Stem separation",
            "Model",
            "stem",
            "Drums",
            "drums",
            Some(60.0),
        )
        .unwrap();
    let trace = capture.observe_stem(&mut span);
    span.started.set(Instant::now()).unwrap();
    Trace::measure(Some(&trace), "Chunks", || trace.chunks(2, 3));
    assert_eq!(capture.snapshot().active[0].phase, "Chunks 2 / 3");
}

#[test]
fn console_and_diagnostic_work_timing_use_the_same_interval() {
    let mut capture = Capture::default();
    capture.start();
    let span = capture
        .begin("Energy", "Full", "energy", "Energy", "RMS", None)
        .unwrap();
    let (value, elapsed) = Span::measure_timed(Some(&span), || 42);
    assert_eq!(value, 42);
    assert_eq!(
        elapsed,
        span.ended
            .get()
            .unwrap()
            .duration_since(*span.started.get().unwrap())
    );
    assert_eq!(Span::measure_timed(None, || 43).0, 43);
}
