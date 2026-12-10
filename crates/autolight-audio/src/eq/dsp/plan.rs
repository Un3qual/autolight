use crate::eq::{
    Rolloff,
    settings::{Band, BandId, BandKind, EqSettings, MAX_BANDS},
};
use biquad::Type;
use std::{
    f64::consts::{PI, TAU},
    sync::Arc,
};
pub(super) const MAX_SECTIONS: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Coefficients {
    pub(super) b: [f64; 3],
    pub(super) a: [f64; 2],
}
impl Coefficients {
    const IDENTITY: Self = Self {
        b: [1.0, 0.0, 0.0],
        a: [0.0, 0.0],
    };
    fn normalized(b: [f64; 3], a: [f64; 3]) -> Self {
        Self {
            b: b.map(|v| v / a[0]),
            a: [a[1] / a[0], a[2] / a[0]],
        }
    }
    fn biquad(kind: Type<f64>, w: f64, q: f64) -> Result<Self, String> {
        let c = biquad::Coefficients::from_normalized_params(kind, w / PI, q)
            .map_err(|error| format!("Invalid EQ coefficients: {error:?}"))?;
        Ok(Self {
            b: [c.b0, c.b1, c.b2],
            a: [c.a1, c.a2],
        })
    }
    fn power(self, w: f64) -> f64 {
        let (sin, cos) = w.sin_cos();
        let (sin2, cos2) = (2.0 * w).sin_cos();
        let norm = |v: [f64; 3]| {
            (v[0] + v[1] * cos + v[2] * cos2).powi(2) + (v[1] * sin + v[2] * sin2).powi(2)
        };
        norm(self.b) / norm([1.0, self.a[0], self.a[1]])
    }
    fn group_delay(self, w: f64) -> f64 {
        let (sin, cos) = w.sin_cos();
        let (sin2, cos2) = (2.0 * w).sin_cos();
        let delay = |v: [f64; 3]| {
            let re = v[0] + v[1] * cos + v[2] * cos2;
            let im = -v[1] * sin - v[2] * sin2;
            ((v[1] * cos + 2.0 * v[2] * cos2) * re + (-v[1] * sin - 2.0 * v[2] * sin2) * im)
                / (re * re + im * im)
        };
        delay(self.b) - delay([1.0, self.a[0], self.a[1]])
    }
    pub(super) fn stable(self) -> bool {
        self.a[1].abs() < 1.0
            && 1.0 + self.a[0] + self.a[1] > 0.0
            && 1.0 - self.a[0] + self.a[1] > 0.0
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CompiledBand {
    id: BandId,
    kind: BandKind,
    rolloff: Rolloff,
    pub(super) coefficients: [Coefficients; MAX_SECTIONS],
    pub(super) sections: usize,
    pub(super) warmup_frames: u32,
}
impl CompiledBand {
    pub(super) const EMPTY: Self = Self {
        id: BandId(0),
        kind: BandKind::Bell,
        rolloff: Rolloff::Db24,
        coefficients: [Coefficients::IDENTITY; MAX_SECTIONS],
        sections: 0,
        warmup_frames: 0,
    };
    fn new(band: Band, rate: u32) -> Result<Self, String> {
        let mut result = Self {
            id: band.id,
            kind: band.kind,
            rolloff: band.rolloff,
            ..Self::EMPTY
        };
        if !band.enabled {
            return Ok(result);
        }
        let w = TAU * band.frequency_millihz as f64 / 1000.0 / f64::from(rate);
        if band.kind.is_cut() {
            let order = band.rolloff.pole_count();
            result.sections = order.div_ceil(2);
            let odd = order % 2;
            if odd == 1 {
                // Odd Butterworth orders have a real pole as well as conjugate
                // pairs. Half-angle terms keep its bilinear transform well scaled.
                let (s, c) = (w / 2.0).sin_cos();
                let b = if band.kind == BandKind::LowPass {
                    [s, s, 0.0]
                } else {
                    [c, -c, 0.0]
                };
                result.coefficients[0] = Coefficients::normalized(b, [s + c, s - c, 0.0]);
            }
            for k in 0..order / 2 {
                let mut q =
                    1.0 / (2.0 * ((2 * k + 1 + odd) as f64 * PI / (2 * order) as f64).cos());
                // Shape one pole pair, keeping the chosen rolloff and the default
                // Butterworth response. Scaling every pair compounds resonance gain.
                if k + 1 == order / 2 {
                    q *= f64::from(band.q_milli) / f64::from(band.kind.default_q_milli());
                }
                let kind = if band.kind == BandKind::LowPass {
                    Type::LowPass
                } else {
                    Type::HighPass
                };
                result.coefficients[k + odd] = Coefficients::biquad(kind, w, q)?;
            }
        } else if band.kind == BandKind::TiltShelf {
            result.sections = 2;
            // Opposing shelves share one pivot: −gain at DC, +gain at Nyquist,
            // and unity at the pivot. Reuse the same shelf DSP as plotted and rendered EQ.
            result.coefficients[0] = Self::new(
                Band {
                    kind: BandKind::LowShelf,
                    gain_millidb: -band.gain_millidb,
                    ..band
                },
                rate,
            )?
            .coefficients[0];
            result.coefficients[1] = Self::new(
                Band {
                    kind: BandKind::HighShelf,
                    ..band
                },
                rate,
            )?
            .coefficients[0];
        } else {
            result.sections = 1;
            let gain = f64::from(band.gain_millidb) / 1000.0;
            let q = f64::from(band.q_milli) / 1000.0;
            let kind = match band.kind {
                BandKind::Notch => Type::Notch,
                BandKind::BandPass => Type::BandPass,
                BandKind::Bell => Type::PeakingEQ(gain),
                BandKind::LowShelf => Type::LowShelf(gain),
                BandKind::HighShelf => Type::HighShelf(gain),
                _ => unreachable!(),
            };
            let mut c = Coefficients::biquad(kind, w, q)?;
            // biquad's band-pass peaks at Q; Autolight uses unity peak gain.
            if band.kind == BandKind::BandPass {
                c.b = c.b.map(|value| value / q);
            }
            result.coefficients[0] = c;
        }
        Ok(result.with_warmup(
            rate,
            w,
            band.has_adjustable_q() && band.q_milli != band.kind.default_q_milli(),
        ))
    }
    fn with_warmup(mut self, rate: u32, cutoff: f64, resonant: bool) -> Self {
        // Steep or resonant cuts can take longer than the output fade to settle.
        if self.kind.is_cut() && (self.sections > 4 || resonant) {
            // Include passed frequencies near the knee: Nyquist alone misses
            // high-pass bass settling. Warped ratios work near either endpoint.
            let high_pass = self.kind == BandKind::HighPass;
            let knee =
                2.0 * ((cutoff / 2.0).tan() * if high_pass { 1.1 } else { 1.0 / 1.1 }).atan();
            let endpoint = if high_pass { PI } else { 0.0 };
            let delay = [endpoint, knee, if resonant { cutoff } else { knee }]
                .into_iter()
                .map(|w| {
                    self.coefficients[..self.sections]
                        .iter()
                        .map(|c| c.group_delay(w))
                        .sum::<f64>()
                })
                .fold(0.0, f64::max);
            self.warmup_frames = (delay.max(0.0) * 2.0 + f64::from(rate) / 100.0)
                .ceil()
                .clamp(0.0, f64::from(rate)) as u32;
        }
        self
    }
}
#[derive(Clone, Debug, PartialEq)]
/// Coefficients compiled for one immutable sample rate.
/// ```compile_fail
/// use autolight_audio::eq::settings::EqSettings;
/// let mut plan = EqSettings::default().compile(48000).unwrap();
/// plan.sample_rate = 24000;
/// ```
pub struct CompiledEq {
    pub(super) data: Arc<CompiledData>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CompiledData {
    pub(super) sample_rate: u32,
    pub(super) bands: [CompiledBand; MAX_BANDS],
    pub(super) len: usize,
}
impl CompiledEq {
    pub fn sample_rate(&self) -> u32 {
        self.data.sample_rate
    }
    pub(in crate::eq) fn compile(settings: &EqSettings, rate: u32) -> Result<Self, String> {
        let mut result = CompiledData {
            sample_rate: rate,
            bands: [CompiledBand::EMPTY; MAX_BANDS],
            len: settings.bands.len(),
        };
        for (slot, band) in result.bands.iter_mut().zip(&settings.bands) {
            *slot = CompiledBand::new(*band, rate)?;
            if slot
                .coefficients
                .iter()
                .any(|c| !c.stable() || c.b.iter().chain(&c.a).any(|v| !v.is_finite()))
            {
                return Err("EQ coefficients cannot be represented at this sample rate".into());
            }
        }
        let result = Self {
            data: Arc::new(result),
        };
        for band in &settings.bands {
            let hz = f64::from(band.frequency_hz());
            if !result
                .band_response_db(band.id, hz)
                .is_some_and(f64::is_finite)
                || !result.response_db(hz).is_finite()
            {
                return Err("EQ response cannot be represented at this sample rate".into());
            }
        }
        Ok(result)
    }
    pub fn response_db(&self, hz: f64) -> f64 {
        self.data.bands[..self.data.len]
            .iter()
            .map(|b| self.response(b, hz))
            .sum()
    }
    pub fn band_response_db(&self, id: BandId, hz: f64) -> Option<f64> {
        self.data.bands[..self.data.len]
            .iter()
            .find(|b| b.id == id)
            .map(|b| self.response(b, hz))
    }
    fn response(&self, band: &CompiledBand, hz: f64) -> f64 {
        let w = TAU * hz.clamp(0.0, f64::from(self.data.sample_rate) / 2.0)
            / f64::from(self.data.sample_rate);
        band.coefficients[..band.sections]
            .iter()
            .map(|c| 10.0 * c.power(w).max(1e-30).log10())
            .sum()
    }
}
