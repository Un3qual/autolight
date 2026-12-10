use super::super::{frequency_bounds, settings::Band};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphDomain {
    pub min_hz: f64,
    pub max_hz: f64,
}
impl GraphDomain {
    pub fn new(rate: u32) -> Result<Self, String> {
        let (min, max) = frequency_bounds(rate)?;
        let min = if max > 20.0 { 20.0 } else { min };
        Ok(Self {
            min_hz: f64::from(min),
            max_hz: f64::from(max.min(20000.0)),
        })
    }
    /// Maps a clamped horizontal plot fraction (0 left, 1 right) to hertz.
    pub fn frequency_at(&self, x_fraction: f32) -> f64 {
        self.min_hz * (self.max_hz / self.min_hz).powf(f64::from(x_fraction.clamp(0.0, 1.0)))
    }
    /// Maps a clamped frequency to the horizontal 0–1 plot fraction.
    pub fn x_at(&self, hz: f64) -> f32 {
        ((hz.clamp(self.min_hz, self.max_hz) / self.min_hz).ln() / (self.max_hz / self.min_hz).ln())
            as f32
    }
}
pub struct SmoothSegment {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub end: (f32, f32),
}
pub fn smooth_segments(points: &[(f32, f32)]) -> Vec<SmoothSegment> {
    if points.len() < 2 {
        return Vec::new();
    }
    let slopes: Vec<_> = points
        .windows(2)
        .map(|p| (p[1].1 - p[0].1) / (p[1].0 - p[0].0).max(f32::EPSILON))
        .collect();
    let derivative = |i: usize| {
        if i == 0 {
            return slopes[0];
        }
        if i == slopes.len() {
            return slopes[i - 1];
        }
        let (a, b) = (slopes[i - 1], slopes[i]);
        if a * b <= 0.0 {
            0.0
        } else {
            2.0 * a * b / (a + b)
        }
    };
    points
        .windows(2)
        .enumerate()
        .map(|(i, p)| {
            let dx = (p[1].0 - p[0].0) / 3.0;
            let lo = p[0].1.min(p[1].1);
            let hi = p[0].1.max(p[1].1);
            SmoothSegment {
                a: (p[0].0 + dx, (p[0].1 + derivative(i) * dx).clamp(lo, hi)),
                b: (p[1].0 - dx, (p[1].1 - derivative(i + 1) * dx).clamp(lo, hi)),
                end: p[1],
            }
        })
        .collect()
}
/// Maps a clamped vertical fraction (0 top, 1 bottom) to gain in dB.
pub fn gain_at(y_fraction_from_top: f32) -> f32 {
    *Band::GAIN_DB.end() - y_fraction_from_top.clamp(0.0, 1.0) * Band::GAIN_SPAN_DB
}
/// Maps clamped gain to a vertical 0–1 plot fraction measured from the top.
pub fn y_at(gain_db: f32) -> f32 {
    (*Band::GAIN_DB.end() - gain_db.clamp(*Band::GAIN_DB.start(), *Band::GAIN_DB.end()))
        / Band::GAIN_SPAN_DB
}
pub(crate) fn band_y(band: Band) -> f32 {
    y_at(if band.kind.has_gain() {
        band.gain_db()
    } else if band.kind.is_cut() {
        // All neutral Butterworth orders meet at -3 dB at the cutoff.
        // Cut Q scales that response through one resonant pole pair.
        let resonance = if band.has_adjustable_q() {
            20.0 * (band.q_milli as f32 / band.kind.default_q_milli() as f32).log10()
        } else {
            0.0
        };
        -10.0 * 2.0_f32.log10() + resonance
    } else {
        0.0
    })
}
