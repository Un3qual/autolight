//! Authoritative worker and latest-intent transitions on the application owning thread.
//! No executor, timer, widget or document copy lives here.
mod queue;
use super::Outcome;
use crate::diagnostics::capture::Span;
use crate::document::results::origin::Origin;
use crate::{
    document::layers::{LayerId, LayerKind},
    processing::queue::{Dispatch, Intent, Request, Slot},
};
pub use queue::{Reuse, Revision};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
#[derive(Default)]
pub struct Jobs {
    epoch: u64,
    slots: std::collections::HashMap<LayerId, crate::processing::jobs::Job>,
    #[cfg(any(test, feature = "test-support"))]
    pub gate: Option<std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>>,
}
/// Mutable worker ownership is separate from immutable document results.
#[derive(Default)]
pub struct Job {
    active: Option<Active>,
    kind: Option<crate::document::layers::LayerKind>,
    pub message: Option<String>,
    rerun: bool,
    queue: crate::processing::queue::Slot,
    #[cfg(any(test, feature = "test-support"))]
    pub gate: Option<std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>>,
    progress: Option<autolight_audio::job_progress::JobProgress>,
}
/// Captured scope and cancellation subscription retire with their worker lease.
struct Active {
    token: Arc<AtomicBool>,
    origin: Option<Arc<Origin>>,
    import_revision: u64,
    cancelled: Option<futures::channel::oneshot::Sender<()>>,
    request: Option<Arc<Request>>,
}
impl Job {
    pub fn new(id: LayerId) -> Self {
        let mut job = Self::default();
        job.kind = Some(id.kind());
        job
    }
    fn feedback(
        &self,
    ) -> (
        Option<&'static str>,
        Option<&'static str>,
        Option<&'static str>,
    ) {
        use crate::document::layers::LayerKind;
        match self.kind {
            Some(LayerKind::Beats | LayerKind::Downbeats) => (
                Some("Analyzing beats…"),
                Some("Cancelling… finishing current inference."),
                Some("Analysis cancelled."),
            ),
            Some(LayerKind::Energy) => (
                Some("Analyzing energy…"),
                Some("Cancelling energy analysis…"),
                Some("Energy analysis cancelled."),
            ),
            Some(LayerKind::OnsetStrength) => (
                Some("Analyzing onsets…"),
                Some("Cancelling onset analysis…"),
                Some("Onset analysis cancelled."),
            ),
            Some(LayerKind::Sections) => (
                Some("Analyzing sections…"),
                Some("Cancelling section analysis…"),
                Some("Section analysis cancelled."),
            ),
            Some(LayerKind::Harmonic | LayerKind::Percussive) => {
                (None, None, Some("Separation cancelled."))
            }
            Some(LayerKind::Stem) => (None, None, Some("Separation cancelled")),
            _ => (None, None, None),
        }
    }
    pub fn owns(&self, token: &Arc<AtomicBool>) -> bool {
        self.token()
            .is_some_and(|active| Arc::ptr_eq(active, token))
    }
    pub fn begin(&mut self) -> Option<Arc<AtomicBool>> {
        self.begin_with(None, 0, None)
    }
    fn begin_with(
        &mut self,
        origin: Option<Arc<Origin>>,
        import_revision: u64,
        request: Option<Arc<Request>>,
    ) -> Option<Arc<AtomicBool>> {
        if self.active.is_some() {
            return None;
        }
        let token = Arc::new(AtomicBool::new(false));
        self.active = Some(Active {
            token: token.clone(),
            origin,
            import_revision,
            cancelled: None,
            request,
        });
        self.message = self.feedback().0.map(str::to_owned);
        Some(token)
    }
    pub fn cancel(&mut self) {
        if let Some(notify) = self.active.as_mut().and_then(|run| run.cancelled.take()) {
            let _ = notify.send(());
        }
        if self.kind == Some(crate::document::layers::LayerKind::FrequencyFilter) {
            self.queue.cancel();
        }
        self.rerun = false;
        if let Some(token) = self.token() {
            token.store(true, Ordering::Relaxed);
            if let Some(message) = self.feedback().1 {
                self.message = Some(message.into());
            }
        }
    }
    pub fn finish<T>(
        &mut self,
        token: &Arc<AtomicBool>,
        result: Result<T, String>,
    ) -> Result<T, Outcome> {
        self.finish_with(token, result, |output, _| Ok(output))
    }

    fn finish_with<T, U>(
        &mut self,
        token: &Arc<AtomicBool>,
        result: Result<T, String>,
        publish: impl FnOnce(T, Option<Arc<Origin>>) -> Result<U, Outcome>,
    ) -> Result<U, Outcome> {
        let Active {
            origin, request, ..
        } = self
            .active
            .take_if(|active| Arc::ptr_eq(&active.token, token))
            .ok_or(Outcome::Discarded)?;
        let outcome = if token.load(Ordering::Relaxed) {
            if let Some(message) = self.feedback().2 {
                self.message = Some(message.into());
            }
            Err(Outcome::Cancelled)
        } else {
            match result {
                Ok(output) => {
                    self.message = None;
                    publish(output, origin)
                }
                Err(error) => {
                    self.message = Some(error);
                    Err(Outcome::Failed)
                }
            }
        };
        if request.is_some() {
            self.queue.applied_current = outcome.is_ok();
        }
        outcome
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Job {
    pub fn progress(&self) -> Option<&autolight_audio::job_progress::JobProgress> {
        self.progress.as_ref()
    }
    pub fn follow_progress(&mut self, progress: autolight_audio::job_progress::JobProgress) {
        self.progress = Some(progress);
    }
    pub fn clear_progress(&mut self) {
        self.progress = None;
    }

    pub fn token(&self) -> Option<&Arc<AtomicBool>> {
        self.active.as_ref().map(|run| &run.token)
    }
    pub fn origin(&self) -> Option<&Arc<Origin>> {
        self.active.as_ref().and_then(|run| run.origin.as_ref())
    }
    pub fn import_revision(&self) -> u64 {
        self.active.as_ref().map_or(0, |run| run.import_revision)
    }
    pub fn queue(&self) -> &Slot {
        &self.queue
    }
    pub fn queued_request(&self) -> Option<&Arc<Request>> {
        self.active.as_ref()?.request.as_ref()
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn rerun_requested(&self) -> bool {
        self.rerun
    }
    pub fn request_rerun(&mut self) {
        self.rerun = true;
    }
    pub fn take_rerun(&mut self) -> bool {
        let restart = self.rerun && self.active.is_none();
        self.rerun = false;
        restart
    }
    pub fn watch_cancellation(&mut self, notify: futures::channel::oneshot::Sender<()>) {
        if let Some(run) = &mut self.active {
            run.cancelled = Some(notify);
        }
    }
    /// The accepted set can satisfy the existing request to run again.
    pub fn continue_stem(&mut self) {
        self.rerun = false;
    }
}
impl Jobs {
    pub fn get(&self, id: &LayerId) -> Option<&Job> {
        self.slots.get(id)
    }
    pub fn get_mut(&mut self, id: &LayerId) -> Option<&mut Job> {
        self.slots.get_mut(id)
    }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&LayerId, &mut Job)> {
        self.slots.iter_mut()
    }
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Job> {
        self.slots.values_mut()
    }
    pub fn contains_key(&self, id: &LayerId) -> bool {
        self.slots.contains_key(id)
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn ensure(&mut self, id: LayerId) -> &mut Job {
        self.slots.entry(id).or_default()
    }
    pub fn install(&mut self, id: LayerId, original: Option<LayerId>) {
        let generation = if id.kind() == LayerKind::FrequencyFilter {
            original
                .and_then(|old| self.get(&old))
                .map_or(0, |j| j.queue.generation)
        } else {
            0
        };
        let mut job = Job::new(id);
        job.queue.generation = generation;
        self.slots.insert(id, job);
    }
    pub fn begin(
        &mut self,
        id: LayerId,
        origin: Arc<Origin>,
        revision: u64,
    ) -> Option<Arc<AtomicBool>> {
        self.get_mut(&id)?.begin_with(Some(origin), revision, None)
    }
    pub fn remove(&mut self, id: LayerId) -> Option<Span> {
        self.slots
            .remove(&id)
            .and_then(|s| s.queue.pending.as_ref().and_then(|r| r.diagnostic.clone()))
    }
    pub fn retire_live(&mut self) -> Vec<Span> {
        let mut cancelled = Vec::new();
        self.epoch = self.epoch.wrapping_add(1);
        for job in self.slots.values_mut() {
            if let Some(active) = &mut job.active
                && active.request.take().is_some()
            {
                // Detach the retired queue while keeping the worker occupied until reply.
                active.token.store(true, Ordering::Relaxed);
            }
            if let Some(span) = job.queue.pending.take().and_then(|r| r.diagnostic) {
                cancelled.push(span);
            }
            job.queue = Slot::default();
        }
        cancelled
    }
    /// History retires all subscriptions but preserves occupied EQ workers until drain.
    /// Document restoration/reconciliation remains the caller's separate policy.
    pub(crate) fn restore(&mut self, ids: impl Iterator<Item = LayerId>) {
        let mut previous = std::mem::take(&mut self.slots);
        for job in previous.values_mut() {
            job.cancel();
        }
        for id in ids {
            let mut job = if id.kind() == LayerKind::FrequencyFilter {
                previous.remove(&id).unwrap_or_else(|| Job::new(id))
            } else {
                Job::new(id)
            };
            job.progress = None;
            job.message = None;
            self.slots.insert(id, job);
        }
    }
}
impl Job {
    fn cancel_live_worker(&self) {
        if let Some(active) = &self.active
            && active.request.is_some()
        {
            active.token.store(true, Ordering::Relaxed);
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_generation(&mut self, value: u64) {
        self.queue.generation = value;
    }
}

#[cfg(test)]
#[path = "../../../tests/processing/job_transitions.rs"]
mod transition_tests;

impl Jobs {
    /// Finish the owned lease and install the complete typed producer before any
    /// dependent captures its weak identity. Effects/history remain in the adapter.
    pub fn publish<T>(
        &mut self,
        layers: &mut crate::document::layers::Layers,
        id: LayerId,
        token: &Arc<AtomicBool>,
        result: Result<T, String>,
        completed: impl Fn(
            &mut crate::document::layers::Layers,
            LayerId,
        ) -> Option<&mut crate::document::results::Completed<T>>,
    ) -> Outcome {
        self.publish_with(layers, id, token, result, |layers, id, output| {
            completed(layers, id).is_some_and(|slot| slot.publish(Some(output)))
        })
    }

    /// Install a typed result that already owns its output handle.
    pub fn publish_with<T>(
        &mut self,
        layers: &mut crate::document::layers::Layers,
        id: LayerId,
        token: &Arc<AtomicBool>,
        result: Result<T, String>,
        install: impl FnOnce(&mut crate::document::layers::Layers, LayerId, T) -> bool,
    ) -> Outcome {
        let Some(job) = self.get_mut(&id) else {
            return Outcome::Discarded;
        };
        match job.finish_with(token, result, |output, origin| {
            if !install(layers, id, output) {
                return Err(Outcome::Failed);
            }
            if let Some(node) = layers.computation_mut(id) {
                node.available = true;
                node.retain_origin(origin);
            }
            Ok(())
        }) {
            Ok(()) => Outcome::Published,
            Err(outcome) => outcome,
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
mod fixture_queries;
