use crate::{
    app::workspace::Workspace,
    layers::{RULER_HEIGHT, edit::LayerDragPreview, panel::RAIL_WIDTH},
};
use gpui_kit::{Context, IntoElement, TestSupportExt, div, prelude::*, px, rgb, rgba};

pub fn overlay(
    view: &Workspace,
    preview: Option<&LayerDragPreview>,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    div()
        .absolute()
        .top(px(RULER_HEIGHT))
        .bottom_0()
        .left_0()
        .right_0()
        .overflow_hidden()
        .when_some(preview, |el, preview| {
            let rows = &preview.picked_up;
            el.child(
                div()
                    .id("layer-drag-ghost")
                    .test_support()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(preview.top - RULER_HEIGHT))
                    .h(px(preview.gap_height))
                    .opacity(0.65)
                    .shadow_2xl()
                    .rounded(px(5.0))
                    .border_1()
                    .border_color(rgba(0xffffff38))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .child(
                                div()
                                    .relative()
                                    .w(px(RAIL_WIDTH))
                                    .h_full()
                                    .flex_shrink_0()
                                    .bg(rgb(0x303035))
                                    .children(rows.iter().map(|row| {
                                        let mut row = *row;
                                        row.top += RULER_HEIGHT;
                                        crate::layers::panel::rail_row(view, row, false, cx)
                                    })),
                            )
                            .child(crate::timeline::content(view, rows, false, 0.0, cx)),
                    )
                    .child(crate::layers::row_chrome::processing_for(
                        view, rows, 0.0, "ghost-",
                    )),
            )
        })
}
