//! The owning thread checks a lease and consumes it in the same completion callback.
use super::{Jobs, Outcome};
use crate::{
    document::{
        layers::{LayerId, Layers},
        provenance::audio::{AudioInput, InputSnapshot, SourceSnapshot},
        results::{
            ResultData,
            beats::BeatAnalysis,
            curves::CurveAnalysis,
            events::{EventAnalysis, EventSource},
            sections::SectionAnalysis,
        },
    },
    processing::inputs::Queries,
};
use autolight_models::stem_separation::CompletedOperation;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Checked within a synchronous callback. Never retain across edits or await points.
pub struct Completion<'a> {
    id: LayerId,
    input: &'a InputSnapshot,
    token: &'a Arc<AtomicBool>,
    inputs_current: bool,
}
impl Completion<'_> {
    pub fn id(&self) -> LayerId {
        self.id
    }
    pub fn input(&self) -> &InputSnapshot {
        self.input
    }
    pub fn inputs_current(&self) -> bool {
        self.inputs_current
    }
    pub fn cancelled(&self) -> bool {
        self.token.load(Ordering::Relaxed)
    }
}
impl Queries<'_> {
    /// Foreign callbacks cannot release a lease. An obsolete owner still needs
    /// to finish its lease, so mark it cancelled and let publication drain it.
    pub fn check_completion<'a>(
        &self,
        id: LayerId,
        input: &'a InputSnapshot,
        token: &'a Arc<AtomicBool>,
        import_revision: u64,
    ) -> Option<Completion<'a>> {
        let job = self.jobs.get(&id).filter(|job| job.owns(token))?;
        let inputs_current = job.origin().is_some_and(|origin| {
            origin.binding == input.binding && origin.audio == input.audio.key
        }) && self.job_inputs_current(id, import_revision);
        if !inputs_current {
            token.store(true, Ordering::Relaxed);
        }
        Some(Completion {
            id,
            input,
            token,
            inputs_current,
        })
    }
}

/// A worker supplies data. The document chooses the compatible destination.
pub enum Output {
    Beats(BeatAnalysis),
    Curve(CurveAnalysis),
    Events(EventAnalysis),
    Sections(SectionAnalysis),
    Audio(Arc<SourceSnapshot>, Option<CompletedOperation>),
}
impl Output {
    fn install(self, layers: &mut Layers, id: LayerId) -> bool {
        match self {
            Self::Curve(output) => {
                output.matches_layer(id.kind())
                    && layers
                        .curve_result_mut(&id)
                        .is_some_and(|s| s.publish(Some(output)))
            }
            Self::Beats(output) => layers
                .analysis_result_mut(&id)
                .is_some_and(|s| s.completed.publish(Some(output))),
            Self::Sections(output) => layers
                .sections_result_mut(&id)
                .is_some_and(|s| s.publish(Some(output))),
            Self::Events(output) => {
                let kind = id.kind();
                let compatible = match &output.source {
                    EventSource::Curve { .. } => kind.is_curve_event(),
                    EventSource::Events { .. } => kind == crate::layers::LayerKind::BeatFilter,
                    EventSource::RegionFiltered { .. } => {
                        kind == crate::layers::LayerKind::RegionFilter
                    }
                };
                compatible
                    && layers
                        .binding(id)
                        .is_some_and(|b| kind.accepts_detector(b, output.settings.kind()))
                    && layers
                        .events_result_mut(&id)
                        .is_some_and(|s| s.publish(Some(output)))
            }
            Self::Audio(output, set) => {
                if output.key.provider != AudioInput::Layer(id) {
                    return false;
                }
                let Some(ResultData::Audio(audio)) =
                    layers.computation_mut(id).map(|n| &mut n.data)
                else {
                    return false;
                };
                audio.completed.output = Some(output);
                audio.completed.run += 1;
                audio.set = set;
                true
            }
        }
    }
}
impl Jobs {
    /// Consume a checked callback once. Failure leaves the retained output intact.
    pub fn publish(
        &mut self,
        layers: &mut Layers,
        completion: Completion<'_>,
        result: Result<Output, String>,
    ) -> Outcome {
        self.publish_with(
            layers,
            completion.id,
            completion.token,
            result,
            |layers, id, output| output.install(layers, id),
        )
    }
}
