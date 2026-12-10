use super::super::{
    Rolloff,
    settings::{Band, BandId, BandKind},
};
use super::Parameter;
use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::{Context, Window};
impl Workspace {
    pub(crate) fn eq_sample_rate(&self, id: LayerId) -> u32 {
        self.analysis_source_ref(id).map_or_else(
            |_| {
                self.sources
                    .original_source()
                    .map_or(48000, |s| s.sample_rate)
            },
            |(_, audio)| audio.source.sample_rate,
        )
    }
    pub fn sync_filter_editor(&mut self, id: LayerId, window: &mut Window, cx: &mut Context<Self>) {
        let rate = self.eq_sample_rate(id);
        let appearance = self.layers.appearance(id).copied();
        if let Some(settings) = self.layers.eq(id).cloned()
            && let Some(editor) = self.filter_editor_mut(id)
        {
            editor.sync(&settings, rate, window, cx);
            if let Some(appearance) = appearance {
                editor.spectrum.sync(appearance.spectrum, cx);
            }
        }
    }
    pub fn edit_eq_band(
        &mut self,
        id: LayerId,
        band: Band,
        flush: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut settings = self.layers.eq(id).ok_or("Missing EQ layer")?.clone();
        *settings
            .bands
            .iter_mut()
            .find(|b| b.id == band.id)
            .ok_or("Band no longer exists")? = band;
        let result = self.request_frequency_filter(id, settings, flush, cx);
        self.sync_filter_editor(id, window, cx);
        result
    }
    pub(super) fn apply_eq_parameter(
        &mut self,
        id: LayerId,
        parameter: Parameter,
        value: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected = self.filter_editor(id).and_then(|e| e.popup.selected());
        if let Some(mut band) = self
            .layers
            .eq(id)
            .and_then(|s| s.bands.iter().find(|b| Some(b.id) == selected))
            .copied()
        {
            // Dragging a value must not move its own coordinate system under the pointer.
            if let Some(editor) = self.filter_editor_mut(id)
                && (editor.frequency.dragging(cx)
                    || editor.gain.dragging(cx)
                    || editor.q.dragging(cx))
            {
                editor.popup.anchor.get_or_insert(band);
            }
            match parameter {
                Parameter::Frequency => {
                    band.frequency_millihz = (f64::from(value) * 1000.0).round() as u64
                }
                Parameter::Gain => band.gain_millidb = (value * 1000.0).round() as i32,
                Parameter::Q => band.q_milli = (value * 1000.0).round() as u32,
            }
            if let Err(error) = self.edit_eq_band(id, band, false, window, cx)
                && let Some(state) = self.job_mut(id)
            {
                state.message = Some(error);
            }
        }
        cx.notify();
    }
    pub fn select_eq_band(
        &mut self,
        id: LayerId,
        band: BandId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .eq_band_audition
            .is_some_and(|target| target != (id, band))
        {
            self.stop_eq_band_audition();
        }
        if let Some(editor) = self.filter_editor_mut(id) {
            editor.popup.select(band);
        }
        self.sync_filter_editor(id, window, cx);
        cx.notify();
    }
    #[cfg(test)]
    pub fn add_eq_band(
        &mut self,
        id: LayerId,
        kind: BandKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_eq_gesture(window, cx);
        let rate = self.eq_sample_rate(id);
        if let Some(mut settings) = self.layers.eq(id).cloned()
            && let Ok(band) = settings.add_band(kind, 1000.0, rate)
        {
            let _ = self.request_frequency_filter(id, settings, true, cx);
            self.select_eq_band(id, band, window, cx);
        }
    }
    pub fn remove_eq_band(
        &mut self,
        id: LayerId,
        band: BandId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_eq_band_audition();
        self.finish_eq_gesture(window, cx);
        if let Some(mut settings) = self.layers.eq(id).cloned()
            && settings.remove_band(band)
        {
            let _ = self.request_frequency_filter(id, settings, true, cx);
            self.sync_filter_editor(id, window, cx);
        }
    }
    pub fn choose_eq_settings(
        &mut self,
        id: LayerId,
        kind: Option<BandKind>,
        rolloff: Option<Rolloff>,
        bypass: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_eq_gesture(window, cx);
        let selected = self.filter_editor(id).and_then(|e| e.popup.selected());
        if let Some(mut band) = self
            .layers
            .eq(id)
            .and_then(|s| s.bands.iter().find(|b| Some(b.id) == selected))
            .copied()
        {
            if let Some(kind) = kind {
                if !band.kind.has_gain() && kind.has_gain() {
                    band.gain_millidb = 0;
                }
                if band.kind.is_cut() && !kind.is_cut() {
                    band.q_milli = kind.default_q_milli();
                }
                if !band.kind.is_cut() && kind.is_cut() {
                    band.rolloff = Rolloff::Db24;
                    band.q_milli = kind.default_q_milli();
                }
                band.kind = kind;
            }
            if let Some(rolloff) = rolloff {
                band.rolloff = rolloff;
            }
            if bypass {
                band.enabled = !band.enabled;
            }
            let _ = self.edit_eq_band(id, band, true, window, cx);
        }
    }
}
