//! Per-layer beat inference, completed-result reuse and consumer timing offsets.
pub(crate) mod editing;
mod state;
pub use state::AnalysisState;

use crate::{app::workspace::Workspace, layers::LayerId};
use autolight_audio::source::WaveformSource;
use gpui_kit::{Context, Window};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub use crate::document::results::beats::BeatAnalysis;
pub fn analyze(
    source: &WaveformSource,
    cancel: &AtomicBool,
    progress: &crate::processing::job_progress::JobProgress,
) -> Result<BeatAnalysis, String> {
    autolight_models::beat_detection::analyze(source, cancel, progress).map(BeatAnalysis::from)
}
impl Workspace {
    pub(crate) fn reusable_beat_analysis(
        &self,
        input: &crate::processing::inputs::audio::InputSnapshot,
    ) -> Option<Arc<BeatAnalysis>> {
        self.layers.analysis_results().find_map(|(_, state)| {
            state
                .unshifted_output()
                .filter(|o| {
                    o.audio_input
                        .as_ref()
                        .is_some_and(|p| p.key == input.audio.key)
                })
                .cloned()
        })
    }

    pub(crate) fn analyze_beats_for(
        &mut self,
        layer: LayerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let captured = match self.analysis_source(layer) {
            Ok(input) => input,
            Err(error) => {
                if let Some(state) = self.job_mut(layer) {
                    state.message = Some(error);
                }
                cx.notify();
                return;
            }
        };
        let reusable = self.reusable_beat_analysis(&captured);
        let source = captured.audio.source.clone();
        let input = captured.provenance();
        let Some(cancel) = self.begin_job_for_input(layer, &captured) else {
            return;
        };
        self.layers.analysis_result_mut(&layer).unwrap().estimate = None;
        let token = cancel.clone();
        let progress = self.begin_progress(layer, false, cx);
        let diagnostic = self.diagnostic_span(
            layer,
            "Beat analysis",
            if reusable.is_some() { "Cached" } else { "Full" },
            || "Beat This! full".to_owned(),
            Some(source.duration_seconds()),
        );
        let mut run = crate::processing::jobs::Run::new(layer, token.clone(), diagnostic);
        run.window = Some(window.window_handle());
        self.run_processing(
            run,
            move || {
                let mut output = if cancel.load(Ordering::Relaxed) {
                    return Err("Analysis cancelled.".into());
                } else if let Some(output) = reusable {
                    // Reuse raw detector output; offsets and provenance belong to the consumer.
                    source.open_pcm()?;
                    progress.indeterminate();
                    (*output).clone()
                } else {
                    analyze(&source, &cancel, &progress)?
                };
                output.audio_input = Some(input);
                Ok(output)
            },
            move |view, result, elapsed, window, cx| {
                let Some(window) = window else {
                    return crate::diagnostics::capture::Outcome::Discarded;
                };
                let Some(completion) = view.check_completion(layer, &captured, &token) else {
                    return crate::processing::jobs::Outcome::Discarded;
                };

                if view.perf.borrow().enabled {
                    eprintln!(
                        "BEAT_ANALYSIS elapsed_ms={:.3} cancelled={} result={:?}",
                        elapsed.as_secs_f64() * 1000.0,
                        token.load(Ordering::Relaxed),
                        result.as_ref().map(|o| (
                            o.beats.len(),
                            o.downbeats.len(),
                            o.grid
                                .as_ref()
                                .map(|fit| { (fit.grid, fit.bar_aligned, fit.error_ms) })
                        ))
                    );
                }
                let outcome = view.complete_analysis(
                    completion,
                    result.map(crate::processing::jobs::Output::Beats),
                );
                if outcome == crate::processing::jobs::Outcome::Discarded {
                    return outcome;
                }
                view.accept_beat_analysis(
                    layer,
                    outcome == crate::processing::jobs::Outcome::Published,
                    window,
                    cx,
                );

                outcome
            },
            cx,
        );
        cx.notify();
    }
    pub(crate) fn accept_beat_analysis(
        &mut self,
        layer: LayerId,
        published: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if published {
            let duration = self
                .sources
                .original_source()
                .map_or(0.0, |s| s.duration_seconds());
            if let Some(state) = self.layers.analysis_result_mut(&layer) {
                state.accept_output(duration);
                self.jobs.get_mut(&layer).unwrap().message = state
                    .output
                    .as_ref()
                    .and_then(|o| o.grid.as_ref().err())
                    .map(|e| format!("Events ready. Grid: {e}"));
            }
            if self
                .layers
                .analysis_result(&layer)
                .is_some_and(|s| s.estimate.is_some())
            {
                self.apply_detected_grid(layer, window, cx);
            }
        }
        self.discard_stale_event_selection();
        cx.notify();
    }
}
