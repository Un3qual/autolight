use super::{Cue, CueEditor, CuePart};
use crate::{app::workspace::Workspace, layers::LayerId};
use autolight_audio::viewport::Viewport;
use gpui_kit::component::{Sizable, input::Input};
use gpui_kit::{Context, IntoElement, TestSupportExt, canvas, div, prelude::*, px, rgb, rgba};

// Shared geometry keeps tiny ranges hittable without changing their audio timing.
fn extent(cue: &Cue, editor: &CueEditor, viewport: Viewport, width: f64) -> Option<(f64, f64)> {
    let start =
        (editor.seconds(cue.start_frame) - viewport.start_seconds) * viewport.pixels_per_second;
    let end = (editor.seconds(cue.end_frame) - viewport.start_seconds) * viewport.pixels_per_second;
    if end < 0.0 || start > width {
        return None;
    }
    if cue.is_point() {
        return (start >= 0.0 && start <= width).then_some((start - 6.0, start + 6.0));
    }
    let left = start.clamp(0.0, (width - 12.0).max(0.0));
    let right = end.max(left + 12.0).min(width);
    Some((left, right))
}

pub fn hit(
    editor: &CueEditor,
    viewport: Viewport,
    x: f64,
    y: f64,
    width: f64,
) -> Option<(u64, CuePart)> {
    if !(20.0..=64.0).contains(&y) {
        return None;
    }
    editor.items().iter().rev().find_map(|cue| {
        let (left, right) = extent(cue, editor, viewport, width)?;
        if x < left - 2.0 || x > right + 2.0 {
            return None;
        }
        if cue.is_point() {
            return Some((cue.id, CuePart::Move));
        }
        let handle = ((right - left) / 4.0).min(6.0);
        let start_visible = editor.seconds(cue.start_frame) >= viewport.start_seconds;
        let end_visible = (editor.seconds(cue.end_frame) - viewport.start_seconds)
            * viewport.pixels_per_second
            <= width;
        let part = if start_visible && x <= left + handle {
            CuePart::Start
        } else if end_visible && x >= right - handle {
            CuePart::End
        } else {
            CuePart::Move
        };
        Some((cue.id, part))
    })
}

pub fn lane_content(
    view: &Workspace,
    layer: LayerId,
    interactive: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let entity = cx.entity();
    let editor = view.layers.cue(layer);
    let selected = editor.and_then(CueEditor::selected).map(|cue| cue.id);
    let renaming = (interactive && view.layers.annotation_target() == Some(layer))
        .then_some(view.renaming_cue)
        .flatten();
    let items = editor.map(CueEditor::items).unwrap_or_default();
    let mut labels = Vec::new();
    let cues = items.iter().filter_map(|cue| {
        let (left, right) = extent(cue, editor?, view.viewport, view.width())?;
        let id = cue.id;
        let color = rgb(cue.color.rgb());
        if right - left <= 46.0 && renaming != Some(id) {
            // Keep narrow cue names in a separate strip above the drag targets.
            let x = if cue.is_point() { left + 6.0 } else { left };
            labels.push((x, cue));
        }
        let element_id = if layer == LayerId::Annotations {
            gpui_kit::ElementId::from(("cue", cue.id))
        } else {
            format!("cue-{}-{}", layer.key(), cue.id).into()
        };
        Some(
            div()
                .group("cue-marker")
                .id(if interactive {
                    element_id
                } else {
                    format!("ghost-cue-{}-{}", layer.key(), cue.id).into()
                })
                .test_support()
                .absolute()
                .left(px(left as f32))
                .top(px(20.0))
                .w(px((right - left) as f32))
                .h(px(44.0))
                .overflow_hidden()
                .rounded(px(3.0))
                .border_1()
                .border_color(if cue.is_point() {
                    rgba(0xffffff00)
                } else if selected == Some(cue.id) {
                    rgb(0xe6e6eb)
                } else {
                    color.opacity(0.6)
                })
                .bg(color.opacity(if cue.is_point() {
                    0.0
                } else if selected == Some(id) {
                    0.3
                } else {
                    0.16
                }))
                .cursor(gpui_kit::CursorStyle::OpenHand)
                .when(interactive, |el| {
                    el.on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(move |v, event: &gpui_kit::MouseDownEvent, window, cx| {
                            if event.click_count == 2 {
                                v.select_layer(layer, window, cx);
                                v.begin_cue_rename(id, window, cx);
                                cx.stop_propagation();
                            }
                        }),
                    )
                })
                .when(cue.is_point(), |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(px(5.0))
                            .top(px(5.0))
                            .w(px(2.0))
                            .h(px(34.0))
                            .bg(color),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(2.0))
                            .top(px(1.0))
                            .size(px(8.0))
                            .rounded(px(2.0))
                            .bg(if selected == Some(id) {
                                rgb(0xffffff)
                            } else {
                                color
                            }),
                    )
                })
                .when(!cue.is_point(), |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(px(3.0))
                            .top(px(12.0))
                            .w(px(2.0))
                            .h(px(18.0))
                            .cursor(gpui_kit::CursorStyle::ResizeLeftRight)
                            .bg(rgba(0xffffffaa))
                            .when(selected != Some(id), |el| {
                                el.opacity(0.0)
                                    .group_hover("cue-marker", |el| el.opacity(1.0))
                            }),
                    )
                    .child(
                        div()
                            .absolute()
                            .right(px(3.0))
                            .top(px(12.0))
                            .w(px(2.0))
                            .h(px(18.0))
                            .cursor(gpui_kit::CursorStyle::ResizeLeftRight)
                            .bg(rgba(0xffffffaa))
                            .when(selected != Some(id), |el| {
                                el.opacity(0.0)
                                    .group_hover("cue-marker", |el| el.opacity(1.0))
                            }),
                    )
                })
                .when(right - left > 46.0 && renaming != Some(id), |el| {
                    el.child(
                        div()
                            .px(px(12.0))
                            .py(px(12.0))
                            .text_size(px(12.0))
                            .truncate()
                            .child(cue.name.clone()),
                    )
                }),
        )
    });
    let rename = renaming.and_then(|id| {
        let editor = editor?;
        let cue = editor.items().iter().find(|cue| cue.id == id)?;
        let (left, right) = extent(cue, editor, view.viewport, view.width())?;
        let width = (right - left).max(160.0).min(view.width());
        Some(
            div()
                .id("cue-inline-editor")
                .test_support()
                .absolute()
                .left(px(left.min((view.width() - width).max(0.0)) as f32))
                .top(px(28.0))
                .w(px(width as f32))
                .px(px(6.0))
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation()
                })
                .child(
                    Input::new(&view.inline_name)
                        .id("cue-inline-name")
                        .aria_label("Rename cue")
                        .small(),
                ),
        )
    });
    div()
        .id(if !interactive {
            format!("ghost-cue-lane-{}", layer.key())
        } else if layer == LayerId::Annotations {
            "cue-lane".to_owned()
        } else {
            format!("cue-lane-{}", layer.key())
        })
        .test_support()
        .relative()
        .h_full()
        .overflow_hidden()
        .border_t_1()
        .border_color(rgba(0xffffff14))
        .bg(rgba(0xffffff03))
        .child(
            canvas(
                move |bounds, _, cx| {
                    entity.update(cx, |v, _| {
                        if interactive && v.layers.annotation_target() == Some(layer) {
                            v.cue_bounds = bounds;
                        }
                    });
                },
                |_, _, _, _| {},
            )
            .size_full(),
        )
        .children(cues)
        .children(cue_labels(labels, selected, view.width()))
        .children(rename)
}

fn cue_labels(
    mut labels: Vec<(f64, &Cue)>,
    selected: Option<u64>,
    width: f64,
) -> impl Iterator<Item = impl IntoElement> {
    // Cue order is also hit-test order. Sort only the visible labels, giving the
    // selected one first claim on space even at the right edge.
    labels.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let mut right = width;
    let mut output = Vec::new();
    let reserved = labels
        .iter()
        .find(|(_, cue)| selected == Some(cue.id))
        .map(|(x, _)| {
            let left = x.min((width - 144.0).max(0.0));
            left..left + 144.0
        });
    for (x, cue) in labels {
        let active = selected == Some(cue.id);
        let mut left = x;
        if let Some(area) = &reserved {
            if active {
                left = area.start;
                right = area.end.min(width);
            } else if area.contains(&x) {
                continue;
            } else if x < area.start {
                right = right.min(area.start);
            }
        }
        let space = (right - left - 5.0).min(144.0);
        if space < 38.0 {
            continue;
        }
        right = left;
        output.push(
            div()
                .absolute()
                .top(px(2.0))
                .left(px(left as f32 + 3.0))
                .w(px(space as f32))
                .truncate()
                .text_size(px(12.0))
                .line_height(px(16.0))
                .text_color(if active { rgb(0xffffff) } else { rgb(0xcacaca) })
                .child(cue.name.clone()),
        );
    }
    output.into_iter()
}

#[cfg(test)]
#[path = "../../tests/annotations/annotation_instances.rs"]
mod instance_tests;
