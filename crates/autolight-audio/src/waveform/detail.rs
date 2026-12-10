//! Fine waveform peaks read on demand from an immutable audio source.
use super::peak_levels;
use super::{Peak, PeakLevel};
use crate::{pcm::read_samples, source::WaveformSource};

/// Audio frames in one fine-detail tile before the final partial tile.
pub const TILE_FRAMES: u64 = 16_384;

/// Peaks from all channels, pooled at resolutions from one to 32 audio frames.
pub struct DetailTile {
    pub index: u64,
    pub frames: u64,
    levels: Vec<PeakLevel>,
}
impl DetailTile {
    /// Borrows the pooled peaks for one available resolution within this tile.
    pub fn peaks(&self, resolution: u64) -> Option<&[Peak]> {
        self.levels
            .iter()
            .find(|l| l.frames_per_peak == resolution)
            .map(|l| l.peaks.as_slice())
    }
    /// Returns a peak at a global audio frame and an available frames-per-peak resolution.
    pub fn peak(&self, frame: u64, resolution: u64) -> Option<Peak> {
        let relative = frame.checked_sub(self.index * TILE_FRAMES)?;
        if relative >= self.frames {
            return None;
        }
        self.peaks(resolution)?
            .get((relative / resolution) as usize)
            .copied()
    }
    /// Stored peak bytes, preserving the caller's existing cache accounting.
    pub fn bytes(&self) -> usize {
        self.levels
            .iter()
            .map(|l| std::mem::size_of_val(l.peaks.as_slice()))
            .sum()
    }
}

/// Reads fine peaks from an immutable source without changing its frame domain.
///
/// # Errors
/// Rejects invalid tile positions, changed/truncated audio and PCM read/seek failures.
pub fn read_tile(source: &WaveformSource, index: u64) -> Result<DetailTile, String> {
    let start = index
        .checked_mul(TILE_FRAMES)
        .ok_or("Invalid detail tile")?;
    if start >= source.frames {
        return Err("Detail tile is beyond audio".into());
    }
    let mut reader = source.open_pcm()?;
    let spec = reader.spec();
    reader
        .seek(u32::try_from(start).map_err(|_| "Detail position is too large")?)
        .map_err(|e| format!("Cannot seek waveform detail: {e}"))?;
    let frames = TILE_FRAMES.min(source.frames - start);
    let mut peaks = Vec::with_capacity(frames as usize);
    let mut peak = Peak::EMPTY;
    let mut channel = 0;
    read_samples(&mut reader, frames * u64::from(spec.channels), |sample| {
        peak.include(sample);
        channel += 1;
        if channel == spec.channels {
            peaks.push(peak);
            peak = Peak::EMPTY;
            channel = 0;
        }
    })?;
    source.validate_audio(reader.into_inner().get_ref())?;
    Ok(DetailTile {
        index,
        frames,
        levels: peak_levels(peaks, 1, 32),
    })
}

#[cfg(test)]
#[path = "../tests/waveform_detail.rs"]
mod tests;
