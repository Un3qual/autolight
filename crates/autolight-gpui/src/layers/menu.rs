use crate::app::workspace::Menu;
use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind, Row},
};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    popover::Popover,
};
use gpui_kit::{Context, IntoElement, div, prelude::*, px, rgb};

/// Plain choices share keyboard/pointer activation and controlled-popover dismissal.
pub(crate) fn choice_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<gpui_kit::SharedString>,
    owner: &gpui_kit::Entity<Workspace>,
    popup: &gpui_kit::Entity<gpui_kit::component::popover::PopoverState>,
    choose: impl Fn(&mut Workspace, &mut gpui_kit::Window, &mut Context<Workspace>) + Clone + 'static,
) -> Button {
    activate_choice(
        Button::new(id)
            .ghost()
            .small()
            .label(label)
            .w_full()
            .justify_start(),
        owner,
        popup,
        choose,
    )
}

/// Shared ownership and dismissal for processor selectors; content stays local.
pub(crate) fn processor_selector<E: IntoElement>(
    view: &Workspace,
    key: &'static str,
    trigger: Button,
    cx: &Context<Workspace>,
    content: impl Fn(
        &gpui_kit::Entity<Workspace>,
        &gpui_kit::Entity<gpui_kit::component::popover::PopoverState>,
        &gpui_kit::App,
    ) -> E
    + 'static,
) -> Popover {
    let owner = cx.entity();
    let contents = owner.clone();
    Popover::new(key)
        .open(view.menus.root == Some(Menu::Processor(key)))
        .on_open_change(move |open, _, cx| {
            owner.update(cx, |v, cx| {
                v.menus.set(Menu::Processor(key), *open);
                cx.notify();
            })
        })
        .trigger(trigger)
        .content(move |_, _, cx| content(&contents, &cx.entity(), cx))
}

/// Standard choice menus keep typed values and processor-specific edits at the call site.
pub(crate) fn choices<T: Clone + 'static>(
    view: &Workspace,
    key: &'static str,
    trigger: Button,
    width: Option<f32>,
    options: impl IntoIterator<Item = (String, gpui_kit::SharedString, T)> + Clone + 'static,
    cx: &Context<Workspace>,
    choose: impl Fn(&mut Workspace, T, &mut gpui_kit::Window, &mut Context<Workspace>) + Clone + 'static,
) -> Popover {
    processor_selector(view, key, trigger, cx, move |owner, popup, _| {
        div()
            .flex()
            .flex_col()
            .when_some(width, |el, width| el.w(px(width)))
            .children(options.clone().into_iter().map(|(id, label, value)| {
                let choose = choose.clone();
                choice_button(id, label, owner, popup, move |v, w, cx| {
                    choose(v, value.clone(), w, cx)
                })
            }))
    })
}

/// Adds the same activation behavior without changing a caller's button layout.
fn activate_choice(
    button: Button,
    owner: &gpui_kit::Entity<Workspace>,
    popup: &gpui_kit::Entity<gpui_kit::component::popover::PopoverState>,
    choose: impl Fn(&mut Workspace, &mut gpui_kit::Window, &mut Context<Workspace>) + Clone + 'static,
) -> Button {
    let owner = owner.clone();
    let popup = popup.clone();
    let activate = move |window: &mut gpui_kit::Window, cx: &mut gpui_kit::App| {
        owner.update(cx, |view, cx| choose(view, window, cx));
        popup.update(cx, |state, cx| state.dismiss(window, cx));
    };
    let confirm = activate.clone();
    button
        .on_action(move |_: &gpui_kit::base::actions::Confirm, window, cx| {
            confirm(window, cx);
            cx.stop_propagation();
        })
        .on_click(move |_, window, cx| activate(window, cx))
}

fn heading(text: impl Into<gpui_kit::SharedString>) -> gpui_kit::Div {
    div()
        .px(px(8.0))
        .py(px(4.0))
        .text_size(px(12.0))
        .text_color(rgb(0xb8b8b8))
        .child(text.into())
}

/// Open an existing analysis on this input, or install it with the same path as the row menu.
pub fn analysis(view: &Workspace, cx: &Context<Workspace>) -> Popover {
    let selected = view.layers.selected;
    let audio = if selected.kind().is_audio() && view.layers.record(selected).is_some() {
        Some(selected)
    } else {
        view.layers
            .records()
            .iter()
            .find(|l| l.id.kind() == LayerKind::Audio)
            .map(|l| l.id)
    };
    let trigger = Button::new("analysis")
        .ghost()
        .small()
        .icon(IconName::AudioLines)
        .label("Analysis")
        .dropdown_caret(true)
        .disabled(
            audio.is_none() || view.import.loading || view.sources.original_source().is_none(),
        );
    processor_selector(
        view,
        "analysis-menu",
        trigger,
        cx,
        move |owner, popup, cx| {
            use LayerKind::*;
            let view = owner.read(cx);
            let mut menu = div().w(px(210.0)).flex().flex_col();
            if let Some(audio) = audio {
                for (parent, kinds) in [
                    (
                        selected,
                        &[Events, Changes, Regions, Density, BeatFilter, RegionFilter][..],
                    ),
                    (
                        audio,
                        &[
                            Beats,
                            Downbeats,
                            Sections,
                            Energy,
                            OnsetStrength,
                            FrequencyBalance,
                        ][..],
                    ),
                ] {
                    let mut first = true;
                    for &kind in kinds
                        .iter()
                        .filter(|&&kind| view.can_add_child(kind, parent))
                    {
                        if first {
                            menu = menu.child(heading(view.layers.name(parent)));
                            first = false;
                        }
                        menu = menu.child(choice_button(
                            format!("analysis-{}", kind.key()),
                            kind.title(),
                            owner,
                            popup,
                            move |v, w, cx| {
                                v.open_analysis(parent, kind, w, cx);
                            },
                        ));
                    }
                }
            }
            menu
        },
    )
}

impl Workspace {
    fn open_analysis(
        &mut self,
        parent: LayerId,
        kind: LayerKind,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        if !self.prepare_layer_interaction(window, cx) {
            return;
        }
        let existing = self
            .layers
            .records()
            .iter()
            .find(|r| r.parent == Some(parent) && r.id.kind() == kind)
            .map(|r| r.id);
        if let Some(id) = existing {
            self.layers.reveal(id);
            self.history.reveal_layer(id);
            self.select_layer(id, window, cx);
        } else {
            let _ = self.add_child_layer(kind, parent, window, cx);
        }
    }
}

pub fn menu(view: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    let owner = cx.entity();
    let contents = owner.clone();
    Popover::new("layer-actions-menu")
        .open(view.menus.root == Some(Menu::Layers))
        .on_open_change(move |open, _, cx| {
            owner.update(cx, |v, cx| {
                v.menus.set(Menu::Layers, *open);
                cx.notify();
            })
        })
        .trigger(
            Button::new("add-layer")
                .ghost()
                .small()
                .compact()
                .h(px(24.0))
                .icon(IconName::Plus)
                .accessibility_label("Add or manage layers"),
        )
        .content(move |_, _, cx| {
            let selected = contents.read(cx).layers.selected;
            let exists = contents
                .read(cx)
                .layers
                .records()
                .iter()
                .any(|l| l.id == selected);
            let state = cx.entity();
            div()
                .w(px(225.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(4.0))
                        .text_size(px(11.0))
                        .text_color(rgb(0x9c9ca3))
                        .child("ADD LAYER"),
                )
                .children(
                    LayerKind::ALL
                        .into_iter()
                        .filter(|kind| kind.accepts_parent(None))
                        .map(|kind| {
                            choice_button(
                                format!("add-layer-{}", kind.key()),
                                kind.title(),
                                &contents,
                                &state,
                                move |v, window, cx| {
                                    if let Err(error) = v.add_layer(kind, window, cx) {
                                        if let Some(editor) = v.label_editor_mut(v.layers.selected)
                                        {
                                            editor.error = Some(error);
                                        }
                                        cx.notify();
                                    }
                                },
                            )
                        }),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(4.0))
                        .text_size(px(11.0))
                        .text_color(rgb(0x9c9ca3))
                        .child(contents.read(cx).layers.name(selected)),
                )
                .child(activate_choice(
                    Button::new("duplicate-layer")
                        .ghost()
                        .small()
                        .label("Duplicate selected layer")
                        .disabled(!exists),
                    &contents,
                    &state,
                    move |v, window, cx| {
                        v.duplicate_layer(selected, window, cx);
                    },
                ))
                .child(activate_choice(
                    Button::new("remove-layer")
                        .ghost()
                        .small()
                        .label("Remove selected layer")
                        .disabled(!exists),
                    &contents,
                    &state,
                    move |v, window, cx| v.request_remove_layer(selected, window, cx),
                ))
                .child(
                    div()
                        .px(px(8.0))
                        .pt(px(4.0))
                        .text_size(px(11.0))
                        .text_color(rgb(0x9c9ca3))
                        .child("LAYER COLOR"),
                )
                .child(
                    div().flex().gap(px(3.0)).children(
                        crate::annotations::cues::CueColor::ALL
                            .into_iter()
                            .map(|color| {
                                let owner = contents.clone();
                                let activate = move |cx: &mut gpui_kit::App| {
                                    owner.update(cx, |v, cx| {
                                        v.layers.set_color(selected, color.rgb());
                                        v.history_changed(cx);
                                    });
                                };
                                let confirm = activate.clone();
                                Button::new(format!("layer-color-{}", color.name()))
                                    .ghost()
                                    .small()
                                    .compact()
                                    .disabled(!exists)
                                    .accessibility_label(format!("{} layer color", color.name()))
                                    .child(div().size(px(18.0)).rounded_full().bg(rgb(color.rgb())))
                                    .on_action(
                                        move |_: &gpui_kit::base::actions::Confirm, _, cx| {
                                            confirm(cx);
                                            cx.stop_propagation();
                                        },
                                    )
                                    .on_click(move |_, _, cx| activate(cx))
                            }),
                    ),
                )
        })
}

pub fn child_menu(view: &Workspace, row: Row, cx: &mut Context<Workspace>) -> impl IntoElement {
    let parent = row.layer.id;
    let owner = cx.entity();
    let contents = owner.clone();
    Popover::new(format!("child-layer-menu-{}", parent.key()))
        .trigger_style(gpui_kit::StyleRefinement::default().h_full())
        .open(view.menus.root == Some(Menu::Child(parent)))
        .on_open_change(move |open, _, cx| {
            owner.update(cx, |v, cx| {
                v.menus.set(Menu::Child(parent), *open);
                cx.notify();
            })
        })
        .trigger(
            Button::new(format!("add-child-layer-{}", parent.key()))
                .ghost()
                .small()
                .compact()
                .w(px(22.0))
                .min_w_0()
                .h_full()
                .min_h_0()
                .p_0()
                .icon(IconName::Plus)
                .accessibility_label(format!("Add child to {} layer", view.layers.name(parent)))
                .tooltip(format!("Add child to {}", view.layers.name(parent))),
        )
        .content(move |_, _, cx| {
            let state = cx.entity();
            div()
                .w(px(235.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(4.0))
                        .text_size(px(11.0))
                        .text_color(rgb(0x9c9ca3))
                        .child(format!("INSIDE {}", contents.read(cx).layers.name(parent))),
                )
                .children(
                    LayerKind::ALL
                        .into_iter()
                        .filter(|kind| contents.read(cx).can_add_child(*kind, parent))
                        .map(|kind| {
                            choice_button(
                                format!("add-child-{}", kind.key()),
                                kind.title(),
                                &contents,
                                &state,
                                move |v, w, cx| {
                                    let _ = v.add_child_layer(kind, parent, w, cx);
                                },
                            )
                        }),
                )
        })
}
