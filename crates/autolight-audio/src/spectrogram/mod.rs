//! Source-independent PCM/FFT spectrogram tiles. The caller owns caching and publication.
mod dsp;
pub use dsp::{pool_tiles, read_tile};

/// Maximum time columns in one tile.
pub const TILE_COLUMNS: u64 = 256;
/// Minimum stored power, corresponding to -160 dBFS.
pub const FLOOR: f32 = 1e-16;
/// Supported FFT window lengths in audio frames.
pub const FFT_SIZES: &[u16] = &[256, 512, 1024, 2048, 4096, 8192];

pub use crate::window::WindowFunction;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
/// Fraction of successive FFT windows shared in time.
pub enum Overlap {
    None,
    Half,
    #[default]
    ThreeQuarters,
    SevenEighths,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
/// Mono/stereo power averaging or explicit stereo signal selection.
pub enum Channel {
    #[default]
    Combined,
    Left,
    Right,
    Mid,
    Side,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// Numerical analysis settings, independent of display and source identity.
pub struct ComputeSettings {
    pub fft_size: u16,
    pub window: WindowFunction,
    pub overlap: Overlap,
    pub channel: Channel,
}
impl Default for ComputeSettings {
    fn default() -> Self {
        Self {
            fft_size: 2048,
            window: WindowFunction::default(),
            overlap: Overlap::default(),
            channel: Channel::default(),
        }
    }
}
impl ComputeSettings {
    /// Distance between FFT window centers in audio frames.
    pub fn hop(self) -> u64 {
        u64::from(self.fft_size)
            / match self.overlap {
                Overlap::None => 1,
                Overlap::Half => 2,
                Overlap::ThreeQuarters => 4,
                Overlap::SevenEighths => 8,
            }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// A numerical tile request. The caller supplies and identifies its source separately.
pub struct TileKey {
    pub compute: ComputeSettings,
    /// Overview level: each column pools `2^level` successive FFT powers by maximum.
    pub level: u8,
    /// Tile index in the source's global audio frame domain.
    pub index: u64,
}
impl TileKey {
    /// Time span of one column, or `None` when the level overflows.
    pub fn frames_per_column(self) -> Option<u64> {
        self.compute
            .hop()
            .checked_mul(1_u64.checked_shl(u32::from(self.level))?)
    }
}
#[derive(Debug)]
/// Window-normalized power in row-major time-column/frequency-bin order.
pub struct Tile {
    pub key: TileKey,
    pub first_frame: u64,
    pub frames_per_column: u64,
    pub columns: usize,
    pub bins: usize,
    pub powers: Vec<f32>,
}
impl Tile {
    /// Pools adjacent aligned tiles into one overview level without repeating FFTs.
    /// The caller must establish common source provenance and complete EOF coverage.
    /// Returns `None` for incompatible/incomplete geometry or invalid powers.
    ///
    /// # Errors
    /// Returns an error if canceled before or during pooling.
    pub fn coarsen(
        &self,
        next: Option<&Self>,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<Option<Self>, String> {
        let check = || {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                Err("Spectrogram canceled".to_owned())
            } else {
                Ok(())
            }
        };
        check()?;
        let valid = |tile: &Self| {
            FFT_SIZES.contains(&tile.key.compute.fft_size)
                && tile.columns > 0
                && tile.columns <= TILE_COLUMNS as usize
                && tile.bins == usize::from(tile.key.compute.fft_size) / 2 + 1
                && tile.columns.checked_mul(tile.bins) == Some(tile.powers.len())
                && tile.key.frames_per_column() == Some(tile.frames_per_column)
                && tile
                    .key
                    .index
                    .checked_mul(TILE_COLUMNS)
                    .and_then(|n| n.checked_mul(tile.frames_per_column))
                    == Some(tile.first_frame)
        };
        if !self.key.index.is_multiple_of(2)
            || !valid(self)
            || next.is_some_and(|next| {
                self.columns != TILE_COLUMNS as usize
                    || !valid(next)
                    || next.key.compute != self.key.compute
                    || next.key.level != self.key.level
                    || self.key.index.checked_add(1) != Some(next.key.index)
            })
        {
            return Ok(None);
        }
        let Some(level) = self.key.level.checked_add(1) else {
            return Ok(None);
        };
        let key = TileKey {
            level,
            index: self.key.index / 2,
            ..self.key
        };
        let Some(frames_per_column) = key.frames_per_column() else {
            return Ok(None);
        };
        let fine_columns = self.columns + next.map_or(0, |t| t.columns);
        let columns = fine_columns.div_ceil(2);
        let mut powers = vec![FLOOR; columns * self.bins];
        for column in 0..columns {
            check()?;
            for bin in 0..self.bins {
                for fine in column * 2..(column * 2 + 2).min(fine_columns) {
                    let power = if fine < self.columns {
                        self.power(fine, bin)
                    } else {
                        next.map_or(FLOOR, |t| t.power(fine - self.columns, bin))
                    };
                    if !power.is_finite() || power < FLOOR {
                        return Ok(None);
                    }
                    let value = &mut powers[column * self.bins + bin];
                    *value = value.max(power);
                }
            }
        }
        check()?;
        Ok(Some(Self {
            key,
            first_frame: self.first_frame,
            frames_per_column,
            columns,
            bins: self.bins,
            powers,
        }))
    }
    /// Power at a valid time column and frequency bin.
    ///
    /// # Panics
    /// Panics if the resulting flat index is outside `powers`.
    pub fn power(&self, column: usize, bin: usize) -> f32 {
        self.powers[column * self.bins + bin]
    }
    /// Retained power-buffer capacity in bytes, for caller-owned cache accounting.
    pub fn bytes(&self) -> usize {
        self.powers.capacity() * size_of::<f32>()
    }
}

#[cfg(test)]
#[path = "../tests/spectrogram.rs"]
mod tests;
