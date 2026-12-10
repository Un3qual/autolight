//! Diagnostic dashboard tabs and their shared presentation helpers.
mod audio;
mod diagnostics;
mod overview;
mod processing;

use gpui_kit::component::{
    IconName, Sizable,
    button::{Button, ButtonVariants},
};
use gpui_kit::{
    FontWeight, IntoElement, ParentElement, Styled, TestSupportExt, div, prelude::*, px, rgb, rgba,
};
use std::collections::BTreeMap;

fn dashboard() -> gpui_kit::Div {
    div().size_full().min_h_0().flex().flex_col().gap(px(10.0))
}
fn muted(text: impl Into<gpui_kit::SharedString>) -> gpui_kit::Div {
    div()
        .text_size(px(10.0))
        .text_color(rgb(0x8f8f9c))
        .child(text.into())
}
fn metric(label: &str, value: String) -> impl IntoElement {
    div()
        .id(format!("diagnostic-metric-{label}"))
        .test_support()
        .aria_label(format!("{label}: {value}"))
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(muted(label.to_owned()))
        .child(
            div()
                .text_size(px(19.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(value),
        )
}
fn compact_metric(label: &str, value: String) -> impl IntoElement {
    div()
        .id(format!("processing-metric-{label}"))
        .test_support()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(muted(label.to_owned()))
        .child(div().text_size(px(12.0)).child(value))
}
fn summary<E: IntoElement>(items: impl IntoIterator<Item = E>) -> gpui_kit::Div {
    div()
        .flex()
        .flex_shrink_0()
        .gap(px(12.0))
        .pb(px(6.0))
        .border_b_1()
        .border_color(rgba(0xffffff0b))
        .children(items)
}
fn panel(
    id: &'static str,
    title: &'static str,
    content: impl IntoElement,
) -> impl IntoElement + Styled + ParentElement {
    div()
        .id(id.to_owned())
        .test_support()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .p(px(8.0))
        .border_1()
        .border_color(rgba(0xffffff0c))
        .rounded(px(6.0))
        .child(muted(title.to_owned()))
        .child(content)
}
fn scroll(id: &'static str) -> impl IntoElement + Styled + ParentElement {
    div()
        .id(id.to_owned())
        .test_support()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
}
fn info(id: impl Into<gpui_kit::ElementId>, tip: &str) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .icon(IconName::Info)
        .accessibility_label("Details")
        .tooltip(tip.to_owned())
}
fn memory(bytes: Option<u64>) -> String {
    bytes.map_or_else(
        || "—".into(),
        |v| format!("{:.1} MiB", v as f64 / 1048576.0),
    )
}
fn format_ms(v: Option<f64>) -> String {
    v.map_or_else(|| "—".into(), |v| format!("{v:.2} ms"))
}
fn counter(c: &BTreeMap<String, usize>, name: &str) -> usize {
    *c.get(name).unwrap_or(&0)
}
