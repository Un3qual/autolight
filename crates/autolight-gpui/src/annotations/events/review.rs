//! Accepted-event name/color widgets and their captured-owner subscriptions.
use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::{
    Context, IntoElement, TestSupportExt, Window,
    component::{
        Disableable, Sizable,
        input::{Input, InputEvent},
    },
    div,
    prelude::*,
    px,
};
pub struct EventEditor {
    pub name: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub color: crate::annotations::cues::CueColor,
    pub error: Option<String>,
}
impl EventEditor {
    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self {
            name: cx.new(|cx| {
                gpui_kit::component::input::InputState::new(window, cx)
                    .placeholder("Default event name")
            }),
            color: crate::annotations::cues::CueColor::Slate,
            error: None,
        }
    }
}

impl Workspace {
    pub(crate) fn new_event_editor(
        id: LayerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> crate::annotations::events::EventEditor {
        let editor = crate::annotations::events::EventEditor::new(window, cx);
        Self::watch_history_label(id, &editor.name, window, cx);
        cx.subscribe_in(&editor.name, window, move |v, _, event, window, cx| {
            if v.layers.selected != id {
                return;
            }
            if matches!(event, InputEvent::PressEnter { .. }) {
                v.accept_event(window, cx);
            } else if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        editor
    }
}
pub(crate) fn controls(
    view: &Workspace,
    disabled: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let id = view.layers.selected;
    let Some(editor) = view.label_editor(id) else {
        return div().into_any_element();
    };
    div()
        .id("event-options")
        .test_support()
        .flex()
        .items_center()
        .gap(px(4.0))
        .flex_shrink_0()
        .child(crate::app::presentation::secondary_text().child("Name"))
        .child(
            Input::new(&editor.name)
                .id("event-name")
                .aria_label("Name for accepted events")
                .small()
                .w(px(120.0))
                .disabled(disabled),
        )
        .children(crate::annotations::cues::CueColor::ALL.map(|color| {
            crate::annotations::cues::inspector::color_button(
                format!("event-color-{}", color.name()),
                color,
                color == editor.color,
            )
            .accessibility_label(format!("{} accepted cue color", color.name()))
            .disabled(disabled)
            .on_click(cx.listener(move |v, _, _, cx| {
                if let Some(editor) = v.label_editor_mut(id) {
                    editor.color = color;
                    v.layers.set_label_color(id, color);
                }
                v.history_changed(cx);
            }))
        }))
        .into_any_element()
}
