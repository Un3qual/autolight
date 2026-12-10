//! Pure follow-up and retention decisions. Native effects reevaluate these facts
//! between queue/scan operations so earlier work can invalidate later inputs.
use super::invalidation::AuditionInvalidation;
use crate::{
    layers::{LayerId, LayerKind, SignalType},
    processing::inputs::Queries,
};

#[derive(Clone, Copy)]
pub enum Change {
    Requested,
    Completed { published: bool, queued: bool },
    AudioPublished,
}
pub enum CompletionRefresh {
    Queue,
    Cached,
}
pub enum DependentWork<'a> {
    Eq(&'a autolight_audio::eq::settings::EqSettings),
    Cached,
}
impl Change {
    pub fn invalidates_signals(self, kind: LayerKind) -> bool {
        matches!(self, Self::Requested)
            && (kind.output_type() == SignalType::Curve || kind.is_event_processor())
    }
    pub fn completion_refresh(self, kind: LayerKind) -> Option<CompletionRefresh> {
        match self {
            Self::Completed { queued: true, .. } => Some(CompletionRefresh::Queue),
            Self::Completed { .. }
                if matches!(
                    kind,
                    LayerKind::Energy
                        | LayerKind::Sections
                        | LayerKind::Density
                        | LayerKind::FrequencyBalance
                ) =>
            {
                Some(CompletionRefresh::Cached)
            }
            _ => None,
        }
    }
}
impl<'a> Queries<'a> {
    pub fn completed_dependents_ready(
        &self,
        id: LayerId,
        change: Change,
        processing: bool,
    ) -> bool {
        let Change::Completed { published, queued } = change else {
            return false;
        };
        let retained_curve = matches!(id.kind(), LayerKind::Energy | LayerKind::OnsetStrength)
            && self
                .layers
                .curve_result(&id)
                .is_some_and(|s| s.output.is_some());
        !processing && (retained_curve || queued || published)
    }
    /// HPSS normally falls back, except when replacing its heard live-EQ/filtered
    /// branch would unnecessarily interrupt the retained listening chain.
    pub fn audio_publication_policy(
        &self,
        id: LayerId,
        live_eq: bool,
        heard: Option<LayerId>,
    ) -> AuditionInvalidation {
        let retain = !matches!(id.kind(), LayerKind::Harmonic | LayerKind::Percussive)
            || (live_eq
                || self
                    .applied_input(id)
                    .is_some_and(|p| p.lineage.iter().any(|s| s.filter.is_some())))
                && heard.is_some_and(|heard| self.layers.subtree_ids(id).contains(&heard));
        if retain {
            AuditionInvalidation::RetainApplied
        } else {
            AuditionInvalidation::Fallback
        }
    }
    /// Borrow settings only for stale supported recipes. Explicit Analyze remains
    /// a different policy; automatic completion never restarts unrelated processors.
    pub fn dependent_work(&self, id: LayerId) -> Option<DependentWork<'a>> {
        if self
            .layers
            .record(id)
            .is_some_and(|r| r.computation.reusable(self, id))
        {
            return None;
        }
        if id.kind() == LayerKind::FrequencyFilter {
            self.layers.eq(id).map(DependentWork::Eq)
        } else if id.is_event_processor() || id.kind() == LayerKind::Density {
            Some(DependentWork::Cached)
        } else {
            None
        }
    }
    pub fn grid_dependents(&self) -> impl Iterator<Item = LayerId> + use<'a> {
        let queries = *self;
        self.layers
            .records()
            .iter()
            .filter(move |r| {
                queries.grid_input(r.id).is_some()
                    && (r.id.kind() == LayerKind::BeatFilter || r.computation.data.has_output())
            })
            .map(|r| r.id)
    }
}
