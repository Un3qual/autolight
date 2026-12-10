use super::ValueEntry;
use gpui_kit::{
    Context, DispatchPhase, Entity, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, Window, canvas,
    component::slider::{SliderEvent, SliderScale},
    prelude::*,
    px,
};

pub(super) struct Drag {
    origin: Point<Pixels>,
    last: Point<Pixels>,
    start: f32,
    position: f32,
    min: f32,
    max: f32,
    scale: SliderScale,
    moved: bool,
}
impl ValueEntry {
    pub(super) fn begin_drag(
        &mut self,
        origin: Point<Pixels>,
        scale: SliderScale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editing {
            return;
        }
        if self.activation_watch.is_none() {
            self.activation_watch = Some(cx.observe_window_activation(window, |v, w, cx| {
                if !w.is_window_active() {
                    v.finish_drag(false, w, cx);
                }
            }));
        }
        let state = self.slider.read(cx);
        let (min, max) = (state.min_value(), state.max_value());
        let start = state.value().end().clamp(min, max);
        let position = match scale {
            SliderScale::Linear => (start - min) / (max - min),
            SliderScale::Logarithmic => (start / min).ln() / (max / min).ln(),
        };
        self.drag = Some(Drag {
            origin,
            last: origin,
            start,
            position,
            min,
            max,
            scale,
            moved: false,
        });
        self.focus.focus(window, cx);
        cx.notify();
    }
    fn move_drag(&mut self, event: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.finish_drag(false, w, cx);
            return;
        }
        if !drag.moved && f32::from(event.position.y - drag.origin.y).abs() < 3.0 {
            return;
        }
        drag.moved = true;
        let delta = f32::from(drag.last.y - event.position.y) / 480.0;
        drag.last = event.position;
        drag.position =
            (drag.position + delta * if event.modifiers.shift { 0.1 } else { 1.0 }).clamp(0.0, 1.0);
        let value = match drag.scale {
            SliderScale::Linear => drag.min + drag.position * (drag.max - drag.min),
            SliderScale::Logarithmic => drag.min * (drag.max / drag.min).powf(drag.position),
        };
        // Set this before state observers run so the popup anchors to the original band.
        self.dragging = true;
        self.slider.update(cx, |s, cx| {
            s.set_value(value, w, cx);
            cx.emit(SliderEvent::Change(value.into()));
        });
        cx.notify();
    }
    pub(super) fn finish_drag(&mut self, cancel: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        self.dragging = false;
        if drag.moved {
            self.slider.update(cx, |s, cx| {
                if cancel {
                    s.set_value(drag.start, w, cx);
                    cx.emit(SliderEvent::Change(drag.start.into()));
                }
                cx.emit(SliderEvent::Release(s.value()));
            });
        }
        cx.notify();
    }
}

pub(super) fn capture(entry: Entity<ValueEntry>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, w, _| {
            let moving = entry.clone();
            w.on_mouse_event(move |event: &MouseMoveEvent, phase, w, cx| {
                if phase == DispatchPhase::Capture && moving.read(cx).drag.is_some() {
                    moving.update(cx, |v, cx| v.move_drag(event, w, cx));
                    cx.stop_propagation();
                }
            });
            let released = entry.clone();
            w.on_mouse_event(move |event: &MouseUpEvent, phase, w, cx| {
                if phase == DispatchPhase::Capture
                    && event.button == MouseButton::Left
                    && released.read(cx).drag.is_some()
                {
                    released.update(cx, |v, cx| v.finish_drag(false, w, cx));
                    cx.stop_propagation();
                }
            });
        },
    )
    .size(px(0.0))
}
