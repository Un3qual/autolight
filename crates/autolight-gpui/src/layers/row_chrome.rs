//! Shared row framing, clipping, resize grips and one cross-panel processing sheen.
use crate::{
    app::workspace::Workspace,
    layers::{RULER_HEIGHT, Row},
};
use gpui_kit::base::ObservedElement;
use gpui_kit::{
    Bounds, Context, Div, IntoElement, MouseButton, Stateful, TestSupportExt, div, prelude::*, px,
    rgba,
};

pub(crate) fn row_in_view(view: &Workspace, row: Row, interactive: bool) -> bool {
    // Rows passed here are relative to the area below the ruler. Drag previews
    // have their own bounds and keep their content regardless of the main scroll.
    !interactive
        || (row.top + row.height > 0.0
            && row.top < f32::from(view.timeline_bounds.size.height) - RULER_HEIGHT)
}
pub(crate) fn intersects_mask(bounds: Bounds<gpui_kit::Pixels>, window: &gpui_kit::Window) -> bool {
    let visible = bounds.intersect(&window.content_mask().bounds);
    visible.size.width > px(0.0) && visible.size.height > px(0.0)
}

pub(crate) fn processing_for(
    view: &Workspace,
    rows: &[Row],
    ruler_height: f32,
    prefix: &'static str,
) -> impl IntoElement {
    use gpui_kit::{
        Animation, AnimationExt, PathBuilder, canvas, linear_color_stop, linear_gradient, point,
    };
    div()
        .absolute()
        .top(px(ruler_height))
        .bottom_0()
        .left_0()
        .right_0()
        .overflow_hidden()
        .children(
            rows.iter()
                .filter(|row| view.processing_visible(row.layer.id))
                .map(|row| {
                    div()
                        .id(format!("{prefix}processing-row-{}", row.layer.id.key()))
                        .test_support()
                        .role(gpui_kit::accesskit::Role::Label)
                        .aria_label(format!("{} processing", view.layers.name(row.layer.id)))
                        .absolute()
                        .top(px(row.top - ruler_height))
                        .left_0()
                        .right_0()
                        .h(px(row.height))
                        .overflow_hidden()
                        .bg(rgba(0x96969e0c))
                        .with_animation(
                            "processing-sheen",
                            Animation::new(std::time::Duration::from_millis(1800)).repeat(),
                            |el, delta| {
                                el.child(
                                    canvas(
                                        |_, _, _| (),
                                        move |bounds, _, window, _| {
                                            let width = bounds.size.width;
                                            let band = width * 0.26;
                                            let center = width * (delta * 1.52 - 0.26);
                                            let slant = bounds.size.height * 0.28;
                                            // Both halves share the full row's coordinates across the rail divider.
                                            for half in 0..2 {
                                                let x = bounds.origin.x
                                                    + center
                                                    + band * (half as f32 * 0.5 - 0.5);
                                                let next = x + band / 2.0;
                                                let y = bounds.origin.y;
                                                let bottom = bounds.bottom();
                                                let mut path = PathBuilder::fill();
                                                path.move_to(point(x + slant / 2.0, y));
                                                path.line_to(point(next + slant / 2.0, y));
                                                path.line_to(point(next - slant / 2.0, bottom));
                                                path.line_to(point(x - slant / 2.0, bottom));
                                                path.close();
                                                if let Ok(path) = path.build() {
                                                    let colors = if half == 0 {
                                                        (0xffffff00, 0xffffff16)
                                                    } else {
                                                        (0xffffff16, 0xffffff00)
                                                    };
                                                    window.paint_path(
                                                        path,
                                                        linear_gradient(
                                                            90.0,
                                                            linear_color_stop(rgba(colors.0), 0.0),
                                                            linear_color_stop(rgba(colors.1), 1.0),
                                                        ),
                                                    );
                                                }
                                            }
                                        },
                                    )
                                    .size_full(),
                                )
                            },
                        )
                }),
        )
}

pub(crate) fn resize_grip(row: Row, area: &str, cx: &mut Context<Workspace>) -> impl IntoElement {
    let id = row.layer.id;
    div()
        .id(format!("resize-{area}-{}", id.key()))
        .test_support()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(5.0))
        .cursor(gpui_kit::CursorStyle::ResizeUpDown)
        .hover(|el| el.bg(rgba(0xffffff30)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |v, e: &gpui_kit::MouseDownEvent, w, cx| {
                v.begin_layer_edit(id, true, e.position, w, cx);
                cx.stop_propagation();
            }),
        )
}

/// Position a supplied row without adding clipping, borders or element identity.
pub(crate) fn frame(row: Row) -> Div {
    div()
        .absolute()
        .top(px(row.top))
        .left_0()
        .right_0()
        .h(px(row.height))
}

/// Common signal-lane chrome; processors own their paint, state and gestures.
pub(crate) fn lane_frame(row: Row, interactive: bool) -> ObservedElement<Stateful<Div>> {
    frame(row)
        .id(format!(
            "{}lane-{}",
            if interactive { "" } else { "ghost-" },
            row.layer.id.key()
        ))
        .test_support()
        .overflow_hidden()
        .border_b_1()
        .border_color(rgba(0xffffff14))
}
