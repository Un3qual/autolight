//! One transient dependency classification and one ordered model/runtime mutation pass.
//! Playback, gestures, history and diagnostic observation stay in the native adapter.
use crate::{
    diagnostics::capture::Span,
    document::layers::{LayerId, LayerKind, Layers},
    processing::{
        inputs::{Queries, audio::AudioInput},
        jobs::Jobs,
    },
};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AuditionInvalidation {
    Fallback,
    RetainApplied,
}

/// Contains only the dependency sets already needed by invalidation. It is consumed
/// immediately on the owning thread; there is no retained graph or per-layer action list.
pub struct Invalidation<'a> {
    primary: HashSet<LayerId>,
    affected: HashSet<LayerId>,
    roots: &'a [LayerId],
    include_roots: bool,
    policy: AuditionInvalidation,
}
#[derive(Default)]
pub struct Effects {
    /// Pending diagnostic receipts, in the same document order as cancellation.
    /// Empty Vec does not allocate when diagnostic capture is disabled.
    pub cancelled: Vec<Span>,
    pub cancel_event_drag: bool,
    pub listen_to_original: bool,
}
impl<'a> Invalidation<'a> {
    pub fn new(
        queries: &Queries<'_>,
        primary: &[LayerId],
        roots: &'a [LayerId],
        include_roots: bool,
        policy: AuditionInvalidation,
    ) -> Self {
        let affected = queries.dependent_layers(roots);
        let primary = primary.iter().copied().collect();
        Self {
            primary,
            affected,
            roots,
            include_roots,
            policy,
        }
    }
    pub fn apply(
        self,
        layers: &mut Layers,
        jobs: &mut Jobs,
        event_drag: Option<LayerId>,
        audition: AudioInput,
    ) -> Effects {
        let mut effects = Effects::default();
        for index in 0..layers.records().len() {
            let layer = layers.records()[index].header;
            let id = layer.id;
            let branch = self.primary.contains(&id);
            let signal = self.affected.contains(&id)
                && (self.include_roots || !self.roots.contains(&id))
                && (id.is_event_processor() || id.kind().is_descriptor());
            if !branch && !signal {
                continue;
            }
            // Roots remain in affected: only their direct descendants clear feedback.
            let clear_feedback = signal && layer.parent.is_some_and(|p| self.affected.contains(&p));
            if let Some(span) = jobs.cancel_live(id) {
                effects.cancelled.push(span);
            }
            if let Some(job) = jobs.get_mut(&id) {
                job.cancel();
                if clear_feedback {
                    job.message = None;
                }
            }
            if id.kind().is_descriptor()
                && let Some(state) = layers.curve_result_mut(&id)
            {
                state.output = None;
            }
            if (signal || self.policy == AuditionInvalidation::Fallback)
                && let Some(state) = layers.events_result_mut(&id)
            {
                state.output = None;
            }
            effects.cancel_event_drag |= signal && event_drag == Some(id);
            if !branch {
                continue;
            }
            if id.kind() == LayerKind::FrequencyFilter
                && let Some(job) = jobs.get_mut(&id)
            {
                job.message = None;
                if self.policy != AuditionInvalidation::RetainApplied {
                    layers.filters_result_mut(&id).unwrap().completed.output = None;
                }
            }
            if let Some(state) = layers.analysis_result_mut(&id) {
                state.estimate = None;
            }
            layers.make_source_unavailable(id);
            effects.listen_to_original |=
                audition == AudioInput::Layer(id) && self.policy == AuditionInvalidation::Fallback;
        }
        effects
    }
}
