//! Undoable display choices; waveform strategies are resolved by the renderer.
pub mod spectrogram;
use spectrogram::Settings;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AudioDisplay {
    #[default]
    Waveform,
    Spectrogram,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioAppearance {
    pub mode: AudioDisplay,
    pub theme: &'static str,
    pub spectrogram: Settings,
    pub spectrum: autolight_audio::eq::spectrum::Settings,
}
impl AudioAppearance {
    pub fn new(theme: &'static str) -> Self {
        Self {
            mode: AudioDisplay::Waveform,
            theme,
            spectrogram: Settings::default(),
            spectrum: Default::default(),
        }
    }
}
impl Default for AudioAppearance {
    fn default() -> Self {
        Self::new("blue")
    }
}
