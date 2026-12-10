use super::frequency_bounds;
use crate::app::workspace::Workspace;
use gpui_kit::{
    Context, IntoElement, TestSupportExt,
    assets::IconName,
    component::{
        Disableable, Sizable,
        button::{Button, ButtonVariants},
    },
    div,
    prelude::*,
    px, rgb,
};
pub fn inspector(
    view: &Workspace,
    window_height: f32,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let height = (window_height - 286.0).clamp(202.0, 286.0);
    let id = view.layers.selected;
    let Some(_state) = view.layers.filters_result(&id) else {
        return div().into_any_element();
    };
    let Some(_) = view.filter_editor(id) else {
        return div().into_any_element();
    };
    let rate = view.eq_sample_rate(id);
    let disabled = view.import.loading || frequency_bounds(rate).is_err();
    let error = view.job(id).and_then(|job| job.message.clone());
    crate::app::presentation::inspector_frame("layer-inspector")
        .h(px(height))
        .py(px(7.0))
        .gap(px(7.0))
        .child(super::graph::view(view, id, cx))
        .child(
            div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap(px(5.0))
                .child(super::spectrum_ui::selector(view, id, cx))
                .child(super::spectrum_ui::overlays(view, id, cx))
                .when(view.processing_visible(id), |el| {
                    el.child(
                        view.progress_button(
                            id,
                            Button::new("frequency-filter-progress")
                                .secondary()
                                .small()
                                .label("EQ")
                                .loading(true)
                                .disabled(true),
                        ),
                    )
                })
                .when_some(error.clone(), |el, _| {
                    el.child(
                        Button::new("frequency-filter-retry")
                            .ghost()
                            .small()
                            .icon(IconName::RefreshCw)
                            .tooltip("Retry EQ rendering")
                            .disabled(disabled || view.analysis_source_ref(id).is_err())
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if let Some(settings) = v.layers.eq(id).cloned() {
                                    let _ = v.request_frequency_filter(id, settings, true, cx);
                                }
                            })),
                    )
                }),
        )
        .when_some(error, |el, message| {
            el.child(
                div()
                    .id("frequency-filter-error")
                    .test_support()
                    .aria_label(message.clone())
                    .flex_shrink_0()
                    .text_size(px(10.0))
                    .text_color(rgb(0xffb9a1))
                    .truncate()
                    .child(message),
            )
        })
        .into_any_element()
}
