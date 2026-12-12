//! Global grid commands and detection target selection, adapting existing application owners.
use crate::{
    app::workspace::{Menu, Workspace},
    layers::{LayerId, LayerKind},
    processing::beat_detection::AnalysisState,
};
use autolight_analysis::beat_grid::BeatGrid;
use gpui_kit::{Context, Window};

impl Workspace {
    pub fn open_grid_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_cue_gesture();
        self.cancel_grid_drag(cx);
        self.scrubbing = false;
        self.follow_playback = false;
        self.grid_editor.error = None;
        self.grid_editor.sync(self.grid, window, cx);
        self.menus.set(Menu::Grid, true);
        cx.notify();
    }
    pub fn snap_grid(&self, bypass: bool) -> Option<BeatGrid> {
        (self.snap_enabled && !bypass).then_some(self.grid)
    }
    pub fn set_grid(
        &mut self,
        bpm: f64,
        first: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        if self.import.loading {
            return Err("Wait for the audio import to finish.");
        }
        let duration = self
            .sources
            .original_source()
            .ok_or("Import audio first.")?
            .duration_seconds();
        let grid = BeatGrid::new(bpm, first, duration)?;
        self.cancel_grid_drag(cx);
        self.cancel_cue_gesture();
        for (&id, job) in self.jobs.iter_mut() {
            if matches!(
                id.kind(),
                crate::layers::LayerKind::Beats | crate::layers::LayerKind::Downbeats
            ) {
                job.message = None;
                job.cancel();
                if let Some(s) = self.layers.analysis_result_mut(&id) {
                    s.estimate = None;
                }
            }
        }
        self.grid = grid;
        self.reconcile_grid(true, cx);
        self.grid_editor.error = None;
        self.grid_editor.sync(grid, window, cx);
        self.history_changed(cx);
        Ok(())
    }
    pub fn apply_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bpm = self.grid_editor.bpm.read(cx).value().trim().parse::<f64>();
        let first = self
            .grid_editor
            .first
            .read(cx)
            .value()
            .trim()
            .parse::<f64>();
        let result = match (bpm, first) {
            (Ok(bpm), Ok(first)) => self.set_grid(bpm, first, window, cx),
            _ => Err("Enter BPM and beat 1 in seconds."),
        };
        self.grid_editor.error = result.err().map(str::to_owned);
        if result.is_ok() {
            self.grid_editor.reset_taps();
        }
        cx.notify();
    }
    pub fn toggle_grid(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.sources.original_source().is_none() || self.import.loading {
            return;
        }
        self.grid_visible = !self.grid_visible;
        cx.notify();
    }
    pub(super) fn toggle_snap(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.sources.original_source().is_none() || self.import.loading {
            return;
        }
        self.cancel_cue_gesture();
        self.snap_enabled = !self.snap_enabled;
        self.history_changed(cx);
    }
    pub fn tap_grid_at(&mut self, seconds: f64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bpm) = self.grid_editor.taps.tap(seconds)
            && let Some(source) = self.sources.original_source()
            && let Some(grid) = crate::timeline::grid::edit::shifted(
                BeatGrid {
                    bpm: bpm.clamp(BeatGrid::MIN_BPM, BeatGrid::MAX_BPM),
                    ..self.grid
                },
                0.0,
                source.duration_seconds(),
            )
        {
            let _ = self.set_grid(grid.bpm, grid.first_beat, window, cx);
        }
    }
    pub(super) fn tap_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tap_grid_at(self.grid_editor.clock.elapsed().as_secs_f64(), window, cx);
    }
    pub(super) fn align_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let result = self.set_grid(self.grid.bpm, self.preview_seconds, window, cx);
        self.grid_editor.error = result.err().map(str::to_owned);
        cx.notify();
    }
    pub(super) fn correct_grid(
        &mut self,
        bpm: f64,
        seconds: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = self.sources.original_source() else {
            return;
        };
        let duration = source.duration_seconds();
        let result =
            crate::timeline::grid::edit::shifted(BeatGrid { bpm, ..self.grid }, seconds, duration)
                .ok_or("Use a BPM between 20 and 400 and a finite phase.")
                .and_then(|grid| self.set_grid(grid.bpm, grid.first_beat, window, cx));
        self.grid_editor.error = result.err().map(str::to_owned);
        self.grid_editor.reset_taps();
        cx.notify();
    }
    pub(super) fn half_grid(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.correct_grid(self.grid.bpm / 2.0, 0.0, w, cx);
    }
    pub(super) fn double_grid(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.correct_grid(self.grid.bpm * 2.0, 0.0, w, cx);
    }
    pub(super) fn bar_earlier(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.correct_grid(self.grid.bpm, -60.0 / self.grid.bpm, w, cx);
    }
    pub(super) fn bar_later(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.correct_grid(self.grid.bpm, 60.0 / self.grid.bpm, w, cx);
    }
    pub(super) fn nudge_earlier(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.correct_grid(self.grid.bpm, -0.005, w, cx);
    }
    pub(super) fn nudge_later(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.correct_grid(self.grid.bpm, 0.005, w, cx);
    }
}

impl Workspace {
    pub(crate) fn grid_analysis(&self) -> Option<&AnalysisState> {
        self.layers.analysis_result(&self.grid_analysis_layer?)
    }
    pub fn analyze_beats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.import.loading {
            return;
        }
        let layer = match self.grid_analysis_layer {
            Some(layer) => layer,
            None => match self.add_layer(LayerKind::Beats, window, cx) {
                Ok(id) => id,
                Err(error) => {
                    self.grid_editor.error = Some(error);
                    cx.notify();
                    return;
                }
            },
        };
        self.layers.reveal(layer);
        self.history.reveal_layer(layer);
        if self.layers.selected != layer {
            self.select_layer(layer, window, cx);
        }
        self.analyze_beats_for(layer, window, cx);
    }
    pub fn cancel_beat_analysis(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.grid_analysis_layer {
            if let Some(state) = self.layers.analysis_result_mut(&id) {
                state.estimate = None;
            }
            if let Some(job) = self.jobs.get_mut(&id) {
                job.message = None;
                job.cancel();
            }
        }
        cx.notify();
    }
    pub(crate) fn apply_detected_grid(
        &mut self,
        layer: LayerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.input_stale(layer) {
            if let Some(state) = self.job_mut(layer) {
                state.message =
                    Some("Input changed — reanalyze beats before applying the grid".into());
            }
            cx.notify();
            return;
        }
        let Some(estimate) = self.layers.analysis_result(&layer).and_then(|s| s.estimate) else {
            return;
        };
        if self
            .set_grid(
                estimate.grid.bpm.round(),
                estimate.grid.first_beat,
                window,
                cx,
            )
            .is_ok()
        {
            self.grid_visible = true;
            self.grid_editor.reset_taps();
            if !estimate.bar_aligned
                && let Some(state) = self.job_mut(layer)
            {
                state.message = Some("Check bar start".into());
            }
        }
        cx.notify();
    }
}
