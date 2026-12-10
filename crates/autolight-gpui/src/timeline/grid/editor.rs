//! Retained grid fields and tap-tempo state; no document or job mutation.
use crate::app::workspace::Workspace;
use autolight_analysis::beat_grid::{BeatGrid, TapTempo};
use gpui_kit::{AppContext, Context, Entity, Window, component::input::InputState};
use std::time::Instant;

pub struct GridEditor {
    pub bpm: Entity<InputState>,
    pub first: Entity<InputState>,
    pub error: Option<String>,
    pub(super) taps: TapTempo,
    pub(super) clock: Instant,
}
impl GridEditor {
    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        cx.bind_keys([
            gpui_kit::KeyBinding::new("enter", gpui_kit::NoAction, Some("GridControl")),
            gpui_kit::KeyBinding::new("space", gpui_kit::NoAction, Some("GridControl")),
        ]);
        Self {
            bpm: cx.new(|cx| InputState::new(window, cx)),
            first: cx.new(|cx| InputState::new(window, cx)),
            error: None,
            taps: TapTempo::default(),
            clock: Instant::now(),
        }
    }
    pub fn reset_taps(&mut self) {
        self.taps = TapTempo::default();
    }
    pub(crate) fn sync(
        &mut self,
        grid: BeatGrid,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        for (input, value) in [
            (&self.bpm, grid.bpm.to_string()),
            (&self.first, grid.first_beat.to_string()),
        ] {
            input.update(cx, |state, cx| state.set_value(value, window, cx));
        }
    }
}
