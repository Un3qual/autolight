use super::*;

#[test]
fn measured_stages_share_updates_without_leaking_between_jobs() {
    let progress = JobProgress::default();
    let worker = progress.clone();
    let other = JobProgress::default();
    assert_eq!(progress.percent(), None);
    worker.report(25, 100);
    assert_eq!(progress.percent(), Some(25.0));
    assert_eq!(other.percent(), None);
    worker.report(120, 100);
    assert_eq!(progress.percent(), Some(100.0));
    worker.indeterminate();
    assert_eq!(progress.percent(), None);
    worker.report(0, 100);
    assert_eq!(progress.percent(), Some(0.0));
    worker.report(1, 0);
    assert_eq!(progress.percent(), None);
}
