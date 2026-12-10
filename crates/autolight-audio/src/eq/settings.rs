use super::{Rolloff, frequency_bounds};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

pub const VERSION: &str = "parametric-resonant-cut-3";
pub const MAX_BANDS: usize = 16;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BandId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BandKind {
    HighPass,
    LowPass,
    Bell,
    LowShelf,
    HighShelf,
    /// Reject the center frequency; Q controls the rejected bandwidth.
    Notch,
    /// Pass a frequency region with unity peak gain; Q controls its width.
    BandPass,
    /// Opposing shelves: −gain at DC, +gain at Nyquist and unity at the pivot.
    TiltShelf,
}
impl BandKind {
    pub const ALL: [Self; 8] = [
        Self::HighPass,
        Self::LowPass,
        Self::Bell,
        Self::LowShelf,
        Self::HighShelf,
        Self::Notch,
        Self::BandPass,
        Self::TiltShelf,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::HighPass => "High pass",
            Self::LowPass => "Low pass",
            Self::Bell => "Bell",
            Self::LowShelf => "Low shelf",
            Self::HighShelf => "High shelf",
            Self::Notch => "Notch",
            Self::BandPass => "Band pass",
            Self::TiltShelf => "Tilt shelf",
        }
    }
    pub fn is_cut(self) -> bool {
        matches!(self, Self::HighPass | Self::LowPass)
    }
    pub fn has_gain(self) -> bool {
        matches!(
            self,
            Self::Bell | Self::LowShelf | Self::HighShelf | Self::TiltShelf
        )
    }
    pub fn default_q_milli(self) -> u32 {
        if self.is_cut() || matches!(self, Self::LowShelf | Self::HighShelf | Self::TiltShelf) {
            707
        } else {
            1000
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Band {
    pub id: BandId,
    pub kind: BandKind,
    pub enabled: bool,
    pub frequency_millihz: u64,
    pub gain_millidb: i32,
    pub q_milli: u32,
    pub rolloff: Rolloff,
}
impl Band {
    pub const GAIN_MILLIDB: RangeInclusive<i32> = -24000..=24000;
    pub const Q_MILLI: RangeInclusive<u32> = 100..=20000;
    pub const GAIN_DB: RangeInclusive<f32> =
        (*Self::GAIN_MILLIDB.start() as f32 / 1000.0)..=(*Self::GAIN_MILLIDB.end() as f32 / 1000.0);
    pub const Q: RangeInclusive<f32> =
        (*Self::Q_MILLI.start() as f32 / 1000.0)..=(*Self::Q_MILLI.end() as f32 / 1000.0);
    pub const GAIN_SPAN_DB: f32 = *Self::GAIN_DB.end() - *Self::GAIN_DB.start();

    /// A one-pole cut has no independently adjustable resonance.
    pub fn has_adjustable_q(self) -> bool {
        !self.kind.is_cut() || self.rolloff.pole_count() > 1
    }

    /// Unity-gain listening region, separate from the persisted EQ band.
    pub fn audition_plan(self, rate: u32) -> Result<super::dsp::CompiledEq, String> {
        let mut settings = EqSettings {
            bands: Vec::new(),
            next_band_id: 1,
        };
        let hz = self.frequency_hz();
        let (lo, hi) = frequency_bounds(rate)?;
        let mut add = |kind, frequency: f32| -> Result<(), String> {
            settings.add_band(kind, frequency.clamp(lo, hi), rate)?;
            settings.bands.last_mut().unwrap().rolloff = self.rolloff;
            Ok(())
        };
        match self.kind {
            BandKind::Notch | BandKind::BandPass => {
                settings.add_band(BandKind::BandPass, hz, rate)?;
                settings.bands[0].q_milli = self.q_milli;
            }
            BandKind::Bell => {
                let width = 0.5 / self.q().clamp(*Self::Q.start(), *Self::Q.end());
                let span = (1.0 + width * width).sqrt();
                add(BandKind::HighPass, hz * (span - width))?;
                add(BandKind::LowPass, hz * (span + width))?;
            }
            BandKind::LowShelf | BandKind::LowPass => add(BandKind::LowPass, hz)?,
            BandKind::HighShelf | BandKind::HighPass => add(BandKind::HighPass, hz)?,
            // Both sides of a tilt are affected; its audition region is the full spectrum.
            BandKind::TiltShelf => {}
        }
        if matches!(
            self.kind,
            BandKind::HighPass | BandKind::LowPass | BandKind::LowShelf | BandKind::HighShelf
        ) {
            // Recreating through f32 Hz loses millihertz near Nyquist; steep cuts
            // make even that tiny difference audible. Keep the exact model pivot.
            settings.bands[0].frequency_millihz = self.frequency_millihz;
            if self.kind.is_cut() {
                settings.bands[0].q_milli = self.q_milli;
            }
        }
        settings.compile(rate)
    }
    pub fn frequency_hz(self) -> f32 {
        self.frequency_millihz as f32 / 1000.0
    }
    pub fn gain_db(self) -> f32 {
        self.gain_millidb as f32 / 1000.0
    }
    pub fn q(self) -> f32 {
        self.q_milli as f32 / 1000.0
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EqSettings {
    pub bands: Vec<Band>,
    pub next_band_id: u64,
}
impl Default for EqSettings {
    fn default() -> Self {
        let mut value = Self {
            bands: Vec::new(),
            next_band_id: 1,
        };
        value.add_band(BandKind::HighPass, 40.0, 48000).unwrap();
        value.add_band(BandKind::LowPass, 250.0, 48000).unwrap();
        value
    }
}
impl EqSettings {
    pub fn resolved(&self, rate: u32) -> Result<Self, String> {
        let (_, max) = frequency_bounds(rate)?;
        if self.bands.len() > MAX_BANDS {
            return Err("An EQ supports at most 16 bands".into());
        }
        let mut result = self.clone();
        for (index, band) in result.bands.iter_mut().enumerate() {
            if band.id.0 == 0 || self.bands[..index].iter().any(|b| b.id == band.id) {
                return Err("EQ band IDs must be unique and nonzero".into());
            }
            band.frequency_millihz = band
                .frequency_millihz
                .clamp(1000, (f64::from(max) * 1000.0).round() as u64);
            band.gain_millidb = band
                .gain_millidb
                .clamp(*Band::GAIN_MILLIDB.start(), *Band::GAIN_MILLIDB.end());
            band.q_milli = band
                .q_milli
                .clamp(*Band::Q_MILLI.start(), *Band::Q_MILLI.end());
        }
        let highest = self.bands.iter().map(|b| b.id.0).max().unwrap_or(0);
        result.next_band_id = result
            .next_band_id
            .max(highest.checked_add(1).ok_or("EQ band IDs exhausted")?);
        Ok(result)
    }
    pub fn add_band(
        &mut self,
        kind: BandKind,
        frequency_hz: f32,
        rate: u32,
    ) -> Result<BandId, String> {
        let (min, max) = frequency_bounds(rate)?;
        if !frequency_hz.is_finite() {
            return Err("Band frequency must be finite".into());
        }
        if self.bands.len() >= MAX_BANDS {
            return Err("An EQ supports at most 16 bands".into());
        }
        let id = BandId(
            self.next_band_id.max(
                self.bands
                    .iter()
                    .map(|b| b.id.0)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1),
            ),
        );
        let next = id.0.checked_add(1).ok_or("EQ band IDs exhausted")?;
        self.bands.push(Band {
            id,
            kind,
            enabled: true,
            frequency_millihz: (f64::from(frequency_hz.clamp(min, max)) * 1000.0).round() as u64,
            gain_millidb: 0,
            q_milli: kind.default_q_milli(),
            rolloff: Rolloff::Db24,
        });
        self.next_band_id = next;
        Ok(id)
    }
    pub fn remove_band(&mut self, id: BandId) -> bool {
        let before = self.bands.len();
        self.bands.retain(|b| b.id != id);
        self.bands.len() != before
    }
    pub fn compile(&self, rate: u32) -> Result<super::dsp::CompiledEq, String> {
        super::dsp::CompiledEq::compile(&self.resolved(rate)?, rate)
    }
}
