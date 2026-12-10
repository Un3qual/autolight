use super::detail::DetailCache;
use crate::timeline::AudioRow;
use autolight_audio::viewport::Viewport;
use gpui_kit::{Bounds, Pixels, Window, fill, point, px, rgb, size};
use std::cell::RefCell;
pub(in crate::timeline) fn paint(
    (row, snapshot, appearance): &AudioRow,
    bounds: Bounds<Pixels>,
    viewport: Viewport,
    detail: &RefCell<DetailCache>,
    window: &mut Window,
    #[cfg(test)] metrics: &RefCell<crate::diagnostics::perf::Metrics>,
) {
    let Some(snapshot) = snapshot else {
        return;
    };
    let source = &snapshot.source;
    let width = f64::from(bounds.size.width);
    let theme = super::theme::resolve(appearance.theme);
    // Peak rectangles batch directly into GPUI's scene; no polygon tessellation during navigation.
    let mut spans = Vec::with_capacity(8);
    crate::timeline::waveform::detail::for_visible_peaks(
        snapshot.key,
        source,
        &detail.borrow(),
        &viewport,
        width,
        f64::from(window.scale_factor()),
        |start_frame, end_frame, peak| {
            #[cfg(test)]
            {
                *metrics
                    .borrow_mut()
                    .waveform_peak_visits
                    .entry(row.layer.id)
                    .or_default() += 1;
            }
            let left = ((start_frame as f64 / source.sample_rate as f64 - viewport.start_seconds)
                * viewport.pixels_per_second)
                .clamp(0.0, width);
            let end_time = end_frame as f64 / source.sample_rate as f64;
            let right = ((end_time - viewport.start_seconds) * viewport.pixels_per_second)
                .clamp(0.0, width);
            if right <= left {
                return;
            }
            let feature = source.feature_at(start_frame, end_frame - start_frame);
            let features = crate::timeline::waveform::theme::WaveformFeatures {
                amplitude: peak,
                rms: feature.rms,
                band_energy: feature.energy,
                band_peaks: feature.peaks,
            };
            {
                if row.height <= 0.0 {
                    return;
                }
                let track_height = px(row.height);
                let center = bounds.origin.y + px(row.top) + track_height / 2.0;
                let amplitude = track_height * 0.38;
                let y = center - amplitude * peak.max.clamp(-1.0, 1.0);
                let height = (amplitude * (peak.max.clamp(-1.0, 1.0) - peak.min.clamp(-1.0, 1.0)))
                    .max(px(1.0));
                theme.spans(&features, &mut spans);
                for &span in &spans {
                    if let Some((y, height)) =
                        crate::timeline::waveform::theme::span_bounds(span, y.into(), height.into())
                    {
                        window.paint_quad(fill(
                            Bounds::new(
                                point(bounds.origin.x + px(left as f32), px(y)),
                                size(px((right - left) as f32), px(height)),
                            ),
                            rgb(span.color),
                        ));
                    }
                }
            }
        },
    );
}
