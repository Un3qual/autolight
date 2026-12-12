//! Ordinary tests of the real runtime owner, without a native app or executor.
use super::*;
use crate::document::{
    layers::InputBinding,
    provenance::audio::{AudioInput, InputSnapshot, SourceKey, SourceSnapshot},
};
use crate::processing::queue::{Basis, Dispatch, Request};

fn request() -> Request {
    let source = autolight_audio::test_support::AudioFixture::new(48000, 1, 64, |_, _| 0.0).source;
    Request {
        input: InputSnapshot {
            binding: InputBinding {
                parent: None,
                revision: 0,
            },
            audio: Arc::new(SourceSnapshot {
                key: SourceKey {
                    track: 1,
                    provider: AudioInput::Original,
                    generation: 1,
                },
                name: "Input".into(),
                source,
                separation: None,
                filter: None,
                stem: None,
                lineage: Arc::from([]),
                applied_input: None,
            }),
        },
        origin: None,
        diagnostic: None,
        basis: Basis::Eq {
            settings: Default::default(),
            requested_at: None,
        },
    }
}
fn origin(request: &Request) -> Arc<Origin> {
    Arc::new(Origin {
        binding: request.input.binding,
        audio: request.input.audio.key,
        grid: None,
        regions: None,
        dependencies: vec![],
    })
}
fn installed(kind: LayerKind) -> (Jobs, LayerId) {
    let id = LayerId::new(kind, 10);
    let mut jobs = Jobs::default();
    jobs.install(id, None);
    (jobs, id)
}

#[test]
#[ignore = "paired release queued lease probe"]
fn queued_lease_timing() {
    let (mut jobs, id) = installed(LayerKind::Energy);
    let request = Arc::new(request());
    let captured = origin(&request);
    let revision = Revision {
        epoch: jobs.epoch(),
        generation: jobs.get(&id).unwrap().queue().generation,
    };
    let mut times = [0_u128; 9];
    for time in &mut times {
        let start = std::time::Instant::now();
        for _ in 0..100_000 {
            let jobs = std::hint::black_box(&mut jobs);
            let token = jobs
                .begin_queued(id, request.clone(), captured.clone(), 1)
                .unwrap();
            assert!(jobs.queued_current(id, revision, &token));
            assert_eq!(jobs.get_mut(&id).unwrap().finish(&token, Ok(())), Ok(()));
        }
        *time = start.elapsed().as_nanos();
    }
    times.sort();
    assert!(jobs.get(&id).unwrap().queue().applied_current);
    eprintln!("LEASE_PROBE ns={:.3}", times[4] as f64 / 100_000.0);
}

#[test]
fn equivalent_release_promotes_pending_work_without_replacing_it() {
    let (mut jobs, id) = installed(LayerKind::Energy);
    let work = request();
    let equivalent = Request {
        input: work.input.clone(),
        origin: None,
        diagnostic: None,
        basis: work.basis.clone(),
    };
    let enqueued = jobs.enqueue(id, Some(work), Dispatch::Deferred);
    assert!(enqueued.wakeup.is_some());
    let generation = jobs.get(&id).unwrap().queue().generation;
    assert!(jobs.take_ready(id).is_none());
    assert!(matches!(
        jobs.reuse(id, &equivalent, Dispatch::Flush),
        Reuse::Pending
    ));
    let queued = jobs.take_ready(id).unwrap();
    assert_eq!(jobs.get(&id).unwrap().queue().generation, generation);
    assert!(Arc::ptr_eq(
        &queued.request.input.audio,
        &equivalent.input.audio
    ));
}
#[test]
fn cancelled_eq_worker_must_drain_before_the_latest_render_starts() {
    let (mut jobs, id) = installed(LayerKind::FrequencyFilter);
    assert!(
        jobs.enqueue(id, Some(request()), Dispatch::Deferred)
            .wakeup
            .is_none()
    );
    assert!(jobs.take_ready(id).is_none());
    jobs.get_mut(&id).unwrap().queue.ready = true;
    let first = jobs.take_ready(id).unwrap();
    let work = Arc::new(first.request);
    let token = jobs
        .begin_queued(id, work.clone(), origin(&work), 2)
        .unwrap();
    jobs.enqueue(id, Some(request()), Dispatch::Flush);
    assert!(token.load(Ordering::Relaxed));
    assert!(!jobs.processing(id));
    assert!(!jobs.queued_current(id, first.revision, &token));
    assert!(jobs.take_ready(id).is_none());
    assert_eq!(
        jobs.get_mut(&id).unwrap().finish(&token, Ok(())),
        Err(Outcome::Cancelled)
    );
    assert!(jobs.take_ready(id).is_some());
}
#[test]
fn retirement_rejects_old_timers_and_preserves_eq_drain_during_history() {
    let (mut jobs, id) = installed(LayerKind::FrequencyFilter);
    let work = Arc::new(request());
    let token = jobs
        .begin_queued(id, work.clone(), origin(&work), 2)
        .unwrap();
    let old_epoch = jobs.epoch();
    jobs.retire_live();
    jobs.restore(std::iter::once(id));
    assert!(token.load(Ordering::Relaxed));
    assert!(jobs.get(&id).unwrap().owns(&token));
    assert!(jobs.get(&id).unwrap().queued_request().is_none());
    assert!(!jobs.wake(id, old_epoch));
    jobs.enqueue(id, Some(request()), Dispatch::Flush);
    assert!(jobs.take_ready(id).is_none());
    assert_eq!(
        jobs.get_mut(&id)
            .unwrap()
            .finish(&token, Err::<(), _>("old".into())),
        Err(Outcome::Cancelled)
    );
    assert!(jobs.take_ready(id).is_some());
}
#[test]
fn stale_completion_cannot_clear_a_replacement_worker_or_its_feedback() {
    let (mut jobs, id) = installed(LayerKind::Energy);
    let work = request();
    let first = jobs.begin(id, origin(&work), 1).unwrap();
    jobs.install(id, None);
    let replacement = jobs.begin(id, origin(&work), 2).unwrap();
    jobs.get_mut(&id).unwrap().message = Some("new worker".into());
    assert_eq!(
        jobs.get_mut(&id).unwrap().finish(&first, Ok(3)),
        Err(Outcome::Discarded)
    );
    assert!(jobs.get(&id).unwrap().owns(&replacement));
    assert_eq!(
        jobs.get(&id).unwrap().message.as_deref(),
        Some("new worker")
    );
}
#[test]
fn cancelled_intent_does_not_reuse_a_matching_retained_result() {
    let (mut jobs, id) = installed(LayerKind::Energy);
    let work = request();
    jobs.cancel_live(id);
    assert!(matches!(
        jobs.reuse(id, &work, Dispatch::Flush),
        Reuse::Submit
    ));
    jobs.scan_finished(id, true);
    assert!(matches!(
        jobs.reuse(id, &work, Dispatch::Flush),
        Reuse::CheckApplied
    ));
    jobs.enqueue(id, Some(request()), Dispatch::Deferred);
    jobs.scan_finished(id, true);
    assert!(!jobs.get(&id).unwrap().queue().applied_current);
}
#[test]
fn runtime_progress_keeps_worker_identity_without_presentation_state() {
    let (mut jobs, id) = installed(LayerKind::Energy);
    let progress = autolight_audio::job_progress::JobProgress::default();
    jobs.get_mut(&id).unwrap().follow_progress(progress.clone());
    progress.report(1, 4);
    assert_eq!(
        jobs.get(&id).unwrap().progress().unwrap().percent(),
        Some(25.0)
    );
    assert!(
        jobs.get(&id)
            .unwrap()
            .progress()
            .unwrap()
            .same_job(&progress)
    );
    jobs.get_mut(&id).unwrap().clear_progress();
    assert!(jobs.get(&id).unwrap().progress().is_none());
}

#[test]
fn typed_publication_installs_origin_and_payload_together_and_keeps_retained_results() {
    use crate::document::{layers::Layers, results::curves::CurveAnalysis};
    use crate::processing::{
        inputs::{Queries, audio::AudioSources},
        jobs::Output,
    };
    let id = LayerId::OnsetStrength;
    let mut layers = Layers::with_analysis();
    let mut jobs = Jobs::default();
    jobs.install(id, None);
    let mut sources = AudioSources::default();
    sources.set_original(1, request().input.audio.source.clone());
    let input = Queries::new(&layers, &sources, &jobs, Default::default(), false)
        .analysis_source(id)
        .unwrap();
    let captured = Queries::new(&layers, &sources, &jobs, Default::default(), false)
        .computation_origin(id)
        .unwrap();
    let output = || {
        Output::Curve(CurveAnalysis::strength(
            Some(input.provenance()),
            Arc::new(
                autolight_analysis::signal_curve::SignalCurve::new(vec![0.0, 1.0], 0.5, 1.0)
                    .unwrap(),
            ),
        ))
    };
    let token = jobs.begin(id, captured.clone(), 1).unwrap();
    let completion = Queries::new(&layers, &sources, &jobs, Default::default(), false)
        .check_completion(id, &input, &token, 1)
        .unwrap();
    assert_eq!(
        jobs.publish(&mut layers, completion, Ok(output())),
        Outcome::Published
    );
    let installed = layers.record(id).unwrap().computation.clone();
    assert!(Arc::ptr_eq(installed.origin.as_ref().unwrap(), &captured));
    assert!(installed.available);
    for expected in [Outcome::Cancelled, Outcome::Failed] {
        let next = jobs.begin(id, captured.clone(), 1).unwrap();
        assert!(jobs.begin(id, captured.clone(), 1).is_none());
        assert!(
            Queries::new(&layers, &sources, &jobs, Default::default(), false)
                .check_completion(id, &input, &token, 1)
                .is_none()
        );
        let result = if expected == Outcome::Cancelled {
            jobs.get_mut(&id).unwrap().cancel();
            Ok(output())
        } else {
            Err("invalid audio".into())
        };
        let completion = Queries::new(&layers, &sources, &jobs, Default::default(), false)
            .check_completion(id, &input, &next, 1)
            .unwrap();
        assert_eq!(jobs.publish(&mut layers, completion, result), expected);
        assert!(Arc::ptr_eq(
            &installed,
            &layers.record(id).unwrap().computation
        ));
        assert_eq!(layers.curve_result(&id).unwrap().run, 1);
    }
    assert_eq!(
        jobs.get(&id).unwrap().message.as_deref(),
        Some("invalid audio")
    );
}

#[test]
fn event_cancellation_preserves_feedback_and_removal_cancels_the_next_lease() {
    let (mut jobs, id) = installed(LayerKind::Events);
    let captured = origin(&request());
    let first = jobs.begin(id, captured.clone(), 1).unwrap();
    let job = jobs.get_mut(&id).unwrap();
    job.message = Some("Current feedback".into());
    job.cancel();
    assert_eq!(job.message.as_deref(), Some("Current feedback"));
    assert_eq!(
        job.finish(&first, Err::<(), _>("worker cancelled".into())),
        Err(Outcome::Cancelled)
    );
    assert_eq!(job.message.as_deref(), Some("Current feedback"));
    let next = jobs.begin(id, captured, 1).unwrap();
    jobs.remove(id);
    assert!(next.load(Ordering::Relaxed));
}

#[test]
fn failed_queued_install_drains_the_lease_without_marking_the_result_current() {
    let id = LayerId::OnsetStrength;
    let mut layers = crate::document::layers::Layers::with_analysis();
    let mut jobs = Jobs::default();
    jobs.install(id, None);
    jobs.enqueue(id, Some(request()), Dispatch::Flush);
    let queued = jobs.take_ready(id).unwrap();
    let work = Arc::new(queued.request);
    let token = jobs
        .begin_queued(id, work.clone(), origin(&work), 1)
        .unwrap();
    let retained = layers.record(id).unwrap().computation.clone();
    assert_eq!(
        jobs.publish_with(&mut layers, id, &token, Ok(()), |_, _, _| false),
        Outcome::Failed,
    );
    let job = jobs.get(&id).unwrap();
    assert!(job.token().is_none());
    assert!(job.queued_request().is_none());
    assert!(!job.queue().applied_current);
    assert!(Arc::ptr_eq(
        &retained,
        &layers.record(id).unwrap().computation
    ));
}

#[test]
fn finishing_queue_retires_its_worker_and_request_without_touching_the_next_run() {
    let (mut jobs, id) = installed(LayerKind::Energy);
    let work = Arc::new(request());
    let first = jobs
        .begin_queued(id, work.clone(), origin(&work), 7)
        .unwrap();
    let progress = autolight_audio::job_progress::JobProgress::default();
    jobs.get_mut(&id).unwrap().follow_progress(progress.clone());
    assert_eq!(jobs.get_mut(&id).unwrap().finish(&first, Ok(3)), Ok(3));
    let job = jobs.get(&id).unwrap();
    assert!(job.token().is_none());
    assert!(job.origin().is_none());
    assert!(job.queued_request().is_none());
    assert!(job.progress().unwrap().same_job(&progress));
    assert!(jobs.get(&id).unwrap().queue().applied_current);

    let captured = origin(&work);
    let next = jobs.begin(id, captured.clone(), 8).unwrap();
    let (notify, mut cancelled) = futures::channel::oneshot::channel();
    jobs.get_mut(&id).unwrap().watch_cancellation(notify);
    assert_eq!(
        jobs.get_mut(&id).unwrap().finish(&first, Ok(4)),
        Err(Outcome::Discarded)
    );
    let job = jobs.get(&id).unwrap();
    assert!(job.owns(&next));
    assert!(Arc::ptr_eq(job.origin().unwrap(), &captured));
    assert_eq!(job.import_revision(), 8);
    assert!(cancelled.try_recv().unwrap().is_none());
    jobs.get_mut(&id).unwrap().cancel();
    assert_eq!(cancelled.try_recv().unwrap(), Some(()));
}

#[test]
fn ensure_uses_layer_specific_feedback_for_a_new_job() {
    let id = LayerId::Energy;
    let mut jobs = Jobs::default();
    jobs.ensure(id);
    let token = jobs.begin(id, origin(&request()), 1).unwrap();
    let job = jobs.get_mut(&id).unwrap();
    assert_eq!(job.message.as_deref(), Some("Analyzing energy…"));
    job.cancel();
    assert!(matches!(
        job.finish(&token, Ok(())),
        Err(Outcome::Cancelled)
    ));
    assert_eq!(job.message.as_deref(), Some("Energy analysis cancelled."));
}
