use autolight_audio::viewport::Viewport;
use gpui_kit::{Bounds, Pixels, Window, fill, point, px, rgba, size};
pub fn time_label(seconds: f64, fractional: bool) -> String {
    let millis = (seconds.max(0.0) * 1000.0).round() as u64;
    let minutes = millis / 60000;
    let seconds = (millis / 1000) % 60;
    if fractional {
        format!("{minutes:02}:{seconds:02}.{:03}", millis % 1000)
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

pub(super) fn paint_lines(
    bounds: Bounds<Pixels>,
    viewport: Viewport,
    first: f64,
    step: f64,
    window: &mut Window,
) {
    let width = f64::from(bounds.size.width);
    for i in 0..=((width / (step * viewport.pixels_per_second)).ceil() as usize).min(100) {
        let time = first + i as f64 * step;
        let x = bounds.origin.x
            + px(((time - viewport.start_seconds) * viewport.pixels_per_second) as f32);
        window.paint_quad(fill(
            Bounds::new(point(x, bounds.origin.y), size(px(1.0), bounds.size.height)),
            rgba(0xffffff08),
        ));
    }
}
