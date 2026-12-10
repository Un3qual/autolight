use crate::{
    event_detection as events,
    event_detection::{
        AdaptivePeakSettings, CrossingSettings, DetectorKind, DetectorSettings, Direction,
        EventKind, PeakSettings,
    },
    job_progress::JobProgress,
    signal_curve::SignalCurve,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

fn detect(values: &[f32], step: f64, settings: DetectorSettings) -> events::DetectedEvents {
    events::dsp::detect(
        &SignalCurve::new(values.to_vec(), step, values.len() as f64 * step).unwrap(),
        settings,
        &AtomicBool::new(false),
        &JobProgress::default(),
    )
    .unwrap()
}
fn peaks(height: f32, prominence: f32, spacing_ms: f32) -> DetectorSettings {
    DetectorSettings::Peaks(PeakSettings {
        minimum_height: height,
        prominence,
        spacing_ms,
    })
}
fn crossings(direction: Direction, rearm: f32, spacing_ms: f32) -> DetectorSettings {
    DetectorSettings::Crossings(CrossingSettings {
        threshold: 50.0,
        rearm,
        direction,
        spacing_ms,
    })
}

#[test]
fn curve_events_dsp_serialized_settings_preserve_detector_and_parameters() {
    for (settings, kind) in [
        (
            DetectorSettings::AdaptivePeaks(AdaptivePeakSettings::default()),
            DetectorKind::AdaptivePeaks,
        ),
        (DetectorSettings::default(), DetectorKind::Peaks),
        (
            crossings(Direction::Both, 2.5, 123.4),
            DetectorKind::Crossings,
        ),
    ] {
        let decoded: DetectorSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(decoded, settings);
        assert_eq!(decoded.kind(), kind);
        assert!(decoded.validate().is_ok());
    }
}

#[test]
fn curve_events_dsp_plateau_midpoint_and_endpoint_omission() {
    let result = detect(
        &[0.0, 0.8, 0.8, 0.0, 0.6, 0.0],
        0.1,
        peaks(50.0, 10.0, 20.0),
    );
    assert_eq!(result.times(), vec![0.1, 0.4]);
    assert_eq!(result.kinds(), vec![EventKind::Peak; 2]);
    assert_eq!(
        detect(
            &[1.0, 0.0, 0.8, 0.8, 0.8, 0.0, 1.0],
            0.1,
            peaks(50.0, 10.0, 20.0)
        )
        .times(),
        vec![0.3]
    );
}

#[test]
fn curve_events_dsp_prominence_stops_at_strictly_higher_peaks() {
    // The small peak's right basin stops at the .8 peak; its prominence is .2.
    assert_eq!(
        detect(&[0.0, 0.6, 0.4, 0.8, 0.0], 0.1, peaks(0.0, 25.0, 20.0)).times(),
        vec![0.3]
    );
    // Equal peaks do not bound one another; both have prominence .8.
    assert_eq!(
        detect(&[0.0, 0.8, 0.7, 0.8, 0.0], 0.1, peaks(0.0, 75.0, 20.0)).times(),
        vec![0.1, 0.3]
    );
}

#[test]
fn curve_events_dsp_strongest_first_spacing_and_earlier_ties() {
    assert_eq!(
        detect(
            &[0.0, 0.6, 0.0, 0.8, 0.0, 0.8, 0.0],
            0.1,
            peaks(0.0, 0.0, 300.0)
        )
        .times(),
        vec![0.3]
    );
    assert_eq!(
        detect(&[0.0, 0.8, 0.0, 0.8, 0.0], 0.1, peaks(0.0, 0.0, 200.0)).times(),
        vec![0.1, 0.3]
    );
    assert!(
        detect(&[0.0, 0.6, 0.0], 0.1, peaks(70.0, 0.0, 20.0))
            .times()
            .is_empty()
    );
}

#[test]
fn curve_events_dsp_crossing_interpolation_and_directions() {
    let values = [0.0, 1.0, 0.0];
    let both = detect(&values, 1.0, crossings(Direction::Both, 5.0, 20.0));
    assert_eq!(both.times(), vec![0.5, 1.5]);
    assert_eq!(
        both.kinds(),
        vec![EventKind::RisingCrossing, EventKind::FallingCrossing]
    );
    assert_eq!(
        detect(&values, 1.0, crossings(Direction::Rising, 5.0, 20.0)).times(),
        vec![0.5]
    );
    assert_eq!(
        detect(&values, 1.0, crossings(Direction::Falling, 5.0, 20.0)).times(),
        vec![1.5]
    );
}

#[test]
fn curve_events_dsp_threshold_plateaus_confirm_only_strict_passage() {
    for (values, expected) in [
        (vec![0.0, 0.5, 0.5, 1.0], vec![1.0]),
        (vec![0.0, 0.5, 0.5, 0.0], vec![]),
        (vec![1.0, 0.5, 0.5, 0.0], vec![1.0]),
        (vec![0.5, 0.5, 1.0], vec![]),
        (vec![0.0, 0.5, 0.5], vec![]),
    ] {
        assert_eq!(
            detect(&values, 1.0, crossings(Direction::Both, 0.0, 20.0)).times(),
            expected
        );
    }
}

#[test]
fn curve_events_dsp_rearm_filters_chatter_without_losing_direction_state() {
    let values = [0.0, 1.0, 0.49, 0.51, 0.0, 1.0];
    assert_eq!(
        detect(&values, 1.0, crossings(Direction::Rising, 10.0, 20.0)).times(),
        vec![0.5, 4.5]
    );
    let both = detect(&values, 1.0, crossings(Direction::Both, 10.0, 20.0));
    assert_eq!(
        both.kinds(),
        vec![
            EventKind::RisingCrossing,
            EventKind::FallingCrossing,
            EventKind::RisingCrossing
        ]
    );
    assert_eq!(
        detect(
            &[0.49, 0.51, 0.49, 0.51],
            1.0,
            crossings(Direction::Rising, 0.0, 20.0)
        )
        .times(),
        vec![0.5, 2.5]
    );
}

#[test]
fn curve_events_dsp_crossing_spacing_is_chronological() {
    let result = detect(
        &[0.0, 1.0, 0.0, 1.0, 0.0],
        0.1,
        crossings(Direction::Both, 5.0, 200.0),
    );
    assert_eq!(result.times(), vec![0.05, 0.25]);
}

#[test]
fn curve_events_dsp_existing_onsets_keep_exact_timestamps() {
    let values = [0.0, 1.0, 0.0, 0.4, 0.0, 0.8, 0.0];
    for (sensitivity, spacing_ms, expected) in [
        (100.0, 20.0, vec![0.04, 0.12, 0.2]),
        (100.0, 200.0, vec![0.04]),
        (0.0, 20.0, vec![0.04, 0.2]),
    ] {
        let result = detect(
            &values,
            0.04,
            DetectorSettings::AdaptivePeaks(AdaptivePeakSettings {
                sensitivity,
                spacing_ms,
            }),
        );
        assert_eq!(result.times(), expected);
        assert!(
            result
                .kinds()
                .iter()
                .all(|kind| *kind == EventKind::AdaptivePeak)
        );
    }
    assert_eq!(
        detect(
            &[1.0],
            0.005,
            DetectorSettings::AdaptivePeaks(AdaptivePeakSettings::default())
        )
        .times(),
        vec![0.0]
    );
}

#[test]
fn curve_events_dsp_empty_short_constant_and_truncated_duration() {
    for values in [vec![], vec![0.0], vec![0.0, 1.0], vec![0.8; 200_000]] {
        assert!(
            detect(&values, 0.1, DetectorSettings::default())
                .times()
                .is_empty()
        );
    }
    let curve = SignalCurve::new(vec![0.0, 1.0, 0.0, 1.0, 0.0], 0.1, 0.2).unwrap();
    let result = events::dsp::detect(
        &curve,
        peaks(0.0, 0.0, 20.0),
        &AtomicBool::new(false),
        &JobProgress::default(),
    )
    .unwrap();
    assert_eq!(result.times(), vec![0.1]);
}

#[test]
fn curve_events_dsp_invalid_geometry_data_and_settings_are_rejected() {
    for (values, step, duration) in [
        (vec![0.0], 0.0, 1.0),
        (vec![0.0], f64::NAN, 1.0),
        (vec![0.0], 0.1, -1.0),
        (vec![0.0], 0.1, f64::INFINITY),
        (vec![f32::NAN], 0.1, 1.0),
        (vec![1.1], 0.1, 1.0),
        (vec![-0.1], 0.1, 1.0),
    ] {
        assert!(SignalCurve::new(values, step, duration).is_err());
    }
    for settings in [
        peaks(f32::NAN, 10.0, 500.0),
        peaks(50.0, 101.0, 500.0),
        peaks(50.0, 10.0, 19.0),
        crossings(Direction::Both, 51.0, 500.0),
        crossings(Direction::Both, 5.0, 30_001.0),
        DetectorSettings::AdaptivePeaks(AdaptivePeakSettings {
            sensitivity: -1.0,
            spacing_ms: 80.0,
        }),
        DetectorSettings::Crossings(CrossingSettings {
            threshold: 2.0,
            rearm: 5.0,
            direction: Direction::Rising,
            spacing_ms: 500.0,
        }),
    ] {
        assert!(settings.validate().is_err());
    }
}

#[test]
fn curve_events_dsp_long_equal_peaks_and_monotone_curves() {
    let values: Vec<_> = (0..100_001)
        .map(|i| if i % 2 == 1 { 0.8 } else { 0.0 })
        .collect();
    let result = detect(&values, 0.02, peaks(50.0, 75.0, 20.0));
    assert_eq!(result.times().len(), 50_000);
    assert_eq!(result.times().first(), Some(&0.02));
    assert_eq!(result.times().last(), Some(&1999.98));
    let monotone: Vec<_> = (0..100_000).map(|i| i as f32 / 100_000.0).collect();
    assert!(
        detect(&monotone, 0.02, DetectorSettings::default())
            .times()
            .is_empty()
    );
}

#[test]
fn curve_events_dsp_cancels_started_work_and_reports_progress() {
    let curve = Arc::new(SignalCurve::new(vec![0.0; 2_000_000], 0.005, 10_000.0).unwrap());
    let cancel = Arc::new(AtomicBool::new(false));
    let progress = JobProgress::default();
    let worker_curve = curve.clone();
    let worker_cancel = cancel.clone();
    let worker_progress = progress.clone();
    let worker = std::thread::spawn(move || {
        events::dsp::detect(
            &worker_curve,
            DetectorSettings::default(),
            &worker_cancel,
            &worker_progress,
        )
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while progress.percent().is_none_or(|p| p == 0.0)
        && !worker.is_finished()
        && std::time::Instant::now() < deadline
    {
        std::thread::yield_now();
    }
    assert!(progress.percent().is_some_and(|p| p > 0.0 && p < 100.0));
    cancel.store(true, Ordering::Relaxed);
    assert!(worker.join().unwrap().is_err());
    let progress = JobProgress::default();
    events::dsp::detect(
        &SignalCurve::new(vec![0.0, 1.0, 0.0], 0.1, 0.3).unwrap(),
        DetectorSettings::default(),
        &AtomicBool::new(false),
        &progress,
    )
    .unwrap();
    assert_eq!(progress.percent(), Some(100.0));
}
