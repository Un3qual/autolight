pub mod cache;
pub(super) mod overlay;
pub(super) mod paint;
pub mod palette;
pub mod raster;
pub(crate) mod ui;
mod workspace;
use crate::processing::inputs::audio::SourceKey;

pub use autolight_audio::spectrogram::Channel;
pub use autolight_audio::spectrogram::{
    ComputeSettings, FFT_SIZES, FLOOR, Overlap, TILE_COLUMNS, WindowFunction,
};

pub use crate::document::appearance::spectrogram::{
    DisplaySettings, FrequencyScale, Palette, Settings,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SpectralKey {
    pub source: SourceKey,
    pub compute: ComputeSettings,
    pub level: u8,
    pub index: u64,
}
impl SpectralKey {
    pub fn tile_key(self) -> autolight_audio::spectrogram::TileKey {
        autolight_audio::spectrogram::TileKey {
            compute: self.compute,
            level: self.level,
            index: self.index,
        }
    }
    pub fn frames_per_column(self) -> Option<u64> {
        self.tile_key().frames_per_column()
    }
}
#[derive(Debug)]
pub struct SpectralTile {
    pub key: SpectralKey,
    pub data: autolight_audio::spectrogram::Tile,
}

#[cfg(test)]
#[path = "../../tests/timeline/spectrogram_timeline.rs"]
mod timeline_tests;
