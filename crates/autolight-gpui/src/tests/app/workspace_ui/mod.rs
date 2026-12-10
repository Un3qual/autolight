use crate::app::workspace::{ImportAudio, TogglePlayback};
use crate::tests::support::{setup, setup_with_preferences};

use super::Workspace;
use crate::tests::support::metadata_source;
use autolight_audio::viewport::Viewport;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    Entity, InputEvent, Modifiers, MouseButton, PinchEvent, ScrollDelta, ScrollWheelEvent,
    TestAppContext, TouchPhase, VisualTestContext, point, px,
};

fn cue_point(
    view: &Entity<Workspace>,
    cx: &VisualTestContext,
    seconds: f64,
) -> gpui_kit::Point<gpui_kit::Pixels> {
    view.read_with(cx, |v, _| {
        point(
            v.cue_bounds.origin.x
                + px(((seconds - v.viewport.start_seconds) * v.viewport.pixels_per_second) as f32),
            v.cue_bounds.origin.y + px(42.0),
        )
    })
}

fn grid_point(
    view: &Entity<Workspace>,
    cx: &VisualTestContext,
    seconds: f64,
) -> gpui_kit::Point<gpui_kit::Pixels> {
    view.read_with(cx, |v, _| {
        point(
            v.timeline_bounds.origin.x
                + px(((seconds - v.viewport.start_seconds) * v.viewport.pixels_per_second) as f32),
            v.timeline_bounds.origin.y + px(27.0),
        )
    })
}

fn dispatch_pinch(
    cx: &mut VisualTestContext,
    position: gpui_kit::Point<gpui_kit::Pixels>,
    delta: f32,
    phase: TouchPhase,
) {
    cx.update(|window, cx| {
        window.dispatch_event(
            PinchEvent {
                position,
                delta,
                phase,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
    });
}

fn event_output() -> crate::processing::beat_detection::BeatAnalysis {
    crate::processing::beat_detection::BeatAnalysis::from_events(
        vec![1.25, 1.75, 2.25],
        vec![1.25],
        100.0,
    )
    .unwrap()
}

mod annotations;
mod appearance;
mod grid_detection;
mod grid_editing;
mod imports;
mod layers;
mod navigation;
mod transport;
