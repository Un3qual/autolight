use crate::{
    event_detection as events,
    event_detection::{DetectorSettings, EventKind, RegionMode, RegionSettings},
    job_progress::JobProgress,
    signal_curve::SignalCurve,
};
use std::sync::atomic::AtomicBool;

fn config(mode: RegionMode, minimum: f32, gap: f32) -> RegionSettings {
    RegionSettings {
        mode,
        exit: if mode == RegionMode::Above {
            45.0
        } else {
            55.0
        },
        minimum_duration_seconds: minimum,
        join_gap_seconds: gap,
        ..Default::default()
    }
}
fn detect_regions(
    values: &[f32],
    hop: f64,
    duration: f64,
    settings: RegionSettings,
) -> events::DetectedEvents {
    events::dsp::detect(
        &SignalCurve::new(values.to_vec(), hop, duration).unwrap(),
        DetectorSettings::Regions(settings),
        &AtomicBool::new(false),
        &JobProgress::default(),
    )
    .unwrap()
}

#[test]
fn regions_dsp_hysteresis_equality_and_symmetry() {
    for (mode, values, kind) in [
        (
            RegionMode::Above,
            [0.2, 0.6, 0.46, 0.45, 0.44, 0.7],
            EventKind::AboveThresholdRegion,
        ),
        (
            RegionMode::Below,
            [0.8, 0.4, 0.54, 0.55, 0.56, 0.3],
            EventKind::BelowThresholdRegion,
        ),
    ] {
        let out = detect_regions(&values, 0.25, 1.5, config(mode, 0.25, 0.0));
        assert_eq!(out.times(), vec![0.25, 1.25]);
        assert_eq!(out.ends(), Some(vec![1.0, 1.5]).as_deref());
        assert_eq!(out.kinds(), vec![kind; 2]);
        assert_eq!(out.region_at(1.0), None);
        assert_eq!(out.region_at(0.5), Some(0));
        assert_eq!(out.region_at(1.5), None);
        assert_eq!(out.region_at(f64::NAN), None);
        assert_eq!(out.range(2), None);
    }
}
#[test]
fn regions_dsp_merge_before_duration_and_cutoff_tolerance() {
    let values = [0.2, 0.8, 0.8, 0.2, 0.8, 0.8, 0.2];
    let out = detect_regions(&values, 0.1, 0.7, config(RegionMode::Above, 0.5, 0.1));
    assert_eq!(out.times(), vec![0.1]);
    assert_eq!(out.ends(), Some(vec![0.6]).as_deref());
    for gap in [0.0, 0.09] {
        assert!(
            detect_regions(&values, 0.1, 0.7, config(RegionMode::Above, 0.5, gap))
                .times()
                .is_empty()
        );
    }
    let out = detect_regions(&values, 0.1, 0.7, config(RegionMode::Above, 0.2, 0.0));
    assert_eq!(out.times(), vec![0.1, 0.4]);
    assert_eq!(out.ends(), Some(vec![0.3, 0.6]).as_deref());
}
#[test]
fn regions_dsp_partial_bin_and_output_geometry() {
    for (hop, duration, values) in [
        (0.2_f64, 0.45_f64, vec![0.8; 10]),
        (0.2, 1.1, vec![0.8; 6]),
        (0.2, 2.0, vec![0.8; 3]),
    ] {
        let available = duration.min(values.len() as f64 * hop);
        let out = detect_regions(&values, hop, duration, config(RegionMode::Above, 0.05, 0.0));
        assert_eq!(out.times(), vec![0.0]);
        let (start, end) = out.range(0).unwrap();
        assert!(start < end && end <= available);
        assert!(available - end < 0.000001);
        assert_eq!(out.region_at(available), None);
        assert_eq!(out.kinds().len(), out.times().len());
    }
    let values: Vec<_> = (0..10000)
        .map(|i| if i % 2 == 0 { 0.8 } else { 0.1 })
        .collect();
    let out = detect_regions(&values, 0.05, 500.0, config(RegionMode::Above, 0.05, 0.0));
    assert_eq!(out.times().len(), 5000);
    for i in 0..out.times().len() {
        let (s, e) = out.range(i).unwrap();
        assert!(s < e && e <= 500.0);
        if i > 0 {
            assert!(out.range(i - 1).unwrap().1 <= s);
        }
    }
}
#[test]
fn regions_dsp_constant_empty_short_and_final_closure() {
    for (values, mode, want) in [
        (vec![], RegionMode::Above, vec![]),
        (vec![0.8; 10], RegionMode::Above, vec![0.0]),
        (vec![0.0; 10], RegionMode::Below, vec![0.0]),
        (vec![0.0; 10], RegionMode::Above, vec![]),
        (vec![0.8], RegionMode::Above, vec![]),
    ] {
        let out = detect_regions(
            &values,
            0.1,
            values.len() as f64 * 0.1,
            config(mode, 0.5, 0.0),
        );
        assert_eq!(out.times(), want);
        assert_eq!(
            out.ends(),
            Some(if out.times().is_empty() {
                vec![]
            } else {
                vec![1.0]
            })
            .as_deref()
        );
    }
    let out = detect_regions(
        &[0.5, 0.45, 0.44],
        0.25,
        0.75,
        config(RegionMode::Above, 0.25, 0.0),
    );
    assert_eq!(out.range(0), Some((0.0, 0.5)));
}
#[test]
fn regions_dsp_invalid_settings_and_inputs() {
    let base = RegionSettings::default();
    for s in [
        RegionSettings {
            entry: f32::NAN,
            ..base
        },
        RegionSettings { exit: 51.0, ..base },
        RegionSettings {
            mode: RegionMode::Below,
            exit: 49.0,
            ..base
        },
        RegionSettings {
            minimum_duration_seconds: 0.0,
            ..base
        },
        RegionSettings {
            join_gap_seconds: 11.0,
            ..base
        },
    ] {
        assert!(DetectorSettings::Regions(s).validate().is_err());
    }
    for (v, hop, duration) in [
        (f32::NAN, 0.1, 1.0),
        (1.1, 0.1, 1.0),
        (0.8, 0.0, 1.0),
        (0.8, 0.1, f64::INFINITY),
        (0.8, 0.1, -1.0),
    ] {
        assert!(SignalCurve::new(vec![v], hop, duration).is_err());
    }
}
#[test]
fn regions_dsp_progress_cancel_and_point_compatibility() {
    let curve = SignalCurve::new(
        (0..100000)
            .map(|i| if i % 2 == 0 { 0.8 } else { 0.1 })
            .collect(),
        0.1,
        10000.0,
    )
    .unwrap();
    let settings = DetectorSettings::Regions(config(RegionMode::Above, 0.05, 0.0));
    let progress = JobProgress::default();
    assert_eq!(
        events::dsp::detect(&curve, settings, &AtomicBool::new(false), &progress)
            .unwrap()
            .times()
            .len(),
        50000
    );
    assert_eq!(progress.percent(), Some(100.0));
    assert!(
        events::dsp::detect(
            &curve,
            settings,
            &AtomicBool::new(true),
            &JobProgress::default()
        )
        .unwrap_err()
        .contains("cancelled")
    );
    let point = events::dsp::detect(
        &curve,
        DetectorSettings::default(),
        &AtomicBool::new(false),
        &JobProgress::default(),
    )
    .unwrap();
    assert_eq!(point.ends(), None);
    assert_eq!(point.range(0), None);
    assert_eq!(point.region_at(1.0), None);
    assert_eq!(
        serde_json::from_str::<DetectorSettings>(&serde_json::to_string(&settings).unwrap())
            .unwrap(),
        settings
    );
    assert_eq!(EventKind::AboveThresholdRegion.name(), "Above threshold");
    assert_eq!(EventKind::BelowThresholdRegion.name(), "Below threshold");
}
