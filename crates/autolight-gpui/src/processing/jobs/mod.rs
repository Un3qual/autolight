pub(crate) use autolight_app::processing::jobs::state;
mod worker;
use crate::{app::workspace::Workspace, layers::LayerId, processing::inputs::audio::InputSnapshot};
pub(crate) use autolight_app::processing::jobs::{Disposition, Job, Jobs, Outcome};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
pub(crate) use worker::Run;

pub(crate) use crate::document::results::Completed;
impl Workspace {
    pub(crate) fn job(&self, id: LayerId) -> Option<&Job> {
        self.jobs.get(&id)
    }
    pub(crate) fn job_mut(&mut self, id: LayerId) -> Option<&mut Job> {
        self.jobs.get_mut(&id)
    }
}
/// Ownership and input currentness checked within the synchronous completion callback.
pub(crate) struct Completion<'a> {
    id: LayerId,
    input: &'a InputSnapshot,
    token: &'a Arc<AtomicBool>,
    pub(crate) inputs_current: bool,
}
impl Workspace {
    pub(crate) fn check_completion<'a>(
        &self,
        id: LayerId,
        input: &'a InputSnapshot,
        token: &'a Arc<AtomicBool>,
    ) -> Option<Completion<'a>> {
        if !self.job(id).is_some_and(|job| job.owns(token)) {
            return None;
        }
        let inputs_current = self.job_inputs_current(id);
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

    /// Commit an owned worker result into the document's immutable node.
    pub(crate) fn publish_result<T>(
        &mut self,
        id: LayerId,
        token: &Arc<AtomicBool>,
        result: Result<T, String>,
        completed: impl Fn(&mut crate::document::layers::Layers, LayerId) -> Option<&mut Completed<T>>,
    ) -> Outcome {
        let outcome = self
            .jobs
            .publish(&mut self.layers, id, token, result, completed);
        if outcome == Outcome::Published {
            self.history.changed();
        }
        outcome
    }
    pub(crate) fn complete_analysis<T>(
        &mut self,
        completion: Completion<'_>,
        result: Result<T, String>,
        completed: impl Fn(&mut crate::document::layers::Layers, LayerId) -> Option<&mut Completed<T>>,
    ) -> Outcome {
        let Completion {
            id, input, token, ..
        } = completion;
        let result = result.and_then(|output| {
            if !token.load(Ordering::Relaxed) {
                self.validate_audio_input(&input.audio)?;
            }
            Ok(output)
        });
        self.publish_result(id, token, result, completed)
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
        let Completion {
            id, input, token, ..
        } = completion;
        let result = if token.load(Ordering::Relaxed) {
            Err("Audio processing cancelled".into())
        } else {
            result.and_then(|(source, metadata)| {
                self.validate_audio_input(&input.audio)?;
                self.sources.publish(id, input, source, metadata)
            })
        };
        let outcome =
            self.jobs
                .publish_with(&mut self.layers, id, token, result, |layers, id, output| {
                    let Some(node) = layers.computation_mut(id) else {
                        return false;
                    };
                    if let crate::document::results::ResultData::Audio(audio) = &mut node.data {
                        audio.completed.output = Some(output);
                        audio.completed.run += 1;
                        audio.set = set;
                        true
                    } else {
                        false
                    }
                });
        if outcome == Outcome::Published {
            self.history.changed();
            self.reconcile_processing(id, crate::processing::graph::Change::AudioPublished, cx);
        }
        cx.notify();
        outcome
    }
}
