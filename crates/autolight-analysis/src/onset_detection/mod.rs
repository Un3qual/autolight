//! SuperFlux strength analysis from validated PCM sources.
pub mod dsp;
use crate::{job_progress::JobProgress, pcm::read_chunks};
use autolight_audio::source::WaveformSource;
use dsp::{Stream, Strength};
use std::sync::atomic::{AtomicBool, Ordering};
pub const VERSION: &str = "autolight-superflux-v1";
fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Onset analysis cancelled.".into())
    } else {
        Ok(())
    }
}
pub fn analyze(
    source: &WaveformSource,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<Strength, String> {
    check_cancel(cancel)?;
    if source.duration_seconds() > 3600.0 {
        return Err("Onset analysis supports audio up to 60 minutes long.".into());
    }
    let mut reader = source.open_pcm()?;
    let spec = reader.spec();
    let mut stream = Stream::new(spec.sample_rate, spec.channels)?;
    read_chunks(
        &mut reader,
        source.frames,
        progress,
        || check_cancel(cancel),
        |samples| stream.push(samples),
    )?;
    check_cancel(cancel)?;
    progress.indeterminate();
    let result = stream.finish()?;
    source.validate_audio(reader.into_inner().get_ref())?;
    check_cancel(cancel)?;
    Ok(result)
}
#[cfg(test)]
#[path = "../tests/onset_detection/mod.rs"]
mod tests;
