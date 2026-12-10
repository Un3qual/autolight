use crate::{
    event_detection as events, event_detection::*, job_progress::JobProgress,
    signal_curve::SignalCurve,
};
use std::sync::{Arc, atomic::AtomicBool};

fn fixture() -> Arc<SignalCurve> {
    Arc::new(
        SignalCurve::new(
            vec![
                0.0, 0.3, 0.8, 0.8, 0.2, 0.6, 0.1, 0.0, 0.7, 0.2, 0.2, 0.9, 0.0,
            ],
            0.1,
            1.237,
        )
        .unwrap(),
    )
}
fn families() -> Vec<Vec<DetectorSettings>> {
    let mut families: Vec<Vec<DetectorSettings>> = vec![
        vec![0.0, 30.0, 80.0]
            .into_iter()
            .map(|height| {
                DetectorSettings::Peaks(PeakSettings {
                    minimum_height: height,
                    prominence: 10.0,
                    spacing_ms: 100.0,
                })
            })
            .collect(),
        vec![0.0, 50.0, 100.0]
            .into_iter()
            .map(|sensitivity| {
                DetectorSettings::AdaptivePeaks(AdaptivePeakSettings {
                    sensitivity,
                    spacing_ms: 100.0,
                })
            })
            .collect(),
        vec![0.0, 50.0, 100.0]
            .into_iter()
            .map(|sensitivity| {
                DetectorSettings::Changes(ChangeSettings {
                    sensitivity,
                    window_seconds: 0.2,
                    spacing_seconds: 0.25,
                })
            })
            .collect(),
        vec![0.05, 0.2, 0.5]
            .into_iter()
            .map(|minimum_duration_seconds| {
                DetectorSettings::Regions(RegionSettings {
                    mode: RegionMode::Above,
                    entry: 50.0,
                    exit: 30.0,
                    minimum_duration_seconds,
                    join_gap_seconds: 0.1,
                })
            })
            .collect(),
    ];
    families[0].extend([
        DetectorSettings::Peaks(PeakSettings {
            minimum_height: 0.0,
            prominence: 80.0,
            spacing_ms: 100.0,
        }),
        DetectorSettings::Peaks(PeakSettings {
            minimum_height: 0.0,
            prominence: 10.0,
            spacing_ms: 400.0,
        }),
    ]);
    families[1].push(DetectorSettings::AdaptivePeaks(AdaptivePeakSettings {
        sensitivity: 50.0,
        spacing_ms: 400.0,
    }));
    families[2].push(DetectorSettings::Changes(ChangeSettings {
        sensitivity: 50.0,
        window_seconds: 0.2,
        spacing_seconds: 0.5,
    }));
    families[3].push(DetectorSettings::Regions(RegionSettings {
        mode: RegionMode::Above,
        entry: 50.0,
        exit: 30.0,
        minimum_duration_seconds: 0.2,
        join_gap_seconds: 0.5,
    }));
    families
}
#[test]
fn selection_edits_reuse_preparation_and_match_uncached_outputs() {
    let curve = fixture();
    let cancel = AtomicBool::new(false);
    let progress = JobProgress::default();
    for family in families() {
        let first = Prepared::new(curve.clone(), family[0], None, &cancel, &progress).unwrap();
        let original_settings = family[0];
        for settings in family {
            let reused =
                Prepared::new(curve.clone(), settings, Some(&first), &cancel, &progress).unwrap();
            assert!(Arc::ptr_eq(&first, &reused));
            assert_eq!(
                reused.detect(settings, &cancel, &progress).unwrap(),
                events::dsp::detect(&curve, settings, &cancel, &progress).unwrap()
            );
        }
        let equal_but_new = fixture();
        let changed = Prepared::new(
            equal_but_new,
            original_settings,
            Some(&first),
            &cancel,
            &progress,
        );
        assert!(changed.is_ok());
        assert!(!Arc::ptr_eq(&first, &changed.unwrap()));
    }
}
#[test]
fn window_and_region_threshold_edits_rebuild_complete_preparation() {
    let curve = fixture();
    let cancel = AtomicBool::new(false);
    let progress = JobProgress::default();
    for (before, after) in [
        (
            DetectorSettings::Changes(ChangeSettings {
                window_seconds: 0.2,
                ..Default::default()
            }),
            DetectorSettings::Changes(ChangeSettings {
                window_seconds: 0.3,
                ..Default::default()
            }),
        ),
        (
            DetectorSettings::Regions(RegionSettings::default()),
            DetectorSettings::Regions(RegionSettings {
                entry: 70.0,
                ..Default::default()
            }),
        ),
        (
            DetectorSettings::Regions(RegionSettings::default()),
            DetectorSettings::Regions(RegionSettings {
                mode: RegionMode::Below,
                entry: 30.0,
                exit: 50.0,
                ..Default::default()
            }),
        ),
    ] {
        let first = Prepared::new(curve.clone(), before, None, &cancel, &progress).unwrap();
        assert!(!first.matches(&curve, after));
        let changed =
            Prepared::new(curve.clone(), after, Some(&first), &cancel, &progress).unwrap();
        assert!(!Arc::ptr_eq(&first, &changed));
        if let (super::Data::Changes(a), super::Data::Changes(b)) = (&first.data, &changed.data) {
            assert!(
                Arc::ptr_eq(&a.statistics, &b.statistics),
                "window edits rebuilt invariant curve statistics"
            );
        }
        assert_eq!(
            changed.detect(after, &cancel, &progress).unwrap(),
            events::dsp::detect(&curve, after, &cancel, &progress).unwrap()
        );
        assert!(
            Prepared::new(
                curve.clone(),
                after,
                Some(&first),
                &AtomicBool::new(true),
                &progress
            )
            .is_err()
        );
        assert!(
            first
                .detect(before, &AtomicBool::new(true), &progress)
                .is_err()
        );
        assert!(first.matches(&curve, before));
    }
}
