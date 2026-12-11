use super::*;
use crate::stem_separation::{Model, RequestKind, StemSet};
use futures::{channel::oneshot, executor::block_on};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

fn finish(request: OperationRequest) -> Result<CompletedOperation, String> {
    let (_notify, cancelled) = oneshot::channel();
    block_on(request.result(cancelled, None))
}
#[test]
fn taking_work_preserves_admission_kind_and_shared_progress() {
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 32);
    let source = Arc::new(source);
    let mut operations = Operations::default();
    let mut computed = operations
        .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
        .unwrap();
    let mut shared = operations
        .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
        .unwrap();
    assert_eq!(computed.kind(), RequestKind::Computed);
    assert_eq!(shared.kind(), RequestKind::Shared);
    assert!(computed.cached().is_none());
    assert!(shared.cached().is_none());
    let progress = computed.progress().clone();
    assert!(progress.same_job(shared.progress()));
    let work = computed.take_work().unwrap();
    assert!(computed.take_work().is_none());
    assert!(shared.take_work().is_none());
    let set = Arc::new(StemSet::new(Model::ScnetSmall, "fixture", vec![]));
    work.run(|_, worker_progress| {
        assert!(progress.same_job(worker_progress));
        worker_progress.report(3, 4);
        Ok(set.clone())
    });
    assert_eq!(shared.progress().percent(), Some(75.0));
    // Completion does not rewrite the decision made when each subscriber was admitted.
    assert_eq!(computed.kind(), RequestKind::Computed);
    assert_eq!(shared.kind(), RequestKind::Shared);
    assert!(computed.cached().is_none());
    assert!(shared.cached().is_none());
    assert!(Arc::ptr_eq(&finish(computed).unwrap(), &set));
    let trace = Trace::default();
    let (_notify, cancelled) = oneshot::channel();
    let completed = block_on(shared.result(cancelled, Some(&trace))).unwrap();
    assert!(Arc::ptr_eq(&completed, &set));
    assert_eq!(trace.snapshot().request, RequestKind::Shared);

    let mut cached = operations
        .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
        .unwrap();
    assert_eq!(cached.kind(), RequestKind::Cached);
    assert!(cached.take_work().is_none());
    assert!(progress.same_job(cached.progress()));
    assert!(Arc::ptr_eq(&cached.cached().unwrap(), &set));
    let (_notify, cancelled) = oneshot::channel();
    assert!(Arc::ptr_eq(
        &block_on(cached.result(cancelled, Some(&trace))).unwrap(),
        &set
    ));
    let timing = trace.snapshot();
    assert_eq!(timing.request, RequestKind::Cached);
    assert_eq!(timing.runtime, Some("fixture"));
    assert_eq!(timing.phase, "Ready");
}

#[test]
fn completed_history_handles_retain_reuse_without_retaining_the_input_source() {
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 32);
    let source = Arc::new(source);
    let weak_source = Arc::downgrade(&source);
    let mut operations = Operations::default();
    let mut request = operations
        .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
        .unwrap();
    let set = Arc::new(StemSet::new(Model::ScnetSmall, "fixture", vec![]));
    let weak_set = Arc::downgrade(&set);
    request.take_work().unwrap().run(|_, _| Ok(set));
    let completed = finish(request).unwrap();
    let history = completed.clone();
    drop(completed);
    let cached = operations
        .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
        .unwrap();
    assert_eq!(cached.kind(), RequestKind::Cached);
    assert_eq!(Arc::strong_count(&source), 1);
    drop(cached);
    assert!(weak_set.upgrade().is_some());
    drop(history);
    assert!(weak_set.upgrade().is_none());
    let retry = operations
        .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
        .unwrap();
    assert_eq!(retry.kind(), RequestKind::Computed);
    drop(source);
    assert!(weak_source.upgrade().is_none());
    drop(retry);
}

#[test]
fn identical_consumers_share_work_and_cancelling_one_keeps_the_other_alive() {
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 32);
    let source = Arc::new(source);
    let mut operations = Operations::default();
    let first = Arc::new(AtomicBool::new(false));
    let second = Arc::new(AtomicBool::new(false));
    let mut a = operations
        .request(&source, Model::ScnetSmall, first.clone())
        .unwrap();
    let mut b = operations
        .request(&source, Model::ScnetSmall, second)
        .unwrap();
    assert_eq!(a.kind(), RequestKind::Computed);
    assert_eq!(b.kind(), RequestKind::Shared);
    assert!(b.take_work().is_none());
    first.store(true, Ordering::Relaxed);
    let set = Arc::new(StemSet::new(Model::ScnetSmall, "fixture", vec![]));
    a.take_work().unwrap().run(|check, _| {
        check()?;
        Ok(set.clone())
    });
    assert!(finish(a).is_err());
    let output = finish(b).unwrap();
    assert!(Arc::ptr_eq(&output, &set));
    let mut cached = operations
        .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
        .unwrap();
    assert_eq!(cached.kind(), RequestKind::Cached);
    assert!(cached.take_work().is_none());
    assert!(Arc::ptr_eq(&finish(cached).unwrap(), &set));
}
#[test]
fn new_consumer_does_not_join_a_job_that_has_decided_to_cancel() {
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 32);
    let source = Arc::new(source);
    let mut operations = Operations::default();
    let token = Arc::new(AtomicBool::new(false));
    let mut old = operations
        .request(&source, Model::ScnetSmall, token.clone())
        .unwrap();
    token.store(true, Ordering::Relaxed);
    assert!(old.operation.checkpoint().is_err());
    let mut new = operations
        .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
        .unwrap();
    assert_eq!(new.kind(), RequestKind::Computed);
    assert!(!Arc::ptr_eq(&old.operation, &new.operation));
    old.take_work()
        .unwrap()
        .run(|_, _| panic!("cancelled work started"));
    assert!(finish(old).is_err());
    let set = Arc::new(StemSet::new(Model::ScnetSmall, "fixture", vec![]));
    new.take_work().unwrap().run(|_, _| Ok(set.clone()));
    assert!(Arc::ptr_eq(&finish(new).unwrap(), &set));
}
#[test]
fn sixty_four_shared_consumers_keep_independent_cancellation_and_one_physical_job() {
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 32);
    let source = Arc::new(source);
    let mut operations = Operations::default();
    let tokens: Vec<_> = (0..64).map(|_| Arc::new(AtomicBool::new(false))).collect();
    let mut requests: Vec<_> = tokens
        .iter()
        .map(|t| {
            operations
                .request(&source, Model::ScnetSmall, t.clone())
                .unwrap()
        })
        .collect();
    assert_eq!(
        requests
            .iter()
            .filter(|r| r.kind() == RequestKind::Computed)
            .count(),
        1
    );
    for token in tokens.iter().step_by(2) {
        token.store(true, Ordering::Relaxed);
    }
    let set = Arc::new(StemSet::new(Model::ScnetSmall, "fixture", vec![]));
    requests[0].take_work().unwrap().run(|check, p| {
        check()?;
        p.report(3, 4);
        Ok(set.clone())
    });
    for (i, request) in requests.into_iter().enumerate() {
        assert_eq!(request.progress().percent(), Some(75.0));
        let result = finish(request);
        if i % 2 == 0 {
            assert!(result.is_err());
        } else {
            assert!(Arc::ptr_eq(&result.unwrap(), &set));
        }
    }
}
#[test]
fn dropped_or_panicked_work_releases_waiters_and_allows_retry() {
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 32);
    let source = Arc::new(source);
    let mut operations = Operations::default();
    for panic in [false, true] {
        let mut request = operations
            .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
            .unwrap();
        assert_eq!(request.kind(), RequestKind::Computed);
        let work = request.take_work().unwrap();
        if panic {
            work.run(|_, _| panic!("fixture"));
        } else {
            drop(work);
        }
        assert!(finish(request).is_err());
    }
}
#[test]
fn cancellation_wakes_only_that_subscriber_and_weak_registry_releases_results() {
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 32);
    let source = Arc::new(source);
    let mut operations = Operations::default();
    let mut owner = operations
        .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
        .unwrap();
    let subscriber = operations
        .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
        .unwrap();
    let (tx, rx) = oneshot::channel();
    tx.send(()).unwrap();
    assert!(block_on(subscriber.result(rx, None)).is_err());
    let set = Arc::new(StemSet::new(Model::ScnetSmall, "fixture", vec![]));
    let weak = Arc::downgrade(&set);
    owner.take_work().unwrap().run(|check, _| {
        check()?;
        Ok(set)
    });
    let completed = finish(owner).unwrap();
    assert!(weak.upgrade().is_some());
    drop(completed);
    assert!(weak.upgrade().is_none());
}
#[test]
#[ignore = "frozen sharing coordination comparison"]
fn sharing_coordination_comparison() {
    use std::time::Instant;
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 32);
    let source = Arc::new(source);
    let set = Arc::new(StemSet::new(Model::ScnetSmall, "fixture", vec![]));
    for count in [1, 8, 64] {
        let mut times = Vec::new();
        for _ in 0..9 {
            let mut operations = Operations::default();
            let tokens: Vec<_> = (0..count)
                .map(|_| Arc::new(AtomicBool::new(false)))
                .collect();
            let gate = (std::sync::Mutex::new(false), std::sync::Condvar::new());
            let started = Instant::now();
            let mut requests: Vec<_> = tokens
                .iter()
                .map(|token| {
                    operations
                        .request(&source, Model::ScnetSmall, token.clone())
                        .unwrap()
                })
                .collect();
            assert_eq!(
                requests
                    .iter()
                    .filter(|r| r.kind() == RequestKind::Computed)
                    .count(),
                1
            );
            let work = requests[0].take_work().unwrap();
            let outputs = std::thread::scope(|scope| {
                let set = &set;
                let gate = &gate;
                scope.spawn(move || {
                    work.run(|check, _| {
                        let mut open = gate.0.lock().unwrap();
                        while !*open {
                            open = gate.1.wait(open).unwrap();
                        }
                        check()?;
                        Ok(set.clone())
                    })
                });
                if count > 1 {
                    for token in tokens.iter().step_by(2) {
                        token.store(true, Ordering::Relaxed);
                    }
                }
                *gate.0.lock().unwrap() = true;
                gate.1.notify_all();
                block_on(futures::future::join_all(requests.into_iter().map(
                    |request| async move {
                        let (_tx, rx) = oneshot::channel();
                        request.result(rx, None).await
                    },
                )))
            });
            times.push(started.elapsed().as_secs_f64() * 1000.0);
            for (i, output) in outputs.iter().enumerate() {
                if count > 1 && i % 2 == 0 {
                    assert!(output.is_err());
                } else {
                    assert!(Arc::ptr_eq(output.as_ref().unwrap(), &set));
                }
            }
            let cached = operations
                .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
                .unwrap();
            assert_eq!(cached.kind(), RequestKind::Cached);
            assert!(Arc::ptr_eq(&finish(cached).unwrap(), &set));
        }
        times.sort_by(f64::total_cmp);
        eprintln!(
            "SHARING_PROBE consumers={count} median_ms={:.6} physical_jobs=1 cancelled={}",
            times[4],
            if count > 1 { count / 2 } else { 0 }
        );
    }
}
#[test]
fn models_and_sources_have_independent_operations() {
    let (_a, source) = autolight_audio::test_support::pcm_fixture(2, 32);
    let (_b, other) = autolight_audio::test_support::pcm_fixture(2, 32);
    let source = Arc::new(source);
    let other = Arc::new(other);
    let mut operations = Operations::default();
    let first = operations
        .request(&source, Model::ScnetSmall, Arc::new(AtomicBool::new(false)))
        .unwrap();
    for (input, model) in [(&source, Model::HtDemucs), (&other, Model::ScnetSmall)] {
        let request = operations
            .request(input, model, Arc::new(AtomicBool::new(false)))
            .unwrap();
        assert_eq!(request.kind(), RequestKind::Computed);
        assert!(!Arc::ptr_eq(&first.operation, &request.operation));
    }
}

#[test]
fn awaiting_undispatched_work_fails_and_releases_other_consumers() {
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 32);
    let source = Arc::new(source);
    let mut operations = Operations::default();
    let mut request = || {
        operations
            .request(&source, Model::ScnetSmall, Arc::default())
            .unwrap()
    };
    let owner = request();
    let shared = request();
    let (_tx, rx) = oneshot::channel();
    let (_other_tx, other_rx) = oneshot::channel();
    let mut waiting = Box::pin(shared.result(other_rx, None));
    assert!(waiting.as_mut().now_or_never().is_none());
    let result = owner
        .result(rx, None)
        .now_or_never()
        .expect("cannot wait on its own work");
    assert!(result.err().unwrap().contains("dispatch"));
    assert!(waiting.now_or_never().unwrap().is_err());
    let mut retry = request();
    retry
        .take_work()
        .unwrap()
        .run(|_, _| Ok(Arc::new(StemSet::new(Model::ScnetSmall, "retry", vec![]))));
    assert!(finish(retry).is_ok());
}
