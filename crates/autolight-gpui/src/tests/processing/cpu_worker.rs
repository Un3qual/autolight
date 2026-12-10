use super::cpu_task;

#[test]
fn cpu_worker_returns_results_from_another_thread_and_propagates_panics() {
    let caller = std::thread::current().id();
    let worker = futures::executor::block_on(cpu_task(|| std::thread::current().id()));
    assert_ne!(caller, worker);
    let panic = std::panic::catch_unwind(|| {
        futures::executor::block_on(cpu_task(|| std::panic::panic_any(123_u32)))
    });
    assert_eq!(*panic.unwrap_err().downcast::<u32>().unwrap(), 123);
}
