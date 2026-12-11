pub use autolight_models::stem_separation::*;
pub mod ui;
use crate::{
    app::workspace::Workspace,
    layers::LayerId,
    processing::inputs::audio::{InputSnapshot, StemMetadata},
    processing::jobs::Outcome,
};
use gpui_kit::Context;
use std::sync::{Arc, atomic::AtomicBool};

#[cfg(test)]
#[path = "../../tests/processing/stem_separation.rs"]
mod tests;

#[derive(Debug, PartialEq, Eq)]
enum Disposition {
    Finished(Outcome),
    Continuing,
}

impl Disposition {
    // An accepted inference closes its span. The mix keeps the lease and publishes audio later.
    fn stage_outcome(self) -> Outcome {
        match self {
            Self::Finished(outcome) => outcome,
            Self::Continuing => Outcome::Published,
        }
    }
}

impl Workspace {
    pub(crate) fn set_stem_settings(
        &mut self,
        id: LayerId,
        settings: Settings,
        cx: &mut Context<Self>,
    ) {
        let Some(current_settings) = self.layers.stem(id).cloned() else {
            return;
        };
        let Some(state) = self.layers.stems_result(&id) else {
            return;
        };
        if current_settings == settings {
            return;
        }
        let reprocess = state.completed.output.is_some()
            || self.jobs.get(&id).is_some_and(|j| j.token().is_some());
        let keep_running = current_settings.model == settings.model
            && self
                .jobs
                .get(&id)
                .and_then(|j| j.token())
                .as_ref()
                .is_some_and(|token| !token.load(std::sync::atomic::Ordering::Relaxed));
        self.layers.set_stem(id, settings);
        // Inference produces every stem. Only descendants become stale when the
        // publication choice changes; keep the parent's model/input worker alive.
        self.invalidate_branch_with_policy(
            id,
            !keep_running,
            crate::processing::graph::invalidation::AuditionInvalidation::RetainApplied,
            cx,
        );
        self.remove_source(id);
        if reprocess && !keep_running {
            self.request_stem_separation(id, cx);
        }
        self.history_changed(cx);
    }
    pub(crate) fn request_stem_separation(&mut self, id: LayerId, cx: &mut Context<Self>) {
        if self.import.loading {
            return;
        }
        let input = match self.analysis_source(id) {
            Ok(input) => input,
            Err(error) => {
                if let Some(state) = self.job_mut(id) {
                    state.message = Some(error);
                }
                cx.notify();
                return;
            }
        };
        let Some(current_settings) = self.layers.stem(id).cloned() else {
            return;
        };
        if self.layers.stems_result(&id).is_none() {
            return;
        }
        if self.jobs.get(&id).and_then(|j| j.token()).is_some() {
            self.jobs.get_mut(&id).unwrap().request_rerun();
            return;
        }
        if !current_settings
            .model
            .outputs()
            .iter()
            .any(|s| s.id == current_settings.stem)
        {
            self.jobs.get_mut(&id).unwrap().message =
                Some("Select a stem available in this model".into());
            cx.notify();
            return;
        }
        let settings = current_settings.clone();
        let Some(token) = self.begin_job_for_input(id, &input) else {
            return;
        };
        let mut diagnostic = self.diagnostic_span(
            id,
            "Stem separation",
            settings.model.name(),
            || settings.stem.clone(),
            Some(input.audio.source.duration_seconds()),
        );
        let trace = diagnostic
            .as_mut()
            .map(|span| self.perf.borrow_mut().capture.observe_stem(span));
        let mut request =
            match self
                .stem_operations
                .request(&input.audio.source, settings.model, token.clone())
            {
                Ok(request) => request,
                Err(error) => {
                    self.complete_stem_separation(id, &input, &token, &settings, Err(error), cx);
                    return;
                }
            };
        let cached = request.cached();
        if let Some(trace) = &trace {
            trace.request(request.kind());
            if let Some(set) = &cached {
                trace.runtime(set.runtime);
            }
        }
        if let Some(set) = cached
            .as_ref()
            .filter(|set| set.source(&settings.stem).is_some())
        {
            if let Some(trace) = &trace {
                trace.finish();
            }
            let completed = crate::diagnostics::capture::Span::measure(diagnostic.as_ref(), || {
                self.complete_stem_separation(id, &input, &token, &settings, Ok(set.clone()), cx)
            });
            self.finish_diagnostic(diagnostic, completed.stage_outcome());
            return;
        }
        let run = crate::processing::jobs::Run::new(id, token.clone(), diagnostic.clone());
        if let Some(set) = cached {
            self.start_stem_mix(run, input, settings, set, trace, cx);
            return;
        }
        let physical_work = request
            .take_work()
            .map(|work| (work, input.audio.source.clone()));
        let complete = move |v: &mut Self,
                             result,
                             _: std::time::Duration,
                             _: Option<&mut gpui_kit::Window>,
                             cx: &mut Context<Self>| {
            v.complete_stem_separation(id, &input, &token, &settings, result, cx)
                .stage_outcome()
        };
        self.follow_progress(id, request.progress().clone(), false, cx);
        let (notify, cancelled) = futures::channel::oneshot::channel();
        self.jobs.get_mut(&id).unwrap().watch_cancellation(notify);
        if let Some((work, source)) = physical_work {
            let model = current_settings.model;
            let trace = trace.clone();
            let measured = diagnostic.clone();
            cx.background_executor()
                .scheduler_executor()
                .spawn_dedicated(move |_| async move {
                    crate::diagnostics::capture::Span::measure(measured.as_ref(), || {
                        work.run(|check, progress| {
                            separate_with(&source, model, check, progress, trace.as_ref())
                        })
                    });
                })
                .detach();
        }
        self.finish_processing(
            run,
            async move {
                let start = std::time::Instant::now();
                if request.kind() != RequestKind::Computed
                    && let Some(span) = &diagnostic
                {
                    let _ = span.started.set(start);
                }
                let result = request.result(cancelled, trace.as_ref()).await;
                let end = std::time::Instant::now();
                if let Some(span) = &diagnostic {
                    let _ = span.ended.set(end);
                }
                (result, end.duration_since(start))
            },
            complete,
            cx,
        );
        cx.notify();
    }

    fn start_stem_mix(
        &mut self,
        run: crate::processing::jobs::Run,
        input: InputSnapshot,
        settings: Settings,
        set: CompletedOperation,
        trace: Option<Trace>,
        cx: &mut Context<Self>,
    ) {
        let id = run.id;
        let token = run.token.clone();
        let cancel = token.clone();
        let output = settings.stem.clone();
        let progress = crate::processing::job_progress::JobProgress::default();
        progress.report(0, 1);
        self.follow_progress(id, progress.clone(), true, cx);
        self.run_processing(
            run,
            move || {
                let result = Trace::measure(trace.as_ref(), "Mix", || {
                    set.prepare_source(&output, &cancel, &progress)
                });
                if result.is_ok()
                    && let Some(trace) = &trace
                {
                    trace.finish();
                }
                (set, result)
            },
            move |v, (set, mixed), _, _, cx| {
                // Selection may have moved to an already available output while mixing.
                let result = if v.layers.stem(id).is_some_and(|current| {
                    current.model == set.model && set.source(&current.stem).is_some()
                }) {
                    Ok(set)
                } else {
                    mixed.map(|_| set)
                };
                v.complete_stem_separation(id, &input, &token, &settings, result, cx)
                    .stage_outcome()
            },
            cx,
        );
        cx.notify();
    }

    fn complete_stem_separation(
        &mut self,
        id: LayerId,
        input: &InputSnapshot,
        token: &Arc<AtomicBool>,
        settings: &Settings,
        result: Result<CompletedOperation, String>,
        cx: &mut Context<Self>,
    ) -> Disposition {
        let Some(current_settings) = self.layers.stem(id) else {
            return Disposition::Finished(Outcome::Discarded);
        };
        let Some(_state) = self.layers.stems_result(&id) else {
            return Disposition::Finished(Outcome::Discarded);
        };
        let Some(completion) = self.check_completion(id, input, token) else {
            return Disposition::Finished(Outcome::Discarded);
        };
        // Removed/restored/reconfigured layers and stale parent results never publish.
        let accepted = !token.load(std::sync::atomic::Ordering::Relaxed)
            && current_settings.model == settings.model;
        let settings = current_settings.clone();
        if accepted
            && settings.stem == "instrumental"
            && let Ok(set) = &result
            && set.model == settings.model
            && set.source("instrumental").is_none()
        {
            let mut diagnostic = self.diagnostic_span(
                id,
                "Stem separation",
                settings.model.name(),
                || settings.stem.clone(),
                Some(input.audio.source.duration_seconds()),
            );
            let trace = diagnostic.as_mut().map(|span| {
                let trace = self.perf.borrow_mut().capture.observe_stem(span);
                trace.request(RequestKind::Cached);
                trace.runtime(set.runtime);
                trace
            });
            let run = crate::processing::jobs::Run::new(id, token.clone(), diagnostic);
            self.jobs.get_mut(&id).unwrap().continue_stem();
            self.start_stem_mix(run, input.clone(), settings, set.clone(), trace, cx);
            return Disposition::Continuing;
        }
        let completed = result.as_ref().ok().cloned();
        let result = if accepted {
            result.and_then(|set| {
                if set.model != settings.model {
                    return Err("Separated model no longer matches the layer".into());
                }
                let source = set
                    .source(&settings.stem)
                    .ok_or("Selected stem unavailable in model output")?;
                Ok((
                    source,
                    crate::processing::inputs::audio::ProcessingMetadata::Stem(StemMetadata {
                        settings: settings.clone(),
                        model_id: settings.model.id().into(),
                        checkpoint_sha256: settings.model.checkpoint_sha256().into(),
                        artifact_sha256: artifact_digest(settings.model),
                        adapter_version: ADAPTER_VERSION.into(),
                        runtime: set.runtime.into(),
                    }),
                ))
            })
        } else {
            Err("Stem separation result superseded".into())
        };
        let outcome = self.complete_audio(completion, result, completed, cx);
        let restart = self.jobs.get_mut(&id).unwrap().take_rerun();
        if outcome == Outcome::Published
            && let Some(runtime) = self
                .layers
                .stems_result(&id)
                .and_then(|s| s.set.as_ref())
                .map(|s| s.runtime)
        {
            self.diagnostic_event(&format!(
                "{} · {} · {}",
                settings.model.name(),
                settings.stem,
                runtime
            ));
        }
        if restart {
            self.request_stem_separation(id, cx);
        }
        cx.notify();
        Disposition::Finished(outcome)
    }
}
