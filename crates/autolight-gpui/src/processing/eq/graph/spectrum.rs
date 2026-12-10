use super::{GraphDomain, geometry::SmoothSegment, smooth_segments};
use gpui_kit::{Bounds, PathBuilder, Pixels, Window, point, px};
use std::sync::Arc;
pub(crate) struct SpectrumGeometry {
    points: Vec<(f32, f32)>,
    segments: Vec<SmoothSegment>,
}
struct SpectrumTrace {
    reading: Arc<super::super::spectrum::SpectrumReading>,
    domain: GraphDomain,
    range: u16,
    tilt: u16,
    width: f32,
    geometry: Arc<SpectrumGeometry>,
}
#[derive(Default)]
pub(crate) struct SpectrumCache([Option<SpectrumTrace>; 4]);
impl SpectrumCache {
    pub(crate) fn get(
        &mut self,
        slot: usize,
        reading: Option<&Arc<super::super::spectrum::SpectrumReading>>,
        domain: GraphDomain,
        display: super::super::spectrum::Settings,
        width: f32,
    ) -> Option<Arc<SpectrumGeometry>> {
        let Some(reading) = reading else {
            self.0[slot] = None;
            return None;
        };
        let trace = &mut self.0[slot];
        if trace.as_ref().is_none_or(|t| {
            !Arc::ptr_eq(&t.reading, reading)
                || t.domain != domain
                || t.range != display.range_db
                || t.tilt != display.tilt_half_db
                || t.width != width
        }) {
            let points: Vec<_> = reading
                .frequencies_hz
                .iter()
                .zip(&reading.bins_dbfs)
                .filter(|(hz, _)| {
                    f64::from(**hz) >= domain.min_hz && f64::from(**hz) <= domain.max_hz
                })
                .map(|(&hz, &db)| {
                    (
                        domain.x_at(f64::from(hz)),
                        super::super::spectrum_display::y(display, hz, db),
                    )
                })
                .collect();
            let points = rounded_spectrum(&points, width);
            let segments = smooth_segments(&points);
            *trace = Some(SpectrumTrace {
                reading: reading.clone(),
                domain,
                range: display.range_db,
                tilt: display.tilt_half_db,
                width,
                geometry: Arc::new(SpectrumGeometry { points, segments }),
            });
        }
        trace.as_ref().map(|t| t.geometry.clone())
    }
}
pub(super) fn spectrum_path(
    geometry: &SpectrumGeometry,
    bounds: Bounds<Pixels>,
    color: gpui_kit::Hsla,
    area_enabled: bool,
    window: &mut Window,
) {
    let Some(&first) = geometry.points.first() else {
        return;
    };
    let screen = |p: (f32, f32)| {
        point(
            bounds.left() + bounds.size.width * p.0,
            bounds.top() + bounds.size.height * p.1,
        )
    };
    let mut stroke = PathBuilder::stroke(px(1.2));
    let mut area = area_enabled.then(PathBuilder::fill);
    stroke.move_to(screen(first));
    if let Some(area) = &mut area {
        area.move_to(point(screen(first).x, bounds.bottom()));
        area.line_to(screen(first));
    }
    for segment in &geometry.segments {
        stroke.cubic_bezier_to(screen(segment.end), screen(segment.a), screen(segment.b));
        if let Some(area) = &mut area {
            area.cubic_bezier_to(screen(segment.end), screen(segment.a), screen(segment.b));
        }
    }
    if let Some(mut area) = area {
        area.line_to(point(
            screen(*geometry.points.last().unwrap()).x,
            bounds.bottom(),
        ));
        area.close();
        if let Ok(path) = area.build() {
            window.paint_path(path, color.opacity(color.a * 0.12));
        }
    }
    if let Ok(path) = stroke.build() {
        window.paint_path(path, color);
    }
}
pub(crate) fn rounded_spectrum(points: &[(f32, f32)], width: f32) -> Vec<(f32, f32)> {
    // A small display-only kernel rounds subpixel corners independently of FFT/frequency smoothing.
    const SIGMA_PX: f32 = 1.5;
    let radius = 3.0 * SIGMA_PX / width.max(1.0);
    let mut lo = 0;
    let mut hi = 0;
    points
        .iter()
        .map(|&(x, y)| {
            while lo < points.len() && points[lo].0 < x - radius {
                lo += 1;
            }
            while hi < points.len() && points[hi].0 <= x + radius {
                hi += 1;
            }
            let (mut sum, mut weights) = (0.0, 0.0);
            for &(other_x, other_y) in &points[lo..hi] {
                let dx = (other_x - x) * width / SIGMA_PX;
                let weight = (-0.5 * dx * dx).exp();
                sum += weight * (other_y - y);
                weights += weight;
            }
            (x, y + sum / weights.max(f32::EPSILON))
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/processing/eq/spectrum_geometry.rs"]
mod tests;
