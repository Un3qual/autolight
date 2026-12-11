use super::*;
use std::sync::atomic::Ordering;
#[test]
fn completion_reports_only_newly_published_output() {
    let mut job = Job::default();
    let first = job.begin().unwrap();
    assert_eq!(job.finish(&first, Ok(1)), Ok(1));
    let current = job.begin().unwrap();
    assert_eq!(job.finish(&first, Ok(2)), Err(Outcome::Discarded));
    assert!(Arc::ptr_eq(job.token().unwrap(), &current));
    job.cancel();
    assert_eq!(job.finish(&current, Ok(3)), Err(Outcome::Cancelled));
    let failed = job.begin().unwrap();
    assert_eq!(
        job.finish::<u32>(&failed, Err("Failed".into())),
        Err(Outcome::Failed)
    );
    assert_eq!(job.message.as_deref(), Some("Failed"));
    let next = job.begin().unwrap();
    assert_eq!(job.finish(&next, Ok(4)), Ok(4));
}
#[test]
fn completed_snapshot_restore_retires_workers_and_rejects_their_late_output() {
    let mut job = Job::default();
    let token = job.begin().unwrap();
    let saved = Arc::new(job.finish(&token, Ok(7_u32)).unwrap());
    let late = job.begin().unwrap();
    drop(job);
    assert!(late.load(Ordering::Relaxed));
    let mut restored = Job::default();
    assert_eq!(restored.finish(&late, Ok(9)), Err(Outcome::Discarded));
    assert_eq!(*saved, 7);
}

#[test]
#[ignore = "frozen release processing-slot allocation probe"]
fn processing_slot_layout() {
    for id in [
        LayerId::Energy,
        LayerId::new(crate::layers::LayerKind::FrequencyFilter, 1),
    ] {
        crate::tests::support::measure::measure(
            &format!("processing-slot-{}", id.key()),
            1000,
            || Box::new(Job::new(id)),
        );
    }
}

#[gpui_kit::test]
fn applied_settings_follow_the_result_instead_of_newer_document_edits(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (view, cx, _) = crate::tests::support::setup(cx);
    view.update(cx, |v, _| {
        crate::tests::support::install_energy_steps(v);
        let id = LayerId::Energy;
        let previous = v.layers.energy_result(&id).unwrap().output.clone().unwrap();
        let applied = v.computation_recipe(id).unwrap();
        assert!(
            v.layers
                .record(id)
                .unwrap()
                .computation
                .data
                .matches_recipe(id, &applied)
        );
        let token = v.begin_job(id).unwrap();
        v.layers.energy_mut(id).unwrap().smoothing_seconds += 0.1;
        let newer = v.computation_recipe(id).unwrap();
        assert!(
            v.publish_result(id, &token, Ok((*previous).clone()), |v, id| v
                .energy_result_mut(&id))
                == Outcome::Published
        );
        let node = &v.layers.record(id).unwrap().computation;
        assert!(node.data.matches_recipe(id, &applied));
        assert!(!node.data.matches_recipe(id, &newer));
        assert!(v.computation_current(id));
        v.capture_analysis_intent(id);
        assert!(!v.computation_current(id));
    });
}

#[test]
fn independent_jobs_reject_stale_cancelled_completions() {
    let mut a = Job::default();
    let old = a.begin().unwrap();
    let mut b = Job::default();
    let job = b.begin().unwrap();
    assert!(!Arc::ptr_eq(&old, &job));
    a.cancel();
    assert!(Arc::ptr_eq(b.token().unwrap(), &job));
    assert!(old.load(Ordering::Relaxed));
    assert!(!job.load(Ordering::Relaxed));
    assert_eq!(
        a.finish::<()>(&old, Err("cancelled".into())),
        Err(crate::processing::jobs::Outcome::Cancelled)
    );
    assert!(a.token().is_none());
    let current = a.begin().unwrap();
    assert_eq!(
        a.finish::<()>(&old, Err("obsolete".into())),
        Err(crate::processing::jobs::Outcome::Discarded)
    );
    assert!(Arc::ptr_eq(a.token().unwrap(), &current));
    drop(a);
    assert!(current.load(Ordering::Relaxed));
}
