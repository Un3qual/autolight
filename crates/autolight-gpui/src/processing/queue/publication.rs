use super::Output;
use crate::{
    app::workspace::Workspace,
    layers::LayerId,
    processing::jobs::{Completion, Output as Published},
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
                result.map(|o| Published::Events(o.analysis)),
                latest,
            );
            // Only a successfully published result may replace complete preparation.
            if published == crate::processing::jobs::Outcome::Published {
                view.jobs.retain_preparation(id, prepared);
            }
            published
        }
        Output::Curve(result) => {
            finish_job(view, id, completion, result.map(Published::Curve), latest)
        }
        Output::Audio(result) => view.complete_audio(completion, result, None, cx),
        Output::Sections(result) => finish_job(
            view,
            id,
            completion,
            result.map(Published::Sections),
            latest,
        ),
    }
}
fn finish_job(
    view: &mut Workspace,
    id: LayerId,
    completion: Completion<'_>,
    result: Result<Published, String>,
    latest: bool,
) -> crate::processing::jobs::Outcome {
    let published = view.complete_analysis(completion, result);
    if published != crate::processing::jobs::Outcome::Discarded
        && !latest
        && let Some(job) = view.job_mut(id)
    {
        job.message = None;
    }
    published
}
