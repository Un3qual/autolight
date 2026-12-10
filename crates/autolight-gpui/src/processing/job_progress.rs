use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
};
pub use autolight_audio::job_progress::JobProgress;
use gpui_kit::{
    Context,
    component::{button::Button, progress::ProgressCircle},
};
use std::time::Duration;
const INDICATOR_DELAY: Duration = Duration::from_millis(150);

impl Workspace {
    /// Includes pending/live layer work; cancelled-worker policies remain processor-specific.
    pub(crate) fn layer_processing(&self, layer: LayerId) -> bool {
        (layer.kind().is_audio() && self.spectrogram.borrow().pending(layer))
            || self.jobs.processing(layer)
            || (layer.kind() == LayerKind::Audio && self.import.loading)
    }

    pub fn begin_progress(
        &mut self,
        id: LayerId,
        measured: bool,
        cx: &mut Context<Self>,
    ) -> JobProgress {
        let progress = JobProgress::default();
        if measured {
            progress.report(0, 1);
        }
        self.follow_progress(id, progress.clone(), false, cx);
        progress
    }
    pub(crate) fn follow_progress(
        &mut self,
        id: LayerId,
        progress: JobProgress,
        continuing: bool,
        cx: &mut Context<Self>,
    ) {
        let visible = continuing
            && self.processing_indicators.contains(&id)
            && self.job(id).and_then(|j| j.progress()).is_some();
        if !visible {
            self.processing_indicators.remove(&id);
        }
        self.jobs.ensure(id).follow_progress(progress.clone());
        let watch = progress.clone();
        cx.spawn(async move |view, cx| {
            let mut previous = watch.percent();
            let mut interval = if visible {
                Duration::ZERO
            } else {
                INDICATOR_DELAY
            };
            loop {
                cx.background_executor().timer(interval).await;
                interval = Duration::from_millis(100);
                let active = view.update(cx, |v, cx| {
                    if !v
                        .job(id)
                        .and_then(|j| j.progress())
                        .is_some_and(|p| p.same_job(&watch))
                    {
                        return false;
                    }
                    if !v.layer_processing(id) {
                        if let Some(j) = v.job_mut(id) {
                            j.clear_progress();
                        }
                        v.processing_indicators.remove(&id);
                        return false;
                    }
                    let value = watch.percent();
                    if !v.processing_indicators.contains(&id) || value != previous {
                        v.processing_indicators.insert(id);
                        previous = value;
                        cx.notify();
                    }
                    true
                });
                if !matches!(active, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }
    pub(crate) fn sync_processing_progress(&mut self, cx: &mut Context<Self>) {
        for index in 0..self.layers.records().len() {
            let id = self.layers.records()[index].id;
            if !self.layer_processing(id) {
                if let Some(j) = self.job_mut(id) {
                    j.clear_progress();
                }
                self.processing_indicators.remove(&id);
            } else if !(self.live_running(id)
                || self.job(id).is_some_and(|j| j.progress().is_some()))
            {
                // Work without a measured progress handle still shares the indicator delay.
                self.begin_progress(id, false, cx);
            }
        }
    }
    pub(crate) fn processing_visible(&self, id: LayerId) -> bool {
        self.layer_processing(id)
            && self.processing_indicators.contains(&id)
            && self.job(id).and_then(|j| j.progress()).is_some()
    }
    pub fn progress_button(&self, id: LayerId, button: Button) -> Button {
        if !self.processing_visible(id) {
            return button;
        }
        let Some(value) = self
            .job(id)
            .and_then(|j| j.progress())
            .and_then(|p| p.percent())
        else {
            return button;
        };
        let separation = id.kind().component().is_some() || id.kind() == LayerKind::Stem;
        let label = if separation {
            format!("Separate: {value:.1}%")
        } else if id.is_event_processor() {
            format!("{} progress: {value:.1}%", id.label())
        } else {
            format!("{} scan progress: {value:.1}%", id.label())
        };
        button.accessibility_label(label).icon(
            ProgressCircle::new(format!("progress-{}", id.key()))
                .value(value)
                .accessibility_label(if separation {
                    "Separation progress"
                } else {
                    "Analysis progress"
                }),
        )
    }
}

#[cfg(test)]
#[path = "../tests/processing/loading_indicators_ui.rs"]
mod tests;
