use super::{ToggleAnnotationBrowser, processor};
use crate::app::presentation::toolbar_icon;
use crate::app::workspace::Workspace;
use gpui_kit::{
    Context, IntoElement, TestSupportExt,
    assets::IconName,
    component::{
        Disableable, Selectable, Sizable,
        button::{Button, ButtonVariants},
        input::Input,
        popover::Popover,
    },
    div,
    prelude::*,
    px, rgb, rgba, uniform_list,
};

pub(crate) fn toggle(view: &Workspace, cx: &mut Context<Workspace>) -> Button {
    toolbar_icon("annotation-browser-toggle", IconName::ListMusic)
        .size(px(32.0))
        .selected(view.annotation_browser.open)
        .toggled(view.annotation_browser.open)
        .accessibility_label("Annotation browser")
        .tooltip("Annotations  ⇧⌘A")
        .on_click(
            cx.listener(|v, _, w, cx| v.toggle_annotation_browser(&ToggleAnnotationBrowser, w, cx)),
        )
}

fn filter(view: &Workspace, by_layer: bool, cx: &mut Context<Workspace>) -> impl IntoElement {
    let key = if by_layer {
        "annotation-layer-filter"
    } else {
        "annotation-processor-filter"
    };
    let label = if by_layer {
        view.annotation_browser
            .layer
            .map(|id| view.layers.name(id))
            .unwrap_or_else(|| "All layers".into())
    } else {
        view.annotation_browser
            .processor
            .clone()
            .unwrap_or_else(|| "All processors".into())
    };
    let owner = cx.entity();
    let contents = owner.clone();
    Popover::new(format!("{key}-menu"))
        .open(view.annotation_browser.menu == Some(key))
        .on_open_change(move |open, _, cx| {
            owner.update(cx, |v, cx| {
                v.annotation_browser.menu = if *open { Some(key) } else { None };
                cx.notify();
            })
        })
        .trigger(
            Button::new(key)
                .secondary()
                .small()
                .label(label)
                .flex_1()
                .min_w_0()
                .icon(IconName::ChevronDown)
                .disabled(view.import.loading),
        )
        .content(move |_, _, cx| {
            let popup = cx.entity();
            let choices: Vec<_> = if by_layer {
                contents
                    .read(cx)
                    .annotation_browser
                    .sources
                    .iter()
                    .map(|s| {
                        (
                            format!("annotation-layer-{}", s.id.key()),
                            s.name.clone(),
                            Some(s.id),
                            None,
                        )
                    })
                    .collect()
            } else {
                contents
                    .read(cx)
                    .annotation_browser
                    .processors
                    .iter()
                    .map(|p| {
                        (
                            format!("annotation-processor-{p}"),
                            p.clone(),
                            None,
                            Some(p.clone()),
                        )
                    })
                    .collect()
            };
            div()
                .id(format!("{key}-options"))
                .w(px(240.0))
                .max_h(px(280.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(crate::layers::menu::choice_button(
                    format!("{key}-all"),
                    if by_layer {
                        "All layers"
                    } else {
                        "All processors"
                    },
                    &contents,
                    &popup,
                    move |v, _, cx| {
                        if by_layer {
                            v.annotation_browser.layer = None;
                        } else {
                            v.annotation_browser.processor = None;
                        }
                        v.annotation_browser.menu = None;
                        cx.notify();
                    },
                ))
                .children(choices.into_iter().map(|(id, label, layer, processor)| {
                    crate::layers::menu::choice_button(
                        id,
                        label,
                        &contents,
                        &popup,
                        move |v, _, cx| {
                            if by_layer {
                                v.annotation_browser.layer = layer;
                            } else {
                                v.annotation_browser.processor = processor.clone();
                            }
                            v.annotation_browser.menu = None;
                            cx.notify();
                        },
                    )
                }))
        })
}

fn item(view: &Workspace, index: usize, cx: &mut Context<Workspace>) -> gpui_kit::AnyElement {
    let entry = view.annotation_browser.rows[index];
    let source = &view.annotation_browser.sources[entry.source];
    let cue = &source.editor.items()[entry.cue];
    let (layer, id) = (source.id, cue.id);
    let selected = view.annotation_browser.selection == Some((source.id, cue.id));
    let duration = source.editor.seconds(cue.end_frame - cue.start_frame);
    div()
        .id(format!("annotation-row-{}-{}", source.id.key(), cue.id))
        .test_support()
        .role(gpui_kit::accesskit::Role::ListBoxOption)
        .aria_label(format!(
            "{} at {}",
            cue.name,
            crate::timeline::time_label(entry.seconds, true)
        ))
        .h(px(52.0))
        .w_full()
        .px(px(12.0))
        .flex()
        .items_center()
        .gap(px(10.0))
        .border_b_1()
        .border_color(rgba(0xffffff08))
        .bg(if selected {
            rgba(0xffffff14)
        } else {
            rgba(0xffffff00)
        })
        .hover(|el| el.bg(rgba(0xffffff0c)))
        .cursor_pointer()
        .child(
            div()
                .w(px(3.0))
                .h(px(30.0))
                .rounded_full()
                .flex_shrink_0()
                .bg(rgb(cue.color.rgb())),
        )
        .child(
            div()
                .w(px(76.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .font_family(".AppleSystemUIFontMonospaced")
                .text_size(px(12.0))
                .child(crate::timeline::time_label(entry.seconds, true))
                .child(div().text_size(px(11.0)).text_color(rgb(0xb5b5b5)).child(
                    if cue.is_point() {
                        "Point".into()
                    } else {
                        format!("{duration:.3} s")
                    },
                )),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(div().truncate().child(cue.name.clone()))
                .child(
                    div()
                        .truncate()
                        .text_size(px(11.0))
                        .text_color(rgb(0xb5b5b5))
                        .child(format!("{} · {}", source.name, processor(cue))),
                ),
        )
        .on_click(cx.listener(move |v, _, w, cx| v.open_annotation(layer, id, w, cx)))
        .into_any_element()
}

pub(crate) fn panel(view: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    let browser = &view.annotation_browser;
    let owner = cx.entity();
    div()
        .id("annotation-browser")
        .test_support()
        .track_focus(&browser.focus)
        .key_context("AnnotationBrowser")
        .on_key_down(cx.listener(Workspace::annotation_key))
        .w(px(super::PANEL_WIDTH))
        .flex_shrink_0()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        // The inspector overlays the lower timeline rows; keep the list's last row reachable too.
        .mb(px((f32::from(view.timeline_bounds.size.height)
            - view.layer_viewport_height())
        .max(0.0)))
        .border_l_1()
        .border_r_1()
        .border_color(rgba(0xffffff14))
        .bg(rgba(0x1e1e1eff))
        .child(
            div()
                .h(px(38.0))
                .flex_shrink_0()
                .px(px(12.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().flex_1().child("Annotations"))
                .child(div().text_size(px(11.0)).text_color(rgb(0xb5b5b5)).child(
                    if browser.total == browser.rows.len() {
                        browser.total.to_string()
                    } else {
                        format!("{} of {}", browser.rows.len(), browser.total)
                    },
                ))
                .children(
                    [
                        (
                            false,
                            IconName::ChevronUp,
                            "annotation-previous",
                            "Previous annotation  ↑",
                        ),
                        (
                            true,
                            IconName::ChevronDown,
                            "annotation-next",
                            "Next annotation  ↓",
                        ),
                    ]
                    .map(|(forward, icon, id, tip)| {
                        Button::new(id)
                            .ghost()
                            .small()
                            .compact()
                            .icon(icon)
                            .tooltip(tip)
                            .accessibility_label(if forward {
                                "Next annotation"
                            } else {
                                "Previous annotation"
                            })
                            .disabled(view.import.loading || browser.neighbor(forward).is_none())
                            .on_click(
                                cx.listener(move |v, _, w, cx| v.step_annotation(forward, w, cx)),
                            )
                    }),
                )
                .child(
                    Button::new("annotation-browser-close")
                        .ghost()
                        .small()
                        .compact()
                        .icon(IconName::X)
                        .tooltip("Close annotations")
                        .accessibility_label("Close annotations")
                        .on_click(cx.listener(|v, _, w, cx| {
                            v.toggle_annotation_browser(&ToggleAnnotationBrowser, w, cx)
                        })),
                ),
        )
        .child(
            div().px(px(10.0)).pb(px(8.0)).child(
                Input::new(&browser.query)
                    .id("annotation-search")
                    .aria_label("Search annotations")
                    .small()
                    .prefix(IconName::Search)
                    .cleanable(true)
                    .disabled(view.import.loading),
            ),
        )
        .child(
            div()
                .flex()
                .gap(px(6.0))
                .px(px(10.0))
                .pb(px(8.0))
                .child(filter(view, true, cx))
                .child(filter(view, false, cx)),
        )
        .when(browser.rows.is_empty(), |el| {
            el.child(
                div()
                    .p(px(18.0))
                    .text_size(px(12.0))
                    .text_color(rgb(0xb5b5b5))
                    .child(if browser.total == 0 {
                        "No annotations"
                    } else {
                        "No matches"
                    }),
            )
        })
        .child(
            uniform_list(
                "annotation-list",
                browser.rows.len(),
                move |range, _, cx| {
                    owner.update(cx, |v, cx| {
                        range
                            .filter(|&i| i < v.annotation_browser.rows.len())
                            .map(|i| item(v, i, cx))
                            .collect::<Vec<_>>()
                    })
                },
            )
            .track_scroll(&browser.scroll)
            .flex_1()
            .min_h_0()
            .test_support(),
        )
}
