use std::ops::RangeInclusive;
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Method {
    Rms,
    MomentaryLufs,
    Multiband,
    Envelope,
    RhythmicActivity,
    StructuralNovelty,
}
impl Method {
    pub const ALL: [Self; 6] = [
        Self::Rms,
        Self::MomentaryLufs,
        Self::Multiband,
        Self::Envelope,
        Self::RhythmicActivity,
        Self::StructuralNovelty,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Rms => "RMS",
            Self::MomentaryLufs => "Momentary LUFS",
            Self::Multiband => "Multiband energy",
            Self::Envelope => "RMS attack/release envelope",
            Self::RhythmicActivity => "Rhythmic activity",
            Self::StructuralNovelty => "Local spectral contrast",
        }
    }
    pub fn scale(self) -> &'static str {
        match self {
            Self::Rms | Self::Multiband | Self::Envelope => "−60 to 0 dBFS",
            Self::MomentaryLufs => "−60 to 0 LUFS",
            Self::RhythmicActivity => "Relative positive spectral flux",
            Self::StructuralNovelty => "Relative local spectral contrast",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Band {
    Low,
    Mid,
    High,
    Weighted,
}
impl Band {
    pub const ALL: [Self; 4] = [Self::Low, Self::Mid, Self::High, Self::Weighted];
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "Low (<250 Hz)",
            Self::Mid => "Mid (250–2000 Hz)",
            Self::High => "High (>2000 Hz)",
            Self::Weighted => "Weighted bands",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Aggregation {
    Time,
    Beat,
    Bar,
}
impl Aggregation {
    pub const ALL: [Self; 3] = [Self::Time, Self::Beat, Self::Bar];
    pub fn name(self) -> &'static str {
        match self {
            Self::Time => "Time",
            Self::Beat => "Beat",
            Self::Bar => "Bar (4 beats)",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Config {
    pub method: Method,
    pub smoothing_seconds: f32,
    pub band: Band,
    /// Nonnegative multipliers for low, mid and high powers; `[1, 1, 1]` sums all bands.
    pub band_weights: [f32; 3],
    /// Time constants of the exponential RMS amplitude follower.
    pub attack_seconds: f32,
    pub release_seconds: f32,
    pub aggregation: Aggregation,
    pub aggregation_seconds: f32,
    /// Duration on each side of a local spectral contrast comparison.
    pub novelty_seconds: f32,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            method: Method::Rms,
            smoothing_seconds: 1.0,
            band: Band::Weighted,
            band_weights: [1.0; 3],
            attack_seconds: 0.05,
            release_seconds: 0.5,
            aggregation: Aggregation::Time,
            aggregation_seconds: 0.05,
            novelty_seconds: 2.0,
        }
    }
}
impl Config {
    pub const SMOOTHING_SECONDS: RangeInclusive<f32> = 0.05..=10.0;
    pub const AGGREGATION_SECONDS: RangeInclusive<f32> = 0.05..=30.0;
    pub const ATTACK_SECONDS: RangeInclusive<f32> = 0.005..=10.0;
    pub const RELEASE_SECONDS: RangeInclusive<f32> = 0.005..=30.0;
    pub const NOVELTY_SECONDS: RangeInclusive<f32> = 0.25..=15.0;
    pub const BAND_WEIGHT: RangeInclusive<f32> = 0.0..=10.0;

    /// Resolves an authored draft to active execution values, then validates it.
    /// Inactive controls use defaults so they do not change request/reuse identity.
    pub fn resolve_for_execution(self) -> Result<Self, String> {
        let mut config = Self {
            method: self.method,
            band: self.band,
            aggregation: self.aggregation,
            smoothing_seconds: self.smoothing_seconds,
            ..Default::default()
        };
        if config.aggregation == Aggregation::Time {
            config.aggregation_seconds = self.aggregation_seconds;
        }
        match config.method {
            Method::Envelope => {
                config.attack_seconds = self.attack_seconds;
                config.release_seconds = self.release_seconds;
            }
            Method::StructuralNovelty => config.novelty_seconds = self.novelty_seconds,
            Method::Multiband if config.band == Band::Weighted => {
                config.band_weights = self.band_weights;
            }
            _ => {}
        }
        config.validate()
    }

    /// Checks all numerical values without changing them, including inactive controls.
    /// Resolve authored drafts before validation; numerical entry points remain defensive.
    pub fn validate(self) -> Result<Self, String> {
        let within = |v: f32, range: RangeInclusive<f32>| v.is_finite() && range.contains(&v);
        if !within(self.smoothing_seconds, Self::SMOOTHING_SECONDS)
            || !within(self.aggregation_seconds, Self::AGGREGATION_SECONDS)
            || !within(self.attack_seconds, Self::ATTACK_SECONDS)
            || !within(self.release_seconds, Self::RELEASE_SECONDS)
            || !within(self.novelty_seconds, Self::NOVELTY_SECONDS)
            || !self
                .band_weights
                .iter()
                .all(|v| within(*v, Self::BAND_WEIGHT))
            || !self.band_weights.iter().any(|v| *v > 0.0)
        {
            return Err("Use smoothing 0.05–10 s, time bins 0.05–30 s, attack 0.005–10 s, release 0.005–30 s, contrast window 0.25–15 s and band weights 0–10 (at least one positive).".into());
        }
        Ok(self)
    }
    pub fn description(self) -> String {
        let detail = match self.method {
            Method::Multiband if self.band == Band::Weighted => format!(
                " · Bands {:.2}/{:.2}/{:.2}",
                self.band_weights[0], self.band_weights[1], self.band_weights[2]
            ),
            Method::Multiband => format!(" · {}", self.band.name()),
            Method::Envelope => format!(
                " · Attack {} s · Release {} s",
                self.attack_seconds, self.release_seconds
            ),
            Method::StructuralNovelty => format!(" · Contrast {} s per side", self.novelty_seconds),
            _ => String::new(),
        };
        let aggregation = match self.aggregation {
            Aggregation::Time => format!("Time {} s", self.aggregation_seconds),
            value => value.name().into(),
        };
        format!(
            "{} · {}{detail} · Smoothing {} s · {aggregation}",
            self.method.name(),
            self.method.scale(),
            self.smoothing_seconds
        )
    }
}

#[cfg(test)]
#[path = "../../tests/energy_detection/settings.rs"]
mod tests;
