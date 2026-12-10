//! Audio import requests, replacement and publication.
use super::{ImportAudio, Workspace};
use crate::app::workspace::Menu;
use crate::{
    annotations::cues::CueEditor,
    layers::{LayerId, LayerKind},
};
use autolight_audio::{audio_import::load_audio, source::WaveformSource, viewport::Viewport};
use autolight_playback::Snapshot;
use gpui_kit::{Context, ExternalPaths, Window};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Default)]
pub struct ImportState {
    pub revision: u64,
    pub error: Option<String>,
    pub loading: bool,
}
impl ImportState {
    pub fn begin(&mut self) -> u64 {
        self.revision += 1;
        self.loading = true;
        self.error = None;
        self.revision
    }
}

impl Workspace {
    pub fn import_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.stop_eq_band_audition();
        if let Some((_, editor)) = &mut self.editors.eq {
            editor.abandon_gesture();
        }
        self.cancel_grid_drag(cx);
        for span in self.cancel_all_live_updates() {
            self.finish_diagnostic(Some(span), crate::diagnostics::capture::Outcome::Cancelled);
        }
        self.cancel_layer_edit();
        self.cancel_event_drag();
        self.cancel_cue_gesture();
        for job in self.jobs.values_mut() {
            job.cancel();
        }
        let revision = self.import.begin();
        if self.perf.borrow().enabled {
            eprintln!("IMPORT_REQUEST revision={revision}");
        }
        let progress = self.begin_progress(LayerId::Audio, false, cx);
        let diagnostic = self.diagnostic_span(
            LayerId::Audio,
            "Import",
            "Full",
            || "Decode / waveform".to_owned(),
            None,
        );
        let work_diagnostic = diagnostic.clone();
        let work = cx.background_executor().spawn(async move {
            crate::diagnostics::capture::Span::measure_timed(work_diagnostic.as_ref(), || {
                load_audio(&path, &progress).map(Arc::new)
            })
        });
        cx.spawn(async move |view, cx| {
            let (result, elapsed) = work.await;
            let _ = view.update(cx, |view, cx| {
                let current = revision == view.import.revision;
                let succeeded = result.is_ok();
                if let (Some(span), Ok(source)) = (&diagnostic, &result) {
                    view.perf
                        .borrow_mut()
                        .capture
                        .audio_duration(span, source.duration_seconds());
                }
                view.finish_import(revision, result, elapsed, cx);
                view.finish_diagnostic(
                    diagnostic,
                    if current {
                        crate::diagnostics::capture::Outcome::completion(succeeded, false)
                    } else {
                        crate::diagnostics::capture::Outcome::Discarded
                    },
                );
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn finish_import(
        &mut self,
        revision: u64,
        result: Result<Arc<WaveformSource>, String>,
        elapsed: std::time::Duration,
        cx: &mut Context<Self>,
    ) {
        if result.is_ok() {
            self.perf.borrow_mut().peak_builds += 1;
        }
        if self.perf.borrow().enabled
            && let Err(error) = &result
        {
            eprintln!("IMPORT_ERROR revision={revision} error={error}");
        }
        if revision != self.import.revision {
            return;
        }
        self.import.loading = false;
        let source = match result {
            Ok(source) => {
                self.import.error = None;
                source
            }
            Err(error) => {
                self.import.error = Some(error);
                cx.notify();
                return;
            }
        };
        self.cancel_grid_drag(cx);
        for span in self.cancel_all_live_updates() {
            self.finish_diagnostic(Some(span), crate::diagnostics::capture::Outcome::Cancelled);
        }
        for job in self.jobs.values_mut() {
            job.cancel();
            job.clear_progress();
        }
        self.processing_indicators.clear();
        self.layers.reset_computations();
        for (_, editor) in self.editors.numeric.iter_mut() {
            editor.controls_mut().error = None;
        }
        self.cancel_event_drag();
        if let Some(editor) = self.label_editor_mut(self.layers.selected) {
            editor.error = None;
        }
        self.layers.event = None;
        let duration = source.duration_seconds();
        let limit = crate::processing::beat_detection::editing::offset_limit(duration);
        for (id, offset_ms, result) in self.layers.clamp_beat_offsets(limit, duration) {
            if let Err(error) = result {
                self.jobs.get_mut(&id).unwrap().message = Some(error);
            }
            if let Some(p) = self
                .editors
                .beat
                .as_mut()
                .filter(|(owner, _)| *owner == id)
                .map(|(_, p)| p)
            {
                p.reconfigure_range(-limit, limit, cx);
                p.reconfigure_value(offset_ms, cx);
            }
        }
        self.sources.set_original(revision, source.clone());
        self.refresh_all_filters(cx);
        self.resolve_audio_appearances(cx);
        self.spectrogram.borrow_mut().clear();
        self.audition = crate::processing::inputs::audio::AudioInput::Original;
        self.live_eq = None;
        self.audition_layer = self
            .layers
            .records()
            .iter()
            .find(|l| l.id.kind() == LayerKind::Audio)
            .map(|l| l.id);
        self.detail
            .borrow_mut()
            .set_sources(vec![self.resolve_source(self.audition).unwrap()]);
        self.playback.load(source.clone());
        self.audio = Snapshot::default();
        self.follow_playback = true;
        self.viewport = Viewport::new(source.duration_seconds(), self.width());
        self.preview_seconds = 0.0;
        self.scrubbing = false;
        for (_, cues) in self.layers.cue_layers_mut() {
            *cues = CueEditor::new(source.frames, source.sample_rate);
        }
        self.renaming_cue = None;
        self.rename_error = None;
        self.grid = autolight_analysis::beat_grid::BeatGrid::default();
        self.grid_visible = false;
        self.snap_enabled = false;
        self.menus.set(Menu::Grid, false);
        self.grid_edit_mode = false;
        self.grid_editor.reset_taps();
        self.grid_editor.error = None;
        self.monitor_audio(cx);
        if self.perf.borrow().enabled {
            let bytes: usize = source
                .levels
                .iter()
                .map(|level| std::mem::size_of_val(level.peaks.as_slice()))
                .sum();
            eprintln!(
                "IMPORT frames={} channels={} rate={} duration_s={:.3} peaks_bytes={} features_bytes={} build_ms={:.3}",
                source.frames,
                source.channels,
                source.sample_rate,
                source.duration_seconds(),
                bytes,
                source
                    .features
                    .iter()
                    .map(|level| std::mem::size_of_val(level.bins.as_slice()))
                    .sum::<usize>(),
                elapsed.as_secs_f64() * 1000.0
            );
        }
        cx.notify();
    }

    pub(super) fn choose_audio(
        &mut self,
        _: &ImportAudio,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.request_audio(None, window, cx);
    }

    pub(super) fn drop_audio(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.audio_drop_files = None;
        cx.notify();
        if self.import.loading {
            return;
        }
        match paths.paths() {
            [path] => self.request_audio(Some(path.clone()), window, cx),
            [] => {}
            _ => {
                self.import.error = Some("Drop one audio file at a time.".into());
            }
        }
    }

    pub(super) fn open_audio(&mut self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        if let Some(path) = path {
            self.import_path(path, cx);
        } else {
            self.prompt_audio(cx);
        }
    }

    pub(super) fn request_audio(
        &mut self,
        path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.import.loading {
            return;
        }
        self.cancel_cue_gesture();
        if self
            .layers
            .cue_layers()
            .all(|(_, cues)| cues.items().is_empty())
        {
            self.open_audio(path, cx);
            return;
        }
        let answer = window.prompt(
            gpui_kit::PromptLevel::Warning,
            "Replace audio and clear cues?",
            Some("Cues are only kept in this session. Cancel to keep editing the current audio."),
            &[
                gpui_kit::PromptButton::cancel("Cancel"),
                gpui_kit::PromptButton::ok("Replace Audio"),
            ],
            cx,
        );
        let revision = self.import.revision;
        cx.spawn(async move |view, cx| {
            if matches!(answer.await, Ok(1)) {
                let _ = view.update(cx, |v, cx| {
                    if v.import.revision == revision && !v.import.loading {
                        v.open_audio(path, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn prompt_audio(&mut self, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import Audio".into()),
        });
        cx.spawn(async move |view, cx| match prompt.await {
            Ok(Ok(Some(paths))) => {
                if let Some(path) = paths.into_iter().next() {
                    let _ = view.update(cx, |view, cx| view.import_path(path, cx));
                }
            }
            Ok(Ok(None)) => {}
            _ => {
                let _ = view.update(cx, |view, cx| {
                    view.import.error =
                        Some("The file chooser could not open. Try importing audio again.".into());
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

#[cfg(test)]
#[path = "../../tests/app/import_state.rs"]
mod tests;
