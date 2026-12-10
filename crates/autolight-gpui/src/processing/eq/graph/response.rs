use super::super::settings::{BandId, EqSettings};
use super::{GraphDomain, y_at};
use std::sync::Arc;
/// Curve points are normalized plot fractions: x from the left, y from the top.
pub struct Curves {
    pub combined: Vec<(f32, f32)>,
    pub bands: Vec<(BandId, Vec<(f32, f32)>)>,
}
impl Curves {
    pub fn new(settings: &EqSettings, rate: u32) -> Result<Self, String> {
        let domain = GraphDomain::new(rate)?;
        let plan = settings.compile(rate)?;
        let mut points: Vec<_> = (0..512).map(|i| i as f32 / 511.0).collect();
        // Fixed samples can miss narrow notch nulls and band-pass peaks as they move.
        // At most 16 center samples preserve those features without unbounded rendering.
        points.extend(settings.bands.iter().filter(|b| b.enabled).filter_map(|b| {
            let hz = f64::from(b.frequency_hz());
            (hz >= domain.min_hz && hz <= domain.max_hz).then(|| domain.x_at(hz))
        }));
        points.sort_unstable_by(f32::total_cmp);
        points.dedup();
        let frequencies: Vec<_> = points.iter().map(|&x| domain.frequency_at(x)).collect();
        let mut total = vec![0.0_f64; points.len()];
        let bands = settings
            .bands
            .iter()
            .filter(|b| b.enabled)
            .map(|b| {
                let curve = points
                    .iter()
                    .zip(&frequencies)
                    .zip(&mut total)
                    .map(|((&x, &hz), total)| {
                        let response = plan.band_response_db(b.id, hz).unwrap_or(0.0);
                        // Sum raw responses in band order before clipping either plotted curve.
                        *total += response;
                        (x, y_at(response as f32))
                    })
                    .collect();
                (b.id, curve)
            })
            .collect();
        let combined = points
            .into_iter()
            .zip(total)
            .map(|(x, db)| (x, y_at(db as f32)))
            .collect();
        Ok(Self { combined, bands })
    }
}

pub struct Cache {
    pub(super) settings: EqSettings,
    pub(super) rate: u32,
    pub(in crate::processing::eq) curves: Arc<Curves>,
    pub(super) scene: gpui_kit::Entity<ResponseScene>,
}

/// Native retained scene: dynamic spectra and controls remain in the surrounding view.
pub(super) struct ResponseScene {
    pub curves: Arc<Curves>,
    pub selected: Option<BandId>,
}
impl gpui_kit::Render for ResponseScene {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::prelude::*;
        let curves = self.curves.clone();
        let selected = self.selected;
        gpui_kit::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                #[cfg(test)]
                tests::painted(bounds);
                for (band, points) in &curves.bands {
                    let mut color = super::view::band_color(*band);
                    color.a = if Some(*band) == selected { 0.85 } else { 0.35 };
                    super::view::curve_path(points.iter().copied(), bounds, 1.0, color, window);
                }
                super::view::curve_path(
                    curves.combined.iter().copied(),
                    bounds,
                    1.8,
                    gpui_kit::rgb(0xeee7da).into(),
                    window,
                );
            },
        )
        .size_full()
    }
}

#[cfg(test)]
#[path = "../../../tests/processing/eq/response_scene.rs"]
mod tests;
