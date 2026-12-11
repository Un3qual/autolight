use super::Request;
use crate::{
    app::workspace::Workspace,
    document::settings::Settings,
    layers::{LayerId, LayerKind},
    processing::{
        energy_detection, graph::Change, jobs::Run, signal_descriptors::Settings as Descriptor,
    },
};
use gpui_kit::{Context, Window};
use std::sync::{Arc, atomic::Ordering};

impl Workspace {
    pub(crate) fn analyze_curve(
        &mut self,
        id: LayerId,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if id.kind() == LayerKind::Density {
            let _ = self.queue_live_update(id, true, cx);
            return;
        }
        let running = if id.kind() == LayerKind::FrequencyBalance {
            self.layer_processing(id)
        } else {
            self.job(id).is_some_and(|job| job.token().is_some())
        };
        if self.import.loading || running {
            return;
        }
        self.capture_analysis_intent(id);
        let input = match self.analysis_source(id) {
            Ok(input) => input,
            Err(error) => {
                if id.kind() == LayerKind::OnsetStrength {
                    if let Some(job) = self.job_mut(id) {
                        job.message = Some(error);
                    }
                } else if let Some(editor) = self.numeric_controls_mut(id) {
                    editor.error = Some(error);
                }
                if id.is_energy() {
                    self.reconcile_processing(id, Change::Requested, cx);
                }
                cx.notify();
                return;
            }
        };
        let recipe = match self.input_queries().computation_recipe(id) {
            Ok(recipe) => recipe,
            Err(error) => {
                if let Some(editor) = self.numeric_controls_mut(id) {
                    editor.error = Some(error);
                }
                cx.notify();
                return;
            }
        };
        let Some(token) = self.begin_job_for_input(id, &input) else {
            return;
        };
        if let Some(editor) = self.numeric_controls_mut(id) {
            editor.error = None;
        }
        if let Some(window) = window {
            self.focus.focus(window, cx);
        }
        let strength = id.kind() == LayerKind::OnsetStrength;
        let reused_curve = strength
            .then(|| self.reusable_onset_curve(&input))
            .flatten();
        let reused_features = (!strength)
            .then(|| self.reusable_energy_features(&input))
            .flatten();
        let cached = reused_curve.is_some() || reused_features.is_some();
        let progress = self.begin_progress(id, !strength || !cached, cx);
        let diagnostic = self.diagnostic_span(
            id,
            id.title(),
            if cached {
                if strength {
                    "Cached"
                } else {
                    "Cached features"
                }
            } else if id.kind() == LayerKind::FrequencyBalance {
                "Audio scan"
            } else {
                "Full"
            },
            || match recipe.settings {
                Settings::Energy(c) => c.description(),
                Settings::Descriptor(c) => c.description(),
                _ => "Spectral flux".into(),
            },
            Some(input.audio.source.duration_seconds()),
        );
        let captured = input.clone();
        let cancel = token.clone();
        self.run_processing(
            Run::new(id, token.clone(), diagnostic),
            move || {
                let request = if strength {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("Onset analysis cancelled.".into());
                    }
                    let curve = if let Some(curve) = reused_curve {
                        input.audio.source.open_pcm()?;
                        progress.indeterminate();
                        curve
                    } else {
                        Arc::new(crate::processing::onset_detection::analyze(
                            &input.audio.source,
                            &cancel,
                            &progress,
                        )?)
                    };
                    Request::Strength(curve)
                } else {
                    let features = energy_detection::load_features(
                        &input.audio.source,
                        reused_features,
                        &cancel,
                        &progress,
                    )?;
                    match recipe.settings {
                        Settings::Energy(config) => Request::Energy {
                            features,
                            config,
                            grid: recipe.grid,
                        },
                        Settings::Descriptor(Descriptor::Balance(config)) => {
                            Request::Balance { features, config }
                        }
                        _ => return Err("Incompatible audio curve settings".into()),
                    }
                };
                let output = request.derive(&input, &cancel)?;
                if id.is_energy() && cancel.load(Ordering::Relaxed) {
                    return Err("Energy analysis cancelled.".into());
                }
                Ok(output)
            },
            move |v, result, elapsed, _, cx| {
                let Some(completion) = v.check_completion(id, &captured, &token) else {
                    return crate::processing::jobs::Outcome::Discarded;
                };
                if v.perf.borrow().enabled {
                    eprintln!(
                        "CURVE_ANALYSIS layer={} elapsed_ms={:.3} samples={:?}",
                        id.key(),
                        elapsed.as_secs_f64() * 1000.0,
                        result.as_ref().map(|o| o.curve.values().len())
                    );
                }
                let outcome = v.complete_analysis(
                    completion,
                    result.map(crate::processing::jobs::Output::Curve),
                );
                if outcome == crate::processing::jobs::Outcome::Discarded {
                    return outcome;
                }
                cx.notify();
                outcome
            },
            cx,
        );
        cx.notify();
    }
    pub(crate) fn cancel_curve(&mut self, id: LayerId, cx: &mut Context<Self>) {
        if id.kind() != LayerKind::OnsetStrength {
            self.cancel_live_update(id);
        }
        if let Some(job) = self.job_mut(id) {
            job.cancel();
        }
        match id.kind() {
            LayerKind::Energy => self.reconcile_processing(
                id,
                Change::Completed {
                    published: false,
                    queued: false,
                },
                cx,
            ),
            LayerKind::Density | LayerKind::FrequencyBalance => {
                self.reconcile_processing(id, Change::Requested, cx)
            }
            _ => {}
        }
        cx.notify();
    }
}
