use crate::app::presentation::layer_action;
use crate::app::workspace::Menu;
use crate::app::workspace::Workspace;
use crate::layers::row_chrome::resize_grip;
use crate::layers::{LayerKind, RULER_HEIGHT, Row};
use gpui_kit::TestSupportExt;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::Input;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Disableable, Sizable};
use gpui_kit::{Context, IntoElement, MouseButton, div, prelude::*, px, relative, rgb, rgba};
fn hidden_layers(view: &Workspace, cx: &mut Context<Workspace>) -> Option<Popover> {
    let count = view
        .layers
        .records()
        .iter()
        .filter(|layer| !layer.visible)
        .count();
    if count == 0 {
        return None;
    }
    let owner = cx.entity();
    let content_owner = owner.clone();
    Some(
        Popover::new("hidden-layer-menu")
            .open(view.menus.root == Some(Menu::HiddenLayers))
            .on_open_change(move |open, _, cx| {
                owner.update(cx, |v, cx| {
                    v.menus.set(Menu::HiddenLayers, *open);
                    cx.notify();
                });
            })
            .trigger(
                Button::new("hidden-layers")
                    .ghost()
                    .small()
                    .compact()
                    .h(px(24.0))
                    .label(format!("{count} hidden"))
                    .accessibility_label("Show hidden layers"),
            )
            .content(move |_, _, cx| {
                let state = cx.entity();
                let hidden = content_owner
                    .read(cx)
                    .layers
                    .records()
                    .iter()
                    .filter(|layer| !layer.visible)
                    .map(|layer| layer.id);
                div()
                    .w(px(180.0))
                    .flex()
                    .flex_col()
                    .children(hidden.map(|id| {
                        crate::layers::menu::choice_button(
                            format!("show-layer-{}", id.key()),
                            content_owner.read(cx).layers.name(id),
                            &content_owner,
                            &state,
                            move |v, window, cx| {
                                v.layers.reveal(id);
                                v.select_layer(id, window, cx);
                                v.history_changed(cx);
                            },
                        )
                        .accessibility_label(format!(
                            "Show {} layer",
                            content_owner.read(cx).layers.name(id)
                        ))
                    }))
            }),
    )
}

pub fn rail(
    view: &mut Workspace,
    rows: &[Row],
    window: &gpui_kit::Window,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let mut cache = std::mem::take(&mut view.rail_rows);
    let content = cache.element(view, rows, window, cx);
    view.rail_rows = cache;
    let window_height = f32::from(window.viewport_size().height);
    div()
        .w(px(view.rail_width))
        .bg(rgb(0x202020))
        .h_full()
        .relative()
        .flex_shrink_0()
        .on_scroll_wheel(cx.listener(Workspace::scroll_layers))
        .border_r_1()
        .border_color(rgba(0xffffff12))
        .child(
            div()
                .h(px(RULER_HEIGHT))
                .px(px(8.0))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(12.0))
                .text_color(rgb(0xb9b9b9))
                .child("Layers")
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(crate::layers::menu::menu(view, cx))
                        .children(hidden_layers(view, cx)),
                ),
        )
        .child(
            div()
                .absolute()
                .top(px(RULER_HEIGHT))
                .bottom_0()
                .left_0()
                .right_0()
                .overflow_hidden()
                .children(group_guides(rows))
                .when(view.layer_edit.is_none(), |el| {
                    el.children(
                        rows.iter()
                            .filter(|r| {
                                // The current window is a safe upper bound even before
                                // the timeline's first resized frame has been measured.
                                r.top + r.height > RULER_HEIGHT
                                    && r.top - RULER_HEIGHT < window_height
                            })
                            .map(|row| background(view, *row, cx)),
                    )
                })
                .child(content),
        )
        .child(
            div()
                .id("resize-layer-panel")
                .test_support()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(px(5.0))
                .cursor(gpui_kit::CursorStyle::ResizeLeftRight)
                .hover(|el| el.bg(rgba(0xffffff2b)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, event: &gpui_kit::MouseDownEvent, w, cx| {
                        if v.prepare_layer_interaction(w, cx) {
                            if event.click_count == 2 {
                                v.rail_width = super::DEFAULT_WIDTH;
                                cx.notify();
                            } else {
                                v.resizing_rail = true;
                            }
                        }
                        cx.stop_propagation();
                    }),
                ),
        )
        .when_some(view.layer_drop_feedback(), |el, feedback| {
            el.child(
                div()
                    .id("layer-drop-feedback")
                    .test_support()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .p(px(6.0))
                    .bg(rgb(0x29292e))
                    .text_size(px(12.0))
                    .child(feedback.to_owned()),
            )
        })
}

fn group_guides(rows: &[Row]) -> Vec<gpui_kit::AnyElement> {
    rows.iter()
        .zip(group_ends(rows))
        .enumerate()
        .filter_map(|(index, (parent, end))| {
            if end <= index + 1 {
                return None;
            }
            let last = &rows[end - 1];
            Some(
                div()
                    .id(format!("layer-group-{}", parent.layer.id.key()))
                    .test_support()
                    .absolute()
                    .top(px(parent.top - RULER_HEIGHT))
                    .left(px(4.0 + (parent.depth as f32 * 10.0).min(26.0)))
                    .right(px(4.0))
                    .h(px(last.top + last.height - parent.top))
                    .border_l_1()
                    .border_color(rgb(parent.layer.color).opacity(0.28))
                    .into_any_element(),
            )
        })
        .collect()
}

// Rows remain in tree order even while their vertical positions animate.
fn group_ends(rows: &[Row]) -> Vec<usize> {
    let mut ends = vec![rows.len(); rows.len()];
    let mut parents: Vec<usize> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        while let Some(&parent) = parents.last() {
            if rows[parent].depth < row.depth {
                break;
            }
            ends[parent] = index;
            parents.pop();
        }
        parents.push(index);
    }
    ends
}
fn background(view: &Workspace, row: Row, cx: &Context<Workspace>) -> impl IntoElement {
    div()
        .absolute()
        .top(px(row.top - RULER_HEIGHT))
        .left_0()
        .right_0()
        .h(px(row.height))
        .overflow_hidden()
        .border_b_1()
        .border_color(rgba(0xffffff12))
        .bg(background_color(view, row.layer.id))
        .child(flash(view, row, cx))
}
fn background_color(view: &Workspace, id: crate::layers::LayerId) -> gpui_kit::Rgba {
    if let Some((target, valid)) = view.layer_drop_target()
        && target == id
    {
        if valid {
            rgba(0xffffff25)
        } else {
            rgba(0xff807025)
        }
    } else if view.layers.selected == id {
        rgba(0xffffff1b)
    } else {
        rgba(0xffffff00)
    }
}
fn flash(view: &Workspace, row: Row, cx: &Context<Workspace>) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .bg(rgb(row.layer.color).opacity(view.layer_brightness(row.layer.id, cx) * 0.42))
}

pub(crate) fn rail_row(
    view: &Workspace,
    row: Row,
    interactive: bool,
    cx: &mut Context<Workspace>,
) -> gpui_kit::AnyElement {
    row_with_labels(
        view,
        row,
        interactive,
        true,
        true,
        &view.input_path(row.layer.id),
        cx,
    )
}

pub(super) fn row_with_labels(
    view: &Workspace,
    row: Row,
    interactive: bool,
    decorated: bool,
    visual: bool,
    path: &str,
    cx: &mut Context<Workspace>,
) -> gpui_kit::AnyElement {
    #[cfg(test)]
    {
        view.perf.borrow_mut().rail_row_builds += 1;
    }
    let id = row.layer.id;
    let name = view.layers.name(id);
    let type_label = if id.kind() == LayerKind::Events {
        view.layers.detector(id).map_or_else(
            || id.title().to_owned(),
            |e| format!("Events · {}", e.detector.name()),
        )
    } else {
        id.title().to_owned()
    };
    let prefix = if interactive { "" } else { "ghost-" };
    let title = if interactive && view.layer_name.target == Some(id) {
        Input::new(&view.layer_name.input)
            .id("inline-layer-name")
            .aria_label("Rename layer")
            .small()
            .h_full()
            .flex_1()
            .min_w_0()
            .into_any_element()
    } else {
        Button::new(format!("{prefix}select-layer-{}", id.key()))
            .ghost()
            .small()
            .compact()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .px(px(4.0))
            .py_0()
            .disabled(!interactive)
            .accessibility_label(format!("Select {} → {} layer", path, name))
            // Keep a child so Kit retains normal title-button sizing offscreen.
            .child(
                div()
                    .w_full()
                    .text_left()
                    .text_size(px(13.0))
                    .line_height(px(16.0))
                    .truncate()
                    .text_color(rgb(0xd9d9df))
                    .when(visual, |el| el.child(name.clone())),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &gpui_kit::MouseDownEvent, w, cx| {
                    if interactive && e.click_count == 2 {
                        v.begin_layer_rename(id, w, cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .on_click(cx.listener(move |v, _, w, cx| {
                if interactive && v.layer_name.target != Some(id) {
                    v.select_layer(id, w, cx);
                }
            }))
            .into_any_element()
    };
    div()
        .group("layer-row")
        .id(format!("{prefix}layer-{}", id.key()))
        .test_support()
        .absolute()
        .top(px(row.top - RULER_HEIGHT))
        .left_0()
        .right_0()
        .h(px(row.height))
        .flex()
        .items_start()
        .pl(px(11.0 + (row.depth as f32 * 10.0).min(26.0)))
        .pr(px(8.0))
        .overflow_hidden()
        .border_b_1()
        .border_color(if decorated {
            rgba(0xffffff12)
        } else {
            rgba(0xffffff00)
        })
        .when(decorated, |el| el.bg(background_color(view, id)))
        .when(interactive, |el| {
            el.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, w, cx| {
                    v.select_layer(id, w, cx);
                }),
            )
        })
        .when(decorated, |el| el.child(flash(view, row, cx)))
        .child(
            div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .h(relative(0.5))
                .max_h(px(24.0))
                .when(row.layer.collapsed, |el| el.h_full())
                .child(
                    div()
                        .id(format!("{prefix}drag-layer-{}", id.key()))
                        .when(interactive && view.layers.selected != id, |el| {
                            el.opacity(0.0)
                                .group_hover("layer-row", |el| el.opacity(1.0))
                        })
                        .test_support()
                        .w(px(12.0))
                        .h_full()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor(gpui_kit::CursorStyle::OpenHand)
                        .text_color(rgb(0x9b9ba3))
                        .when(visual, |el| {
                            el.child(
                                gpui_kit::component::Icon::new(IconName::GripVertical)
                                    .size(px(12.0)),
                            )
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |v, e: &gpui_kit::MouseDownEvent, w, cx| {
                                if interactive {
                                    v.begin_layer_edit(id, false, e.position, w, cx);
                                }
                                cx.stop_propagation();
                            }),
                        ),
                )
                .child(
                    layer_action(format!("{prefix}collapse-{}", id.key()))
                        .disabled(!interactive)
                        .w(px(18.0))
                        .when(visual, |button| {
                            button.icon(
                                gpui_kit::component::Icon::new(if row.layer.collapsed {
                                    IconName::ChevronRight
                                } else {
                                    IconName::ChevronDown
                                })
                                .size(px(12.0)),
                            )
                        })
                        .accessibility_label(format!(
                            "{} {} layer",
                            if row.layer.collapsed {
                                "Expand"
                            } else {
                                "Collapse"
                            },
                            name
                        ))
                        .tooltip("Collapse / expand lane")
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |v, _, w, cx| v.change_layer(id, true, w, cx))),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .h(relative(0.5))
                        .max_h(px(24.0))
                        .when(row.layer.collapsed, |el| el.h_full())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(title),
                        )
                        .when(
                            name != id.title() && name != id.label() && !row.layer.collapsed,
                            |el| {
                                el.child(
                                    div()
                                        .id(format!("{prefix}layer-type-{}", id.key()))
                                        .test_support()
                                        .aria_label(type_label.clone())
                                        .max_w(relative(0.36))
                                        .truncate()
                                        .text_size(px(11.0))
                                        .text_color(rgb(0xbcbcbc))
                                        .px(px(4.0))
                                        .flex_shrink_0()
                                        .when(visual, |el| el.child(type_label)),
                                )
                            },
                        )
                        .when(interactive, |el| {
                            el.child(
                                div()
                                    .h_full()
                                    .flex_shrink_0()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .child(crate::layers::menu::manage(view, id, cx)),
                            )
                        }),
                )
                .when(!row.layer.collapsed, |el| {
                    el.child(
                        div()
                            .id(format!("{prefix}layer-controls-{}", id.key()))
                            .test_support()
                            .flex()
                            .items_center()
                            .flex_1()
                            .min_h_0()
                            .max_h(px(22.0))
                            .mt(px(2.0))
                            .gap(px(2.0))
                            .when(interactive && id.kind().is_audio(), |el| {
                                el.child(
                                    div()
                                        .h_full()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .child(crate::timeline::waveform::ui::selector(
                                            view, id, cx,
                                        )),
                                )
                                .child(
                                    div()
                                        .h_full()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .child(
                                            crate::processing::inputs::listening::listen_control(
                                                view, id, cx,
                                            ),
                                        ),
                                )
                            })
                            .child(div().flex_1())
                            .when(interactive, |el| {
                                el.child(
                                    div()
                                        .h_full()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .child(crate::layers::menu::child_menu(view, row, cx)),
                                )
                            })
                            .child(
                                layer_action(format!("{prefix}visible-{}", id.key()))
                                    .disabled(!interactive)
                                    .when(visual, |button| {
                                        button.icon(
                                            gpui_kit::component::Icon::new(IconName::Eye)
                                                .size(px(14.0))
                                                .max_h(relative(1.0)),
                                        )
                                    })
                                    .accessibility_label(format!("Hide {} layer", name))
                                    .tooltip("Hide layer")
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(cx.listener(move |v, _, w, cx| {
                                        v.change_layer(id, false, w, cx)
                                    })),
                            ),
                    )
                }),
        )
        .when(interactive && !row.layer.collapsed, |el| {
            el.child(resize_grip(row, "layer", cx))
        })
        .into_any_element()
}

#[cfg(test)]
#[path = "../../tests/layers/rail.rs"]
mod tests;
