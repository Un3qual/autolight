use autolight_analysis::beat_grid::BeatGrid;
use autolight_audio::viewport::Viewport;

/// Keep the phase reference inside the source or first bar without changing
/// which lines begin bars. Whole-bar wrapping lets the grid move before zero.
pub fn shifted(grid: BeatGrid, seconds: f64, duration: f64) -> Option<BeatGrid> {
    let mut first = grid.first_beat + seconds;
    if !first.is_finite() {
        return None;
    }
    if !(0.0..=duration).contains(&first) {
        first = first.rem_euclid(60.0 * BeatGrid::BEATS_PER_BAR as f64 / grid.bpm);
    }
    BeatGrid::new(grid.bpm, first, duration).ok()
}

pub fn hit(grid: BeatGrid, view: Viewport, x: f64, width: f64) -> Option<i64> {
    grid.visible(
        view.start_seconds,
        view.pixels_per_second,
        width,
        view.duration_seconds,
    )
    .into_iter()
    .filter_map(|tick| {
        let distance = ((tick.seconds - view.start_seconds) * view.pixels_per_second - x).abs();
        (distance <= 5.0).then_some((tick.index, distance))
    })
    .min_by(|a, b| a.1.total_cmp(&b.1))
    .map(|(index, _)| index)
}

#[derive(Clone, Copy)]
pub struct GridDrag {
    pub original: BeatGrid,
    pub stretch: bool,
    pub selected_seconds: f64,
    base: BeatGrid,
    index: i64,
    pointer_start_seconds: f64,
    pointer_last_seconds: f64,
}
impl GridDrag {
    /// `pointer_seconds` is the timeline time under the pointer, including its grab offset.
    pub fn new(grid: BeatGrid, index: i64, pointer_seconds: f64, stretch: bool) -> Self {
        Self {
            original: grid,
            base: grid,
            index,
            pointer_start_seconds: pointer_seconds,
            pointer_last_seconds: pointer_seconds,
            stretch,
            selected_seconds: grid.first_beat + index as f64 * 60.0 / grid.bpm,
        }
    }
    pub fn set_stretch(&mut self, stretch: bool, grid: BeatGrid) {
        if self.stretch == stretch {
            return;
        }
        // Preserve the current grab and grid when changing modes, including
        // the selected line's new index after a whole-bar phase wrap.
        self.index = ((self.selected_seconds - grid.first_beat) * grid.bpm / 60.0).round() as i64;
        self.base = grid;
        self.pointer_start_seconds = self.pointer_last_seconds;
        self.stretch = stretch;
    }
    fn previous_bar_index(&self) -> i64 {
        (self.index - 1).div_euclid(BeatGrid::BEATS_PER_BAR) * BeatGrid::BEATS_PER_BAR
    }
    pub fn stretch_anchor(&self) -> Option<f64> {
        self.stretch
            .then(|| self.base.first_beat + self.previous_bar_index() as f64 * 60.0 / self.base.bpm)
    }
    pub fn preview(&mut self, pointer_seconds: f64, duration: f64) -> Option<BeatGrid> {
        let delta = pointer_seconds - self.pointer_start_seconds;
        if !delta.is_finite() {
            return None;
        }
        self.pointer_last_seconds = pointer_seconds;
        let selected = self.base.first_beat + self.index as f64 * 60.0 / self.base.bpm + delta;
        let grid = if self.stretch {
            let anchor = self.stretch_anchor()?;
            let beats = (self.index - self.previous_bar_index()) as f64;
            let bpm = 60.0 * beats / (selected - anchor);
            if !bpm.is_finite() || bpm <= 0.0 {
                return None;
            }
            let bpm = bpm.clamp(BeatGrid::MIN_BPM, BeatGrid::MAX_BPM);
            // Rotate the whole grid around the local bar. Whole-bar wrapping
            // keeps a valid phase reference without moving the anchor.
            shifted(
                BeatGrid {
                    bpm,
                    first_beat: anchor - self.previous_bar_index() as f64 * 60.0 / bpm,
                },
                0.0,
                duration,
            )?
        } else {
            shifted(self.base, delta, duration)?
        };
        self.selected_seconds = if self.stretch {
            self.stretch_anchor()?
                + (self.index - self.previous_bar_index()) as f64 * 60.0 / grid.bpm
        } else {
            selected
        };
        Some(grid)
    }
}

#[cfg(test)]
#[path = "../../tests/timeline/grid/edit.rs"]
mod tests;
