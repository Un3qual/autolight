use super::{SectionAnalysis, analyze_profile, check_cancel, dsp::Algorithm};
use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::{Context, Window};
use std::sync::{Arc, atomic::Ordering};

impl Workspace {
    pub(crate) fn reusable_section_analysis(
        &self,
        input: &crate::processing::inputs::audio::InputSnapshot,
        settings: super::dsp::Settings,
    ) -> Option<Arc<SectionAnalysis>> {
        self.layers
            .sections_results()
            .map(|(_, s)| s)
            .filter_map(|state| state.output.as_ref())
            .filter(|o| {
                o.audio_input
                    .as_ref()
                    .is_some_and(|p| p.key == input.audio.key)
                    && (settings.algorithm != Algorithm::Sonara
                        || o.scores.profile().sonara_boundaries.is_some())
            })
            .max_by_key(|o| {
                o.scores
                    .matches(o.scores.profile(), settings)
                    .unwrap_or(false)
            })
            .cloned()
    }
    pub fn analyze_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.import.loading
            || self
                .job(self.layers.selected)
                .is_some_and(|s| s.token().is_some())
            || self.event_drag.is_some()
            || self.layers.selected.kind() != crate::layers::LayerKind::Sections
        {
            return;
        }
        let id = self.layers.selected;
        if self.layers.sections_result(&id).is_none() {
            return;
        }
        let snapshot = match self.analysis_source(id) {
            Ok(source) => source,
            Err(error) => {
                if let Some(editor) = self.numeric_controls_mut(id) {
                    editor.error = Some(error);
                }
                cx.notify();
                return;
            }
        };
        let captured = snapshot.clone();
        let input = snapshot.provenance();
        let source = snapshot.audio.source.clone();

        let settings = match self.layers.section_settings(id) {
            Ok(c) => c,
            Err(error) => {
                if let Some(e) = self.numeric_controls_mut(id) {
                    e.error = Some(error);
                }
                cx.notify();
                return;
            }
        };
        if let Some(e) = self.numeric_controls_mut(id) {
            e.error = None;
        }

        let Some(token) = self.begin_job_for_input(id, &snapshot) else {
            return;
        };
        let reusable = self.reusable_section_analysis(&snapshot, settings);
        self.focus.focus(window, cx);
        let cancel = token.clone();
        let progress = self.begin_progress(id, true, cx);
        let diagnostic = self.diagnostic_span(
            id,
            "Sections",
            if reusable.is_some() { "Cached" } else { "Full" },
            || format!("{settings:?}"),
            Some(source.duration_seconds()),
        );
        let run = crate::processing::jobs::Run::new(id, token.clone(), diagnostic);
        self.run_processing(
            run,
            move || {
                (|| {
                    check_cancel(&cancel)?;
                    let mut output = if let Some(previous) = reusable {
                        source.open_pcm()?;
                        progress.indeterminate();
                        previous.rederive(settings, &cancel)?
                    } else {
                        let profile = Arc::new(analyze_profile(
                            &source,
                            settings.algorithm == Algorithm::Sonara,
                            &cancel,
                            &progress,
                        )?);
                        SectionAnalysis::derive(profile, settings, &cancel)?
                    };
                    output.audio_input = Some(input);
                    Ok(output)
                })()
            },
            move |v, result, elapsed, _, cx| {
                let Some(completion) = v.check_completion(id, &captured, &token) else {
                    return crate::processing::jobs::Outcome::Discarded;
                };
                let summary = v.perf.borrow().enabled.then(|| {
                    result
                        .as_ref()
                        .map(|o| o.starts.len())
                        .map_err(Clone::clone)
                });
                let outcome = v.complete_analysis(
                    completion,
                    result.map(crate::processing::jobs::Output::Sections),
                );
                if outcome == crate::processing::jobs::Outcome::Discarded {
                    return outcome;
                }
                if let Some(summary) = summary {
                    eprintln!(
                        "SECTION_ANALYSIS elapsed_ms={:.3} sections={:?} cancelled={}",
                        elapsed.as_secs_f64() * 1000.0,
                        summary,
                        token.load(Ordering::Relaxed)
                    );
                }
                cx.notify();

                outcome
            },
            cx,
        );
        cx.notify();
    }
    pub fn cancel_sections(&mut self, id: LayerId, cx: &mut Context<Self>) {
        self.cancel_live_update(id);
        if let Some(state) = self.job_mut(id) {
            state.cancel();
        }
        cx.notify();
    }
}
