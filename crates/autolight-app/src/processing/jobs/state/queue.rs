//! Latest-intent queue transitions; only this owner mutates stored Slot data.
use super::*;
#[derive(Clone, Copy)]
pub struct Revision {
    pub epoch: u64,
    pub generation: u64,
}
pub struct Queued {
    pub request: Request,
    pub revision: Revision,
}
pub struct Enqueued {
    pub cancelled: Option<Span>,
    pub wakeup: Option<u64>,
}
pub enum Reuse {
    Pending,
    Active,
    CheckApplied,
    Submit,
}

impl Jobs {
    /// Cancellation frees EQ presentation immediately, but not its physical lease.
    pub fn processing(&self, id: LayerId) -> bool {
        self.live_running(id)
            || self.get(&id).is_some_and(|job| {
                if id.kind() == LayerKind::FrequencyFilter {
                    job.token().is_some_and(|t| !t.load(Ordering::Relaxed))
                } else {
                    job.token().is_some()
                }
            })
    }

    pub fn capture_intent(&mut self, id: LayerId, intent: Intent) {
        self.ensure(id).queue.intent = Some(intent);
    }
    pub(crate) fn intent_matches(&self, id: LayerId, intent: Intent) -> bool {
        self.get(&id)
            .and_then(|s| s.queue.intent)
            .is_none_or(|wanted| wanted == intent)
    }
    pub fn live_running(&self, id: LayerId) -> bool {
        id.kind() != LayerKind::FrequencyFilter
            && self
                .get(&id)
                .is_some_and(|s| s.queued_request().is_some() || s.queue.pending.is_some())
    }
    pub fn full_scan_running(&self, id: LayerId) -> bool {
        self.get(&id)
            .is_some_and(|s| s.active.is_some() && s.queued_request().is_none())
    }
    pub fn scan_finished(&mut self, id: LayerId, published: bool) {
        if published
            && let Some(job) = self.get_mut(&id)
            && job.queue.pending.is_none()
            && job.queued_request().is_none()
        {
            job.queue.applied_current = true;
        }
    }
    pub fn reuse(&mut self, id: LayerId, request: &Request, dispatch: Dispatch) -> Reuse {
        if let Some(job) = self.get_mut(&id) {
            if job
                .queue
                .pending
                .as_ref()
                .is_some_and(|p| request.equivalent(p))
            {
                if dispatch == Dispatch::Flush {
                    job.queue.ready = true;
                }
                return Reuse::Pending;
            }
            if job.queue.pending.is_none()
                && job.token().is_some_and(|t| !t.load(Ordering::Relaxed))
                && job.queued_request().is_some_and(|a| request.equivalent(a))
            {
                return Reuse::Active;
            }
            if job.queue.pending.is_some()
                || job.queued_request().is_some()
                || !job.queue.applied_current
            {
                return Reuse::Submit;
            }
        }
        Reuse::CheckApplied
    }
    pub fn enqueue(
        &mut self,
        id: LayerId,
        request: Option<Request>,
        dispatch: Dispatch,
    ) -> Enqueued {
        let epoch = self.epoch;
        let job = self.ensure(id);
        job.cancel_live_worker();
        job.queue.generation = job.queue.generation.wrapping_add(1);
        job.queue.applied_current = false;
        let cancelled = job.queue.pending.take().and_then(|r| r.diagnostic);
        job.queue.pending = request;
        job.queue.ready = dispatch == Dispatch::Flush;
        let wakeup = if dispatch != Dispatch::Flush
            && id.kind() != LayerKind::FrequencyFilter
            && !job.queue.timer
        {
            job.queue.timer = true;
            Some(epoch)
        } else {
            None
        };
        Enqueued { cancelled, wakeup }
    }
    pub fn wake(&mut self, id: LayerId, epoch: u64) -> bool {
        if self.epoch != epoch {
            return false;
        }
        let Some(job) = self.get_mut(&id) else {
            return false;
        };
        job.queue.timer = false;
        job.queue.ready = true;
        true
    }
    pub fn take_ready(&mut self, id: LayerId) -> Option<Queued> {
        let epoch = self.epoch;
        let job = self.get_mut(&id)?;
        if job.active.is_some() || !job.queue.ready {
            return None;
        }
        let request = job.queue.pending.take()?;
        Some(Queued {
            request,
            revision: Revision {
                epoch,
                generation: job.queue.generation,
            },
        })
    }
    pub fn begin_queued(
        &mut self,
        id: LayerId,
        request: Arc<Request>,
        origin: Arc<Origin>,
        revision: u64,
    ) -> Option<Arc<AtomicBool>> {
        self.get_mut(&id)?
            .begin_with(Some(origin), revision, Some(request))
    }
    pub fn queued_current(&self, id: LayerId, revision: Revision, token: &Arc<AtomicBool>) -> bool {
        self.epoch == revision.epoch
            && self.get(&id).is_some_and(|s| {
                s.queue.generation == revision.generation
                    && s.queued_request().is_some()
                    && s.owns(token)
            })
    }
    pub fn retain_preparation(
        &mut self,
        id: LayerId,
        prepared: Option<Arc<autolight_analysis::event_detection::Prepared>>,
    ) {
        if let Some(job) = self.get_mut(&id) {
            job.queue.prepared = prepared;
        }
    }
    pub fn preparation(
        &self,
        id: LayerId,
        curve: &Arc<autolight_analysis::signal_curve::SignalCurve>,
        settings: autolight_analysis::event_detection::DetectorSettings,
    ) -> Option<Arc<autolight_analysis::event_detection::Prepared>> {
        let previous = self.get(&id).and_then(|j| j.queue.prepared.as_ref());
        previous
            .filter(|p| p.matches(curve, settings))
            .or_else(|| {
                self.slots
                    .values()
                    .filter_map(|j| j.queue.prepared.as_ref())
                    .find(|p| p.matches(curve, settings))
            })
            .or(previous)
            .cloned()
    }
    pub fn cancel_live(&mut self, id: LayerId) -> Option<Span> {
        let job = self.get_mut(&id)?;
        job.cancel_live_worker();
        job.queue.generation = job.queue.generation.wrapping_add(1);
        let cancelled = job.queue.pending.take().and_then(|r| r.diagnostic);
        job.queue.applied_current = false;
        job.queue.prepared = None;
        job.queue.ready = false;
        cancelled
    }
}
