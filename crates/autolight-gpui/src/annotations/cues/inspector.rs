use super::{Cue, CueColor, CueEditor};
use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
};
use gpui_kit::{App, AppContext, Entity, Window};
use gpui_kit::{
    Context, IntoElement, TestSupportExt, assets::IconName, div, prelude::*, px, rgb, rgba,
};

pub struct CueInspector {
    pub name: Entity<InputState>,
    pub start: Entity<InputState>,
    pub end: Entity<InputState>,
    pub error: Option<String>,
    current_layer: Option<LayerId>,
    current: Option<Cue>,
}

pub(crate) fn color_button(
    id: impl Into<gpui_kit::ElementId>,
    color: CueColor,
    selected: bool,
) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .compact()
        .min_w_0()
        .size(px(18.0))
        .p_0()
        .tooltip(color.name())
        .child(
            div()
                .size(px(10.0))
                .rounded_full()
                .border_1()
                .border_color(if selected {
                    rgb(0xffffff)
                } else {
                    rgba(0xffffff30)
                })
                .bg(rgb(color.rgb())),
        )
}

impl CueInspector {
    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self {
            name: cx.new(|cx| InputState::new(window, cx)),
            start: cx.new(|cx| InputState::new(window, cx)),
            end: cx.new(|cx| InputState::new(window, cx)),
            current_layer: None,
            current: None,
            error: None,
        }
    }

    pub fn sync(
        &mut self,
        editor: Option<(LayerId, &CueEditor)>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let active = editor.map(|(_, c)| c);
        let selected = active.and_then(CueEditor::selected);
        if editor.map(|(id, _)| id) == self.current_layer && selected == self.current.as_ref() {
            return;
        }
        self.current_layer = editor.map(|(id, _)| id);
        self.current = selected.cloned();
        self.error = None;
        let (name, start, end) = match (&self.current, active) {
            (Some(cue), Some(editor)) => (
                cue.name.clone(),
                format!("{:.9}", editor.seconds(cue.start_frame))
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_owned(),
                format!("{:.9}", editor.seconds(cue.end_frame))
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_owned(),
            ),
            _ => (String::new(), String::new(), String::new()),
        };
        for (input, value) in [(&self.name, name), (&self.start, start), (&self.end, end)] {
            input.update(cx, |state, cx| state.set_value(value, window, cx));
        }
    }
    pub fn apply(&mut self, editor: &mut CueEditor, cx: &App) -> Result<bool, &'static str> {
        let name = self.name.read(cx).value();
        let start = self.start.read(cx).value().trim().parse::<f64>();
        let end = self.end.read(cx).value().trim().parse::<f64>();
        let result = match (start, end) {
            (Ok(start), Ok(end)) => editor.edit_selected(&name, start, end),
            _ => Err("Enter start and end in seconds."),
        };
        self.error = result.as_ref().err().map(|message| message.to_string());
        result
    }
}

pub fn inspector(view: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    let selected = view
        .layers
        .active_cues()
        .and_then(|c| c.selected())
        .is_some();
    let point = view
        .layers
        .active_cues()
        .and_then(|c| c.selected())
        .is_some_and(Cue::is_point);
    let disabled = !selected || view.cue_gesture_active() || view.import.loading;
    let error = view.rename_error.as_ref().or(view.inspector.error.as_ref());
    let field = |label: &'static str, id: &'static str, state: &Entity<InputState>| {
        div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(0xa3a3ad))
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
    crate::app::presentation::inspector_frame("cue-inspector")
        .h_auto()
        .min_h(px(88.0))
        .pb(px(6.0))
        .pt(px(3.0))
        .gap(px(2.0))
        .child(controls(view, cx))
        .when(selected, |el| {
            el.child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(12.0))
                    .child(div().flex_1().min_w_0().child(field(
                        "Cue name",
                        "cue-name",
                        &view.inspector.name,
                    )))
                    .child(div().w(px(144.0)).child(field(
                        if point {
                            "Time (seconds)"
                        } else {
                            "Start (seconds)"
                        },
                        "cue-start",
                        &view.inspector.start,
                    )))
                    .when(!point, |el| {
                        el.child(div().w(px(144.0)).child(field(
                            "End (seconds)",
                            "cue-end",
                            &view.inspector.end,
                        )))
                    })
                    .child(
                        Button::new("apply-cue")
                            .secondary()
                            .small()
                            .label("Apply")
                            .accessibility_label("Apply cue edits")
                            .disabled(disabled)
                            .on_click(cx.listener(|v, _, window, cx| v.apply_cue(window, cx))),
                    )
                    .child(
                        Button::new("delete-cue")
                            .ghost()
                            .small()
                            .icon(IconName::Trash)
                            .accessibility_label("Delete selected cue")
                            .tooltip("Delete selected cue  ⌫")
                            .disabled(disabled)
                            .on_click(cx.listener(|v, _, window, cx| {
                                v.delete_cue(&crate::app::workspace::DeleteCue, window, cx)
                            })),
                    ),
            )
            .child(
                div()
                    .id("cue-provenance")
                    .test_support()
                    .text_size(px(10.0))
                    .text_color(if error.is_some() {
                        rgb(0xffc4c4)
                    } else {
                        rgb(0x93939e)
                    })
                    .truncate()
                    .child(error.cloned().unwrap_or_else(|| {
                        view.layers
                            .active_cues()
                            .and_then(|c| c.selected())
                            .and_then(|cue| cue.provenance.as_ref())
                            .map_or_else(String::new, |p| {
                                format!(
                                    "{} · {}{} · Detected at {:.3}s · Analysis run {}{} · {}",
                                    p.processor,
                                    p.event,
                                    p.audio_input
                                        .as_ref()
                                        .map_or(String::new(), |input| format!(
                                            " · Input: {}",
                                            input.description()
                                        )),
                                    p.detected_seconds,
                                    p.analysis_run,
                                    p.settings
                                        .as_ref()
                                        .map_or(String::new(), |s| format!(" · {s}")),
                                    p.source
                                )
                            })
                    })),
            )
        })
}

pub fn controls(view: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    use crate::app::workspace::CopyCue;
    use crate::app::workspace::DuplicateCue;
    use crate::app::workspace::PasteCue;
    use crate::app::workspace::RenameCue;
    let disabled = view.sources.original_source().is_none()
        || view.import.loading
        || view.cue_gesture_active()
        || view.grid_drag.is_some();
    let selected = view.layers.active_cues().and_then(|c| c.selected());
    let button = |id: &'static str, label: &'static str| {
        Button::new(id)
            .ghost()
            .small()
            .compact()
            .h(px(20.0))
            .min_w_0()
            .px(px(5.0))
            .icon(match id {
                "add-point" => IconName::MapPin,
                "add-cue" => IconName::SquarePlus,
                "duplicate-cue" => IconName::CopyPlus,
                "rename-cue" => IconName::Pencil,
                "copy-cue" => IconName::Copy,
                "paste-cue" => IconName::ClipboardPaste,
                "undo-cue" => IconName::Undo2,
                _ => IconName::Redo2,
            })
            .tooltip(label)
    };
    div()
        .id("cue-controls")
        .test_support()
        .flex()
        .items_center()
        .gap(px(3.0))
        .child(
            button("add-point", "+ Point")
                .accessibility_label("Add point cue at playhead")
                .disabled(disabled)
                .on_click(cx.listener(|v, _, w, cx| {
                    if v.finish_cue_rename(false, w, cx) {
                        v.reveal_annotation_layer(w, cx);
                        let grid = v.snap_grid(w.modifiers().alt);
                        if let Some(cues) = v.layers.active_cues_mut() {
                            cues.add_point(v.preview_seconds, grid);
                        }
                        v.follow_playback = false;
                        v.focus.focus(w, cx);
                        cx.notify();
                    }
                })),
        )
        .child(
            button("add-cue", "+ Range")
                .accessibility_label("Add cue")
                .tooltip("Add range at playhead  C")
                .disabled(disabled)
                .on_click(cx.listener(|v, event: &gpui_kit::ClickEvent, w, cx| {
                    v.add_cue_with_bypass(event.modifiers().alt, w, cx)
                })),
        )
        .child(
            button("duplicate-cue", "Duplicate")
                .accessibility_label("Duplicate selected cue")
                .disabled(disabled || selected.is_none())
                .on_click(cx.listener(|v, _, w, cx| v.duplicate_cue(&DuplicateCue, w, cx))),
        )
        .child(
            button("rename-cue", "Rename")
                .accessibility_label("Rename selected cue")
                .disabled(disabled || selected.is_none())
                .on_click(cx.listener(|v, _, w, cx| v.rename_cue(&RenameCue, w, cx))),
        )
        .child(
            button("copy-cue", "Copy")
                .accessibility_label("Copy selected cue")
                .disabled(disabled || selected.is_none())
                .on_click(cx.listener(|v, _, w, cx| v.copy_cue(&CopyCue, w, cx))),
        )
        .child(
            button("paste-cue", "Paste")
                .accessibility_label("Paste cue at playhead")
                .disabled(disabled)
                .on_click(cx.listener(|v, _, w, cx| v.paste_cue(&PasteCue, w, cx))),
        )
        .child(
            div()
                .id("cue-palette")
                .test_support()
                .flex()
                .gap(px(3.0))
                .children(CueColor::ALL.map(|color| {
                    color_button(
                        format!("cue-color-{}", color.name()),
                        color,
                        selected.is_some_and(|cue| cue.color == color),
                    )
                    .accessibility_label(format!("{} cue color", color.name()))
                    .disabled(disabled || selected.is_none())
                    .on_click(cx.listener(move |v, _, w, cx| v.color_cue(color, w, cx)))
                })),
        )
}
