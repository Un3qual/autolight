//! Generated interval painting, including selected/active spans after decimation.
use crate::{
    annotations::events::EventSelection, app::workspace::Workspace, layers::Row,
    processing::event_detection::DetectedEvents,
};
use gpui_kit::{
    Bounds, Context, IntoElement, MouseButton, canvas, fill, point, prelude::*, px, rgb, size,
};

pub(crate) struct PaintSpan {
    pub index: usize,
    pub left: f64,
    pub right: f64,
}
pub(crate) fn visible_spans(
    output: &DetectedEvents,
    selected: Option<&EventSelection>,
    active: Option<usize>,
    start: f64,
    pps: f64,
    width: f64,
    pixel_size: f64,
) -> Vec<PaintSpan> {
    let mut spans = Vec::new();
    if !start.is_finite()
        || !pps.is_finite()
        || pps <= 0.0
        || !width.is_finite()
        || width <= 0.0
        || !pixel_size.is_finite()
        || pixel_size <= 0.0
    {
        return spans;
    }
    let Some(ends) = &output.ends() else {
        return spans;
    };
    let first = ends.partition_point(|t| f64::from(*t) <= start);
    let last = output
        .times()
        .partition_point(|t| f64::from(*t) < start + width / pps)
        .min(ends.len());
    let span = |index| {
        output.range(index).and_then(|(s, e)| {
            let left = ((s - start) * pps).max(0.0);
            let right = ((e - start) * pps).min(width);
            (right > left).then_some(PaintSpan { index, left, right })
        })
    };
    let mut i = first;
    while i < last {
        let left = ((f64::from(output.times()[i]) - start) * pps).max(0.0);
        let bucket_end = start + ((left / pixel_size).floor() + 1.0) * pixel_size / pps;
        let next = output
            .times()
            .partition_point(|t| f64::from(*t) < bucket_end)
            .max(i + 1)
            .min(last);
        let chosen = selected
            .and_then(|s| {
                let r = s.ranges.get(s.ranges.partition_point(|r| r.end <= i))?;
                (r.start < next).then_some(r.start.max(i))
            })
            .unwrap_or(i);
        let trailing = next - 1;
        let extends_bucket = f64::from(ends[trailing]) > bucket_end;
        // A short start in the same pixel must not hide a later sustained span.
        // Keep actual edges/styles for both selected and trailing representatives.
        let representative = if extends_bucket && selected.is_none_or(|s| !s.contains(chosen)) {
            trailing
        } else {
            chosen
        };
        if let Some(s) = span(representative) {
            spans.push(s);
        }
        if extends_bucket
            && trailing != representative
            && let Some(s) = span(trailing)
        {
            spans.push(s);
        }
        i = next;
    }
    // Heard playback remains visible even when a selected representative shares its pixel.
    if let Some(active) = active.filter(|i| *i >= first && *i < last)
        && !spans.iter().any(|s| s.index == active)
        && let Some(s) = span(active)
    {
        spans.push(s);
    }
    spans
}

pub fn lane_content(
    view: &Workspace,
    row: Row,
    interactive: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let id = row.layer.id;
    let viewport = view.viewport;
    let width = view.width();
    let output = view
        .layers
        .events_result(&id)
        .and_then(|s| s.output.clone());
    let selected = view.event_selection().filter(|s| s.layer == id).cloned();
    let active = view.active_region(id);
    let spans: Vec<_> = output
        .as_ref()
        .filter(|_| {
            !row.layer.collapsed && crate::layers::row_chrome::row_in_view(view, row, interactive)
        })
        .map_or_else(Vec::new, |o| {
            visible_spans(
                &o.events,
                selected.as_ref(),
                active,
                viewport.start_seconds,
                viewport.pixels_per_second,
                width,
                1.0,
            )
            .into_iter()
            .map(|span| {
                (
                    span.index,
                    span.left,
                    span.right,
                    view.sources
                        .original_source()
                        .is_some_and(|s| view.layers.event_index_accepted(id, span.index, &s.path)),
                )
            })
            .collect()
        });
    #[cfg(test)]
    if !spans.is_empty() {
        *view
            .perf
            .borrow_mut()
            .lane_geometry_visits
            .entry(id)
            .or_default() += spans.len();
    }
    crate::layers::row_chrome::lane_frame(row, interactive)
        .when(!row.layer.collapsed, |el| {
            el.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        if !crate::layers::row_chrome::intersects_mask(bounds, window) {
                            return;
                        }
                        for &(index, left, right, accepted) in &spans {
                            let selected = selected.as_ref().is_some_and(|s| s.contains(index));
                            let color = rgb(row.layer.color);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(
                                        bounds.origin.x + px(left as f32),
                                        bounds.origin.y + px(1.0),
                                    ),
                                    size(px((right - left) as f32), bounds.size.height - px(2.0)),
                                ),
                                color.opacity(if active == Some(index) {
                                    0.38
                                } else if selected {
                                    0.32
                                } else if accepted {
                                    0.20
                                } else {
                                    0.12
                                }),
                            ));
                            for x in [left, right] {
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(bounds.origin.x + px(x as f32), bounds.origin.y),
                                        size(
                                            px(if selected { 2.0 } else { 1.0 }),
                                            bounds.size.height,
                                        ),
                                    ),
                                    color.opacity(0.65),
                                ));
                            }
                        }
                    },
                )
                .size_full(),
            )
        })
        .when(
            interactive
                && !row.layer.collapsed
                && !view.import.loading
                && !view.layer_processing(id),
            |el| {
                el.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, e: &gpui_kit::MouseDownEvent, w, cx| {
                        if !v.finish_cue_rename(false, w, cx) {
                            return;
                        }
                        v.begin_event_drag(id, e.position, e.modifiers, w, cx);
                        cx.stop_propagation();
                    }),
                )
            },
        )
}

#[cfg(test)]
#[path = "../../tests/timeline/regions_geometry.rs"]
mod tests;
