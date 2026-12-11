use futures::{channel::oneshot, future::BoxFuture};

pub(crate) fn gate_pair() -> (impl FnOnce(), BoxFuture<'static, ()>) {
    let (send, wait) = oneshot::channel();
    let release = move || {
        // Cancellation may already have dropped the waiting worker.
        let _ = send.send(());
    };
    (
        release,
        Box::pin(async move { wait.await.expect("worker gate dropped without release") }),
    )
}

#[test]
fn release_can_precede_polling_or_follow_cancellation() {
    use futures::FutureExt;
    let (release, wait) = gate_pair();
    release();
    assert_eq!(wait.now_or_never(), Some(()));
    let (release, wait) = gate_pair();
    drop(wait);
    release();
}

#[test]
#[should_panic(expected = "worker gate dropped without release")]
fn dropping_the_sender_cannot_unblock_a_test_successfully() {
    use futures::FutureExt;
    let (release, wait) = gate_pair();
    drop(release);
    let _ = wait.now_or_never();
}
