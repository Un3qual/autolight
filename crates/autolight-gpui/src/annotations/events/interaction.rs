use super::EventSelection;
use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::{Context, Modifiers, Pixels, Point, Window};

pub struct EventDrag {
    pub layer: LayerId,
    pub(crate) run: u64,
    x: f64,
    time: f64,
    before: Option<EventSelection>,
    before_layer: LayerId,
    additive: bool,
    pub region: Option<(f64, f64)>,
    pub(crate) boundary: Option<crate::processing::section_detection::editing::BoundaryDrag>,
}

impl Workspace {
    #[cfg(test)]
    pub fn select_event_at(
        &mut self,
        layer: LayerId,
        x: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.click_event(layer, x, Modifiers::default(), window, cx);
    }
    fn click_event(
        &mut self,
        layer: LayerId,
        x: f64,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if layer.is_event_processor() && (self.layer_processing(layer) || self.input_stale(layer)) {
            return;
        }
        self.cancel_event_drag();
        self.cancel_layer_edit();
        self.cancel_cue_gesture();
        self.cancel_grid_drag(cx);
        self.finish_scrub();
        if let Some(cues) = self.layers.active_cues_mut() {
            cues.deselect();
        }
        self.activate_layer(layer);
        self.layers.selected = layer;
        self.mount_layer_controls(layer, window, cx);
        if let Some(editor) = self.label_editor_mut(layer) {
            editor.error = None;
        }
        let mut selection = self.event_selection().cloned();
        if let Some((events, run)) = self.layers.event_data(layer) {
            let time = self.viewport.time_at_x(x);
            let index = events.partition_point(|t| f64::from(*t) < time);
            let hit = if layer.kind() == crate::layers::LayerKind::Regions {
                self.layers
                    .events_result(&layer)
                    .and_then(|s| s.output.as_ref())
                    .and_then(|o| o.events.region_at(time))
            } else if layer.kind() == crate::layers::LayerKind::Sections {
                (time >= 0.0 && time <= self.viewport.duration_seconds)
                    .then(|| {
                        events
                            .partition_point(|t| f64::from(*t) <= time)
                            .checked_sub(1)
                    })
                    .flatten()
            } else {
                [
                    index.checked_sub(1),
                    (index < events.len()).then_some(index),
                ]
                .into_iter()
                .flatten()
                .min_by(|a, b| {
                    (f64::from(events[*a]) - time)
                        .abs()
                        .total_cmp(&(f64::from(events[*b]) - time).abs())
                })
                .filter(|i| {
                    (f64::from(events[*i]) - time).abs() * self.viewport.pixels_per_second <= 8.0
                })
            };
            if let Some(index) = hit {
                if modifiers.shift
                    && let Some(s) = &mut selection
                {
                    s.replace_range(
                        s.anchor.min(index)..s.anchor.max(index) + 1,
                        modifiers.platform,
                    );
                } else if modifiers.platform
                    && let Some(s) = &mut selection
                {
                    s.toggle(index);
                } else {
                    selection = Some(EventSelection::single(layer, run, index));
                }
            } else if !modifiers.platform {
                selection = None;
            }
        } else {
            selection = None;
        }
        self.layers.event = selection.filter(|s| s.count() > 0);
        self.focus.focus(window, cx);
        cx.notify();
    }
    pub fn begin_event_drag(
        &mut self,
        layer: LayerId,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if layer.is_event_processor() && (self.layer_processing(layer) || self.input_stale(layer)) {
            return;
        }
        self.cancel_event_drag();
        let before = self.layers.event.clone();
        let before_layer = self.layers.selected;
        let x = f64::from(position.x - self.timeline_bounds.origin.x);
        self.click_event(layer, x, modifiers, window, cx);
        if let Some((_, run)) = self.layers.event_data(layer) {
            self.event_drag = Some(EventDrag {
                layer,
                run,
                x,
                time: self.viewport.time_at_x(x),
                before,
                before_layer,
                additive: modifiers.platform,
                region: None,
                boundary: None,
            });
        }
    }
    pub fn preview_event_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = self.event_drag.as_ref() else {
            return;
        };
        let x = f64::from(position.x - self.timeline_bounds.origin.x);
        if (x - drag.x).abs() < 3.0 && drag.region.is_none() {
            return;
        }
        if drag.boundary.is_some() {
            self.preview_section_boundary(self.viewport.time_at_x(x), cx);
            return;
        }
        let end = self.viewport.time_at_x(x);
        let (start, end) = (drag.time.min(end), drag.time.max(end));
        let Some((events, run)) = self.layers.event_data(drag.layer) else {
            self.cancel_event_drag();
            return;
        };
        if run != drag.run {
            self.cancel_event_drag();
            return;
        }
        let left = if drag.layer.kind() == crate::layers::LayerKind::Regions {
            self.layers
                .events_result(&drag.layer)
                .and_then(|s| s.output.as_ref())
                .and_then(|o| o.events.ends())
                .map_or(events.len(), |ends| {
                    ends.partition_point(|t| f64::from(*t) <= start)
                })
        } else if drag.layer.kind() == crate::layers::LayerKind::Sections {
            events
                .partition_point(|t| f64::from(*t) <= start)
                .saturating_sub(1)
        } else {
            events.partition_point(|t| f64::from(*t) < start)
        };
        let right = if drag.layer.kind() == crate::layers::LayerKind::Regions {
            events.partition_point(|t| f64::from(*t) < end)
        } else {
            events.partition_point(|t| f64::from(*t) <= end)
        };
        let range = left..right.max(left);
        let mut selection = drag
            .before
            .as_ref()
            .filter(|s| drag.additive && s.layer == drag.layer && s.run == run)
            .cloned()
            .unwrap_or_else(|| EventSelection::single(drag.layer, run, range.start));
        selection.replace_range(
            range.clone(),
            drag.additive
                && drag
                    .before
                    .as_ref()
                    .is_some_and(|s| s.layer == drag.layer && s.run == run),
        );
        if !range.is_empty() {
            selection.anchor = range.start;
        }
        self.layers.event = (selection.count() > 0).then_some(selection);
        self.event_drag.as_mut().unwrap().region = Some((start, end));
        cx.notify();
    }
    pub fn finish_event_drag(&mut self) {
        if let Some(drag) = self.event_drag.take()
            && let Some(boundary) = drag.boundary
        {
            boundary.finish(self, drag.layer, drag.run);
        }
    }
    pub fn discard_stale_event_selection(&mut self) {
        if self.event_drag.as_ref().is_some_and(|drag| {
            self.layers
                .event_data(drag.layer)
                .is_none_or(|(_, run)| run != drag.run)
        }) {
            self.cancel_event_drag();
        }
        if self.layers.event.as_ref().is_some_and(|selection| {
            self.layers
                .event_data(selection.layer)
                .is_none_or(|(_, run)| run != selection.run)
        }) {
            self.layers.event = None;
        }
    }
    pub fn cancel_event_drag(&mut self) {
        if let Some(drag) = self.event_drag.take() {
            if let Some(boundary) = drag.boundary {
                boundary.cancel(self, drag.layer, drag.run);
            }
            self.layers.event = drag.before;
            self.activate_layer(drag.before_layer);
            self.layers.selected = drag.before_layer;
        }
    }
}
