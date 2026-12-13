//! Exercise production application operations as an external library consumer.
use autolight_analysis::{beat_grid::BeatGrid, signal_curve::SignalCurve};
use autolight_app::{
    document::{
        history::{History, Options},
        layers::{LayerKind, Layers},
    },
    processing::{
        curves::Request,
        graph::{
            invalidation::{AuditionInvalidation, Invalidation},
            restore::restore_model,
        },
        inputs::{
            Queries,
            audio::{AudioInput, AudioSources},
        },
        jobs::{Jobs, Outcome, Output},
    },
};
use autolight_audio::test_support::AudioFixture;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[test]
fn public_application_operations_preserve_completed_handles_through_invalidation_and_history() {
    let mut layers = Layers::default();
    let id = layers.add(LayerKind::OnsetStrength).unwrap();
    let mut jobs = Jobs::default();
    for record in layers.records() {
        jobs.install(record.id, None);
    }
    let mut sources = AudioSources::default();
    sources.set_original(1, AudioFixture::new(8000, 1, 8000, |_, _| 0.0).source);
    let options = Options {
        grid: BeatGrid::default(),
        snap_enabled: true,
        default_theme: "blue",
    };
    let q = Queries::new(&layers, &sources, &jobs, options.grid, false);
    let input = q.analysis_source(id).unwrap();
    q.validate_audio_input(&input.audio).unwrap();
    let origin = q.computation_origin(id).unwrap();
    let token = jobs.begin(id, origin, 42).unwrap();
    let curve = Arc::new(SignalCurve::new(vec![0.0, 1.0, 0.0], 0.25, 1.0).unwrap());
    let result = Request::Strength(curve.clone()).derive(&input, &AtomicBool::new(false));
    let completion = Queries::new(&layers, &sources, &jobs, options.grid, false)
        .check_completion(id, &input, &token, 42)
        .unwrap();
    assert_eq!(
        jobs.publish(&mut layers, completion, result.map(Output::Curve)),
        Outcome::Published
    );
    let published = layers.record(id).unwrap().computation.clone();
    assert!(Queries::new(&layers, &sources, &jobs, options.grid, false).computation_current(id));

    let mut history = History::default();
    history.record(
        &layers,
        options,
        Some(input.audio.key),
        sources.revision(),
        false,
    );
    layers.set_label(id, "Review".into());
    history.record(
        &layers,
        options,
        Some(input.audio.key),
        sources.revision(),
        false,
    );
    let step = history.begin_step(false).unwrap();
    restore_model(&mut layers, &mut jobs, &sources, false, &step.target);
    let restored = history.capture(&layers, options);
    history.finish_step(step, restored);
    assert_eq!(layers.record(id).unwrap().label, "");
    assert!(history.can_redo());
    assert!(Arc::ptr_eq(
        &published,
        &layers.record(id).unwrap().computation
    ));

    let saved = history.capture(&layers, options);
    let origin = Queries::new(&layers, &sources, &jobs, options.grid, false)
        .computation_origin(id)
        .unwrap();
    let token = jobs.begin(id, origin, 42).unwrap();
    let q = Queries::new(&layers, &sources, &jobs, options.grid, false);
    assert!(q.job_inputs_current(id, 42));
    assert!(!q.job_inputs_current(id, 43));
    let roots = [id];
    let invalidation = Invalidation::new(&q, &roots, &roots, true, AuditionInvalidation::Fallback);
    let effects = invalidation.apply(&mut layers, &mut jobs, None, AudioInput::Original);
    assert!(effects.cancelled.is_empty());
    assert!(token.load(Ordering::Relaxed));
    assert!(!Queries::new(&layers, &sources, &jobs, options.grid, false).computation_current(id));
    restore_model(&mut layers, &mut jobs, &sources, false, &saved);
    assert!(Arc::ptr_eq(
        &published,
        &layers.record(id).unwrap().computation
    ));
    assert!(Queries::new(&layers, &sources, &jobs, options.grid, false).computation_current(id));
    assert!(Arc::ptr_eq(
        &layers
            .curve_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .curve,
        &curve
    ));
}

#[test]
fn incompatible_and_stale_publications_release_only_the_owned_lease() {
    let mut layers = Layers::default();
    let mut jobs = Jobs::default();
    let mut sources = AudioSources::default();
    sources.set_original(1, AudioFixture::new(8000, 1, 8000, |_, _| 0.0).source);
    let grid = BeatGrid::default();
    let curve = Arc::new(SignalCurve::new(vec![0.0, 1.0, 0.0], 0.25, 1.0).unwrap());
    for (id, revision, expected) in [
        (layers.add(LayerKind::Energy).unwrap(), 42, Outcome::Failed),
        (
            layers.add(LayerKind::OnsetStrength).unwrap(),
            43,
            Outcome::Cancelled,
        ),
    ] {
        jobs.install(id, None);
        let q = Queries::new(&layers, &sources, &jobs, grid, false);
        let input = q.analysis_source(id).unwrap();
        let token = jobs
            .begin(id, q.computation_origin(id).unwrap(), 42)
            .unwrap();
        let before = layers.record(id).unwrap().computation.clone();
        let output = Request::Strength(curve.clone()).derive(&input, &AtomicBool::new(false));
        let q = Queries::new(&layers, &sources, &jobs, grid, false);
        assert!(
            q.check_completion(id, &input, &Arc::default(), revision)
                .is_none()
        );
        let completion = q.check_completion(id, &input, &token, revision).unwrap();
        assert_eq!(
            jobs.publish(&mut layers, completion, output.map(Output::Curve)),
            expected
        );
        assert!(jobs.get(&id).unwrap().token().is_none());
        assert!(Arc::ptr_eq(
            &before,
            &layers.record(id).unwrap().computation
        ));
        let q = Queries::new(&layers, &sources, &jobs, grid, false);
        assert!(!q.computation_current(id));
        assert!(q.live_demand(id).unwrap().is_none());
    }
}
