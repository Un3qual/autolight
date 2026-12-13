use super::settings::EqSettings as Settings;
use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
    processing::inputs::audio::AudioInput,
};
use gpui_kit::Context;
impl Workspace {
    pub(crate) fn update_live_eq(&self, id: LayerId) -> bool {
        if let Some((layer, _, session)) = self.live_eq
            && layer == id
            && let Some(settings) = self.layers.eq(id)
            && let Some(source) = self.playback.desired().source
            && let Ok(plan) = settings.compile(source.sample_rate)
        {
            let queued = self.playback.update_eq(session, plan);
            if let Some((layer, band)) = self.eq_band_audition
                && layer == id
            {
                let audition = settings
                    .bands
                    .iter()
                    .find(|b| b.id == band)
                    .and_then(|b| b.audition_plan(source.sample_rate).ok());
                self.playback.set_eq_audition(session, audition);
            }
            queued
        } else {
            false
        }
    }
    pub fn filter_output_is_current(&self, id: LayerId) -> bool {
        id.kind() == LayerKind::FrequencyFilter
            && self.input_queries().audio_from_parent_ref(Some(id)).is_ok()
    }
    pub fn request_frequency_filter(
        &mut self,
        id: LayerId,
        settings: Settings,
        flush: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if id.kind() != LayerKind::FrequencyFilter || self.layers.binding(id).is_none() {
            return Err("Filter layer no longer exists".into());
        }
        let input = self.analysis_source(id);
        let rate = input.as_ref().map_or_else(
            |_| {
                self.sources
                    .original_source()
                    .map_or(48000, |s| s.sample_rate)
            },
            |i| i.audio.source.sample_rate,
        );
        let settings = settings.resolved(rate).inspect_err(|error| {
            if let Some(state) = self.job_mut(id) {
                state.message = Some(error.clone());
            }
        })?;
        if self.layers.eq(id).is_some_and(|s| *s == settings) && self.filter_output_is_current(id) {
            return Ok(());
        }
        if matches!(
            self.enqueue_eq(id, input, &settings, flush, cx)?,
            crate::processing::queue::EqSubmission::Reused
        ) {
            return Ok(());
        }
        self.layers.set_eq(id, settings.clone());
        if let Some(editor) = self.filter_editor_mut(id) {
            editor.sync_domain(&settings, rate, cx);
        }
        self.remove_source(id);
        self.invalidate_branch_with_policy(
            id,
            false,
            crate::processing::graph::invalidation::AuditionInvalidation::RetainApplied,
            cx,
        );
        let queued = self.update_live_eq(id);
        if self.perf.borrow().enabled {
            eprintln!(
                "EQ_EDIT layer={} listening={} live_session={} queued={queued} flush={flush} bands={:?}",
                id.key(),
                self.audition == AudioInput::Layer(id),
                self.live_eq.is_some_and(|(layer, _, _)| layer == id),
                settings.bands,
            );
        }
        if flush {
            self.start_queued(id, cx);
        }
        self.history_changed(cx);
        Ok(())
    }
    pub(crate) fn refresh_all_filters(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<_> = self
            .layers
            .records()
            .iter()
            .filter(|l| l.id.kind() == LayerKind::FrequencyFilter)
            .map(|l| l.id)
            .collect();
        for id in ids {
            if !self.filter_output_is_current(id)
                && let Some(settings) = self.layers.eq(id).cloned()
            {
                let _ = self.request_frequency_filter(id, settings, true, cx);
            }
        }
    }
}
