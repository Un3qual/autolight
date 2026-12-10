//! Timeline composition and feature-local waveform, spectrogram and grid drawing.
pub(crate) mod audio_appearance;
pub(crate) mod grid;
mod lanes;
mod ruler;
pub(crate) mod spectrogram;
mod view;
pub(crate) mod waveform;

pub use ruler::time_label;
pub(crate) use view::content;
pub use view::element;

type AudioRow = (
    crate::layers::Row,
    Option<std::sync::Arc<crate::processing::inputs::audio::SourceSnapshot>>,
    audio_appearance::AudioAppearance,
);

#[cfg(test)]
#[path = "../tests/timeline/timeline.rs"]
mod tests;
