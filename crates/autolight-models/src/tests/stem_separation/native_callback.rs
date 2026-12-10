use super::*;

#[test]
fn native_checkpoint_preserves_errors_and_contains_panics() {
    let verify = |check: &dyn Fn() -> Result<(), String>, expected| {
        let mut state = Checkpoint { check, error: None };
        // SAFETY: the local context remains alive and exclusively borrowed for the call.
        assert_eq!(
            unsafe { poll((&mut state as *mut Checkpoint<'_>).cast()) },
            0
        );
        assert_eq!(state.error.as_deref(), Some(expected));
    };
    verify(&|| Err("cancelled".into()), "cancelled");
    verify(&|| panic!("checkpoint panic"), "Stem checkpoint failed");
}
