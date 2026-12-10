pub mod audition;
mod band_icon;
pub mod graph;
pub mod popup;
pub mod spectrum_display;
pub mod spectrum_ui;
pub use autolight_audio::eq::{Rolloff, dsp, frequency_bounds, settings, spectrum};
pub use autolight_playback::live;
pub(crate) mod spectrum_source;

pub mod editor;
pub mod ui;
mod workspace;

#[cfg(test)]
#[path = "../../tests/processing/eq/eq_graph.rs"]
mod graph_tests;
#[cfg(test)]
#[path = "../../tests/processing/eq/state.rs"]
mod state_tests;
#[cfg(test)]
#[path = "../../tests/processing/eq/ui/mod.rs"]
mod ui_tests;
