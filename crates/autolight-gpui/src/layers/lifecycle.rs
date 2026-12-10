use crate::app::workspace::Menu;
use crate::layers::LayerLayout;
use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind, Placement, RULER_HEIGHT},
};
use gpui_kit::{AppContext, Context, Window};
impl Workspace {
    pub(crate) fn ensure_annotation_target(&mut self) -> LayerId {
        if let Some(id) = self.layers.annotation_target() {
            return id;
        }
        let id = self
            .layers
            .add(LayerKind::Annotations)
            .expect("Annotations always accept a root placement");
        self.install_layer(id, None);
        self.layers.activate_annotation_layer(id);
        self.history.changed();
        id
    }
    fn initialize_audio_appearance(&mut self, id: LayerId) {
        if self.layers.appearance(id).is_some() {
            let (rate, channels) = self.appearance_format(id);
            let theme = self.default_waveform_theme();
            let mut a = *self.layers.appearance(id).unwrap();
            a.theme = theme.id;
            a.spectrogram = a.spectrogram.resolved(rate, channels);
            self.layers.set_appearance(id, a);
        }
    }
    pub fn add_layer(
        &mut self,
        kind: LayerKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<LayerId, String> {
        self.cancel_layer_edit();
        let id = self.layers.add(kind)?;
        self.initialize_audio_appearance(id);
        self.install_layer(id, None);
        if id.kind() == LayerKind::FrequencyFilter {
            let settings = self.layers.eq(id).unwrap().clone();
            let _ = self.request_frequency_filter(id, settings, true, cx);
        }
        self.select_layer(id, window, cx);
        self.reveal_layer = Some(id);
        self.history.changed();
        Ok(id)
    }
    pub fn add_child_layer(
        &mut self,
        kind: LayerKind,
        parent: LayerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<LayerId, String> {
        if !self.can_add_child(kind, parent) {
            return Err("Choose a compatible parent for this layer".into());
        }
        self.cancel_layer_edit();
        let id = self.layers.insert(
            kind,
            Placement {
                parent: Some(parent),
                before: None,
            },
        )?;
        self.initialize_audio_appearance(id);
        self.install_layer(id, None);
        self.layers.reveal(id);
        self.select_layer(id, window, cx);
        if id.kind() == LayerKind::FrequencyFilter {
            let settings = self.layers.eq(id).unwrap().clone();
            let _ = self.request_frequency_filter(id, settings, true, cx);
        }
        if id.kind() == LayerKind::Density {
            let _ = self.queue_live_update(id, true, cx);
        }
        if id.is_event_processor() {
            self.analyze_events_for(id, cx);
        }
        self.history.changed();
        Ok(id)
    }
    pub fn duplicate_layer(
        &mut self,
        original: LayerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<LayerId> {
        if !self.finish_cue_rename(false, window, cx) {
            return None;
        }
        self.cancel_layer_edit();
        let pairs = autolight_app::processing::branches::duplicate_branch(
            &mut self.layers,
            &mut self.jobs,
            &mut self.sources,
            original,
            self.grid,
            self.import.loading,
        )
        .ok()?;
        let id = pairs.first()?.1;
        for &(_, new) in &pairs {
            if matches!(new.kind(), LayerKind::Beats | LayerKind::Downbeats) {
                self.grid_analysis_layer.get_or_insert(new);
            }
        }
        self.layers.reveal(id);
        self.select_layer(id, window, cx);
        for &(old, parent) in pairs
            .iter()
            .filter(|(_, id)| id.kind() == LayerKind::Energy)
        {
            if self.input_queries().duplicate_needs_update(old, parent) {
                let _ = self.queue_live_update(parent, true, cx);
            }
        }
        for &(_, new) in &pairs {
            if new.kind().is_descriptor() {
                let _ = self.queue_live_update(new, true, cx);
            }
        }
        for (old, child) in pairs
            .iter()
            .copied()
            .filter(|(_, id)| id.is_event_processor())
        {
            if self.input_queries().duplicate_needs_update(old, child) {
                let _ = self.queue_live_update(child, true, cx);
            }
        }
        self.refresh_all_filters(cx);
        self.reveal_layer = Some(id);
        self.history_changed(cx);
        Some(id)
    }
    pub(crate) fn show_added_layer(&mut self, id: LayerId) {
        let height = self.layer_viewport_height();
        let Some(row) = self
            .layers
            .rows(f32::from(self.timeline_bounds.size.height))
            .into_iter()
            .find(|r| r.layer.id == id)
        else {
            return;
        };
        if row.top < self.layer_offset + RULER_HEIGHT || row.height > height - RULER_HEIGHT {
            self.layer_offset = (row.top - RULER_HEIGHT).max(0.0);
        } else if row.top + row.height > self.layer_offset + height {
            self.layer_offset = (row.top + row.height - height).max(0.0);
        }
        self.layer_offset = self.layer_offset.min(self.layer_scroll_max());
    }
    pub(crate) fn install_layer(&mut self, id: LayerId, original: Option<LayerId>) {
        autolight_app::processing::branches::install_layer(
            &mut self.layers,
            &mut self.jobs,
            &mut self.sources,
            id,
            original,
            self.grid,
            self.import.loading,
        );
        if matches!(id.kind(), LayerKind::Beats | LayerKind::Downbeats) {
            self.grid_analysis_layer.get_or_insert(id);
        }
    }
    pub fn request_remove_layer(
        &mut self,
        id: LayerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.import.loading || !self.finish_cue_rename(false, window, cx) {
            return;
        }
        let ids = self.layers.subtree_ids(id);
        if ids.is_empty() {
            return;
        }
        let cues: usize = ids
            .iter()
            .filter_map(|id| self.layers.cue(*id))
            .map(|c| c.items().len())
            .sum();
        if ids.len() == 1 && cues == 0 {
            self.remove_layer(id, window, cx);
            return;
        }
        let detail = format!(
            "Remove {} and its branch: {} layers and {} authored annotations. You can restore this branch with Undo.",
            id.label(),
            ids.len(),
            cues
        );
        let answer = window.prompt(
            gpui_kit::PromptLevel::Warning,
            "Remove layer branch?",
            Some(&detail),
            &[
                gpui_kit::PromptButton::cancel("Cancel"),
                gpui_kit::PromptButton::ok("Remove layers"),
            ],
            cx,
        );
        let revision = self.import.revision;
        let handle = window.window_handle();
        cx.spawn(async move |view, cx| {
            if matches!(answer.await, Ok(1)) {
                let _ = cx.update_window(handle, |_, window, cx| {
                    let _ = view.update(cx, |v, cx| {
                        if v.import.revision == revision
                            && !v.import.loading
                            && v.layers.subtree_ids(id) == ids
                        {
                            v.remove_layer(id, window, cx);
                        }
                    });
                });
            }
        })
        .detach();
    }
    pub(crate) fn remove_layer_state(&mut self, id: LayerId) {
        self.editors.remove(id);

        self.jobs.remove(id);
        self.processing_indicators.remove(&id);
        self.remove_source(id);
        if let Some(job) = self.job_mut(id) {
            job.clear_progress();
        }
        if self.grid_analysis_layer == Some(id) {
            self.grid_analysis_layer = self
                .layers
                .analysis_results()
                .filter(|(id, _)| self.jobs.contains_key(id))
                .map(|(id, _)| id)
                .min_by_key(|id| id.key())
                .copied();
        }
        self.layer_activity.remove(id);
        self.history_label_edit = self.history_label_edit.filter(|owner| *owner != id);
    }
    pub fn remove_layer(&mut self, id: LayerId, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_eq_band_audition();
        self.finish_eq_gesture(window, cx);
        if !self.finish_cue_rename(false, window, cx) {
            return;
        }
        self.cancel_layer_edit();
        self.cancel_event_drag();
        self.cancel_cue_gesture();
        let ids = self.layers.subtree_ids(id);
        if ids.is_empty() {
            return;
        }
        self.invalidate_region_dependents(&ids, cx);
        if matches!(self.menus.root, Some(Menu::Child(parent) | Menu::Audio(parent)) if ids.contains(&parent))
        {
            self.menus = Default::default();
        }
        if ids
            .iter()
            .any(|id| self.audition == crate::processing::inputs::audio::AudioInput::Layer(*id))
        {
            self.listen_to(crate::processing::inputs::audio::AudioInput::Original, cx);
        }
        for id in ids.into_iter().rev() {
            let span = self.jobs.remove(id);
            self.finish_diagnostic(span, crate::diagnostics::capture::Outcome::Cancelled);
            self.remove_layer_state(id);
        }
        self.spectrogram.borrow_mut().clear();
        self.layers.remove_subtree(id);
        if self
            .audition_layer
            .is_some_and(|id| self.layers.records().iter().all(|l| l.id != id))
        {
            self.audition_layer = self
                .layers
                .records()
                .iter()
                .find(|l| l.id.kind() == LayerKind::Audio)
                .map(|l| l.id);
        }
        let sources = self
            .layer_rows()
            .iter()
            .filter(|r| r.layer.id.kind().is_audio() && !r.layer.collapsed)
            .filter_map(|r| self.audio_source(r.layer.id))
            .collect();
        self.detail.borrow_mut().set_sources(sources);
        self.select_layer(self.layers.selected, window, cx);
        self.history_changed(cx);
    }
    pub(crate) fn reveal_annotation_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.ensure_annotation_target();
        self.layers.reveal(id);
        self.select_layer(id, window, cx);
        self.history_changed(cx);
    }
}
#[cfg(test)]
#[path = "../tests/layers/layer_controls.rs"]
mod tests;
