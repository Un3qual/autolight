use super::super::{
    DisplaySettings, TILE_COLUMNS,
    raster::{RasterKey, RasterTile},
};
use super::{Cache, PaintTile, ViewRequest};
use crate::layers::LayerId;
use gpui_kit::RenderImage;
use std::sync::Arc;

pub(super) fn presentation_matches(key: RasterKey, row: &ViewRequest) -> bool {
    key.spectral.source == row.source.key
        && key.spectral.compute == row.settings.compute
        && key.display == row.settings.display
        && key.height == row.height
        && key.scale_bits == row.scale_bits
}

impl Cache {
    pub(super) fn retire(&mut self, tile: RasterTile) {
        self.counters.evict(1);
        self.raster_bytes -= tile.bytes;
        self.retired_bytes += tile.bytes;
        self.retired.push(tile.image);
    }
    fn presentation(&self, layer: LayerId) -> Option<&ViewRequest> {
        let l = self.layers.get(&layer)?;
        let complete = l.keys.iter().all(|k| {
            self.rasters.iter().any(|r| r.key == *k) && !self.raster_errors.contains_key(k)
        });
        Some(
            l.fallback
                .as_ref()
                .filter(|f| {
                    !complete
                        && self.rasters.iter().any(|r| {
                            presentation_matches(r.key, f)
                                && !self.raster_errors.contains_key(&r.key)
                        })
                })
                .unwrap_or(&l.row),
        )
    }
    pub fn display(&self, layer: LayerId) -> Option<DisplaySettings> {
        self.presentation(layer).map(|r| r.settings.display)
    }
    pub fn images(&self, layer: LayerId) -> Vec<PaintTile> {
        let Some(l) = self.layers.get(&layer) else {
            return Vec::new();
        };
        let Some(presentation) = self.presentation(layer) else {
            return Vec::new();
        };
        let mut images: Vec<_> = self
            .rasters
            .iter()
            .filter_map(|t| {
                let k = t.key;
                if !presentation_matches(k, presentation) || self.raster_errors.contains_key(&k) {
                    return None;
                }
                let fpc = k.spectral.frames_per_column()?;
                let first = k
                    .spectral
                    .index
                    .checked_mul(TILE_COLUMNS)?
                    .checked_mul(fpc)?;
                let start = (first as f64 - k.spectral.compute.hop() as f64 / 2.0)
                    / f64::from(l.row.source.source.sample_rate);
                let end = start
                    + f64::from(t.image.size(0).width.0) * fpc as f64
                        / f64::from(l.row.source.source.sample_rate);
                (end > l.start && start < l.end).then(|| {
                    (
                        k.spectral.level,
                        PaintTile {
                            start_seconds: start,
                            end_seconds: end,
                            image: t.image.clone(),
                        },
                    )
                })
            })
            .collect();
        // Settings change as one visible view; compatible coarse tiles still backfill navigation.
        images.sort_by_key(|(level, _)| std::cmp::Reverse(*level));
        images.into_iter().map(|(_, t)| t).collect()
    }
    pub fn image_failed(&mut self, image: &RenderImage, error: String) {
        if let Some(index) = self.rasters.iter().position(|r| r.image.id == image.id) {
            let tile = self.rasters.remove(index).unwrap();
            self.raster_errors.insert(tile.key, error);
            self.retire(tile);
        }
    }
    pub fn drain_evicted(&mut self) -> Vec<Arc<RenderImage>> {
        self.retired_bytes = 0;
        std::mem::take(&mut self.retired)
    }
}
