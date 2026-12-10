//! Manual boundary/merge controls sharing generated-event acceptance and labels.
use crate::app::workspace::Workspace;
use gpui_kit::{
    Context, IntoElement,
    component::{
        Disableable, Sizable,
        button::{Button, ButtonVariants},
        input::Input,
    },
    div,
    prelude::*,
    px,
};

pub(crate) fn controls(
    view: &Workspace,
    disabled: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let id = view.layers.selected;
    let Some(editor) = view.section_editor(id) else {
        return div();
    };
    let selection = view.event_selection();
    let selected = selection.map_or(0, |s| s.count());
    let single = selection
        .filter(|s| s.count() == 1)
        .and_then(|s| s.indices().next());
    let input = |entity: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
                 id: &'static str,
                 width: f32| {
        Input::new(entity)
            .id(id)
            .aria_label(id)
            .small()
            .w(px(width))
            .disabled(disabled)
    };
    crate::app::presentation::secondary_text()
        .flex()
        .items_center()
        .gap(px(8.0))
        .when(selected > 0, |el| {
            el.child(crate::annotations::events::review::controls(
                view, disabled, cx,
            ))
        })
        .when(single.is_some_and(|i| i > 0), |el| {
            el.child("Start (s)")
                .child(input(&editor.boundary, "section-boundary-time", 82.0))
                .child(
                    Button::new("move-section-boundary")
                        .ghost()
                        .small()
                        .label("Move")
                        .disabled(disabled)
                        .on_click(cx.listener(|v, _, w, cx| v.move_section_boundary(w, cx))),
                )
                .child(
                    Button::new("merge-section-previous")
                        .ghost()
                        .small()
                        .label("Merge with previous")
                        .disabled(disabled)
                        .on_click(cx.listener(|v, _, w, cx| v.merge_section_previous(w, cx))),
                )
        })
}
