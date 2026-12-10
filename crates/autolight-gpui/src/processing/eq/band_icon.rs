use super::settings::BandKind;
use gpui_kit::{IntoElement, PathBuilder, canvas, point, prelude::*, px, rgb};

pub(super) fn view(kind: BandKind) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let p = |x: f32, y: f32| {
                point(
                    bounds.left() + bounds.size.width * x / 26.0,
                    bounds.top() + bounds.size.height * y / 18.0,
                )
            };
            let mut path = PathBuilder::stroke(px(1.5));
            match kind {
                BandKind::HighPass => {
                    path.move_to(p(2.0, 16.0));
                    path.cubic_bezier_to(p(14.0, 2.0), p(7.0, 16.0), p(7.0, 2.0));
                    path.line_to(p(24.0, 2.0));
                }
                BandKind::LowPass => {
                    path.move_to(p(2.0, 2.0));
                    path.line_to(p(12.0, 2.0));
                    path.cubic_bezier_to(p(24.0, 16.0), p(19.0, 2.0), p(19.0, 16.0));
                }
                BandKind::Bell => {
                    path.move_to(p(2.0, 16.0));
                    path.cubic_bezier_to(p(13.0, 2.0), p(8.0, 16.0), p(7.0, 2.0));
                    path.cubic_bezier_to(p(24.0, 16.0), p(19.0, 2.0), p(18.0, 16.0));
                }
                BandKind::LowShelf => {
                    path.move_to(p(2.0, 2.0));
                    path.line_to(p(7.0, 2.0));
                    path.cubic_bezier_to(p(19.0, 16.0), p(13.0, 2.0), p(13.0, 16.0));
                    path.line_to(p(24.0, 16.0));
                }
                BandKind::HighShelf => {
                    path.move_to(p(2.0, 16.0));
                    path.line_to(p(7.0, 16.0));
                    path.cubic_bezier_to(p(19.0, 2.0), p(13.0, 16.0), p(13.0, 2.0));
                    path.line_to(p(24.0, 2.0));
                }
                BandKind::Notch => {
                    path.move_to(p(2.0, 2.0));
                    path.cubic_bezier_to(p(13.0, 16.0), p(8.0, 2.0), p(9.0, 16.0));
                    path.cubic_bezier_to(p(24.0, 2.0), p(17.0, 16.0), p(18.0, 2.0));
                }
                BandKind::BandPass => {
                    path.move_to(p(2.0, 16.0));
                    path.line_to(p(8.0, 2.0));
                    path.line_to(p(18.0, 2.0));
                    path.line_to(p(24.0, 16.0));
                }
                BandKind::TiltShelf => {
                    path.move_to(p(2.0, 16.0));
                    path.line_to(p(5.0, 16.0));
                    path.cubic_bezier_to(p(21.0, 2.0), p(11.0, 16.0), p(15.0, 2.0));
                    path.line_to(p(24.0, 2.0));
                    path.move_to(p(11.0, 9.0));
                    path.line_to(p(15.0, 9.0));
                }
            }
            if let Ok(path) = path.build() {
                w.paint_path(path, rgb(0xe2ddd2));
            }
        },
    )
    .w(px(26.0))
    .h(px(18.0))
    .flex_shrink_0()
}
