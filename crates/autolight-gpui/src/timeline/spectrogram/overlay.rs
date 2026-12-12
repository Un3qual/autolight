use crate::app::workspace::Workspace;
use gpui_kit::{
    Context, IntoElement, TestSupportExt,
    component::{Sizable, button::ButtonVariants},
    div,
    prelude::*,
    px, rgb, rgba,
};
pub(in crate::timeline) fn spectrogram_overlay(
    view: &Workspace,
    row: crate::layers::Row,
    interactive: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let id = row.layer.id;
    let spectrum = view
        .layers
        .appearance(id)
        .filter(|a| a.mode == crate::timeline::audio_appearance::AudioDisplay::Spectrogram);
    let panel = div()
        .id(format!(
            "{}spectrogram-labels-{}",
            if interactive { "" } else { "ghost-" },
            id.key()
        ))
        .test_support()
        .absolute()
        .inset_0()
        .overflow_hidden();
    let Some(a) = spectrum else {
        return panel;
    };
    let d = view
        .spectrogram
        .borrow()
        .display(id)
        .unwrap_or(a.spectrogram.display);
    let error = view.spectrogram.borrow().error(id).map(str::to_owned);
    panel
        .children(
            crate::timeline::spectrogram::raster::frequency_labels(d, row.height)
                .into_iter()
                .map(|(top, label)| {
                    div()
                        .absolute()
                        .right(px(6.0))
                        .top(px(top))
                        .text_size(px(11.0))
                        .line_height(px(12.0))
                        .text_color(rgb(0xd1d1d8))
                        .bg(rgba(0x101010cd))
                        .px(px(3.0))
                        .rounded_sm()
                        .child(label)
                }),
        )
        .when(row.height >= 56.0, |p| {
            p.child(
                div()
                    .absolute()
                    .left(px(10.0))
                    .bottom(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .text_size(px(11.0))
                    .line_height(px(12.0))
                    .text_color(rgb(0xc5c5cb))
                    .bg(rgba(0x101010cd))
                    .px(px(3.0))
                    .rounded_sm()
                    .child(div().flex().h(px(5.0)).children((0..32).map(|i| {
                        let [b, g, r, _] = crate::timeline::spectrogram::palette::color(
                            d.palette,
                            i as f32 / 31.0,
                        );
                        div().w(px(2.0)).h_full().bg(rgb((u32::from(r) << 16)
                            | (u32::from(g) << 8)
                            | u32::from(b)))
                    })))
                    .child(format!(
                        "{} … {} dBFS",
                        -i32::from(d.range_db) - i32::from(d.gain_db),
                        -i32::from(d.gain_db)
                    )),
            )
        })
        .when_some(error, |p, error| {
            p.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .bg(rgba(0x171719cc))
                    .child(div().text_size(px(11.0)).child("Spectrogram unavailable"))
                    .when(interactive, |p| {
                        p.child(
                            gpui_kit::component::button::Button::new(format!(
                                "spectrogram-retry-{}",
                                id.key()
                            ))
                            .ghost()
                            .small()
                            .label("Retry")
                            .tooltip(error)
                            .on_click(cx.listener(move |v, _, _, cx| v.retry_spectrogram(id, cx))),
                        )
                    }),
            )
        })
}
