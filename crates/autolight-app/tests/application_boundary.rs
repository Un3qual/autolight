//! Exercise production application operations as an external library consumer.
use autolight_analysis::signal_curve::SignalCurve;
use autolight_app::{
    document::{
        history::{History, Options},
        layers::{LayerId, Layers},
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
        jobs::{Jobs, Outcome},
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
    let mut jobs = Jobs::default();
    for record in layers.records() {
        jobs.install(record.id, None);
    }
    let mut sources = AudioSources::default();
    sources.set_original(1, AudioFixture::new(8000, 1, 8000, |_, _| 0.0).source);
    let options = Options {
        grid: Default::default(),
        snap_enabled: true,
        default_theme: "blue",
    };
    let id = LayerId::OnsetStrength;
    let q = Queries::new(&layers, &sources, &jobs, options.grid, false);
    let input = q.analysis_source(id).unwrap();
    q.validate_audio_input(&input.audio).unwrap();
    let origin = q.computation_origin(id).unwrap();
    let token = jobs.begin(id, origin, 42).unwrap();
    let curve = Arc::new(SignalCurve::new(vec![0.0, 1.0, 0.0], 0.25, 1.0).unwrap());
    let result = Request::Strength(curve.clone()).derive(&input, &AtomicBool::new(false));
    assert_eq!(
        jobs.publish(&mut layers, id, &token, result, |l, id| l
            .curve_result_mut(&id)),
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
