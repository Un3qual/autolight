//! Section intervals and boundary handles over shared row geometry.
use crate::{app::workspace::Workspace, layers::Row};
use gpui_kit::{
    Bounds, Context, IntoElement, MouseButton, TestSupportExt, canvas, div, fill, point,
    prelude::*, px, rgb, rgba, size,
};

pub fn lane_content(
    view: &Workspace,
    row: Row,
    interactive: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let id = row.layer.id;
    let viewport = view.viewport;
    let output = view
        .layers
        .sections_result(&id)
        .and_then(|s| s.output.clone());
    let selected = view.event_selection().filter(|s| s.layer == id).cloned();
    let width = view.width();
    let in_view =
        !row.layer.collapsed && crate::layers::row_chrome::row_in_view(view, row, interactive);
    let visible: Vec<_> = output
        .as_ref()
        .filter(|_| in_view)
        .map_or_else(Vec::new, |o| {
            let first = o
                .starts
                .partition_point(|t| f64::from(*t) <= viewport.start_seconds)
                .saturating_sub(1);
            let last = o.starts.partition_point(|t| {
                f64::from(*t) <= viewport.start_seconds + width / viewport.pixels_per_second
            });
            (first..last)
                .filter_map(|index| {
                    let (start, end) = o.range(index)?;
                    let left =
                        ((start - viewport.start_seconds) * viewport.pixels_per_second).max(0.0);
                    let right =
                        ((end - viewport.start_seconds) * viewport.pixels_per_second).min(width);
                    (right > left).then_some((index, left, right))
                })
                .collect()
        });
    #[cfg(test)]
    if !visible.is_empty() {
        *view
            .perf
            .borrow_mut()
            .lane_geometry_visits
            .entry(id)
            .or_default() += visible.len();
    }
    let paint_regions = visible.clone();
    crate::layers::row_chrome::lane_frame(row, interactive)
        .when(!row.layer.collapsed, |el| {
            el.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        if !crate::layers::row_chrome::intersects_mask(bounds, window) {
                            return;
                        }
                        for &(index, left, right) in &paint_regions {
                            let active = selected.as_ref().is_some_and(|s| s.contains(index));
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(
                                        bounds.origin.x + px(left as f32),
                                        bounds.origin.y + px(1.0),
                                    ),
                                    size(px((right - left) as f32), bounds.size.height - px(2.0)),
                                ),
                                rgb(row.layer.color).opacity(if active {
                                    0.32
                                } else if index % 2 == 0 {
                                    0.10
                                } else {
                                    0.17
                                }),
                            ));
                            if left > 0.0 {
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(bounds.origin.x + px(left as f32), bounds.origin.y),
                                        size(
                                            px(if active { 2.0 } else { 1.0 }),
                                            bounds.size.height,
                                        ),
                                    ),
                                    rgb(row.layer.color).opacity(0.65),
                                ));
                            }
                        }
                    },
                )
                .size_full(),
            )
            .children(
                visible
                    .iter()
                    .filter(|(_, left, right)| right - left > 48.0)
                    .map(|&(index, left, right)| {
                        div()
                            .absolute()
                            .left(px(left as f32))
                            .top(px(if row.height >= 36.0 { 20.0 } else { 5.0 }))
                            .w(px((right - left) as f32))
                            .pl(px(8.0))
                            .pr(px(4.0))
                            .text_size(px(11.0))
                            .text_color(rgb(0xd5cedf))
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .child(format!("Section {}", index + 1)),
                            )
                    }),
            )
        })
        .when(interactive, |el| {
            el.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &gpui_kit::MouseDownEvent, w, cx| {
                    if !row.layer.collapsed
                        && !v.import.loading
                        && !v.layer_processing(id)
                        && v.finish_cue_rename(false, w, cx)
                    {
                        v.begin_event_drag(id, e.position, e.modifiers, w, cx);
                        v.sync_section_boundary(w, cx);
                    }
                    cx.stop_propagation();
                }),
            )
        })
        .when(interactive && !row.layer.collapsed, |el| {
            el.children(
                output
                    .as_ref()
                    .filter(|_| in_view)
                    .into_iter()
                    .flat_map(|o| {
                        crate::layers::visible_events(
                            &o.starts,
                            viewport.start_seconds,
                            viewport.pixels_per_second,
                            width,
                        )
                    })
                    .filter(|(index, _)| *index > 0)
                    .map(|(index, x)| {
                        div()
                            .id(format!("section-boundary-{}-{index}", id.key()))
                            .test_support()
                            .absolute()
                            .left(px(x as f32 - 4.0))
                            .top(px(2.0))
                            .bottom(px(6.0))
                            .w(px(8.0))
                            .cursor(gpui_kit::CursorStyle::ResizeLeftRight)
                            .hover(|el| el.bg(rgba(0xffffff28)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |v, e: &gpui_kit::MouseDownEvent, w, cx| {
                                    v.begin_section_boundary_drag(id, index, e.position, w, cx);
                                    cx.stop_propagation();
                                }),
                            )
                    }),
            )
            .child(crate::layers::row_chrome::resize_grip(row, "lane", cx))
        })
}
