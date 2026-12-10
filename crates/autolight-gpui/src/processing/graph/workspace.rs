//! Native scheduling and post-mutation application effects, in their required order.
use super::{
    invalidation::{AuditionInvalidation, Invalidation},
    reconcile::{Change, CompletionRefresh, DependentWork},
};
use crate::{app::workspace::Workspace, layers::LayerId, processing::inputs::audio::AudioInput};
use gpui_kit::Context;
impl Workspace {
    pub(crate) fn direct_dependents(&self, parent: LayerId) -> impl Iterator<Item = LayerId> + '_ {
        self.input_queries().direct_dependents(parent)
    }
    pub(crate) fn invalidate_region_dependents(
        &mut self,
        changed: &[LayerId],
        cx: &mut Context<Self>,
    ) {
        let roots = self.region_dependent_roots(changed);
        self.invalidate_inputs(&[], &roots, true, AuditionInvalidation::Fallback, cx);
    }
    pub(crate) fn region_dependent_roots(&self, changed: &[LayerId]) -> Vec<LayerId> {
        self.input_queries().region_dependent_roots(changed)
    }
    /// Apply primary audio policy and transitive signal effects in one ordered pass.
    pub(crate) fn invalidate_inputs(
        &mut self,
        primary: &[LayerId],
        roots: &[LayerId],
        include_roots: bool,
        policy: AuditionInvalidation,
        cx: &mut Context<Self>,
    ) {
        if primary.is_empty() && roots.is_empty() {
            self.discard_stale_event_selection();
            return;
        }
        let invalidation =
            Invalidation::new(&self.input_queries(), primary, roots, include_roots, policy);
        let effects = invalidation.apply(
            &mut self.layers,
            &mut self.jobs,
            self.event_drag.as_ref().map(|drag| drag.layer),
            self.audition,
        );
        for span in effects.cancelled {
            self.finish_diagnostic(Some(span), crate::processing::jobs::Outcome::Cancelled);
        }
        if effects.cancel_event_drag {
            self.cancel_event_drag();
        }
        self.discard_stale_event_selection();
        if effects.listen_to_original {
            self.listen_to(AudioInput::Original, cx);
        }
        self.history_changed(cx);
    }
}

impl Workspace {
    pub(crate) fn reconcile_processing(
        &mut self,
        id: LayerId,
        change: Change,
        cx: &mut Context<Self>,
    ) {
        if self.layers.record(id).is_none() {
            return;
        }
        let kind = id.kind();
        match change {
            Change::Requested => {
                if change.invalidates_signals(kind) {
                    self.invalidate_inputs(&[], &[id], false, AuditionInvalidation::Fallback, cx);
                }
            }
            Change::Completed { published, .. } => {
                match change.completion_refresh(kind) {
                    Some(CompletionRefresh::Queue) => {
                        self.start_queued(id, cx);
                        if kind.is_audio() {
                            return;
                        }
                    }
                    Some(CompletionRefresh::Cached) => {
                        self.refresh_live_after_scan(id, published, cx)
                    }
                    None => {}
                }
                // Queue/scan effects above can change readiness. Evaluate against
                // the new facts, never against a precomputed list of actions.
                if self.input_queries().completed_dependents_ready(
                    id,
                    change,
                    self.layer_processing(id),
                ) {
                    self.reconcile_dependents(id, cx);
                }
                self.discard_stale_event_selection();
            }
            Change::AudioPublished => {
                let policy = self.input_queries().audio_publication_policy(
                    id,
                    self.live_eq.is_some(),
                    self.audition_layer,
                );
                self.invalidate_branch_with_policy(id, false, policy, cx);
                self.reconcile_dependents(id, cx);
                if self.audition == AudioInput::Layer(id) {
                    self.listen_to(self.audition, cx);
                }
            }
        }
    }
    /// Only stale dependent recipes need work; explicit Analyze actions still force a run.
    pub(crate) fn reconcile_dependents(&mut self, parent: LayerId, cx: &mut Context<Self>) {
        let ids: Vec<_> = self.direct_dependents(parent).collect();
        for id in ids {
            // Each earlier submission may invalidate later inputs. Borrow the
            // current eligibility here, rather than freezing all decisions up front.
            match self.input_queries().dependent_work(id) {
                Some(DependentWork::Eq(settings)) => {
                    let settings = settings.clone();
                    let _ = self.request_frequency_filter(id, settings, true, cx);
                }
                Some(DependentWork::Cached) => {
                    let _ = self.queue_live_update(id, true, cx);
                }
                None => {}
            }
        }
    }
}

impl Workspace {
    pub(crate) fn reconcile_grid(&mut self, flush: bool, cx: &mut Context<Self>) {
        #[cfg(test)]
        {
            self.perf.borrow_mut().grid_refreshes += 1;
        }
        let ids: Vec<_> = self.input_queries().grid_dependents().collect();
        for id in ids {
            let _ = self.queue_live_update(id, flush, cx);
        }
    }
}
