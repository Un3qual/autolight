//! Shared inference with independent, asynchronously waiting consumers.
use super::{Model, RequestKind, StemSet, Trace, telemetry};
use autolight_audio::{job_progress::JobProgress, source::WaveformSource};
use futures::{
    FutureExt,
    channel::oneshot,
    future::{Either, Shared, select},
};
use std::{
    ops::Deref,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

type Output = Result<Arc<StemSet>, String>;
#[derive(Default)]
pub struct Operations(Vec<Weak<Operation>>);
struct Operation {
    source: Weak<WaveformSource>,
    model: Model,
    result: Shared<oneshot::Receiver<Output>>,
    consumers: Mutex<Consumers>,
    progress: JobProgress,
}
#[derive(Default)]
struct Consumers {
    tokens: Vec<Weak<AtomicBool>>,
    cancelling: bool,
}
#[doc = include_str!("../tests/stem_separation/admission_api.md")]
pub struct OperationRequest {
    operation: Arc<Operation>,
    kind: RequestKind,
    work: Option<Work>,
    cancel: Arc<AtomicBool>,
}
/// The single worker ticket issued to a computed request. Dropping it fails the operation.
pub struct Work {
    operation: Arc<Operation>,
    complete: Option<oneshot::Sender<Output>>,
}
/// Keeps a successful operation reusable for as long as a result/history entry needs it.
#[derive(Clone)]
pub struct CompletedOperation(Arc<Operation>);
impl Deref for CompletedOperation {
    type Target = Arc<StemSet>;
    fn deref(&self) -> &Self::Target {
        match self.0.result.peek() {
            Some(Ok(Ok(set))) => set,
            _ => unreachable!("completed operation has a successful result"),
        }
    }
}
impl Operations {
    /// Admits a consumer by immutable source identity and model; performs no I/O.
    /// Only a computed admission owns work. Retain a successful completed handle
    /// while it should remain reusable; the registry itself keeps only weak references.
    pub fn request(
        &mut self,
        source: &Arc<WaveformSource>,
        model: Model,
        cancel: Arc<AtomicBool>,
    ) -> Result<OperationRequest, String> {
        check_cancel(&cancel)?;
        self.0.retain(|operation| operation.strong_count() > 0);
        for operation in self
            .0
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|o| o.model == model && o.source.ptr_eq(&Arc::downgrade(source)))
        {
            let mut consumers = operation
                .consumers
                .lock()
                .map_err(|_| "Stem request state unavailable")?;
            if consumers.cancelling {
                continue;
            }
            let kind = if matches!(operation.result.peek(), Some(Ok(Ok(_)))) {
                RequestKind::Cached
            } else {
                RequestKind::Shared
            };
            if kind == RequestKind::Shared {
                consumers.tokens.retain(|token| token.strong_count() > 0);
                consumers.tokens.push(Arc::downgrade(&cancel));
            }
            drop(consumers);
            return Ok(OperationRequest {
                operation,
                kind,
                work: None,
                cancel,
            });
        }
        let (complete, result) = oneshot::channel();
        let operation = Arc::new(Operation {
            source: Arc::downgrade(source),
            model,
            result: result.shared(),
            consumers: Mutex::new(Consumers {
                tokens: vec![Arc::downgrade(&cancel)],
                cancelling: false,
            }),
            progress: JobProgress::default(),
        });
        self.0.push(Arc::downgrade(&operation));
        Ok(OperationRequest {
            work: Some(Work {
                operation: operation.clone(),
                complete: Some(complete),
            }),
            operation,
            kind: RequestKind::Computed,
            cancel,
        })
    }
}
fn check_cancel(token: &AtomicBool) -> Result<(), String> {
    if token.load(Ordering::Relaxed) {
        Err("Stem separation cancelled".into())
    } else {
        Ok(())
    }
}
impl Operation {
    fn checkpoint(&self) -> Result<(), String> {
        let mut consumers = self
            .consumers
            .lock()
            .map_err(|_| "Stem request state unavailable")?;
        consumers.cancelling |= consumers.tokens.iter().all(|token| {
            token
                .upgrade()
                .is_none_or(|token| token.load(Ordering::Relaxed))
        });
        if consumers.cancelling {
            Err("Stem separation cancelled".into())
        } else {
            Ok(())
        }
    }
}
impl Work {
    /// Executes once on the calling thread, containing panics and notifying waiters.
    /// Dispatch this ticket on the application's physical worker; it is not a scheduler.
    pub fn run(
        mut self,
        work: impl FnOnce(&dyn Fn() -> Result<(), String>, &JobProgress) -> Output,
    ) {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.operation.checkpoint()?;
            let output = work(&|| self.operation.checkpoint(), &self.operation.progress)?;
            self.operation.checkpoint()?;
            Ok(output)
        }))
        .unwrap_or_else(|_| Err("Stem separation worker failed".into()));
        if result.is_err() {
            self.operation
                .consumers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .cancelling = true;
        }
        if let Some(complete) = self.complete.take() {
            let _ = complete.send(result);
        }
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        if let Some(complete) = self.complete.take() {
            self.operation
                .consumers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .cancelling = true;
            let _ = complete.send(Err("Stem separation worker failed".into()));
        }
    }
}
impl OperationRequest {
    /// Classification at admission; completion and taking work do not change it.
    pub fn kind(&self) -> RequestKind {
        self.kind
    }
    /// Borrows the physical operation's progress. Clone the handle to follow it independently.
    pub fn progress(&self) -> &JobProgress {
        &self.operation.progress
    }
    /// Takes the unique worker ticket once. Shared/cached requests never have one.
    pub fn take_work(&mut self) -> Option<Work> {
        self.work.take()
    }
    /// Reuses an operation admitted as successfully cached. Retains its reuse/history lifetime.
    pub fn cached(&self) -> Option<CompletedOperation> {
        (self.kind == RequestKind::Cached).then(|| CompletedOperation(self.operation.clone()))
    }
    /// Awaits this consumer's completion or cancellation notification.
    /// Keep the notification sender alive while waiting; set the consumer's
    /// cancellation token as well when cancelling physical participation.
    pub async fn result(
        self,
        cancelled: oneshot::Receiver<()>,
        trace: Option<&Trace>,
    ) -> Result<CompletedOperation, String> {
        check_cancel(&self.cancel)?;
        if self.work.is_some() {
            // Waiting would retain the only sender inside this future. Dropping
            // the ticket on return also releases any shared subscribers.
            return Err("Take and dispatch stem separation work before awaiting its result".into());
        }
        if self.kind != RequestKind::Computed
            && let Some(trace) = trace
        {
            trace.request(self.kind);
        }
        let _wait = (self.kind == RequestKind::Shared)
            .then(|| trace.map(|t| t.stage(telemetry::SHARED)))
            .flatten();
        let result = match select(self.operation.result.clone(), cancelled).await {
            Either::Left((result, _)) => {
                result.map_err(|_| "Stem separation worker failed".to_owned())?
            }
            Either::Right(_) => return Err("Stem separation cancelled".into()),
        }?;
        check_cancel(&self.cancel)?;
        drop(_wait);
        if let Some(trace) = trace {
            trace.runtime(result.runtime);
            trace.finish();
        }
        Ok(CompletedOperation(self.operation))
    }
}
#[cfg(test)]
#[path = "../tests/stem_separation/operations.rs"]
mod tests;
