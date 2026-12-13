//! Common curve/point painting and selection gestures for signal-result lanes.
use crate::{
    app::workspace::Workspace,
    layers::{
        Row,
        row_chrome::{intersects_mask, resize_grip},
        visible_events,
    },
};
use gpui_kit::{
    Bounds, Context, IntoElement, MouseButton, PathBuilder, canvas, fill, point, prelude::*, px,
    rgb, size,
};

pub(super) fn lane_content(
    view: &Workspace,
    row: Row,
    interactive: bool,
    cx: &mut Context<Workspace>,
) -> gpui_kit::AnyElement {
    let id = row.layer.id;
    #[cfg(test)]
    let metrics = view.perf.clone();
    let viewport = view.viewport;
    let beats = view
        .layers
        .analysis_result(&id)
        .and_then(|s| s.output.clone());
    let events_output = view
        .layers
        .events_result(&id)
        .and_then(|s| s.output.clone());
    let curve_output = view
        .layers
        .curve_result(&id)
        .and_then(|s| s.output.clone())
        .filter(|_| {
            !id.kind().is_descriptor()
                || view
                    .layers
                    .record(id)
                    .and_then(|r| r.computation.origin.as_ref())
                    .is_some_and(|origin| view.input_queries().origin_inputs_current(id, origin))
        });
    let selected = view.event_selection().filter(|s| s.layer == id).cloned();
    let region = view
        .event_drag
        .as_ref()
        .filter(|d| d.layer == id)
        .and_then(|d| d.region);
    crate::layers::row_chrome::lane_frame(row, interactive)
        .when(!row.layer.collapsed, |el| {
            el.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        if !intersects_mask(bounds, window) {
                            return;
                        }
                        if let Some((start, end)) = region {
                            let left = ((start - viewport.start_seconds)
                                * viewport.pixels_per_second)
                                .clamp(0.0, f64::from(bounds.size.width));
                            let right = ((end - viewport.start_seconds)
                                * viewport.pixels_per_second)
                                .clamp(left, f64::from(bounds.size.width));
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.origin.x + px(left as f32), bounds.origin.y),
                                    size(px((right - left) as f32), bounds.size.height),
                                ),
                                rgb(row.layer.color).opacity(0.14),
                            ));
                        }
                        if id.kind().output_type() == crate::layers::SignalType::Curve {
                            let curve = curve_output.as_ref().map(|o| o.curve.as_ref());
                            if let Some(curve) = curve {
                                let mut path = PathBuilder::stroke(px(1.3));
                                let mut first = true;
                                let top = if row.height < 30.0 { 2.0 } else { 15.0 };
                                let height = (f32::from(bounds.size.height) - top - 3.0).max(1.0);
                                for (x, value) in curve.visible(
                                    viewport.start_seconds,
                                    viewport.pixels_per_second,
                                    f64::from(bounds.size.width),
                                ) {
                                    #[cfg(test)]
                                    {
                                        *metrics
                                            .borrow_mut()
                                            .lane_geometry_visits
                                            .entry(id)
                                            .or_default() += 1;
                                    }
                                    let p = point(
                                        bounds.origin.x + px(x as f32),
                                        bounds.bottom() - px(3.0 + height * value),
                                    );
                                    if first {
                                        path.move_to(p);
                                        first = false;
                                    } else {
                                        path.line_to(p);
                                    }
                                }
                                if !first && let Ok(path) = path.build() {
                                    window.paint_path(path, rgb(row.layer.color));
                                }
                            }
                            return;
                        }
                        let events = if id.is_event_processor() {
                            events_output.as_ref().map(|o| o.events.times())
                        } else {
                            beats.as_ref().map(|o| id.events(o))
                        };
                        if let Some(events) = events {
                            let top = if row.height < 20.0 { 1.0 } else { 13.0 };
                            let height = (bounds.size.height - px(top + 3.0)).max(px(3.0));
                            for (index, x) in visible_events(
                                events,
                                viewport.start_seconds,
                                viewport.pixels_per_second,
                                f64::from(bounds.size.width),
                            ) {
                                #[cfg(test)]
                                {
                                    *metrics
                                        .borrow_mut()
                                        .lane_geometry_visits
                                        .entry(id)
                                        .or_default() += 1;
                                }
                                let active = selected.as_ref().is_some_and(|s| s.contains(index));
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(
                                            bounds.origin.x + px(x as f32),
                                            bounds.origin.y + px(top),
                                        ),
                                        size(px(if active { 3.0 } else { 2.0 }), height),
                                    ),
                                    rgb(if active {
                                        0xffffff
                                    } else if id.is_event_processor() {
                                        events_output
                                            .as_ref()
                                            .and_then(|o| o.events.kinds().get(index))
                                            .map_or(row.layer.color, |k| k.color(row.layer.color))
                                    } else {
                                        row.layer.color
                                    })
                                    .opacity(if active {
                                        1.0
                                    } else {
                                        0.65
                                    }),
                                ));
                            }
                            // Selected markers are painted separately so decimation never hides them.
                            if let Some(selection) = &selected {
                                for (_, x) in selection.visible(
                                    events,
                                    viewport.start_seconds,
                                    viewport.pixels_per_second,
                                    f64::from(bounds.size.width),
                                ) {
                                    window.paint_quad(fill(
                                        Bounds::new(
                                            point(
                                                bounds.origin.x + px(x as f32),
                                                bounds.origin.y + px(top),
                                            ),
                                            size(px(3.0), height),
                                        ),
                                        rgb(0xffffff),
                                    ));
                                }
                            }
                        }
                    },
                )
                .size_full(),
            )
        })
        .when(interactive, |el| {
            el.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, event: &gpui_kit::MouseDownEvent, w, cx| {
                    if !row.layer.collapsed
                        && !v.import.loading
                        && v.finish_cue_rename(false, w, cx)
                    {
                        v.begin_event_drag(id, event.position, event.modifiers, w, cx);
                    }
                    cx.stop_propagation();
                }),
            )
        })
        .when(interactive && !row.layer.collapsed, |el| {
            el.child(resize_grip(row, "lane", cx))
        })
        .into_any_element()
}
