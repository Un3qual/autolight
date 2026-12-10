use crate::document::history::Snapshot;
use crate::{app::workspace::Workspace, processing::inputs::audio::AudioInput};
use gpui_kit::{Context, Window};
use std::{collections::HashSet, sync::Arc};
impl Workspace {
    pub(super) fn restore_history(
        &mut self,
        saved: &Snapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Retire pending work and remove native state before replacing the document.
        self.processing_indicators.clear();
        for span in self.cancel_all_live_updates() {
            self.finish_diagnostic(Some(span), crate::diagnostics::capture::Outcome::Cancelled);
        }
        self.grid_drag = None;
        self.layer_edit = None;
        self.event_drag = None;
        self.menus = Default::default();
        let existing: HashSet<_> = self.layers.records().iter().map(|l| l.id).collect();
        let kept: HashSet<_> = saved.layers.records().iter().map(|l| l.id).collect();
        for id in existing.difference(&kept).copied() {
            self.remove_layer_state(id);
        }
        // Teardown only touched absent IDs. The displaced document still owns every candidate.
        crate::processing::graph::restore::restore_model(
            &mut self.layers,
            &mut self.jobs,
            &self.sources,
            self.import.loading,
            saved,
        );
        self.grid = saved.options.grid;
        // Repair native controls/caches/listening before scheduling derived work.
        self.restore_document_controls(window, cx);
        self.snap_enabled = saved.options.snap_enabled;
        self.grid_editor.sync(self.grid, window, cx);
        self.restore_default_theme(saved.options.default_theme, cx);
        self.refresh_all_filters(cx);
        self.activate_layer(self.layers.selected);
        self.prepare_spectrogram(self.width(), self.spectrogram_scale, cx);
        let sources = self
            .layers
            .records()
            .iter()
            .filter(|l| l.id.kind().is_audio())
            .filter_map(|l| self.audio_source(l.id))
            .collect();
        self.detail.borrow_mut().set_sources(sources);
        match self.audition {
            AudioInput::Layer(id) if !kept.contains(&id) => {
                // Original can share the live EQ's parent PCM, but must drop its DSP.
                self.listen_to(AudioInput::Original, cx);
            }
            AudioInput::Layer(id) if id.kind() == crate::layers::LayerKind::FrequencyFilter => {
                self.listen_to(self.audition, cx);
            }
            audition => {
                // A surviving stale provider can still be heard through retained audio.
                // Replace it only when history restores a currently available source.
                let desired = self.playback.desired();
                if let Ok(restored) = self.resolve_source(audition)
                    && (self.live_eq.is_some()
                        || desired.eq_active()
                        || desired
                            .source
                            .as_ref()
                            .is_none_or(|heard| !Arc::ptr_eq(heard, &restored.source)))
                {
                    self.listen_to(audition, cx);
                }
            }
        }
        self.inspector.sync(
            self.layers
                .annotation_target()
                .and_then(|id| self.layers.cue(id).map(|c| (id, c))),
            window,
            cx,
        );
        for id in kept {
            if self.input_queries().restored_needs_update(id) {
                let _ = self.queue_live_update(id, true, cx);
            }
        }
    }
}
