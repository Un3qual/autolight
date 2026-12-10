//! Section descriptors and timbre, energy, recurrence and Sonara analysis.
pub mod dsp;
mod sonara;
use crate::pcm::read_chunks;
use autolight_audio::source::WaveformSource;
use dsp::{Profile, Stream};
use std::sync::atomic::{AtomicBool, Ordering};
fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Section analysis cancelled.".into())
    } else {
        Ok(())
    }
}
pub fn analyze(
    source: &WaveformSource,
    cancel: &AtomicBool,
    progress: &crate::job_progress::JobProgress,
) -> Result<Profile, String> {
    analyze_profile(source, false, cancel, progress)
}
pub fn analyze_profile(
    source: &WaveformSource,
    include_sonara: bool,
    cancel: &AtomicBool,
    progress: &crate::job_progress::JobProgress,
) -> Result<Profile, String> {
    check_cancel(cancel)?;
    if source.duration_seconds() > 3600.0 {
        return Err("Section analysis supports audio up to 60 minutes long.".into());
    }
    let mut native = if include_sonara {
        Some(sonara::Stream::new(
            source.sample_rate,
            source.channels,
            source.duration_seconds(),
        )?)
    } else {
        None
    };
    let mut reader = source.open_pcm()?;
    let spec = reader.spec();
    let mut stream = Stream::new(spec.sample_rate, spec.channels)?;
    read_chunks(
        &mut reader,
        source.frames,
        progress,
        || check_cancel(cancel),
        |samples| {
            stream.push(samples, cancel)?;
            if let Some(native) = &mut native {
                native.push(samples, cancel)?;
            }
            Ok(())
        },
    )?;
    progress.indeterminate();
    let mut profile = stream.finish(cancel)?;
    let audio = reader.into_inner();
    source.validate_audio(audio.get_ref())?;
    if let Some(native) = native {
        profile.sonara_boundaries = Some(native.finish(cancel)?);
        source.validate_audio(audio.get_ref())?;
    }
    check_cancel(cancel)?;
    Ok(profile)
}
