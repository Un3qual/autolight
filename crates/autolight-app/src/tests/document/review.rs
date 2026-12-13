use crate::document::{
    cues::CueColor,
    layers::{LayerId, LayerKind, Layers, Placement},
    provenance::{
        audio::{AudioInput, AudioInputProvenance, SourceKey},
        curves::{CurveInput, CurveProducerSettings},
    },
    results::{
        beats::BeatAnalysis,
        events::{EventAnalysis, EventSource},
    },
    selection::EventSelection,
};
use autolight_analysis::{
    event_detection::{DetectedEvents, DetectorSettings, EventKind, PeakSettings, RegionSettings},
    signal_curve::SignalCurve,
};
use std::{path::Path, sync::Arc};

fn audio() -> AudioInputProvenance {
    AudioInputProvenance {
        key: SourceKey {
            track: 7,
            provider: AudioInput::Original,
            generation: 1,
        },
        name: "Original audio".into(),
        separation: None,
        filter: None,
        stem: None,
        binding: None,
        lineage: Arc::from([]),
    }
}

#[test]
fn completed_beats_prepare_shared_point_provenance_and_keep_duplicate_acceptance_a_noop() {
    let mut layers = Layers::with_analysis();
    let state = layers.analysis_result_mut(&LayerId::Beats).unwrap();
    let mut output = BeatAnalysis::from_events(vec![0.25, 0.75, 1.25], vec![0.25], 2.0).unwrap();
    output.audio_input = Some(audio());
    state.completed.publish(output);
    state.accept_output(2.0);
    layers
        .active_cues_mut()
        .unwrap()
        .initialize_format(200, 100);
    layers.set_label(LayerId::Beats, "  Hit  ".into());
    layers.set_label_color(LayerId::Beats, CueColor::Coral);
    let selection = EventSelection {
        layer: LayerId::Beats,
        run: 1,
        anchor: 0,
        ranges: Arc::new(vec![0..1, 2..3]),
    };
    let source = Path::new("/music/Track é.mp3");
    assert_eq!(
        layers.event_data(LayerId::Beats).unwrap(),
        (&[0.25, 0.75, 1.25][..], 1)
    );
    let prepared = layers.prepare_cues(&selection, source).unwrap();
    assert_eq!(
        prepared.accept(layers.active_cues_mut().unwrap()).unwrap(),
        2
    );
    let cues = layers.active_cues().unwrap().items();
    assert_eq!(
        cues.iter()
            .map(|c| (c.start_frame, c.end_frame, c.name.as_str(), c.color))
            .collect::<Vec<_>>(),
        vec![
            (25, 25, "Hit", CueColor::Coral),
            (125, 125, "Hit", CueColor::Coral)
        ]
    );
    let a = cues[0].provenance.as_ref().unwrap();
    let b = cues[1].provenance.as_ref().unwrap();
    assert_eq!(
        (&*a.source, &*a.processor, a.event.as_str(), a.analysis_run),
        ("/music/Track é.mp3", "Beat This! full", "Beat", 1)
    );
    assert!(Arc::ptr_eq(
        a.audio_input.as_ref().unwrap(),
        b.audio_input.as_ref().unwrap()
    ));
    assert!(Arc::ptr_eq(&a.source, &b.source));
    assert!(Arc::ptr_eq(
        a.settings.as_ref().unwrap(),
        b.settings.as_ref().unwrap()
    ));
    assert_eq!(layers.accepted_count(&selection, source), 2);
    let saved = layers.clone();
    assert_eq!(
        layers
            .prepare_cues(&selection, source)
            .unwrap()
            .accept(layers.active_cues_mut().unwrap())
            .unwrap(),
        0
    );
    assert!(layers.same_document(&saved));
    layers
        .analysis_result_mut(&LayerId::Beats)
        .unwrap()
        .set_offset_seconds(0.1, 2.0)
        .unwrap();
    assert!(
        layers.prepare_cues(&selection, source).is_none(),
        "old run is no longer a valid selection"
    );
}

#[test]
fn completed_regions_preserve_ranges_kinds_lineage_and_invalid_label_atomicity() {
    let mut layers = Layers::with_analysis();
    let id = layers
        .insert(
            LayerKind::Regions,
            Placement {
                parent: Some(LayerId::Energy),
                before: None,
            },
        )
        .unwrap();
    let binding = layers.binding(id).unwrap();
    let input = Arc::new(CurveInput {
        binding,
        parent: LayerId::Energy,
        parent_binding: layers.binding(LayerId::Energy).unwrap(),
        parent_run: 3,
        audio_input: audio(),
        producer: CurveProducerSettings::Energy {
            config: Default::default(),
            grid: None,
        },
    });
    let curve = Arc::new(SignalCurve::new(vec![0.0, 1.0, 1.0, 0.0], 0.5, 2.0).unwrap());
    layers
        .events_result_mut(&id)
        .unwrap()
        .publish(EventAnalysis {
            source: EventSource::Curve {
                input: input.clone(),
                curve,
            },
            settings: DetectorSettings::Regions(RegionSettings::default()),
            events: DetectedEvents::from_columns(
                vec![0.25, 1.25],
                vec![
                    EventKind::AboveThresholdRegion,
                    EventKind::BelowThresholdRegion,
                ],
                Some(vec![0.75, 1.75]),
                None,
            )
            .unwrap(),
            parent_indices: Vec::new(),
        });
    layers
        .active_cues_mut()
        .unwrap()
        .initialize_format(200, 100);
    let mut selection = EventSelection::single(id, 1, 0);
    selection.replace_range(0..2, false);
    let source = Path::new("/music/regions.wav");
    assert_eq!(layers.event_range(id, 1), Some((1.25, 1.75)));
    assert_eq!(layers.event_name_at(id, 1), "Below threshold");
    layers.set_label(id, "x".repeat(81));
    let saved = layers.clone();
    assert!(
        layers
            .prepare_cues(&selection, source)
            .unwrap()
            .accept(layers.active_cues_mut().unwrap())
            .is_err()
    );
    assert!(layers.same_document(&saved));
    layers.set_label(id, String::new());
    assert_eq!(
        layers
            .prepare_cues(&selection, source)
            .unwrap()
            .accept(layers.active_cues_mut().unwrap())
            .unwrap(),
        2
    );
    let cues = layers.active_cues().unwrap().items();
    assert_eq!(
        cues.iter()
            .map(|c| (c.start_frame, c.end_frame, c.name.as_str()))
            .collect::<Vec<_>>(),
        vec![(25, 75, "Above threshold"), (125, 175, "Below threshold")]
    );
    let a = cues[0].provenance.as_ref().unwrap();
    let b = cues[1].provenance.as_ref().unwrap();
    assert_eq!(a.detected_end_seconds, Some(0.75));
    assert!(Arc::ptr_eq(&a.curve_event.as_ref().unwrap().input, &input));
    assert!(Arc::ptr_eq(
        a.audio_input.as_ref().unwrap(),
        b.audio_input.as_ref().unwrap()
    ));
    assert_eq!(layers.accepted_count(&selection, source), 2);
    selection.replace_range(0..3, false);
    assert!(
        layers.prepare_cues(&selection, source).is_none(),
        "out-of-range selection cannot panic or partially accept"
    );
}

#[test]
fn review_matches_acceptance_for_subsets_of_equal_time_events() {
    let mut layers = Layers::with_analysis();
    let id = LayerId::Events;
    let binding = layers.binding(id).unwrap();
    let input = Arc::new(CurveInput {
        binding,
        parent: LayerId::OnsetStrength,
        parent_binding: layers.binding(LayerId::OnsetStrength).unwrap(),
        parent_run: 1,
        audio_input: audio(),
        producer: CurveProducerSettings::OnsetStrength {
            processor: "test".into(),
            version: "1".into(),
        },
    });
    let curve = Arc::new(SignalCurve::new(vec![0.0, 1.0, 0.0, 1.0], 0.5, 2.0).unwrap());
    layers
        .events_result_mut(&id)
        .unwrap()
        .publish(EventAnalysis {
            source: EventSource::Curve { input, curve },
            settings: DetectorSettings::Peaks(PeakSettings::default()),
            events: DetectedEvents::from_columns(
                vec![0.5, 0.5, 0.5, 1.0],
                vec![
                    EventKind::Peak,
                    EventKind::Peak,
                    EventKind::RisingCrossing,
                    EventKind::Peak,
                ],
                None,
                Some(vec![0.5; 4]),
            )
            .unwrap(),
            parent_indices: vec![],
        });
    layers
        .active_cues_mut()
        .unwrap()
        .initialize_format(200, 100);
    let path = Path::new("equal.wav");
    let mut selection = EventSelection::single(id, 1, 1);
    selection.toggle(3);
    let accept = |layers: &mut Layers, selection: &EventSelection| {
        layers
            .prepare_cues(selection, path)
            .unwrap()
            .accept(layers.active_cues_mut().unwrap())
            .unwrap()
    };
    assert_eq!(accept(&mut layers, &selection), 2);
    assert_eq!(layers.accepted_count(&selection, path), 2);
    assert_eq!(
        layers.accepted_count(&EventSelection::single(id, 1, 2), path),
        0
    );
    selection.replace_range(0..4, false);
    assert_eq!(layers.pending_count(&selection, path), 1);
    assert_eq!(accept(&mut layers, &selection), 1);
    assert_eq!(layers.pending_count(&selection, path), 0);
    assert_eq!(accept(&mut layers, &selection), 0);
}

#[test]
fn beat_offsets_clip_to_the_track_and_reapply_from_the_original() {
    use autolight_analysis::beat_detection::grid_fit::Estimate;
    use autolight_analysis::beat_grid::BeatGrid;

    let mut state = crate::document::results::beats::AnalysisState::default();
    let mut output =
        BeatAnalysis::from_events(vec![0.25, 0.75, 1.75], vec![0.25, 1.75], 2.0).unwrap();
    output.grid = Ok(Estimate {
        grid: BeatGrid::new(128.0, 0.137, 2.0).unwrap(),
        bar_aligned: true,
        error_ms: 10.0,
    });
    state.completed.publish(output);
    state.accept_output(2.0);

    state.set_offset_seconds(0.5, 2.0).unwrap();
    let shifted = state.output.as_ref().unwrap();
    assert_eq!(shifted.beats, [0.75, 1.25]);
    assert_eq!(shifted.downbeats, [0.75]);
    assert!((state.estimate.unwrap().grid.first_beat - 0.637).abs() < 1e-9);

    state.set_offset_seconds(-0.5, 2.0).unwrap();
    let shifted = state.output.as_ref().unwrap();
    assert_eq!(shifted.beats, [0.25, 1.25]);
    assert_eq!(shifted.downbeats, [1.25]);

    state.set_offset_seconds(0.0, 2.0).unwrap();
    assert!(Arc::ptr_eq(
        state.output.as_ref().unwrap(),
        state.unshifted_output().unwrap()
    ));
}

#[test]
fn rejected_beat_offset_preserves_the_reviewed_output() {
    let mut state = crate::document::results::beats::AnalysisState::default();
    state
        .completed
        .publish(BeatAnalysis::from_events(vec![0.25], vec![], 2.0).unwrap());
    state.accept_output(2.0);
    state.set_offset_seconds(0.25, 2.0).unwrap();
    let output = state.output.clone().unwrap();
    let run = state.completed.run;
    assert!(state.set_offset_seconds(f64::NAN, 2.0).is_err());
    assert_eq!(state.offset_seconds, 0.25);
    assert_eq!(state.completed.run, run);
    assert!(Arc::ptr_eq(&output, state.output.as_ref().unwrap()));
}
