pub(crate) use autolight_app::processing::jobs::state;
mod worker;
use crate::{app::workspace::Workspace, layers::LayerId, processing::inputs::audio::InputSnapshot};
pub(crate) use autolight_app::processing::jobs::{Completion, Output};
pub(crate) use autolight_app::processing::jobs::{Disposition, Job, Jobs, Outcome};
use std::sync::{Arc, atomic::AtomicBool};
pub(crate) use worker::Run;

#[cfg(test)]
pub(crate) use crate::document::results::Completed;
impl Workspace {
    pub(crate) fn job(&self, id: LayerId) -> Option<&Job> {
        self.jobs.get(&id)
    }
    pub(crate) fn job_mut(&mut self, id: LayerId) -> Option<&mut Job> {
        self.jobs.get_mut(&id)
    }
}
impl Workspace {
    pub(crate) fn check_completion<'a>(
        &self,
        id: LayerId,
        input: &'a InputSnapshot,
        token: &'a Arc<AtomicBool>,
    ) -> Option<Completion<'a>> {
        #[cfg(test)]
        {
            self.perf.borrow_mut().completion_input_checks += 1;
        }
        self.input_queries()
            .check_completion(id, input, token, self.import.revision)
    }

    #[cfg(test)]
    pub(crate) fn publish_result<T>(
        &mut self,
        id: LayerId,
        token: &Arc<AtomicBool>,
        result: Result<T, String>,
        completed: impl Fn(&mut crate::document::layers::Layers, LayerId) -> Option<&mut Completed<T>>,
    ) -> Outcome {
        let outcome = self
            .jobs
            .publish_fixture(&mut self.layers, id, token, result, completed);
        if outcome == Outcome::Published {
            self.history.changed();
        }
        outcome
    }
    pub(crate) fn complete_analysis(
        &mut self,
        completion: Completion<'_>,
        result: Result<Output, String>,
    ) -> Outcome {
        let result = result.and_then(|output| {
            if !completion.cancelled() {
                self.validate_audio_input(&completion.input().audio)?;
            }
            Ok(output)
        });
        let outcome = self.jobs.publish(&mut self.layers, completion, result);
        if outcome == Outcome::Published {
            self.history.changed();
        }
        outcome
    }
}

#[cfg(test)]
#[path = "../../tests/processing/jobs.rs"]
mod tests;

impl Workspace {
    /// Publish every audio processor through the same ownership and source checks.
    pub(crate) fn complete_audio(
        &mut self,
        completion: Completion<'_>,
        result: Result<
            (
                Arc<autolight_audio::source::WaveformSource>,
                crate::processing::inputs::audio::ProcessingMetadata,
            ),
            String,
        >,
        set: Option<crate::processing::stem_separation::CompletedOperation>,
        cx: &mut gpui_kit::Context<Self>,
    ) -> Outcome {
        let id = completion.id();
        let input = completion.input();
        let result = if completion.cancelled() {
            Err("Audio processing cancelled".into())
        } else {
            result.and_then(|(source, metadata)| {
                self.validate_audio_input(&input.audio)?;
                self.sources.publish(id, input, source, metadata)
            })
        };
        let outcome = self.jobs.publish(
            &mut self.layers,
            completion,
            result.map(|o| Output::Audio(o, set)),
        );
        if outcome == Outcome::Published {
            self.history.changed();
            self.reconcile_processing(id, crate::processing::graph::Change::AudioPublished, cx);
        }
        cx.notify();
        outcome
    }
}
