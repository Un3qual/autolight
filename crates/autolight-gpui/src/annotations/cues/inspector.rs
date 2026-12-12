use super::{Cue, CueColor, CueEditor};
use crate::timeline::time_label;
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
        .size(px(22.0))
        .p_0()
        .tooltip(color.name())
        .child(
            div()
                .size(px(13.0))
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
                time_label(editor.seconds(cue.start_frame), true),
                time_label(editor.seconds(cue.end_frame), true),
            ),
            _ => (String::new(), String::new(), String::new()),
        };
        for (input, value) in [(&self.name, name), (&self.start, start), (&self.end, end)] {
            input.update(cx, |state, cx| state.set_value(value, window, cx));
        }
    }
    pub fn apply(&mut self, editor: &mut CueEditor, cx: &App) -> Result<bool, &'static str> {
        let name = self.name.read(cx).value();
        let result = editor
            .selected()
            .ok_or("Select a cue first.")
            .and_then(|cue| {
                let start = cue_time(
                    &self.start.read(cx).value(),
                    editor.seconds(cue.start_frame),
                )?;
                let end = if cue.is_point() {
                    start
                } else {
                    cue_time(&self.end.read(cx).value(), editor.seconds(cue.end_frame))?
                };
                Ok((start, end))
            })
            .and_then(|(start, end)| editor.edit_selected(&name, start, end));
        self.error = result.as_ref().err().map(|message| message.to_string());
        result
    }
}

fn cue_time(text: &str, original: f64) -> Result<f64, &'static str> {
    let text = text.trim();
    // The display rounds to milliseconds. Editing another field must keep the original frame.
    if text == time_label(original, true) {
        return Ok(original);
    }
    let invalid = "Enter a time as minutes:seconds or decimal seconds.";
    let Some((minutes, seconds)) = text.split_once(':') else {
        return text.parse().map_err(|_| invalid);
    };
    let minutes = minutes.parse::<u32>().map_err(|_| invalid)?;
    let seconds = seconds.parse::<f64>().map_err(|_| invalid)?;
    if !(0.0..60.0).contains(&seconds) {
        return Err(invalid);
    }
    Ok(f64::from(minutes) * 60.0 + seconds)
}

pub fn inspector(view: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    let cue = view.layers.active_cues().and_then(CueEditor::selected);
    let selected = cue.is_some();
    let point = cue.is_some_and(Cue::is_point);
    let disabled = !selected || view.cue_gesture_active() || view.import.loading;
    let error = view.rename_error.as_ref().or(view.inspector.error.as_ref());
    let field = |label: &'static str, id: &'static str, state: &Entity<InputState>| {
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                crate::app::presentation::secondary_text()
                    .flex_shrink_0()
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
        .min_h(px(68.0))
        .py(px(4.0))
        .justify_center()
        .gap(px(2.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .when(!selected, |el| {
                    el.child(
                        crate::app::presentation::secondary_text().child(
                            "Select a cue to edit it, or add a point or range at the playhead.",
                        ),
                    )
                })
                .child(controls(view, cx))
                .when(cue.is_some_and(|c| c.provenance.is_some()), |el| {
                    el.child(source(view, cx))
                })
                .when_some(error, |el, error| {
                    el.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.0))
                            .text_color(rgb(0xffb3ad))
                            .child(error.clone()),
                    )
                }),
        )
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
                    .child(div().w(px(160.0)).child(field(
                        if point { "Time" } else { "Start" },
                        "cue-start",
                        &view.inspector.start,
                    )))
                    .when(!point, |el| {
                        el.child(div().w(px(160.0)).child(field(
                            "End",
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
        })
}

fn source(view: &Workspace, cx: &Context<Workspace>) -> impl IntoElement {
    crate::layers::menu::processor_selector(
        view,
        "cue-source",
        Button::new("cue-provenance")
            .ghost()
            .small()
            .compact()
            .h(px(22.0))
            .label("Source")
            .accessibility_label("Cue source and analysis settings"),
        cx,
        |owner, _, cx| {
            let panel = div()
                .id("cue-source-details")
                .test_support()
                .w(px(356.0))
                .max_h(px(260.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .text_size(px(12.0));
            let Some(p) = owner
                .read(cx)
                .layers
                .active_cues()
                .and_then(CueEditor::selected)
                .and_then(|c| c.provenance.as_ref())
            else {
                return panel;
            };
            let mut detected = time_label(p.detected_seconds, true);
            if let Some(end) = p.detected_end_seconds {
                detected.push_str(&format!(" – {}", time_label(end, true)));
            }
            panel
                .child(
                    div()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child(format!("{} · {}", p.processor, p.event)),
                )
                .child(format!("Detected at {detected} · Run {}", p.analysis_run))
                .when_some(p.audio_input.as_ref(), |el, input| {
                    el.child(input.description())
                })
                .when_some(p.settings.as_ref(), |el, settings| {
                    el.child(settings.to_string())
                })
                .child(crate::app::presentation::secondary_text().child(p.source.to_string()))
        },
    )
}

pub(crate) fn creation(view: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    let disabled = view.import.loading || view.cue_gesture_active() || view.grid_drag.is_some();
    div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .child(
            Button::new("add-point")
                .ghost()
                .small()
                .compact()
                .icon(IconName::MapPin)
                .label("Point")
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
                        v.history_changed(cx);
                    }
                })),
        )
        .child(
            Button::new("add-cue")
                .ghost()
                .small()
                .compact()
                .icon(IconName::SquarePlus)
                .label("Range")
                .accessibility_label("Add cue")
                .tooltip("Add range at playhead  C")
                .disabled(disabled)
                .on_click(cx.listener(|v, event: &gpui_kit::ClickEvent, w, cx| {
                    v.add_cue_with_bypass(event.modifiers().alt, w, cx)
                })),
        )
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
                "duplicate-cue" => IconName::CopyPlus,
                "rename-cue" => IconName::Pencil,
                "copy-cue" => IconName::Copy,
                _ => IconName::ClipboardPaste,
            })
            .tooltip(label)
    };
    div()
        .id("cue-controls")
        .test_support()
        .flex()
        .items_center()
        .gap(px(3.0))
        .when(selected.is_some(), |el| {
            el.child(
                button("duplicate-cue", "Duplicate")
                    .accessibility_label("Duplicate selected cue")
                    .disabled(disabled)
                    .on_click(cx.listener(|v, _, w, cx| v.duplicate_cue(&DuplicateCue, w, cx))),
            )
            .child(
                button("rename-cue", "Rename")
                    .accessibility_label("Rename selected cue")
                    .disabled(disabled)
                    .on_click(cx.listener(|v, _, w, cx| v.rename_cue(&RenameCue, w, cx))),
            )
            .child(
                button("copy-cue", "Copy")
                    .accessibility_label("Copy selected cue")
                    .disabled(disabled)
                    .on_click(cx.listener(|v, _, w, cx| v.copy_cue(&CopyCue, w, cx))),
            )
        })
        .child(
            button("paste-cue", "Paste")
                .accessibility_label("Paste cue at playhead")
                .disabled(disabled)
                .on_click(cx.listener(|v, _, w, cx| v.paste_cue(&PasteCue, w, cx))),
        )
        .when_some(selected, |el, cue| {
            el.child(
                div()
                    .id("cue-palette")
                    .test_support()
                    .flex()
                    .gap(px(3.0))
                    .children(CueColor::ALL.map(|color| {
                        color_button(
                            format!("cue-color-{}", color.name()),
                            color,
                            cue.color == color,
                        )
                        .accessibility_label(format!("{} cue color", color.name()))
                        .disabled(disabled)
                        .on_click(cx.listener(move |v, _, w, cx| v.color_cue(color, w, cx)))
                    })),
            )
        })
}
