//! Shared application chrome. Data colors and feature interactions stay local.
use gpui_kit::{
    Div, ElementId, Stateful, TestSupportExt,
    assets::IconName,
    base::ObservedElement,
    component::{
        Sizable,
        button::{Button, ButtonVariants},
    },
    div,
    prelude::*,
    px, rgb, rgba,
};

pub(crate) fn toolbar_icon(id: impl Into<ElementId>, icon: IconName) -> Button {
    Button::new(id)
        .ghost()
        .with_size(px(24.0))
        .size(px(36.0))
        .icon(icon)
}

pub(crate) fn layer_action(id: impl Into<ElementId>) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .compact()
        .w(px(22.0))
        .min_w_0()
        .h_full()
        .min_h_0()
        .p_0()
}

pub(crate) fn inspector_frame(id: &'static str) -> ObservedElement<Stateful<Div>> {
    div()
        .id(id)
        .test_support()
        .flex_shrink_0()
        .border_t_1()
        .border_color(rgba(0xffffff14))
        .px(px(22.0))
        .flex()
        .flex_col()
}

pub(crate) fn secondary_text() -> Div {
    div().text_size(px(10.0)).text_color(rgb(0xa5a5ae))
}
