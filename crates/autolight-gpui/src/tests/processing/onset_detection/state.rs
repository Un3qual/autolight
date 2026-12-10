use super::*;
use crate::processing::onset_detection::dsp::Strength;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
fn output() -> OnsetAnalysis {
    let curve = Arc::new(Strength::new(vec![0.0, 1.0, 0.0], 0.05, 0.15).unwrap());
    OnsetAnalysis::strength(None, curve)
}
#[test]
fn cancellation_and_failures_keep_last_good_curve_but_replacement_clears_it() {
    let mut state = crate::tests::support::Task::<OnsetAnalysis>::default();
    let first = state.begin().unwrap();
    state.finish(&first, Ok(output()));
    let original = state.output.clone().unwrap();
    let token = state.begin().unwrap();
    assert!(state.begin().is_none());
    state.cancel();
    state.finish(&token, Ok(output()));
    assert!(Arc::ptr_eq(&original, state.output.as_ref().unwrap()));
    let token = state.begin().unwrap();
    state.finish(&token, Err("invalid audio".into()));
    assert!(Arc::ptr_eq(&original, state.output.as_ref().unwrap()));
    assert_eq!(state.run, 1);
    let token = state.begin().unwrap();
    state.clear_source();
    state.finish(&token, Ok(output()));
    assert!(state.output.is_none());
    assert!(state.owner.token().is_none());
}
#[test]
fn unrelated_completion_cannot_replace_a_running_job() {
    let mut state = crate::tests::support::Task::<OnsetAnalysis>::default();
    let token = state.begin().unwrap();
    state.finish(&Arc::new(AtomicBool::new(false)), Ok(output()));
    assert!(state.output.is_none());
    assert!(Arc::ptr_eq(state.owner.token().unwrap(), &token));
    state.finish(&token, Ok(output()));
    assert_eq!(state.run, 1);
}

#[test]
fn restored_completed_curve_is_shared_but_cancel_is_instance_local() {
    let mut original = crate::tests::support::Task::<OnsetAnalysis>::default();
    let completed = original.begin().unwrap();
    original.finish(&completed, Ok(output()));
    let original_token = original.begin().unwrap();
    let mut duplicate = crate::tests::support::Task::<OnsetAnalysis>::default();
    duplicate.restore_completed(original.completed.clone());
    assert!(Arc::ptr_eq(
        original.output.as_ref().unwrap(),
        duplicate.output.as_ref().unwrap()
    ));
    let duplicate_token = duplicate.begin().unwrap();
    duplicate.finish(&original_token, Ok(output()));
    assert!(Arc::ptr_eq(
        duplicate.owner.token().unwrap(),
        &duplicate_token
    ));
    original.cancel();
    assert!(original_token.load(Ordering::Relaxed));
    assert!(!duplicate_token.load(Ordering::Relaxed));
}

#[test]
fn removed_instance_drops_result_and_preserves_other_instance_job() {
    use crate::layers::LayerId;
    use std::collections::HashMap;
    let mut original = crate::tests::support::Task::<OnsetAnalysis>::default();
    let old_token = original.begin().unwrap();
    let mut duplicate = crate::tests::support::Task::<OnsetAnalysis>::default();
    duplicate.restore_completed(original.completed.clone());
    let new_token = duplicate.begin().unwrap();
    let duplicate_id = LayerId::new(LayerId::OnsetStrength.kind(), 1);
    let mut states = HashMap::from([(LayerId::OnsetStrength, original)]);
    states.insert(duplicate_id, duplicate);
    states
        .get_mut(&LayerId::OnsetStrength)
        .unwrap()
        .clear_source();
    states.remove(&LayerId::OnsetStrength);
    if let Some(state) = states.get_mut(&LayerId::OnsetStrength) {
        state.finish(&old_token, Ok(output()));
    }
    assert!(old_token.load(Ordering::Relaxed));
    assert!(Arc::ptr_eq(
        states.get(&duplicate_id).unwrap().owner.token().unwrap(),
        &new_token
    ));
    assert!(states.get(&duplicate_id).unwrap().output.is_none());
}

#[test]
fn completion_updates_origin_while_selected_duplicate_keeps_its_running_job() {
    use crate::layers::LayerId;
    use std::collections::HashMap;
    let mut original = crate::tests::support::Task::<OnsetAnalysis>::default();
    let original_token = original.begin().unwrap();
    let mut duplicate = crate::tests::support::Task::<OnsetAnalysis>::default();
    duplicate.restore_completed(original.completed.clone());
    let duplicate_token = duplicate.begin().unwrap();
    let duplicate_id = LayerId::new(LayerId::OnsetStrength.kind(), 1);
    let mut states = HashMap::from([(LayerId::OnsetStrength, original)]);
    states.insert(duplicate_id, duplicate);
    states
        .get_mut(&LayerId::OnsetStrength)
        .unwrap()
        .finish(&original_token, Ok(output()));
    assert!(
        states
            .get(&LayerId::OnsetStrength)
            .unwrap()
            .output
            .is_some()
    );
    assert!(states.get(&duplicate_id).unwrap().output.is_none());
    assert!(Arc::ptr_eq(
        states.get(&duplicate_id).unwrap().owner.token().unwrap(),
        &duplicate_token
    ));
}
