use crate::layers::LayerLayout;
use crate::{
    app::workspace::Workspace,
    layers::{LayerId, Placement, RULER_HEIGHT, Row},
};
use gpui_kit::{Context, Pixels, Point, ScrollWheelEvent, Window, px};
use std::{collections::HashMap, time::Instant};

enum EditKind {
    Resize {
        height: f32,
    },
    Reorder {
        drop: Option<LayerDrop>,
        moved: bool,
        picked_up: Vec<Row>,
        pointer: Point<Pixels>,
        motion: Box<LayerMotion>,
    },
}
#[derive(Clone)]
struct LayerDrop {
    at: Placement,
    target: Option<LayerId>,
    feedback: String,
    valid: bool,
    top: f32,
    bottom: f32,
    gutter: bool,
    sibling: bool,
}
pub struct LayerEdit {
    id: LayerId,
    anchor: Point<Pixels>,
    original: Vec<Option<f32>>,
    offset: f32,
    kind: EditKind,
}
struct LayerMotion {
    from: HashMap<LayerId, Row>,
    frozen: HashMap<LayerId, Row>,
    headers: Vec<crate::layers::Layer>,
    destination: Option<(Placement, f32)>,
    #[cfg(test)]
    builds: usize,
    to: Vec<Row>,
    started: Instant,
    progress: f32,
}
impl LayerMotion {
    fn retarget(
        &mut self,
        layers: &crate::layers::Layers,
        id: LayerId,
        at: Placement,
        picked_up: &[Row],
        (height, offset): (f32, f32),
        now: Instant,
    ) {
        // Feedback and validation still run on every move. Only the animation
        // destination depends exclusively on the placement and layout.
        let headers = layers.records().iter().map(|r| r.header);
        if self.destination == Some((at, height))
            && self.headers.iter().copied().eq(headers.clone())
        {
            return;
        }
        let Ok(visible) = layers.preview_move(id, at) else {
            return;
        };
        #[cfg(test)]
        {
            self.builds += 1;
        }
        self.destination = Some((at, height));
        self.headers.clear();
        self.headers.extend(headers);
        let target = drag_destination(
            id,
            &self.frozen,
            picked_up,
            super::layout::layout_rows(visible, height),
            offset,
        );
        if !same_positions(&self.to, &target) {
            self.from = self.rows().into_iter().map(|r| (r.layer.id, r)).collect();
            self.started = now;
            self.progress = 0.0;
        }
        self.to = target;
    }

    fn rows(&self) -> Vec<Row> {
        if self.progress >= 1.0 {
            return self.to.clone();
        }
        let t = self.progress * self.progress * (3.0 - 2.0 * self.progress);
        self.to
            .iter()
            .map(|target| {
                let mut row = *target;
                if let Some(origin) = self.from.get(&row.layer.id) {
                    row.top = origin.top + (row.top - origin.top) * t;
                    row.height = origin.height + (row.height - origin.height) * t;
                }
                row
            })
            .collect()
    }
}
pub struct LayerDragPreview {
    pub rows: Vec<Row>,
    pub picked_up: Vec<Row>,
    pub top: f32,
    pub gap_height: f32,
}
impl Workspace {
    pub fn layer_rows(&self) -> Vec<Row> {
        self.layer_drag_preview()
            .map_or_else(|| self.committed_layer_rows(), |p| p.rows)
    }
    pub fn layer_drag_preview(&self) -> Option<LayerDragPreview> {
        let edit = self.layer_edit.as_ref()?;
        let EditKind::Reorder {
            moved: true,
            picked_up,
            pointer,
            motion,
            ..
        } = &edit.kind
        else {
            return None;
        };
        let first = picked_up.first()?;
        #[cfg(test)]
        {
            self.perf.borrow_mut().layer_preview_builds += 1;
        }
        Some(LayerDragPreview {
            rows: motion.rows(),
            picked_up: picked_up
                .iter()
                .map(|r| {
                    let mut row = *r;
                    row.top -= first.top;
                    row
                })
                .collect(),
            top: first.top + f32::from(pointer.y - edit.anchor.y),
            gap_height: picked_up.iter().map(|r| r.height).sum(),
        })
    }
    pub(crate) fn advance_layer_animation(&mut self, now: Instant) -> bool {
        let Some(LayerEdit {
            kind:
                EditKind::Reorder {
                    moved: true,
                    motion,
                    ..
                },
            ..
        }) = &mut self.layer_edit
        else {
            return false;
        };
        let progress = (now.duration_since(motion.started).as_secs_f32() / 0.22).min(1.0);
        let changed = progress != motion.progress;
        motion.progress = progress;
        changed
    }
    pub fn committed_layer_rows(&self) -> Vec<Row> {
        let mut rows = self
            .layers
            .rows(f32::from(self.timeline_bounds.size.height));
        let offset = self
            .layer_offset
            .min(self.layer_scroll_max_for(&rows))
            .max(0.0);
        for row in &mut rows {
            row.top -= offset;
        }
        rows
    }
    pub(crate) fn layer_viewport_height(&self) -> f32 {
        let bottom = if self.inspector_bounds.size.height > px(0.0) {
            self.timeline_bounds
                .bottom()
                .min(self.inspector_bounds.top())
        } else {
            self.timeline_bounds.bottom()
        };
        f32::from(bottom - self.timeline_bounds.top()).max(RULER_HEIGHT)
    }
    pub fn layer_scroll_max(&self) -> f32 {
        self.layer_scroll_max_for(
            &self
                .layers
                .rows(f32::from(self.timeline_bounds.size.height)),
        )
    }
    pub(crate) fn layer_scroll_max_for(&self, rows: &[Row]) -> f32 {
        rows.last().map_or(0.0, |r| {
            (r.top + r.height - self.layer_viewport_height()).max(0.0)
        })
    }
    pub fn scroll_layers(
        &mut self,
        event: &ScrollWheelEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.layer_edit.is_some()
            || self.event_drag.is_some()
            || self.cue_gesture_active()
            || self.grid_drag.is_some()
            || self.scrubbing
        {
            return;
        }
        let delta = f32::from(event.delta.pixel_delta(px(24.0)).y);
        self.layer_offset = (self.layer_offset - delta).clamp(0.0, self.layer_scroll_max());
        cx.stop_propagation();
        cx.notify();
        // Notify this workspace without invalidating its retained controls.
    }
    pub fn begin_layer_edit(
        &mut self,
        id: LayerId,
        resize: bool,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.prepare_layer_interaction(window, cx) {
            return;
        }
        self.focus.focus(window, cx);
        let Some(row) = self.layer_rows().into_iter().find(|r| r.layer.id == id) else {
            return;
        };
        let original = if resize {
            self.layers.records().iter().map(|l| l.height).collect()
        } else {
            Vec::new()
        };
        let kind = if resize {
            if row.layer.collapsed {
                return;
            }
            self.layers
                .freeze_heights(f32::from(self.timeline_bounds.size.height));
            EditKind::Resize { height: row.height }
        } else {
            let frozen = self.committed_layer_rows();
            let branch = self.layers.subtree_ids(id);
            let (picked_up, remaining): (Vec<_>, Vec<_>) = frozen
                .iter()
                .copied()
                .partition(|r| branch.contains(&r.layer.id));
            EditKind::Reorder {
                drop: None,
                moved: false,
                picked_up,
                pointer: position,
                motion: Box::new(LayerMotion {
                    from: HashMap::new(),
                    frozen: frozen.into_iter().map(|r| (r.layer.id, r)).collect(),
                    headers: Vec::new(),
                    destination: None,
                    #[cfg(test)]
                    builds: 0,
                    to: remaining,
                    started: cx.background_executor().now(),
                    progress: 1.0,
                }),
            }
        };
        self.layer_edit = Some(LayerEdit {
            id,
            anchor: position,
            original,
            offset: self.layer_offset,
            kind,
        });
        cx.notify();
    }
    pub fn preview_layer_edit(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let candidate = self.layer_edit.as_ref().and_then(|edit| {
            matches!(edit.kind, EditKind::Reorder { .. })
                .then(|| self.layer_drop(edit.id, position))
        });
        self.advance_layer_animation(cx.background_executor().now());
        let Some(edit) = &mut self.layer_edit else {
            return;
        };
        let delta = f32::from(position.y - edit.anchor.y);
        match &mut edit.kind {
            EditKind::Resize { height } => self.layers.resize(edit.id, *height + delta),
            EditKind::Reorder {
                drop,
                moved,
                pointer,
                motion,
                picked_up,
            } => {
                *moved |= delta.abs() >= 3.0 || f32::from(position.x - edit.anchor.x).abs() >= 3.0;
                *pointer = position;
                if let Some(d) = candidate.as_ref().filter(|d| d.valid) {
                    motion.retarget(
                        &self.layers,
                        edit.id,
                        d.at,
                        picked_up,
                        (f32::from(self.timeline_bounds.size.height), edit.offset),
                        cx.background_executor().now(),
                    );
                }
                *drop = candidate;
            }
        }
        self.layer_offset = self.layer_offset.min(self.layer_scroll_max());
        cx.notify();
    }
    fn layer_drop(&self, id: LayerId, position: Point<Pixels>) -> LayerDrop {
        let rows = self.committed_layer_rows();
        let y = f32::from(position.y - self.timeline_bounds.origin.y);
        let gutter = position.x
            < self.timeline_bounds.origin.x - px(crate::layers::panel::RAIL_WIDTH - 16.0);
        let sibling = !gutter
            && position.x
                < self.timeline_bounds.origin.x - px(crate::layers::panel::RAIL_WIDTH - 80.0);
        let row = rows.iter().find(|r| y < r.top + r.height).and_then(|row| {
            if !gutter {
                return Some(row);
            }
            let mut root = row.layer.id;
            while let Some(parent) = self.layers.binding(root).and_then(|b| b.parent) {
                root = parent;
            }
            rows.iter().find(|r| r.layer.id == root)
        });
        let (top, bottom) = row.map_or_else(
            || {
                (
                    rows.last().map_or(RULER_HEIGHT, |r| r.top + r.height),
                    f32::from(self.timeline_bounds.size.height),
                )
            },
            |row| {
                if gutter {
                    let midpoint = row.top + row.height / 2.0;
                    if y < midpoint {
                        return (row.top, midpoint);
                    }
                    let branch = self.layers.subtree_ids(row.layer.id);
                    let end = rows
                        .iter()
                        .rev()
                        .find(|r| branch.contains(&r.layer.id))
                        .map_or(row.top + row.height, |r| r.top + r.height);
                    return (midpoint, end);
                }
                if sibling {
                    let midpoint = row.top + row.height / 2.0;
                    return if y < midpoint {
                        (row.top, midpoint)
                    } else {
                        (midpoint, row.top + row.height)
                    };
                }
                let (start, end) = if y < row.top + row.height * 0.25 {
                    (0.0, 0.25)
                } else if y < row.top + row.height * 0.75 {
                    (0.25, 0.75)
                } else {
                    (0.75, 1.0)
                };
                (row.top + row.height * start, row.top + row.height * end)
            },
        );
        let (at, target, feedback) = if let Some(row) = row {
            let target = row.layer.id;
            let branch = self.layers.subtree_ids(target);
            let next = branch
                .last()
                .and_then(|last| self.layers.records().iter().position(|l| l.id == *last))
                .and_then(|i| self.layers.records().get(i + 1))
                .filter(|l| l.parent == row.layer.parent)
                .map(|l| l.id);
            if gutter {
                let after = y >= row.top + row.height / 2.0;
                (
                    Placement {
                        parent: None,
                        before: if after { next } else { Some(target) },
                    },
                    Some(target),
                    format!(
                        "Root {} {}",
                        if after { "after" } else { "before" },
                        self.layers.name(target)
                    ),
                )
            } else if !sibling
                && y >= row.top + row.height * 0.25
                && y < row.top + row.height * 0.75
            {
                (
                    Placement {
                        parent: Some(target),
                        before: None,
                    },
                    Some(target),
                    format!("Inside {}", self.layers.name(target)),
                )
            } else {
                let after = y >= row.top + row.height * if sibling { 0.5 } else { 0.75 };
                (
                    Placement {
                        parent: row.layer.parent,
                        before: if after { next } else { Some(target) },
                    },
                    Some(target),
                    format!(
                        "{} {}",
                        if after { "After" } else { "Before" },
                        self.layers.name(target)
                    ),
                )
            }
        } else {
            (
                Placement {
                    parent: None,
                    before: None,
                },
                None,
                "Append at root".into(),
            )
        };
        let outside = position.x
            < self.timeline_bounds.origin.x - px(crate::layers::panel::RAIL_WIDTH)
            || position.x > self.timeline_bounds.right()
            || y < RULER_HEIGHT
            || y > self.layer_viewport_height();
        let error = if outside {
            Some("Drop within the layer area".into())
        } else {
            self.validate_layer_move(id, at).err()
        };
        let valid = error.is_none();
        if valid
            && let Some(previous) = self
                .current_drop()
                .filter(|d| d.valid && d.gutter == gutter && d.sibling == sibling)
        {
            // A little spatial hysteresis absorbs hand jitter without delaying a
            // deliberate crossing or hiding an invalid/outside destination.
            let margin = ((previous.bottom - previous.top) / 3.0).clamp(0.0, 8.0);
            if y >= previous.top - margin && y <= previous.bottom + margin {
                return previous.clone();
            }
        }
        LayerDrop {
            at,
            target,
            feedback: error.unwrap_or(feedback),
            valid,
            top,
            bottom,
            gutter,
            sibling,
        }
    }
    pub fn finish_layer_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(edit) = self.layer_edit.take() {
            let reorder = matches!(edit.kind, EditKind::Reorder { .. });
            if let EditKind::Reorder {
                drop: Some(drop),
                moved: true,
                ..
            } = edit.kind
                && drop.valid
                && self.reparent_layer(edit.id, drop.at, cx).is_ok()
                && let Some(parent) = drop.at.parent
            {
                self.layers.reveal(parent);
            }
            if reorder {
                self.select_layer(edit.id, window, cx);
            }
        }
        self.history_changed(cx);
    }
    pub fn cancel_layer_edit(&mut self) {
        if let Some(edit) = self.layer_edit.take() {
            if matches!(edit.kind, EditKind::Resize { .. }) {
                let mut heights = edit.original.into_iter();
                self.layers
                    .edit_heights(|layer| heights.next().unwrap_or(layer.height));
            }
            self.layer_offset = edit.offset;
        }
    }
    fn current_drop(&self) -> Option<&LayerDrop> {
        let edit = self.layer_edit.as_ref()?;
        if let EditKind::Reorder {
            drop: Some(drop),
            moved: true,
            ..
        } = &edit.kind
        {
            Some(drop)
        } else {
            None
        }
    }
    pub fn layer_drop_feedback(&self) -> Option<&str> {
        self.current_drop().map(|d| d.feedback.as_str())
    }
    pub fn layer_drop_target(&self) -> Option<(LayerId, bool)> {
        let drop = self.current_drop()?;
        drop.target.map(|id| (id, drop.valid))
    }
}

fn drag_destination(
    id: LayerId,
    frozen: &HashMap<LayerId, Row>,
    picked_up: &[Row],
    mut rows: Vec<Row>,
    offset: f32,
) -> Vec<Row> {
    let mut top = RULER_HEIGHT - offset;
    let mut branch_depth = None;
    rows.retain_mut(|row| {
        if row.layer.id == id {
            top += picked_up.iter().map(|r| r.height).sum::<f32>();
            branch_depth = Some(row.depth);
            return false;
        }
        // Descendants follow the dragged root contiguously in display order.
        if branch_depth.is_some_and(|depth| row.depth > depth) {
            return false;
        }
        branch_depth = None;
        if let Some(original) = frozen.get(&row.layer.id)
            && original.layer.collapsed == row.layer.collapsed
        {
            row.height = original.height;
        }
        row.top = top;
        top += row.height;
        true
    });
    rows
}

fn same_positions(a: &[Row], b: &[Row]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.layer.id == b.layer.id && a.top == b.top && a.height == b.height && a.depth == b.depth
        })
}
#[cfg(test)]
#[path = "../tests/layers/layer_drag.rs"]
mod tests;
