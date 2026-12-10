//! Source contracts/catalog, with native integration tests registered here.
pub use autolight_app::processing::inputs::audio::*;

#[cfg(test)]
#[path = "../../tests/processing/inputs/audio.rs"]
mod tests;
