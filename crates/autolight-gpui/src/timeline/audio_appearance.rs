use crate::controls::bindings::Scale;
pub use crate::document::appearance::{AudioAppearance, AudioDisplay};
use crate::{
    app::workspace::Workspace,
    controls::bindings::{Field, Parameters, linear},
    layers::LayerId,
    timeline::spectrogram::{DisplaySettings, FrequencyScale, Settings},
};
use gpui_kit::{App, Context, Window};

pub struct SpectrogramEditor {
    #[cfg(test)]
    pub syncs: usize,
    pub parameters: Parameters,
    pub advanced: bool,
}
fn fields(s: &mut Settings, rate: u32) -> [Field<'_>; 4] {
    let d = &mut s.display;
    let logarithmic = d.scale == FrequencyScale::Logarithmic;
    let minimum = if logarithmic { 1.0 } else { 0.0 };
    let nyquist = (rate as f32 / 2.0).max(0.001);
    let frequency = |key, value| {
        let mut f = linear(key, value, minimum..=nyquist, 0.001).units(1000.0);
        f.scale = if logarithmic {
            Scale::Logarithmic
        } else {
            Scale::Linear
        };
        f
    };
    [
        frequency("min", &mut d.min_millihz),
        frequency("max", &mut d.max_millihz),
        linear(
            "gain",
            &mut d.gain_db,
            f32::from(*DisplaySettings::GAIN_DB.start())
                ..=f32::from(*DisplaySettings::GAIN_DB.end()),
            1.0,
        ),
        linear(
            "range",
            &mut d.range_db,
            f32::from(*DisplaySettings::RANGE_DB.start())
                ..=f32::from(*DisplaySettings::RANGE_DB.end()),
            1.0,
        ),
    ]
}
impl SpectrogramEditor {
    pub fn new(
        id: LayerId,
        settings: Settings,
        rate: u32,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Self {
        let mut settings = settings.resolved(rate, 1);
        Self {
            #[cfg(test)]
            syncs: 0,
            parameters: Parameters::new(
                fields(&mut settings, rate).into_iter(),
                window,
                cx,
                move |v, key, value, w, cx| v.apply_spectrogram_parameter(id, key, value, w, cx),
                |_, _, _, _| {},
            ),
            advanced: false,
        }
    }
    fn sync(&mut self, mut s: Settings, rate: u32, cx: &mut App) {
        #[cfg(test)]
        {
            self.syncs += 1;
        }
        self.parameters
            .reconfigure(fields(&mut s, rate).into_iter(), cx);
    }
}
impl Workspace {
    pub fn set_audio_appearance(
        &mut self,
        id: LayerId,
        mut value: AudioAppearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.layers.appearance(id).is_none() {
            return;
        }
        let (rate, channels) = self.appearance_format(id);
        value.spectrogram = value.spectrogram.resolved(rate, channels);
        value.spectrum = value.spectrum.resolved();
        self.layers.set_appearance(id, value);
        self.mount_spectrogram_controls(id, window, cx);
        self.sync_spectrogram_editor(id, cx);
        if let Some(editor) = self.filter_editor_mut(id) {
            editor.spectrum.sync(value.spectrum, cx);
        }
        self.history_changed(cx);
    }
    pub(crate) fn appearance_format(&self, id: LayerId) -> (u32, u16) {
        self.audio_source_ref(id)
            .map(|s| (s.source.sample_rate, s.source.channels))
            .or_else(|| {
                self.sources
                    .original_source()
                    .map(|s| (s.sample_rate, s.channels))
            })
            .unwrap_or((48000, 2))
    }
    pub(crate) fn resolve_audio_appearances(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<_> = self.layers.appearances().map(|(id, _)| id).collect();
        for id in ids {
            let (rate, channels) = self.appearance_format(id);
            let mut a = *self.layers.appearance(id).unwrap();
            a.spectrogram = a.spectrogram.resolved(rate, channels);
            let spectrum = a.spectrum;
            self.layers.set_appearance(id, a);
            self.sync_spectrogram_editor(id, cx);
            if let Some(editor) = self.filter_editor_mut(id) {
                editor.spectrum.sync(spectrum, cx);
            }
        }
    }
    fn sync_spectrogram_editor(&mut self, id: LayerId, cx: &mut Context<Self>) {
        let (rate, _) = self.appearance_format(id);
        if let Some(a) = self.layers.appearance(id).copied()
            && let Some(e) = self.spectrogram_editor_mut(id)
        {
            e.sync(a.spectrogram, rate, cx);
        }
    }
    fn apply_spectrogram_parameter(
        &mut self,
        id: LayerId,
        key: &str,
        value: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (rate, channels) = self.appearance_format(id);
        let Some(mut a) = self.layers.appearance(id).copied() else {
            return;
        };
        if let Some(mut field) = fields(&mut a.spectrogram, rate)
            .into_iter()
            .find(|f| f.key == key)
        {
            field.set(value);
        }
        if key == "min" {
            let d = &mut a.spectrogram.display;
            d.max_millihz = d.max_millihz.max(d.min_millihz.saturating_add(1));
        }
        a.spectrogram = a.spectrogram.resolved(rate, channels);
        let mut settings = a.spectrogram;
        self.layers.set_appearance(id, a);
        if let Some(e) = self.spectrogram_editor(id) {
            e.parameters
                .sync_values_in_place(fields(&mut settings, rate).into_iter(), window, cx);
        }
        self.history_changed(cx);
    }
}
