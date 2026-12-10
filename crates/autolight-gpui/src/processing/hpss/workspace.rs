use super::{Settings, VERSION};
use crate::{
    app::workspace::Workspace,
    layers::LayerId,
    processing::inputs::audio::{InputSnapshot, SeparationMetadata},
};
use autolight_audio::source::WaveformSource;
use gpui_kit::{Context, Window};
use std::sync::{Arc, atomic::AtomicBool};

impl Workspace {
    pub fn separate_audio(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.layers.selected;
        let Some(component) = id.kind().component() else {
            return;
        };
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

        let Some(token) = self.begin_job_for_input(id, &input) else {
            return;
        };
        let settings = self.layers.separation(id).expect("installed separation");
        let progress = self.begin_progress(id, true, cx);
        let job = token.clone();
        let captured = input.clone();
        let profiling = self.perf.borrow().enabled;
        let diagnostic = self.diagnostic_span(
            id,
            "HPSS",
            "Full",
            || format!("{component:?} · {settings:?}"),
            Some(captured.audio.source.duration_seconds()),
        );
        let run = crate::processing::jobs::Run::new(id, token.clone(), diagnostic);
        self.run_processing(run, move || super::separate(&captured.audio.source, component, settings, &job, |frames| progress.report(frames, captured.audio.source.frames)), move |v, result, elapsed, _, cx| {
            if profiling { eprintln!("HPSS component={component:?} time={:?} frequency={:?} elapsed_ms={:.3} frames={:?}", settings.time, settings.frequency, elapsed.as_secs_f64()*1000.0, result.as_ref().map(|s|s.frames)); }
            v.finish_hpss(id, &input, &token, settings, result, cx)
        }, cx);
        self.focus.focus(window, cx);
        cx.notify();
    }
    pub fn finish_hpss(
        &mut self,
        id: LayerId,
        input: &InputSnapshot,
        token: &Arc<AtomicBool>,
        settings: Settings,
        result: Result<Arc<WaveformSource>, String>,
        cx: &mut Context<Self>,
    ) -> crate::processing::jobs::Outcome {
        let Some(component) = id.kind().component() else {
            return crate::processing::jobs::Outcome::Discarded;
        };
        let Some(completion) = self.check_completion(id, input, token) else {
            return crate::processing::jobs::Outcome::Discarded;
        };
        self.complete_audio(
            completion,
            result.map(|source| {
                (
                    source,
                    SeparationMetadata {
                        component,
                        settings,
                        version: VERSION.into(),
                    }
                    .into(),
                )
            }),
            None,
            cx,
        )
    }
}
