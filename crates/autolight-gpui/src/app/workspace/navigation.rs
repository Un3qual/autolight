//! Timeline pan, zoom, scrubbing and pointer gestures.
use super::{FitWaveform, Workspace};
use crate::layers::{LayerKind, RULER_HEIGHT};
use autolight_audio::viewport::Viewport;
use gpui_kit::{Context, MouseMoveEvent, PinchEvent, Pixels, ScrollWheelEvent, Window, px};
use std::time::Instant;

impl Workspace {
    pub fn width(&self) -> f64 {
        f64::from(self.timeline_bounds.size.width).max(1.0)
    }

    pub(super) fn fit(&mut self, _: &FitWaveform, _: &mut Window, cx: &mut Context<Self>) {
        if self.event_drag.is_some() {
            return;
        }
        self.cancel_grid_drag(cx);
        self.cancel_cue_gesture();
        self.follow_playback = false;
        self.viewport = Viewport::new(self.viewport.duration_seconds, self.width());
        cx.notify();
    }

    pub fn scroll(
        &mut self,
        event: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.scrubbing
            || self.cue_gesture_active()
            || self.grid_drag.is_some()
            || self.layer_edit.is_some()
            || self.event_drag.is_some()
        {
            return;
        }
        let started = Instant::now();
        let delta = event.delta.pixel_delta(px(24.0));
        if delta.x == px(0.0) && delta.y == px(0.0) {
            return;
        }
        if !event.modifiers.platform && !event.modifiers.shift {
            if delta.y != px(0.0) {
                self.scroll_layers(event, window, cx);
            }
            if delta.x == px(0.0) {
                return;
            }
        }
        if self.sources.original_source().is_none() {
            return;
        }
        self.follow_playback = false;
        let x = f64::from(event.position.x - self.timeline_bounds.origin.x);
        if event.modifiers.platform {
            let amount = if delta.y.abs() > delta.x.abs() {
                delta.y
            } else {
                delta.x
            };
            self.viewport
                .zoom((-f64::from(amount) * 0.008).exp(), x, self.width());
        } else {
            let amount = if !event.modifiers.shift || delta.x.abs() > delta.y.abs() {
                delta.x
            } else {
                delta.y
            };
            self.viewport.pan(-f64::from(amount), self.width());
        }
        self.perf.borrow_mut().input(started.elapsed());
        cx.stop_propagation();
        cx.notify();
    }

    pub fn pinch(&mut self, event: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        let factor = 1.0 + f64::from(event.delta);
        if self.sources.original_source().is_none()
            || self.cue_gesture_active()
            || self.grid_drag.is_some()
            || self.layer_edit.is_some()
            || self.event_drag.is_some()
            || !factor.is_finite()
            || factor <= 0.0
            || factor == 1.0
        {
            return;
        }
        let started = Instant::now();
        let x = f64::from(event.position.x - self.timeline_bounds.origin.x);
        self.follow_playback = false;
        self.viewport.zoom(factor, x, self.width());
        self.perf.borrow_mut().input(started.elapsed());
        cx.stop_propagation();
        cx.notify();
    }

    pub fn timeline_mouse_down(
        &mut self,
        position: gpui_kit::Point<Pixels>,
        modifiers: gpui_kit::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sources.original_source().is_none() {
            return;
        }
        if !self.finish_cue_rename(false, window, cx) {
            return;
        }
        if self.try_begin_grid_drag(position, modifiers, window, cx) {
            return;
        }
        let y = f32::from(position.y - self.timeline_bounds.origin.y);
        let annotation = self.layer_rows().into_iter().find(|r| {
            r.layer.id.kind() == LayerKind::Annotations
                && !r.layer.collapsed
                && y >= RULER_HEIGHT
                && y >= r.top
                && y < r.top + r.height
        });
        if let Some(row) = annotation {
            if self.import.loading {
                return;
            }
            self.select_layer(row.layer.id, window, cx);
            if self.layers.selected != row.layer.id {
                return;
            }
            self.focus.focus(window, cx);
            self.finish_scrub();
            self.follow_playback = false;
            let x = f64::from(position.x - self.timeline_bounds.origin.x);
            let y = f64::from(position.y - self.timeline_bounds.origin.y - px(row.top));
            let Some(cues) = self.layers.cue(row.layer.id) else {
                return;
            };
            let hit = crate::annotations::cues::lane::hit(cues, self.viewport, x, y, self.width());
            let grid = self.snap_grid(modifiers.alt);
            if let Some(cues) = self.layers.cue_mut(row.layer.id) {
                cues.begin_with_snap(hit, self.viewport.time_at_x(x), grid);
            }
            cx.notify();
        } else {
            self.start_scrub(position, window, cx);
        }
    }

    pub fn start_scrub(
        &mut self,
        position: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sources.original_source().is_none() {
            return;
        }
        self.focus.focus(window, cx);
        self.follow_playback = false;
        self.scrubbing = true;
        self.scrub(position, cx);
    }

    pub(super) fn scrub(&mut self, position: gpui_kit::Point<Pixels>, cx: &mut Context<Self>) {
        let started = Instant::now();
        self.preview_seconds = self
            .viewport
            .time_at_x(f64::from(position.x - self.timeline_bounds.origin.x));
        self.playback.seek(self.preview_seconds);
        if self.playback.desired().source.is_some() {
            self.monitor_audio(cx);
        }
        self.perf.borrow_mut().input(started.elapsed());
        cx.notify();
    }

    pub(super) fn drag(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.resizing_rail {
            self.resizing_rail = event.dragging();
            if self.resizing_rail {
                let mut width = f32::from(event.position.x).clamp(184.0, 320.0);
                if self.annotation_browser.open {
                    width = width.min(crate::layers::panel::space_beside_browser(window));
                }
                self.rail_width = width;
                cx.notify();
            }
            return;
        }
        if self.eq_drag_layer().is_some() {
            if event.dragging() {
                self.move_eq_drag(event.position, window, cx);
            } else {
                self.finish_eq_gesture(window, cx);
            }
            return;
        }
        if self.event_drag.is_some() {
            if event.dragging() {
                self.preview_event_drag(event.position, cx);
            } else {
                self.finish_event_drag();
                cx.notify();
            }
            return;
        }
        if self.layer_edit.is_some() {
            if event.dragging() {
                self.preview_layer_edit(event.position, cx);
            } else {
                self.finish_layer_edit(window, cx);
                cx.notify();
            }
            return;
        }
        if self.grid_drag.is_some() {
            if event.dragging() {
                self.preview_grid_drag(event.position, event.modifiers.shift, cx);
            } else {
                self.finish_grid_drag(window, cx);
            }
        } else if self.cue_gesture_active() {
            if event.dragging() {
                let started = Instant::now();
                let grid = self.snap_grid(event.modifiers.alt);
                if let Some(cues) = self.layers.active_cues_mut() {
                    cues.drag_to_with_snap(
                        self.viewport
                            .time_at_x(f64::from(event.position.x - self.timeline_bounds.origin.x)),
                        grid,
                    );
                }
                self.perf.borrow_mut().input(started.elapsed());
            } else {
                if let Some(cues) = self.layers.active_cues_mut() {
                    cues.commit();
                    self.history.changed();
                }
            }
            cx.notify();
        } else if self.scrubbing {
            if event.dragging() {
                self.scrub(event.position, cx);
            } else {
                self.finish_scrub();
                cx.notify();
            }
        }
    }

    pub(super) fn end_scrub(
        &mut self,
        event: &gpui_kit::MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if std::mem::take(&mut self.resizing_rail) {
            return;
        }
        if self.eq_drag_layer().is_some() {
            self.move_eq_drag(event.position, window, cx);
            self.finish_eq_gesture(window, cx);
            return;
        }
        if self.event_drag.is_some() {
            self.preview_event_drag(event.position, cx);
            self.finish_event_drag();
            self.sync_section_boundary(window, cx);
        } else if self.layer_edit.is_some() {
            self.preview_layer_edit(event.position, cx);
            self.finish_layer_edit(window, cx);
        } else if self.grid_drag.is_some() {
            self.preview_grid_drag(event.position, event.modifiers.shift, cx);
            self.finish_grid_drag(window, cx);
        } else if self.cue_gesture_active() {
            let grid = self.snap_grid(event.modifiers.alt);
            if let Some(cues) = self.layers.active_cues_mut() {
                cues.drag_to_with_snap(
                    self.viewport
                        .time_at_x(f64::from(event.position.x - self.timeline_bounds.origin.x)),
                    grid,
                );
                cues.commit();
                self.history.changed();
            }
        } else {
            self.finish_scrub();
        }
        cx.notify();
    }

    pub(crate) fn finish_scrub(&mut self) {
        self.scrubbing = false;
        self.accept_audio(self.audio.clone());
    }
}
