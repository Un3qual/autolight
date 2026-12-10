An admission is created by [`Operations::request`]. Its classification, operation and
unique work ticket form one decision; callers cannot replace them independently.
Use `kind()`, `progress()` and `take_work()` to inspect or dispatch it.

This device-free example dispatches one worker, lets two subscribers receive
the same completed set, and retains it for cached/history reuse. The worker
returns a prepared set here; the app's physical worker calls `separate_with`
with the same checkpoint/progress arguments instead.

```
use autolight_audio::{audio_import::load_audio, job_progress::JobProgress};
use autolight_models::stem_separation::{Model, Operations, RequestKind, StemAudio, StemSet};
use futures::{channel::oneshot, executor::block_on};
use std::sync::{Arc, atomic::AtomicBool};
# fn main() -> Result<(), String> {
# let file = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
# let mut writer = hound::WavWriter::new(file.reopen().map_err(|e| e.to_string())?, hound::WavSpec {
#     channels: 2, sample_rate: 44100, bits_per_sample: 32, sample_format: hound::SampleFormat::Float,
# }).map_err(|e| e.to_string())?;
# for _ in 0..64 { writer.write_sample(0.0_f32).map_err(|e| e.to_string())?; }
# writer.finalize().map_err(|e| e.to_string())?;
let source = Arc::new(load_audio(file.path(), &JobProgress::default())?);
let mut operations = Operations::default();
let model = Model::ScnetSmall;
let mut first = operations.request(&source, model, Arc::new(AtomicBool::new(false)))?;
let mut second = operations.request(&source, model, Arc::new(AtomicBool::new(false)))?;
assert_eq!(first.kind(), RequestKind::Computed);
assert_eq!(second.kind(), RequestKind::Shared);
assert!(first.progress().same_job(second.progress()));
let work = first.take_work().expect("computed request owns one worker ticket");
assert!(first.take_work().is_none());
assert!(second.take_work().is_none());
work.run(|checkpoint, progress| {
    checkpoint()?;
    progress.report(1, 1);
    Ok(Arc::new(StemSet::new(model, "prepared example", vec![
        StemAudio { id: "drums", source: source.clone() },
    ])))
});
// Keep each cancellation sender alive until its subscriber finishes.
let (_first_cancel, first_rx) = oneshot::channel();
let (_second_cancel, second_rx) = oneshot::channel();
let completed = block_on(first.result(first_rx, None))?;
let shared = block_on(second.result(second_rx, None))?;
assert!(Arc::ptr_eq(&completed, &shared));
let history = completed.clone();
drop((completed, shared));
let cached = operations.request(&source, model, Arc::new(AtomicBool::new(false)))?;
assert_eq!(cached.kind(), RequestKind::Cached);
assert!(Arc::ptr_eq(&cached.cached().expect("successful cached admission"), &history));
drop((cached, history));
assert_eq!(operations.request(&source, model, Arc::new(AtomicBool::new(false)))?.kind(), RequestKind::Computed);
# Ok(())
# }
```

Classification cannot be rewritten to manufacture a cached completion:

```compile_fail,E0616
use autolight_models::stem_separation::{OperationRequest, RequestKind};
fn retag(request: &mut OperationRequest) {
    request.kind = RequestKind::Cached;
}
```

The operation cannot be replaced while leaving another operation's ticket attached:

```compile_fail,E0616
use autolight_models::stem_separation::OperationRequest;
fn replace(request: &mut OperationRequest, other: &OperationRequest) {
    request.operation = other.operation.clone();
}
```

Work can only be taken through the one-time extraction method:

```compile_fail,E0616
use autolight_models::stem_separation::OperationRequest;
fn replace_ticket(request: &mut OperationRequest, other: &mut OperationRequest) {
    request.work = other.work.take();
}
```
