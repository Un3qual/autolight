use super::cache::Cache;
use crate::timeline::AudioRow;
use autolight_audio::viewport::Viewport;
use gpui_kit::{Bounds, Pixels, Window, point, px, size};
use std::cell::RefCell;
pub(in crate::timeline) fn paint(
    (row, snapshot, appearance): &AudioRow,
    bounds: Bounds<Pixels>,
    viewport: Viewport,
    spectrogram: &RefCell<Cache>,
    window: &mut Window,
) {
    let Some(snapshot) = snapshot else {
        return;
    };
    let source = &snapshot.source;
    let width = f64::from(bounds.size.width);
    let row_bounds = Bounds::new(
        point(bounds.origin.x, bounds.origin.y + px(row.top)),
        size(bounds.size.width, px(row.height)),
    );
    let source_right = ((source.duration_seconds() - viewport.start_seconds)
        * viewport.pixels_per_second)
        .clamp(0.0, width);
    let source_left = (-viewport.start_seconds * viewport.pixels_per_second).clamp(0.0, width);
    let clip = Bounds::new(
        point(
            bounds.origin.x + px(source_left as f32),
            row_bounds.origin.y,
        ),
        size(
            px((source_right - source_left).max(0.0) as f32),
            row_bounds.size.height,
        ),
    )
    .intersect(&bounds);
    let images = spectrogram.borrow().images(row.layer.id);
    for tile in images {
        let left = (tile.start_seconds - viewport.start_seconds) * viewport.pixels_per_second;
        let right = (tile.end_seconds - viewport.start_seconds) * viewport.pixels_per_second;
        let image_bounds = Bounds::new(
            point(bounds.origin.x + px(left as f32), row_bounds.origin.y),
            size(px((right - left) as f32), row_bounds.size.height),
        );
        if let Err(error) = window.paint_image(
            clip,
            image_bounds,
            Default::default(),
            tile.image.clone(),
            0,
            false,
        ) {
            spectrogram
                .borrow_mut()
                .image_failed(&tile.image, format!("Cannot display spectrogram: {error}"));
            window.request_animation_frame();
        }
        // Extend only the final cell to EOF when its centered hop ends just short.
        let gap = source.duration_seconds() - tile.end_seconds;
        if gap > 0.0
            && gap
                <= appearance.spectrogram.compute.hop() as f64
                    / (2.0 * f64::from(source.sample_rate))
        {
            let delta = px((gap * viewport.pixels_per_second) as f32);
            let tail = Bounds::new(
                point(bounds.origin.x + px(right as f32), row_bounds.origin.y),
                size(delta, row_bounds.size.height),
            )
            .intersect(&clip);
            let shifted = Bounds::new(
                point(image_bounds.origin.x + delta, image_bounds.origin.y),
                image_bounds.size,
            );
            if let Err(error) = window.paint_image(
                tail,
                shifted,
                Default::default(),
                tile.image.clone(),
                0,
                false,
            ) {
                spectrogram
                    .borrow_mut()
                    .image_failed(&tile.image, format!("Cannot display spectrogram: {error}"));
                window.request_animation_frame();
            }
        }
    }
}
