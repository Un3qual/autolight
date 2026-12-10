//! Interactive beat-grid alignment and tempo correction.
use crate::{app::workspace::Workspace, layers::RULER_HEIGHT};
use gpui_kit::{Context, Pixels, Window};
use std::time::Instant;

impl Workspace {
    /// Returns true only when this pointer hit starts a grid gesture.
    pub(crate) fn try_begin_grid_drag(
        &mut self,
        position: gpui_kit::Point<Pixels>,
        modifiers: gpui_kit::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.grid_edit_mode || !self.grid_visible || self.import.loading {
            return false;
        }
        let y = f32::from(position.y - self.timeline_bounds.origin.y);
        if !((20.0..RULER_HEIGHT).contains(&y)
            || (y >= RULER_HEIGHT
                && self.layer_rows().iter().any(|r| {
                    r.layer.id.kind().is_audio()
                        && !r.layer.collapsed
                        && y >= r.top
                        && y < r.top + r.height
                })))
        {
            return false;
        }
        let x = f64::from(position.x - self.timeline_bounds.origin.x);
        let Some(index) = super::edit::hit(self.grid, self.viewport, x, self.width()) else {
            return false;
        };
        self.focus.focus(window, cx);
        self.cancel_cue_gesture();
        self.finish_scrub();
        self.follow_playback = false;
        for (&id, job) in self.jobs.iter_mut() {
            if matches!(
                id.kind(),
                crate::layers::LayerKind::Beats | crate::layers::LayerKind::Downbeats
            ) && job.token().is_some()
            {
                job.message = None;
                job.cancel();
                if let Some(state) = self.layers.analysis_result_mut(&id) {
                    state.estimate = None;
                }
            }
        }
        self.grid_drag = Some(crate::timeline::grid::edit::GridDrag::new(
            self.grid,
            index,
            self.viewport.time_at_x(x),
            modifiers.shift,
        ));
        cx.notify();
        true
    }

    pub fn cancel_grid_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.grid_drag.take() {
            self.grid = drag.original;
            self.reconcile_grid(true, cx);
        }
    }
    pub fn toggle_grid_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.grid_visible || self.import.loading {
            return;
        }
        self.cancel_grid_drag(cx);
        self.cancel_cue_gesture();
        self.finish_scrub();
        self.grid_edit_mode = !self.grid_edit_mode;
        self.follow_playback = false;
        self.focus.focus(window, cx);
        cx.notify();
    }
    pub(crate) fn update_grid_drag_mode(&mut self, stretch: bool) {
        if let Some(drag) = &mut self.grid_drag {
            drag.set_stretch(stretch, self.grid);
        }
    }
    pub(crate) fn preview_grid_drag(
        &mut self,
        position: gpui_kit::Point<Pixels>,
        stretch: bool,
        cx: &mut Context<Self>,
    ) {
        let started = Instant::now();
        self.update_grid_drag_mode(stretch);
        let pointer_seconds = self
            .viewport
            .time_at_x(f64::from(position.x - self.timeline_bounds.origin.x));
        if let Some(drag) = &mut self.grid_drag
            && let Some(grid) = drag.preview(pointer_seconds, self.viewport.duration_seconds)
        {
            self.grid = grid;
            self.reconcile_grid(false, cx);
        }
        self.perf.borrow_mut().input(started.elapsed());
        cx.notify();
    }
    pub(crate) fn finish_grid_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(drag) = self.grid_drag.take()
            && (self.grid.bpm != drag.original.bpm
                || self.grid.first_beat != drag.original.first_beat)
        {
            let _ = self.set_grid(self.grid.bpm, self.grid.first_beat, window, cx);
            self.grid_editor.reset_taps();
        }
        cx.notify();
    }
}
