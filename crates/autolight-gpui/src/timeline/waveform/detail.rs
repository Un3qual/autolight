use crate::processing::inputs::audio::{SourceKey, SourceSnapshot};
use autolight_audio::{source::WaveformSource, viewport::Viewport, waveform::Peak};
use std::{
    collections::{HashMap, VecDeque},
    ops::Range,
    sync::Arc,
};

use autolight_audio::waveform::detail::{DetailTile, TILE_FRAMES};
const BUDGET: usize = 8 * 1024 * 1024;
// Amortize foreground delivery without an unbounded read-ahead queue.
const BATCH_TILES: usize = 8;
const TILE_BYTES: usize = 16_384 * 8 * 63 / 32;

pub fn detail_resolution(source: &WaveformSource, view: &Viewport, scale: f64) -> u64 {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let target = source.sample_rate as f64 / (view.pixels_per_second * scale) / 2.0;
    [1, 2, 4, 8, 16, 32, 64]
        .into_iter()
        .find(|&n| n as f64 >= target)
        .unwrap_or(64)
}

pub fn for_visible_peaks(
    key: SourceKey,
    source: &WaveformSource,
    detail: &DetailCache,
    view: &Viewport,
    width: f64,
    scale: f64,
    mut paint: impl FnMut(u64, u64, Peak),
) {
    let (index, range) = source.visible_range(view, width, scale);
    let Some(level) = source.levels.get(index) else {
        return;
    };
    let resolution = detail_resolution(source, view, scale);
    let mut tile_index = None;
    let mut fine = None;
    for i in range {
        let start = i as u64 * level.frames_per_peak;
        let end = (start + level.frames_per_peak).min(source.frames);
        if level.frames_per_peak == 64 && resolution < 64 && tile_index != Some(start / TILE_FRAMES)
        {
            tile_index = Some(start / TILE_FRAMES);
            fine = detail
                .tile(key, start / TILE_FRAMES)
                .and_then(|tile| tile.peaks(resolution).map(|peaks| (tile.frames, peaks)));
        }
        let relative = start % TILE_FRAMES;
        if level.frames_per_peak == 64
            && resolution < 64
            && let Some((frames, peaks)) = fine
            && relative < frames
            && peaks.get((relative / resolution) as usize).is_some()
        {
            for frame in (start..end).step_by(resolution as usize) {
                let relative = frame % TILE_FRAMES;
                if relative < frames
                    && let Some(&peak) = peaks.get((relative / resolution) as usize)
                {
                    paint(frame, (frame + resolution).min(end), peak);
                }
            }
        } else {
            paint(start, end, level.peaks[i]);
        }
    }
}

#[derive(Clone)]
pub struct TileLoad {
    pub key: SourceKey,
    pub source: Arc<WaveformSource>,
    pub index: u64,
}
#[derive(Default)]
pub struct DetailCache {
    pub counters: crate::diagnostics::perf::CacheCounters,
    #[cfg(test)]
    tile_lookups: std::cell::Cell<usize>,
    sources: HashMap<SourceKey, Arc<WaveformSource>>,
    wanted: Vec<(SourceKey, Range<u64>)>,
    tiles: VecDeque<(SourceKey, Arc<DetailTile>)>,
    bytes: usize,
    active: Vec<(SourceKey, u64)>,
    errors: HashMap<SourceKey, String>,
    pub error: Option<String>,
}
impl DetailCache {
    pub fn set_sources(&mut self, sources: Vec<Arc<SourceSnapshot>>) {
        self.set_visible_sources(sources, |_| false);
    }
    pub fn set_visible_sources(
        &mut self,
        sources: Vec<Arc<SourceSnapshot>>,
        available: impl Fn(SourceKey) -> bool,
    ) {
        self.sources = sources
            .into_iter()
            .map(|s| (s.key, s.source.clone()))
            .collect();
        let before = self.tiles.len();
        self.tiles
            .retain(|(key, _)| self.sources.contains_key(key) || available(*key));
        self.counters.evict(before.saturating_sub(self.tiles.len()));
        self.bytes = self.tiles.iter().map(|(_, tile)| tile.bytes()).sum();
        self.errors.retain(|key, _| self.sources.contains_key(key));
        self.error = self.errors.values().next().cloned();
    }
    pub fn request(&mut self, view: &Viewport, width: f64, scale: f64) {
        self.wanted.clear();
        if !width.is_finite() || width <= 0.0 {
            return;
        }
        for (&key, source) in &self.sources {
            if detail_resolution(source, view, scale) >= 64 || source.levels.is_empty() {
                continue;
            }
            let first = (view.start_seconds * source.sample_rate as f64)
                .max(0.0)
                .min(source.frames as f64) as u64;
            let end = ((view.start_seconds + width / view.pixels_per_second)
                * source.sample_rate as f64)
                .ceil()
                .max(0.0)
                .min(source.frames as f64) as u64;
            self.wanted
                .push((key, first / TILE_FRAMES..end.div_ceil(TILE_FRAMES)));
        }
        if self
            .wanted
            .iter()
            .map(|(_, r)| r.end.saturating_sub(r.start))
            .sum::<u64>()
            > (BUDGET / TILE_BYTES) as u64
        {
            self.wanted.clear();
            return;
        }
        self.tiles.make_contiguous().sort_by_key(|(key, tile)| {
            self.wanted
                .iter()
                .any(|(k, r)| k == key && r.contains(&tile.index))
        });
    }
    pub fn next_batch(&mut self) -> Option<Vec<TileLoad>> {
        if !self.active.is_empty() {
            return None;
        }
        let mut loads = Vec::new();
        for (key, range) in &self.wanted {
            if self.errors.contains_key(key) {
                continue;
            }
            let Some(source) = self.sources.get(key) else {
                continue;
            };
            for index in range
                .clone()
                .filter(|i| !self.tiles.iter().any(|(k, t)| k == key && t.index == *i))
            {
                loads.push(TileLoad {
                    key: *key,
                    source: source.clone(),
                    index,
                });
                self.active.push((*key, index));
                if loads.len() == BATCH_TILES {
                    return Some(loads);
                }
            }
        }
        (!loads.is_empty()).then_some(loads)
    }
    pub fn finish(&mut self, load: &TileLoad, result: Result<DetailTile, String>) -> bool {
        let Some(index) = self
            .active
            .iter()
            .position(|a| *a == (load.key, load.index))
        else {
            return false;
        };
        self.active.swap_remove(index);
        if !self.sources.contains_key(&load.key) {
            return false;
        }
        match result {
            Ok(tile) => {
                let bytes = tile.bytes();
                while self.bytes + bytes > BUDGET {
                    if let Some((_, old)) = self.tiles.pop_front() {
                        self.bytes -= old.bytes();
                        self.counters.evict(1);
                    } else {
                        break;
                    }
                }
                self.bytes += bytes;
                self.tiles.push_back((load.key, Arc::new(tile)));
                true
            }
            Err(error) => {
                self.error = Some(error.clone());
                self.errors.insert(load.key, error);
                false
            }
        }
    }
    fn tile(&self, key: SourceKey, index: u64) -> Option<&DetailTile> {
        #[cfg(test)]
        self.tile_lookups.set(self.tile_lookups.get() + 1);
        let tile = self
            .tiles
            .iter()
            .find(|(k, t)| *k == key && t.index == index)
            .map(|(_, t)| t.as_ref());
        self.counters.observe(tile.is_some());
        tile
    }
    #[cfg(test)]
    pub fn peak(&self, key: SourceKey, frame: u64, resolution: u64) -> Option<Peak> {
        self.tile(key, frame / TILE_FRAMES)?.peak(frame, resolution)
    }
    pub fn retained_bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
#[path = "../../tests/timeline/waveform/detail.rs"]
mod tests;
