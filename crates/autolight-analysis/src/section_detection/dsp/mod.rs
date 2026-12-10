//! Streaming timbre/chroma descriptors and cached section scoring/selection.
mod correlation;
mod features;
mod profile;
mod settings;
mod spectral;
pub use features::Stream;
pub use profile::{Profile, Scores};
pub use settings::{Algorithm, Settings};
use std::sync::atomic::{AtomicBool, Ordering};
pub const FEATURE_COUNT: usize = 25;
pub const STEP_SECONDS: f64 = 0.5;
const TIMBRE_COUNT: usize = 13;
fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Section analysis cancelled.".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/section_detection/dsp.rs"]
mod tests;
