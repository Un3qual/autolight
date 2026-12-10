use crate::job_progress::JobProgress;
use autolight_audio::pcm::{PcmReader, read_samples};
use std::io::Read;

/// Callers validate the format and retain the reader for final source revalidation.
pub(crate) fn read_chunks<R: Read>(
    reader: &mut PcmReader<R>,
    frames: u64,
    progress: &JobProgress,
    mut checkpoint: impl FnMut() -> Result<(), String>,
    mut consume: impl FnMut(&[f32]) -> Result<(), String>,
) -> Result<(), String> {
    let spec = reader.spec();
    let mut remaining = frames;
    let mut samples =
        Vec::with_capacity(spec.sample_rate as usize * usize::from(spec.channels) / 10 + 8);
    progress.report(0, frames);
    while remaining > 0 {
        checkpoint()?;
        samples.clear();
        let count = remaining.min(u64::from(spec.sample_rate) / 10);
        read_samples(reader, count * u64::from(spec.channels), |sample| {
            samples.push(sample)
        })?;
        consume(&samples)?;
        remaining -= count;
        progress.report(frames - remaining, frames);
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/pcm.rs"]
mod tests;
