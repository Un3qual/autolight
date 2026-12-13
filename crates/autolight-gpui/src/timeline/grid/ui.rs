//! Grid settings/toolbar presentation; commands live in controller, pointer edits in drag.
use crate::app::presentation::toolbar_icon;
use crate::app::workspace::Menu;
use crate::app::workspace::Workspace;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable, Selectable, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
    popover::Popover,
};
use gpui_kit::{Context, Entity, IntoElement, TestSupportExt, Window, div, prelude::*, px, rgb};

// Mask Popover's Confirm bindings on these controls; Button's native key-up
// activation then handles Enter/Space once per press and ignores held repeats.
fn action_button(
    id: &'static str,
    label: impl Into<gpui_kit::SharedString>,
    owner: &Entity<Workspace>,
    action: fn(&mut Workspace, &mut Window, &mut Context<Workspace>),
    disabled: bool,
) -> Button {
    let pointer = owner.clone();
    Button::new(id)
        .ghost()
        .small()
        .label(label)
        .disabled(disabled)
        .key_context("GridControl")
        .on_click(move |_, window, cx| {
            pointer.update(cx, |v, cx| action(v, window, cx));
        })
}

pub fn grid_toggle(view: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    toolbar_icon("grid-toggle", IconName::Grid3x3)
        .selected(view.grid_visible)
        .toggled(view.grid_visible)
        .accessibility_label(if view.grid_visible {
            "Beat grid visible"
        } else {
            "Beat grid hidden"
        })
        .tooltip("Show / hide beat grid")
        .disabled(view.sources.original_source().is_none() || view.import.loading)
        .on_click(cx.listener(|v, _, w, cx| v.toggle_grid(w, cx)))
}

pub fn snap_toggle(view: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    toolbar_icon("cue-snap", IconName::Magnet)
        .selected(view.snap_enabled)
        .toggled(view.snap_enabled)
        .accessibility_label(if view.snap_enabled {
            "Cue snapping on"
        } else {
            "Cue snapping off"
        })
        .tooltip("Snap cues to beats · Hold Option to bypass")
        .disabled(view.sources.original_source().is_none() || view.import.loading)
        .on_click(cx.listener(|v, _, window, cx| v.toggle_snap(window, cx)))
}
pub fn edit_toggle(view: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    toolbar_icon("grid-edit-toggle", IconName::PencilRuler)
        .selected(view.grid_edit_mode)
        .toggled(view.grid_edit_mode)
        .accessibility_label(if view.grid_edit_mode {
            "Edit grid on"
        } else {
            "Edit grid off"
        })
        .tooltip("Drag grid lines to align · Shift-drag to change BPM around the previous bar")
        .disabled(!view.grid_visible || view.import.loading)
        .on_click(cx.listener(|v, _, window, cx| v.toggle_grid_edit(window, cx)))
}
pub fn follow_toggle(view: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    toolbar_icon("follow", IconName::LocateFixed)
        .accessibility_label("Follow playback")
        .selected(view.follow_playback)
        .toggled(view.follow_playback)
        .disabled(view.sources.original_source().is_none())
        .tooltip("Follow playback · Pan, zoom or scrub to suspend")
        .on_click(cx.listener(|view, _, window, cx| {
            view.cancel_cue_gesture();
            view.focus.focus(window, cx);
            view.follow_playback = !view.follow_playback;
            if view.follow_playback {
                view.viewport.follow(view.preview_seconds, view.width());
            }
            cx.notify();
        }))
}
pub fn selector(view: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    let owner = cx.entity();
    let content_owner = owner.clone();
    Popover::new("beat-grid-settings")
        .open(view.menus.root == Some(Menu::Grid))
        .on_open_change(move |open, window, cx| {
            owner.update(cx, |v, cx| {
                if *open {
                    v.open_grid_settings(window, cx);
                } else {
                    v.menus.set(Menu::Grid, false);
                    cx.notify();
                }
            });
        })
        .trigger(
            Button::new("beat-grid")
                .ghost()
                .small()
                .h(px(28.0))
                .w(px(108.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .child(format!("{} BPM", (view.grid.bpm * 10.0).round() / 10.0)),
                )
                .selected(view.menus.root == Some(Menu::Grid))
                .tooltip("Beat grid settings")
                .dropdown_caret(true)
                .accessibility_label("Beat grid settings")
                .disabled(view.sources.original_source().is_none() || view.import.loading),
        )
        .content(move |_, _, cx| {
            let v = content_owner.read(cx);
            let disabled = v.import.loading;
            let field = |label: &'static str, id: &'static str, state: &Entity<InputState>| {
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    // Input's Enter propagates; keep Popover's fallback Confirm local.
                    .on_action(|_: &gpui_kit::base::actions::Confirm, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(0xa9a9b0))
                            .child(label),
                    )
                    .child(
                        Input::new(state)
                            .id(id)
                            .aria_label(label)
                            .small()
                            .disabled(disabled),
                    )
            };
            let action =
                |id, label, handler| action_button(id, label, &content_owner, handler, disabled);
            let pair = |label: &'static str, earlier: Button, later: Button| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.0))
                            .text_color(rgb(0xa9a9b0))
                            .child(label),
                    )
                    .child(earlier)
                    .child(later)
            };
            let beat_layer = v
                .grid_analysis_layer
                .unwrap_or(crate::layers::LayerId::Beats);
            div()
                .id("beat-grid-panel")
                .test_support()
                .w(px(244.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .child("Beat grid"),
                        )
                        .child(
                            action("grid-analyze", "Detect", Workspace::analyze_beats)
                                .icon(IconName::AudioLines)
                                .tooltip("Detect tempo and bar start")
                                .disabled(
                                    disabled
                                        || v.grid_analysis().is_some_and(|_| {
                                            v.grid_analysis_layer
                                                .and_then(|id| v.job(id))
                                                .is_some_and(|s| s.token().is_some())
                                        })
                                        || v.grid_analysis_layer
                                            .is_some_and(|id| v.analysis_source_ref(id).is_err()),
                                )
                                .loading(
                                    v.grid_analysis_layer
                                        .and_then(|id| v.job(id))
                                        .is_some_and(|s| s.token().is_some())
                                        && v.processing_visible(beat_layer),
                                )
                                .map(|button| v.progress_button(beat_layer, button)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .child(field("BPM", "grid-bpm", &v.grid_editor.bpm))
                        .child(field("Beat 1 (s)", "grid-first", &v.grid_editor.first)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(action("grid-tap", "Tap", Workspace::tap_grid).tooltip("Tap tempo"))
                        .child(
                            action("grid-align", "", Workspace::align_grid)
                                .icon(IconName::LocateFixed)
                                .tooltip("Set beat 1 at playhead")
                                .accessibility_label("Set beat 1 at playhead"),
                        )
                        .child(div().flex_1())
                        .child(action("grid-apply", "Apply", Workspace::apply_grid)),
                )
                .child(pair(
                    "Tempo",
                    action("grid-half-tempo", "½×", Workspace::half_grid)
                        .tooltip("Halve BPM")
                        .disabled(disabled || v.grid.bpm < 40.0),
                    action("grid-double-tempo", "2×", Workspace::double_grid)
                        .tooltip("Double BPM")
                        .disabled(disabled || v.grid.bpm > 200.0),
                ))
                .child(pair(
                    "Bar start · 1 beat",
                    action("grid-bar-earlier", "", Workspace::bar_earlier)
                        .icon(IconName::ArrowLeft)
                        .tooltip("Move bar start one beat earlier")
                        .accessibility_label("Move bar start one beat earlier"),
                    action("grid-bar-later", "", Workspace::bar_later)
                        .icon(IconName::ArrowRight)
                        .tooltip("Move bar start one beat later")
                        .accessibility_label("Move bar start one beat later"),
                ))
                .child(pair(
                    "Alignment · 5 ms",
                    action("grid-nudge-earlier", "", Workspace::nudge_earlier)
                        .icon(IconName::ArrowLeft)
                        .tooltip("Move grid 5 ms earlier")
                        .accessibility_label("Move grid 5 ms earlier"),
                    action("grid-nudge-later", "", Workspace::nudge_later)
                        .icon(IconName::ArrowRight)
                        .tooltip("Move grid 5 ms later")
                        .accessibility_label("Move grid 5 ms later"),
                ))
                .when_some(
                    v.grid_analysis()
                        .and_then(|_| v.grid_analysis_layer.and_then(|id| v.job(id)))
                        .and_then(|s| s.message.clone().filter(|_| s.token().is_none())),
                    |panel, message| {
                        panel.child(
                            div()
                                .id("grid-analysis-status")
                                .text_size(px(11.0))
                                .text_color(rgb(0xa9a9b0))
                                .child(message),
                        )
                    },
                )
                .when_some(v.grid_editor.error.clone(), |panel, error| {
                    panel.child(
                        div()
                            .id("grid-error")
                            .text_size(px(11.0))
                            .text_color(rgb(0xffc4c4))
                            .child(error),
                    )
                })
        })
}
