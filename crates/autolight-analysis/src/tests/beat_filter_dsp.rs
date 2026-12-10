use crate::{
    beat_grid::BeatGrid,
    event_detection::{
        AdaptivePeakSettings, BeatFilterSettings, BeatGroup, CrossingSettings, DetectedEvents,
        DetectorSettings, Direction, EventKind, PeakSettings, beat_filter, dsp,
    },
    job_progress::JobProgress,
    signal_curve::SignalCurve,
};
use std::sync::atomic::AtomicBool;

const GRID: BeatGrid = BeatGrid {
    bpm: 120.0,
    first_beat: 0.0,
};

fn scored() -> DetectedEvents {
    DetectedEvents::from_columns(
        vec![0.125, 0.375, 0.5, 0.5, 0.875, 1.0, 1.75],
        vec![EventKind::AdaptivePeak; 7],
        None,
        Some(vec![0.25, 0.75, 0.75, 0.75, 0.5, 0.5, 1.0]),
    )
    .unwrap()
}
fn run(input: &DetectedEvents, group: BeatGroup, minimum: f32) -> beat_filter::FilteredEvents {
    beat_filter::filter(
        input,
        2.0,
        GRID,
        BeatFilterSettings {
            group,
            minimum_strength_percent: minimum,
        },
        &AtomicBool::new(false),
        &JobProgress::default(),
    )
    .unwrap()
}

#[test]
fn beat_filter_dsp_literal_groups_threshold_and_ties() {
    let input = scored();
    let out = run(&input, BeatGroup::Beat, 0.0);
    assert_eq!(out.parent_indices, vec![1, 2, 5, 6]);
    assert_eq!(
        out.events,
        DetectedEvents::from_columns(
            vec![0.375, 0.5, 1.0, 1.75],
            vec![EventKind::AdaptivePeak; 4],
            None,
            Some(vec![0.75, 0.75, 0.5, 1.0])
        )
        .unwrap()
    );
    assert_eq!(
        run(&input, BeatGroup::HalfBeat, 0.0).parent_indices,
        vec![0, 1, 2, 4, 5, 6]
    );
    assert_eq!(run(&input, BeatGroup::Bar, 0.0).parent_indices, vec![6]);
    assert_eq!(
        run(&input, BeatGroup::Beat, 75.0).parent_indices,
        vec![1, 2, 6]
    );
    assert_eq!(run(&input, BeatGroup::Beat, 100.0).parent_indices, vec![6]);
}

#[test]
fn beat_filter_dsp_chains_only_retained_candidates() {
    let coarse = run(&scored(), BeatGroup::Bar, 0.0);
    let fine = run(&coarse.events, BeatGroup::HalfBeat, 0.0);
    assert_eq!(fine.events.times(), vec![1.75]);
    assert_eq!(fine.parent_indices, vec![0]);
}

#[test]
fn beat_filter_dsp_threshold_crossings_keep_original_times_and_directions() {
    let curve = SignalCurve::new(vec![0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0], 0.125, 1.0).unwrap();
    let input = dsp::detect(
        &curve,
        DetectorSettings::Crossings(CrossingSettings {
            threshold: 50.0,
            rearm: 0.0,
            direction: Direction::Both,
            spacing_ms: 20.0,
        }),
        &AtomicBool::new(false),
        &JobProgress::default(),
    )
    .unwrap();
    assert_eq!(input.strengths(), Some(vec![0.5; 5]).as_deref());
    let output = run(&input, BeatGroup::HalfBeat, 50.0);
    assert_eq!(output.parent_indices, vec![0, 2, 3, 4]);
    assert_eq!(
        output.events,
        DetectedEvents::from_columns(
            vec![0.0625, 0.4375, 0.5625, 0.8125],
            vec![
                EventKind::RisingCrossing,
                EventKind::RisingCrossing,
                EventKind::FallingCrossing,
                EventKind::RisingCrossing,
            ],
            None,
            Some(vec![0.5; 4])
        )
        .unwrap()
    );
    assert!(
        run(&input, BeatGroup::HalfBeat, 51.0)
            .events
            .times()
            .is_empty()
    );
}

#[test]
fn beat_filter_dsp_shifted_grid_includes_pre_beat_one_audio() {
    let input = DetectedEvents::from_columns(
        vec![0.125, 0.25, 0.75],
        vec![EventKind::Peak; 3],
        None,
        Some(vec![0.5; 3]),
    )
    .unwrap();
    let out = beat_filter::filter(
        &input,
        2.0,
        BeatGrid {
            first_beat: 0.25,
            ..GRID
        },
        BeatFilterSettings::default(),
        &AtomicBool::new(false),
        &JobProgress::default(),
    )
    .unwrap();
    assert_eq!(out.parent_indices, vec![0, 1, 2]);
    assert_eq!(out.events, input);
}

#[test]
fn beat_filter_dsp_adjacent_long_track_boundaries() {
    let boundary = 3600.0_f32;
    let input = DetectedEvents::from_columns(
        vec![boundary.next_down(), boundary, boundary.next_up()],
        vec![EventKind::AdaptivePeak; 3],
        None,
        Some(vec![1.0, 0.75, 0.5]),
    )
    .unwrap();
    let out = beat_filter::filter(
        &input,
        3601.0,
        GRID,
        BeatFilterSettings::default(),
        &AtomicBool::new(false),
        &JobProgress::default(),
    )
    .unwrap();
    assert_eq!(out.parent_indices, vec![0, 1]);
    assert_eq!(out.events.times(), vec![boundary.next_down(), boundary]);
}

#[test]
fn beat_filter_dsp_empty_scored_input_succeeds_and_unscored_fails() {
    let input = DetectedEvents::scored_points();
    let out = run(&input, BeatGroup::Beat, 0.0);
    assert_eq!(out.events, input);
    assert!(out.parent_indices.is_empty());
    assert!(
        beat_filter::filter(
            &DetectedEvents::default(),
            2.0,
            GRID,
            BeatFilterSettings::default(),
            &AtomicBool::new(false),
            &JobProgress::default()
        )
        .is_err()
    );
}

#[test]
fn beat_filter_dsp_rejects_malformed_events() {
    for change in 0..11 {
        let input = scored();
        let mut times = input.times().to_vec();
        let mut kinds = input.kinds().to_vec();
        let mut strengths = input.strengths().unwrap().to_vec();
        let mut ends = None;
        match change {
            0 => {
                times.pop();
            }
            1 => {
                kinds.pop();
            }
            2 => {
                strengths.pop();
            }
            3 => ends = Some(vec![1.0; 7]),
            4 => kinds[0] = EventKind::EnergyRise,
            5 => times[0] = -0.1,
            6 => times[0] = f32::NAN,
            7 => times[6] = 2.0,
            8 => times.swap(0, 6),
            9 => strengths[0] = f32::INFINITY,
            10 => strengths[0] = 1.01,
            _ => unreachable!(),
        }
        let result =
            DetectedEvents::from_columns(times, kinds, ends, Some(strengths)).and_then(|input| {
                beat_filter::filter(
                    &input,
                    2.0,
                    GRID,
                    BeatFilterSettings::default(),
                    &AtomicBool::new(false),
                    &JobProgress::default(),
                )
            });
        assert!(result.is_err(), "case {change}");
    }
}

#[test]
fn beat_filter_dsp_rejects_invalid_grid_duration_and_settings() {
    for grid in [
        BeatGrid { bpm: 0.0, ..GRID },
        BeatGrid {
            bpm: f64::NAN,
            ..GRID
        },
        BeatGrid { bpm: 401.0, ..GRID },
        BeatGrid {
            first_beat: -0.1,
            ..GRID
        },
        BeatGrid {
            first_beat: 3.0,
            ..GRID
        },
    ] {
        assert!(
            beat_filter::filter(
                &scored(),
                2.0,
                grid,
                BeatFilterSettings::default(),
                &AtomicBool::new(false),
                &JobProgress::default()
            )
            .is_err()
        );
    }
    for minimum in [-0.1, 100.1, f32::NAN, f32::INFINITY] {
        assert!(
            BeatFilterSettings {
                minimum_strength_percent: minimum,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }
    for duration in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(
            beat_filter::filter(
                &scored(),
                duration,
                GRID,
                BeatFilterSettings::default(),
                &AtomicBool::new(false),
                &JobProgress::default()
            )
            .is_err()
        );
    }
}

#[test]
fn beat_filter_dsp_cancellation_and_measured_progress() {
    assert!(
        beat_filter::filter(
            &scored(),
            2.0,
            GRID,
            BeatFilterSettings::default(),
            &AtomicBool::new(true),
            &JobProgress::default()
        )
        .is_err()
    );
    for input in [scored(), DetectedEvents::scored_points()] {
        let progress = JobProgress::default();
        beat_filter::filter(
            &input,
            2.0,
            GRID,
            BeatFilterSettings::default(),
            &AtomicBool::new(false),
            &progress,
        )
        .unwrap();
        assert_eq!(progress.percent(), Some(100.0));
    }
}

#[test]
fn beat_filter_dsp_producer_scores_keep_candidate_height_and_times() {
    let curve = SignalCurve::new(vec![0.0, 0.8, 0.8, 0.0, 0.6, 0.0], 0.1, 0.6).unwrap();
    for (settings, kind) in [
        (
            DetectorSettings::Peaks(PeakSettings {
                minimum_height: 0.0,
                prominence: 0.0,
                spacing_ms: 20.0,
            }),
            EventKind::Peak,
        ),
        (
            DetectorSettings::AdaptivePeaks(AdaptivePeakSettings {
                sensitivity: 100.0,
                spacing_ms: 20.0,
            }),
            EventKind::AdaptivePeak,
        ),
    ] {
        let out = dsp::detect(
            &curve,
            settings,
            &AtomicBool::new(false),
            &JobProgress::default(),
        )
        .unwrap();
        assert_eq!(out.times(), vec![0.1, 0.4]);
        assert_eq!(out.kinds(), vec![kind; 2]);
        assert_eq!(out.strengths(), Some(vec![0.8, 0.6]).as_deref());
    }
}

#[test]
fn beat_filter_dsp_empty_producers_and_unscored_presets() {
    for settings in [
        DetectorSettings::Peaks(PeakSettings::default()),
        DetectorSettings::AdaptivePeaks(AdaptivePeakSettings::default()),
        DetectorSettings::Crossings(Default::default()),
    ] {
        let out = dsp::detect(
            &SignalCurve::new(Vec::new(), 0.1, 0.0).unwrap(),
            settings,
            &AtomicBool::new(false),
            &JobProgress::default(),
        )
        .unwrap();
        assert_eq!(out.strengths(), Some(Vec::new()).as_deref());
    }
    for settings in [
        DetectorSettings::Changes(Default::default()),
        DetectorSettings::Regions(Default::default()),
    ] {
        let out = dsp::detect(
            &SignalCurve::new(vec![0.0, 1.0, 0.0], 0.1, 0.3).unwrap(),
            settings,
            &AtomicBool::new(false),
            &JobProgress::default(),
        )
        .unwrap();
        assert_eq!(out.strengths(), None);
    }
}
