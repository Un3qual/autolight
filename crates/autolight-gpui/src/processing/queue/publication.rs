use super::Output;
use crate::{
    app::workspace::Workspace,
    layers::LayerId,
    processing::jobs::{Completed, Completion},
};
pub(super) fn finish(
    output: Output,
    view: &mut Workspace,
    id: LayerId,
    completion: Completion<'_>,
    latest: bool,
    cx: &mut gpui_kit::Context<Workspace>,
) -> crate::processing::jobs::Outcome {
    match output {
        Output::CurveEvents(result) => {
            let prepared = result.as_ref().ok().and_then(|o| o.preparation.clone());
            let published = finish_job(
                view,
                id,
                completion,
                result.map(|o| o.analysis),
                latest,
                |v, id| v.events_result_mut(&id),
            );
            // Only a successfully published result may replace complete preparation.
            if published == crate::processing::jobs::Outcome::Published {
                view.jobs.retain_preparation(id, prepared);
            }
            published
        }
        Output::Curve(result) => finish_job(view, id, completion, result, latest, |v, id| {
            v.curve_result_mut(&id)
        }),
        Output::Audio(result) => view.complete_audio(completion, result, None, cx),
        Output::Sections(result) => finish_job(view, id, completion, result, latest, |v, id| {
            v.sections_result_mut(&id)
        }),
    }
}
fn finish_job<T>(
    view: &mut Workspace,
    id: LayerId,
    completion: Completion<'_>,
    result: Result<T, String>,
    latest: bool,
    completed: impl Fn(&mut crate::document::layers::Layers, LayerId) -> Option<&mut Completed<T>>,
) -> crate::processing::jobs::Outcome {
    let published = view.complete_analysis(completion, result, completed);
    if published != crate::processing::jobs::Outcome::Discarded
        && !latest
        && let Some(job) = view.job_mut(id)
    {
        job.message = None;
    }
    published
}
