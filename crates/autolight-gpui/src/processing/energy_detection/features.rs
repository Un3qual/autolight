//! Reuse complete numerical features already owned by a layer result.
use super::{check_cancel, methods};
use crate::{
    app::workspace::Workspace,
    processing::{inputs::audio::InputSnapshot, job_progress::JobProgress},
};
use autolight_audio::source::WaveformSource;
use std::sync::{Arc, atomic::AtomicBool};

impl Workspace {
    pub(crate) fn reusable_energy_features(
        &self,
        input: &InputSnapshot,
    ) -> Option<Arc<methods::Profile>> {
        // Features depend on immutable PCM, not the consuming layer's binding or display settings.
        self.layers.curve_results().find_map(|(_, state)| {
            let output = state.output.as_ref()?;
            if output.audio_input.as_ref()?.key != input.audio.key {
                return None;
            }
            output.features().cloned()
        })
    }
}

pub(crate) fn load(
    source: &WaveformSource,
    reusable: Option<Arc<methods::Profile>>,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<Arc<methods::Profile>, String> {
    check_cancel(cancel)?;
    if let Some(features) = reusable {
        // A cache hit still validates the PCM format/domain and private-file version.
        // Checked publication revalidates the captured source after derivation.
        source.open_pcm()?;
        progress.indeterminate();
        Ok(Arc::new(features.fork()))
    } else {
        methods::analyze(source, cancel, progress).map(Arc::new)
    }
}

#[cfg(test)]
#[path = "../../tests/processing/energy_detection/reuse.rs"]
mod tests;
