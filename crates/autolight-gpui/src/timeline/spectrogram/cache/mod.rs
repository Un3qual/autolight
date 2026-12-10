//! Bounded spectral/raster cache with request, work and presentation operations.
mod presentation;
mod request;
mod work;

use super::{
    Settings, SpectralKey, SpectralTile,
    raster::{RasterKey, RasterTile},
};
use crate::{layers::LayerId, processing::inputs::audio::SourceKey};
use autolight_audio::source::WaveformSource;
use gpui_kit::RenderImage;
use request::LayerRequest;
pub use request::ViewRequest;
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, atomic::Ordering},
};
pub use work::{RasterWork, SpectralWork};

pub struct PaintTile {
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub image: Arc<RenderImage>,
}
const SPECTRAL_BUDGET: usize = 64 * 1024 * 1024;
// Bound transient FFT buffers while allowing independent visible tiles to progress.
const SPECTRAL_WORKERS: usize = 2;
// Reserve one maximum-size 4 MiB completion while retired images await the next frame.
const RASTER_BUDGET: usize = 28 * 1024 * 1024;
#[derive(Clone)]
pub struct FinerTiles {
    first: Arc<SpectralTile>,
    next: Option<Arc<SpectralTile>>,
}
#[derive(Default)]
pub struct Cache {
    #[cfg(test)]
    pub clear_calls: usize,
    pub counters: crate::diagnostics::perf::CacheCounters,
    layers: HashMap<LayerId, LayerRequest>,
    planned_view: Option<(f64, f64, f64)>,
    planned_layers: Vec<LayerId>,
    sources: HashMap<SourceKey, Arc<WaveformSource>>,
    wanted: Vec<RasterKey>,
    spectra: VecDeque<Arc<SpectralTile>>,
    rasters: VecDeque<RasterTile>,
    spectral_bytes: usize,
    raster_bytes: usize,
    retired_bytes: usize,
    retired: Vec<Arc<RenderImage>>,
    active_spectral: Vec<SpectralWork>,
    active_raster: Option<RasterWork>,
    spectral_errors: HashMap<SpectralKey, String>,
    raster_errors: HashMap<RasterKey, String>,
}

impl Cache {
    pub fn clear(&mut self) {
        #[cfg(test)]
        {
            self.clear_calls += 1;
        }
        for w in &self.active_spectral {
            w.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(w) = &self.active_raster {
            w.cancel.store(true, Ordering::Relaxed);
        }
        self.layers.clear();
        self.planned_view = None;
        self.planned_layers.clear();
        self.sources.clear();
        self.wanted.clear();
        self.counters.evict(self.spectra.len());
        self.spectra.clear();
        self.spectral_bytes = 0;
        while let Some(t) = self.rasters.pop_front() {
            self.retire(t);
        }
        self.spectral_errors.clear();
        self.raster_errors.clear();
    }
    pub fn retained_bytes(&self) -> (usize, usize) {
        (self.spectral_bytes, self.raster_bytes + self.retired_bytes)
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        for w in &self.active_spectral {
            w.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(w) = &self.active_raster {
            w.cancel.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/timeline/spectrogram_cache.rs"]
mod tests;
