use super::*;

#[test]
fn stem_trace_records_bounded_stages_wait_runtime_and_real_chunks() {
    let trace = Trace::default();
    trace.request(RequestKind::Computed);
    Trace::measure(Some(&trace), QUEUE, || {
        assert_eq!(trace.snapshot().phase, QUEUE);
    });
    Trace::measure(Some(&trace), "Chunks", || {
        trace.runtime("fixture");
        trace.chunks(2, 3);
    });
    trace.finish();
    let r = trace.snapshot();
    assert_eq!(r.request, RequestKind::Computed);
    assert_eq!(r.runtime, Some("fixture"));
    assert_eq!((r.chunks_done, r.chunks_total), (2, 3));
    assert_eq!(r.phase, "Ready");
    assert!(r.stages_ms[QUEUE] >= 0.0 && r.stages_ms["Chunks"] >= 0.0);
    assert_eq!(r.wait_ms(), r.stages_ms[QUEUE]);
    assert_eq!(Trace::measure(None, "Unused", || 42), 42);
}
