use autolight_analysis::beat_grid::BeatTick;
use autolight_audio::viewport::Viewport;
use gpui_kit::{Bounds, Pixels, Window, fill, point, px, rgb, rgba, size};
pub(in crate::timeline) fn paint(
    bounds: Bounds<Pixels>,
    viewport: Viewport,
    paint_ticks: &[BeatTick],
    editing: bool,
    active: Option<f64>,
    anchor: Option<f64>,
    window: &mut Window,
) {
    let width = f64::from(bounds.size.width);
    for tick in paint_ticks.iter() {
        let bar_start = tick
            .index
            .rem_euclid(autolight_analysis::beat_grid::BeatGrid::BEATS_PER_BAR)
            == 0;
        let x = bounds.origin.x
            + px(((tick.seconds - viewport.start_seconds) * viewport.pixels_per_second) as f32);
        window.paint_quad(fill(
            Bounds::new(
                point(x, bounds.origin.y + px(20.0)),
                size(
                    px(if editing && bar_start { 2.0 } else { 1.0 }),
                    bounds.size.height - px(20.0),
                ),
            ),
            rgba(match (bar_start, editing) {
                (true, true) => 0xd9c9b84d,
                (false, true) => 0xffffff26,
                (true, false) => 0xffffff1e,
                (false, false) => 0xffffff0d,
            }),
        ));
    }
    if editing {
        if let Some(anchor) = anchor {
            let anchor_x = (anchor - viewport.start_seconds) * viewport.pixels_per_second;
            if anchor_x >= 0.0 && anchor_x <= width {
                window.paint_quad(fill(
                    Bounds::new(
                        point(
                            bounds.origin.x + px(anchor_x as f32) - px(3.0),
                            bounds.origin.y + px(33.0),
                        ),
                        size(px(7.0), px(5.0)),
                    ),
                    rgb(0xd9c9b8),
                ));
            }
        }
        if let Some(time) = active {
            let x = (time - viewport.start_seconds) * viewport.pixels_per_second;
            if x >= 0.0 && x <= width {
                window.paint_quad(fill(
                    Bounds::new(
                        point(bounds.origin.x + px(x as f32), bounds.origin.y + px(20.0)),
                        size(px(2.0), bounds.size.height - px(20.0)),
                    ),
                    rgb(0xe7d4be),
                ));
            }
        }
    }
}
