use super::super::{TILE_COLUMNS, raster::RasterKey};
use super::{Cache, RASTER_BUDGET, SPECTRAL_BUDGET, Settings, SpectralKey};
use crate::{layers::LayerId, processing::inputs::audio::SourceSnapshot};
use autolight_audio::{source::WaveformSource, viewport::Viewport};
use std::{collections::HashSet, sync::atomic::Ordering};

#[derive(Clone)]
pub struct ViewRequest {
    pub layer: LayerId,
    pub source: std::sync::Arc<SourceSnapshot>,
    pub settings: Settings,
    pub height: u32,
    pub scale_bits: u32,
}
impl ViewRequest {
    fn matches(&self, previous: &Self) -> bool {
        self.source.key == previous.source.key
            && std::sync::Arc::ptr_eq(&self.source.source, &previous.source.source)
            && self.settings == previous.settings
            && self.height == previous.height
            && self.scale_bits == previous.scale_bits
    }
}
pub(super) struct LayerRequest {
    pub(super) row: ViewRequest,
    pub(super) fallback: Option<ViewRequest>,
    pub(super) keys: Vec<RasterKey>,
    pub(super) start: f64,
    pub(super) end: f64,
}
pub(super) fn columns(key: SpectralKey, source: &WaveformSource) -> usize {
    let Some(fpc) = key.frames_per_column() else {
        return 0;
    };
    let Some(first) = key
        .index
        .checked_mul(TILE_COLUMNS)
        .and_then(|n| n.checked_mul(fpc))
    else {
        return 0;
    };
    source
        .frames
        .saturating_sub(first)
        .div_ceil(fpc)
        .min(TILE_COLUMNS) as usize
}
fn row_keys(row: &ViewRequest, view: &Viewport, width: f64, level: u8) -> Vec<RasterKey> {
    let compute = row.settings.compute;
    let sr = f64::from(row.source.source.sample_rate);
    if view.start_seconds >= row.source.source.duration_seconds() {
        return Vec::new();
    }
    let mut spectral = SpectralKey {
        source: row.source.key,
        compute,
        level,
        index: 0,
    };
    let Some(span) = spectral
        .frames_per_column()
        .and_then(|f| f.checked_mul(TILE_COLUMNS))
    else {
        return Vec::new();
    };
    let first = ((view.start_seconds * sr + compute.hop() as f64 / 2.0).max(0.0) as u64)
        .min(row.source.source.frames - 1)
        / span;
    let end = (((view.start_seconds + width / view.pixels_per_second) * sr
        + compute.hop() as f64 / 2.0)
        .ceil()
        .max(0.0) as u64)
        .min(row.source.source.frames)
        .div_ceil(span)
        .max(first + 1);
    (first..end)
        .filter_map(|index| {
            spectral.index = index;
            (columns(spectral, &row.source.source) > 0).then_some(RasterKey {
                spectral,
                display: row.settings.display,
                height: row.height,
                scale_bits: row.scale_bits,
            })
        })
        .collect()
}

#[derive(Default)]
struct Cost {
    spectral_keys: HashSet<SpectralKey>,
    raster_keys: HashSet<RasterKey>,
    spectral: usize,
    raster: usize,
}
impl Cost {
    fn within_budget(spectral: usize, raster: usize) -> bool {
        spectral <= SPECTRAL_BUDGET && raster <= RASTER_BUDGET
    }

    fn clear(&mut self) {
        self.spectral_keys.clear();
        self.raster_keys.clear();
        self.spectral = 0;
        self.raster = 0;
    }

    /// Count a raster once and share the spectral charge across matching display keys.
    fn admit(&mut self, key: RasterKey, columns: usize, prefetch: bool) -> bool {
        let spectral = columns * (usize::from(key.spectral.compute.fft_size) / 2 + 1) * 4;
        let raster = columns * key.height as usize * 4;
        if prefetch {
            let new_spectral = !self.spectral_keys.contains(&key.spectral);
            if columns == 0
                || !Self::within_budget(
                    self.spectral + usize::from(new_spectral) * spectral,
                    self.raster + raster,
                )
            {
                return false;
            }
        }
        if !self.raster_keys.insert(key) {
            return false;
        }
        if self.spectral_keys.insert(key.spectral) {
            self.spectral += spectral;
        }
        self.raster += raster;
        true
    }
}

impl Cache {
    /// Returns whether the normalized demand required a new plan.
    pub fn request(&mut self, rows: Vec<ViewRequest>, view: &Viewport, width: f64) -> bool {
        let mut rows: Vec<_> = rows
            .into_iter()
            .filter(|r| {
                r.height > 0 && r.source.source.frames > 0 && r.source.source.sample_rate > 0
            })
            .map(|mut r| {
                r.settings = r
                    .settings
                    .resolved(r.source.source.sample_rate, r.source.source.channels);
                r.height = r.height.min(4096);
                let scale = f32::from_bits(r.scale_bits);
                if !scale.is_finite() || scale <= 0.0 {
                    r.scale_bits = 1.0_f32.to_bits();
                }
                r
            })
            .collect();
        if !width.is_finite()
            || width <= 0.0
            || !view.start_seconds.is_finite()
            || !view.pixels_per_second.is_finite()
            || view.pixels_per_second <= 0.0
        {
            rows.clear();
        }
        let geometry = if rows.is_empty() {
            (0.0, 0.0, 0.0)
        } else {
            (view.start_seconds, view.pixels_per_second, width)
        };
        if self.planned_view == Some(geometry)
            && self.layers.len() == rows.len()
            && self
                .planned_layers
                .iter()
                .copied()
                .eq(rows.iter().map(|r| r.layer))
            && rows
                .iter()
                .all(|r| self.layers.get(&r.layer).is_some_and(|l| r.matches(&l.row)))
        {
            for layer in self.layers.values_mut() {
                if layer.fallback.is_some()
                    && !layer.keys.is_empty()
                    && layer
                        .keys
                        .iter()
                        .all(|k| self.rasters.iter().any(|r| r.key == *k))
                {
                    layer.fallback = None;
                }
            }
            self.observe_requests();
            return false;
        }
        self.planned_view = Some(geometry);
        self.planned_layers.clear();
        self.planned_layers.extend(rows.iter().map(|r| r.layer));
        self.sources = rows
            .iter()
            .map(|r| (r.source.key, r.source.source.clone()))
            .collect();
        let mut levels: Vec<u8> = rows
            .iter()
            .map(|r| {
                let target = f64::from(r.source.source.sample_rate)
                    / (view.pixels_per_second * f64::from(f32::from_bits(r.scale_bits)));
                (target / r.settings.compute.hop() as f64)
                    .max(1.0)
                    .log2()
                    .floor()
                    .clamp(0.0, 32.0) as u8
            })
            .collect();
        let mut cost = Cost::default();
        let visible = loop {
            let visible = rows
                .iter()
                .zip(&levels)
                .map(|(r, &l)| row_keys(r, view, width, l))
                .collect::<Vec<_>>();
            cost.clear();
            self.wanted.clear();
            for &key in visible.iter().flatten() {
                let n = columns(key.spectral, &self.sources[&key.spectral.source]);
                if cost.admit(key, n, false) {
                    self.wanted.push(key);
                }
            }
            if Cost::within_budget(cost.spectral, cost.raster) || levels.iter().all(|&l| l >= 32) {
                break visible;
            }
            for l in &mut levels {
                *l = (*l + 1).min(32);
            }
        };
        let mut previous = std::mem::take(&mut self.layers);
        for (row, keys) in rows.into_iter().zip(visible) {
            let fallback = previous.remove(&row.layer).and_then(|old| {
                let completed = !old.keys.is_empty()
                    && old
                        .keys
                        .iter()
                        .all(|k| self.rasters.iter().any(|r| r.key == *k));
                let fallback = if completed {
                    Some(old.row)
                } else {
                    old.fallback
                };
                fallback.filter(|f| {
                    f.source.key == row.source.key
                        && (f.settings != row.settings
                            || f.height != row.height
                            || f.scale_bits != row.scale_bits)
                })
            });
            self.layers.insert(
                row.layer,
                LayerRequest {
                    row,
                    fallback,
                    keys,
                    start: view.start_seconds,
                    end: view.start_seconds + width / view.pixels_per_second,
                },
            );
        }
        for i in 0..self.wanted.len() {
            let k = self.wanted[i];
            for index in [
                k.spectral.index.checked_sub(1),
                k.spectral.index.checked_add(1),
            ]
            .into_iter()
            .flatten()
            {
                let mut adjacent = k;
                adjacent.spectral.index = index;
                let n = columns(adjacent.spectral, &self.sources[&adjacent.spectral.source]);
                if cost.admit(adjacent, n, true) {
                    self.wanted.push(adjacent);
                }
            }
        }
        for w in &self.active_spectral {
            if !cost.spectral_keys.contains(&w.key) {
                w.cancel.store(true, Ordering::Relaxed);
            }
        }
        if let Some(w) = &self.active_raster
            && !cost.raster_keys.contains(&w.key)
        {
            w.cancel.store(true, Ordering::Relaxed);
        }
        self.spectral_errors.retain(|k, _| {
            self.layers
                .values()
                .any(|l| l.row.source.key == k.source && l.row.settings.compute == k.compute)
        });
        self.raster_errors.retain(|k, _| {
            self.layers.values().any(|l| {
                l.row.source.key == k.spectral.source
                    && l.row.settings.compute == k.spectral.compute
                    && l.row.settings.display == k.display
                    && l.row.height == k.height
                    && l.row.scale_bits == k.scale_bits
            })
        });
        self.observe_requests();
        true
    }

    fn observe_requests(&self) {
        for key in &self.wanted {
            self.counters
                .observe(self.rasters.iter().any(|t| t.key == *key));
        }
    }
}
