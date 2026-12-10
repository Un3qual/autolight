use super::super::raster::{RasterKey, RasterTile};
use super::{
    Cache, FinerTiles, RASTER_BUDGET, SPECTRAL_BUDGET, SPECTRAL_WORKERS, SpectralKey, SpectralTile,
    presentation::presentation_matches, request::columns,
};
use crate::{
    layers::LayerId,
    processing::{job_progress::JobProgress, jobs::Outcome},
};
use autolight_audio::source::WaveformSource;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone)]
pub struct SpectralWork {
    pub key: SpectralKey,
    pub source: Arc<WaveformSource>,
    pub cancel: Arc<AtomicBool>,
    pub progress: JobProgress,
    pub finer: Option<FinerTiles>,
}
impl SpectralWork {
    pub fn run(&self) -> Result<autolight_audio::spectrogram::Tile, String> {
        if let Some(finer) = &self.finer
            && let Some(tile) = autolight_audio::spectrogram::pool_tiles(
                &self.source,
                self.key.tile_key(),
                &finer.first.data,
                finer.next.as_ref().map(|t| &t.data),
                &self.cancel,
                &self.progress,
            )?
        {
            return Ok(tile);
        }
        autolight_audio::spectrogram::read_tile(
            &self.source,
            self.key.tile_key(),
            &self.cancel,
            &self.progress,
        )
    }
}
#[derive(Clone)]
pub struct RasterWork {
    pub key: RasterKey,
    pub tile: Arc<SpectralTile>,
    pub sample_rate: u32,
    pub cancel: Arc<AtomicBool>,
}

impl Cache {
    pub fn next_spectral(&mut self) -> Option<SpectralWork> {
        if self.active_spectral.len() >= SPECTRAL_WORKERS {
            return None;
        }
        let key = self.wanted.iter().map(|k| k.spectral).find(|k| {
            !self.spectral_errors.contains_key(k)
                && !self.spectra.iter().any(|t| t.key == *k)
                && !self.active_spectral.iter().any(|w| w.key == *k)
        })?;
        let work = SpectralWork {
            finer: self.finer_tiles(key),
            key,
            source: self.sources.get(&key.source)?.clone(),
            cancel: Arc::new(AtomicBool::new(false)),
            progress: JobProgress::default(),
        };
        self.active_spectral.push(work.clone());
        Some(work)
    }
    fn finer_tiles(&self, key: SpectralKey) -> Option<FinerTiles> {
        let fine = SpectralKey {
            level: key.level.checked_sub(1)?,
            index: key.index.checked_mul(2)?,
            ..key
        };
        let source = self.sources.get(&key.source)?;
        let first = self
            .spectra
            .iter()
            .find(|t| t.key == fine && t.data.columns == columns(fine, source))?
            .clone();
        let next_key = SpectralKey {
            index: fine.index.checked_add(1)?,
            ..fine
        };
        let next = if columns(next_key, source) > 0 {
            Some(
                self.spectra
                    .iter()
                    .find(|t| t.key == next_key && t.data.columns == columns(next_key, source))?
                    .clone(),
            )
        } else {
            None
        };
        Some(FinerTiles { first, next })
    }
    pub fn finish_spectral(
        &mut self,
        work: &SpectralWork,
        result: Result<autolight_audio::spectrogram::Tile, String>,
    ) -> Outcome {
        let rejected = if result.is_ok() {
            Outcome::Discarded
        } else {
            Outcome::Failed
        };
        let Some(index) = self
            .active_spectral
            .iter()
            .position(|w| w.key == work.key && Arc::ptr_eq(&w.cancel, &work.cancel))
        else {
            return outcome(rejected, &work.cancel);
        };
        self.active_spectral.swap_remove(index);
        if work.cancel.load(Ordering::Relaxed)
            || !self.wanted.iter().any(|k| k.spectral == work.key)
        {
            return outcome(rejected, &work.cancel);
        }
        let disposition = match result {
            Ok(data) if data.key == work.key.tile_key() => {
                self.spectral_bytes += data.bytes();
                self.spectra.push_back(Arc::new(SpectralTile {
                    key: work.key,
                    data,
                }));
                while self.spectral_bytes > SPECTRAL_BUDGET {
                    let i = self
                        .spectra
                        .iter()
                        .position(|t| !self.wanted.iter().any(|k| k.spectral == t.key))
                        .unwrap_or(0);
                    if let Some(t) = self.spectra.remove(i) {
                        self.spectral_bytes -= t.data.bytes();
                        self.counters.evict(1);
                    } else {
                        break;
                    }
                }
                Outcome::Published
            }
            Ok(_) => {
                self.spectral_errors.insert(
                    work.key,
                    "Spectrogram result does not match its request".into(),
                );
                Outcome::Discarded
            }
            Err(e) => {
                self.spectral_errors.insert(work.key, e);
                Outcome::Failed
            }
        };
        outcome(disposition, &work.cancel)
    }
    pub fn next_raster(&mut self) -> Option<RasterWork> {
        if self.active_raster.is_some() || !self.retired.is_empty() {
            return None;
        }
        for &key in &self.wanted {
            if self.raster_errors.contains_key(&key) || self.rasters.iter().any(|r| r.key == key) {
                continue;
            }
            let Some(tile) = self.spectra.iter().find(|t| t.key == key.spectral) else {
                continue;
            };
            let work = RasterWork {
                key,
                tile: tile.clone(),
                sample_rate: self.sources.get(&key.spectral.source)?.sample_rate,
                cancel: Arc::new(AtomicBool::new(false)),
            };
            self.active_raster = Some(work.clone());
            return Some(work);
        }
        None
    }
    pub fn finish_raster(
        &mut self,
        work: &RasterWork,
        result: Result<RasterTile, String>,
    ) -> Outcome {
        let rejected = if result.is_ok() {
            Outcome::Discarded
        } else {
            Outcome::Failed
        };
        if self
            .active_raster
            .take_if(|w| w.key == work.key && Arc::ptr_eq(&w.cancel, &work.cancel))
            .is_none()
        {
            return outcome(rejected, &work.cancel);
        }
        if work.cancel.load(Ordering::Relaxed) || !self.wanted.contains(&work.key) {
            return outcome(rejected, &work.cancel);
        }
        let disposition = match result {
            Ok(tile) if tile.key == work.key => {
                self.raster_bytes += tile.bytes;
                self.rasters.push_back(tile);
                while self.raster_bytes > RASTER_BUDGET {
                    let i = self
                        .rasters
                        .iter()
                        .position(|t| {
                            !self.wanted.contains(&t.key)
                                && !self.layers.values().any(|l| {
                                    l.fallback
                                        .as_ref()
                                        .is_some_and(|f| presentation_matches(t.key, f))
                                })
                        })
                        // Keep the cache bounded even if old/new views together exceed it.
                        .or_else(|| {
                            self.rasters
                                .iter()
                                .position(|t| !self.wanted.contains(&t.key))
                        })
                        .unwrap_or(0);
                    if let Some(t) = self.rasters.remove(i) {
                        self.retire(t);
                    } else {
                        break;
                    }
                }
                Outcome::Published
            }
            Ok(_) => {
                self.raster_errors.insert(
                    work.key,
                    "Spectrogram image does not match its request".into(),
                );
                Outcome::Discarded
            }
            Err(e) => {
                self.raster_errors.insert(work.key, e);
                Outcome::Failed
            }
        };
        outcome(disposition, &work.cancel)
    }
    pub fn pending(&self, layer: LayerId) -> bool {
        self.layers.get(&layer).is_some_and(|l| {
            l.keys.iter().any(|k| {
                !self.rasters.iter().any(|r| r.key == *k)
                    && !self.spectral_errors.contains_key(&k.spectral)
                    && !self.raster_errors.contains_key(k)
            })
        })
    }
    pub fn progress(&self, layer: LayerId) -> Option<f32> {
        let l = self.layers.get(&layer)?;
        if l.keys.is_empty() || self.error(layer).is_some() {
            return None;
        }
        let ready = l
            .keys
            .iter()
            .filter(|k| self.rasters.iter().any(|r| r.key == **k))
            .count();
        Some(ready as f32 / l.keys.len() as f32 * 100.0)
    }
    pub fn error(&self, layer: LayerId) -> Option<&str> {
        self.layers.get(&layer)?.keys.iter().find_map(|k| {
            self.spectral_errors
                .get(&k.spectral)
                .or_else(|| self.raster_errors.get(k))
                .map(String::as_str)
        })
    }
    pub fn retry(&mut self, layer: LayerId) {
        if let Some(l) = self.layers.get(&layer) {
            for k in &l.keys {
                self.spectral_errors.remove(&k.spectral);
                self.raster_errors.remove(k);
            }
        }
    }
}

fn outcome(disposition: Outcome, cancelled: &AtomicBool) -> Outcome {
    if cancelled.load(Ordering::Relaxed) {
        Outcome::Cancelled
    } else {
        disposition
    }
}
