//! Embedded Beat This! full-model inference returning validated analysis events.
mod model;
use autolight_analysis::beat_detection::Detection;
use autolight_audio::{pcm::read_samples, source::WaveformSource};
use std::sync::atomic::{AtomicBool, Ordering};
fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Analysis cancelled.".into())
    } else {
        Ok(())
    }
}

/// Runs the embedded full model and fits its events to a constant grid.
///
/// Call on a worker: model setup and inference block the calling thread. The
/// input snapshot is checked before reading and again before returning results.
pub fn analyze(
    source: &WaveformSource,
    cancel: &AtomicBool,
    progress: &autolight_audio::job_progress::JobProgress,
) -> Result<Detection, String> {
    check_cancel(cancel)?;
    if source.duration_seconds() > 3600.0 {
        return Err(
            "Analyze audio up to 60 minutes long; longer audio can use a manual grid.".into(),
        );
    }
    let mut reader = source.open_pcm()?;
    let spec = reader.spec();
    let mut tracker =
        model::tracker(cancel).map_err(|e| format!("Could not load beat model: {e}"))?;
    check_cancel(cancel)?;
    let mut stream = tracker
        .stream(spec.sample_rate)
        .map_err(|e| format!("Could not analyze beats: {e}"))?;
    let mut remaining = source.frames;
    let mut mono = Vec::with_capacity(spec.sample_rate as usize);
    let mut energy = 0.0_f64;
    progress.report(0, source.frames);
    while remaining > 0 {
        check_cancel(cancel)?;
        let frames = remaining.min(u64::from(spec.sample_rate));
        mono.clear();
        let mut channel = 0;
        let mut sum = 0.0;
        read_samples(&mut reader, frames * u64::from(spec.channels), |sample| {
            sum += sample / f32::from(spec.channels);
            channel += 1;
            if channel == spec.channels {
                mono.push(sum);
                energy += f64::from(sum).powi(2);
                channel = 0;
                sum = 0.0;
            }
        })?;
        stream
            .push(&mono)
            .map_err(|e| format!("Could not analyze beats: {e}"))?;
        remaining -= frames;
        progress.report(source.frames - remaining, source.frames);
    }
    let file = reader.into_inner().into_inner();
    source.validate_audio(&file)?;
    check_cancel(cancel)?;
    if energy / source.frames.max(1) as f64 <= 1e-12 {
        return Err("Audio is silent. Set a grid manually or import another track.".into());
    }
    progress.indeterminate();
    let result = stream
        .finish()
        .map_err(|e| format!("Could not analyze beats: {e}"))?;
    check_cancel(cancel)?;
    source.validate_audio(&file)?;
    Detection::from_events(result.beats, result.downbeats, source.duration_seconds())
}
#[cfg(test)]
#[path = "../tests/beat_detection/mod.rs"]
mod tests;
