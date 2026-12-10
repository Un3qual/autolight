use std::ops::RangeInclusive;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Algorithm {
    #[default]
    TimbreHarmony,
    Energy,
    Spectral,
    Sonara,
}

impl Algorithm {
    pub const ALL: [Self; 4] = [
        Self::TimbreHarmony,
        Self::Energy,
        Self::Spectral,
        Self::Sonara,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::TimbreHarmony => "Timbre / harmony novelty",
            Self::Energy => "Energy changes",
            Self::Spectral => "Recurrence / spectral",
            Self::Sonara => "Sonara 0.3.6",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub algorithm: Algorithm,
    pub sensitivity: f32,
    pub minimum_seconds: f32,
    pub context_seconds: f32,
    pub groups: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            algorithm: Algorithm::default(),
            sensitivity: 50.0,
            minimum_seconds: 8.0,
            context_seconds: 8.0,
            groups: 8,
        }
    }
}

impl Settings {
    pub const GROUPS: RangeInclusive<u8> = 2..=12;
    pub const SENSITIVITY: RangeInclusive<f32> = 0.0..=100.0;
    pub const MINIMUM_SECONDS: RangeInclusive<f32> = 1.0..=120.0;
    pub const CONTEXT_SECONDS: RangeInclusive<f32> = 1.0..=30.0;

    /// Resolves algorithm defaults and inactive controls, then validates the execution values.
    /// Non-spectral group counts are canonicalized here, not written back into authored drafts.
    pub fn resolve_for_execution(self) -> Result<Self, String> {
        let settings = match self.algorithm {
            Algorithm::Sonara => Self {
                algorithm: Algorithm::Sonara,
                context_seconds: 4.0,
                ..Self::default()
            },
            Algorithm::Spectral => Self {
                sensitivity: 100.0,
                context_seconds: 8.0,
                ..self
            },
            _ => Self {
                groups: Self::default().groups,
                ..self
            },
        };
        settings.validate()
    }

    /// Checks numerical ranges without replacing the supplied values.
    /// Resolve authored drafts first to ignore inactive controls and apply native defaults.
    pub fn validate(self) -> Result<Self, String> {
        if self.algorithm == Algorithm::Spectral && !Self::GROUPS.contains(&self.groups) {
            return Err("Use 2–12 spectral groups.".into());
        }
        if !self.sensitivity.is_finite()
            || !Self::SENSITIVITY.contains(&self.sensitivity)
            || !self.minimum_seconds.is_finite()
            || !Self::MINIMUM_SECONDS.contains(&self.minimum_seconds)
            || !self.context_seconds.is_finite()
            || !Self::CONTEXT_SECONDS.contains(&self.context_seconds)
        {
            return Err(
                "Use sensitivity 0–100, minimum section length 1–120 s and context 1–30 s.".into(),
            );
        }
        Ok(self)
    }

    pub fn description(self) -> String {
        if self.algorithm == Algorithm::Sonara {
            return "Sonara 0.3.6 · Native defaults: context 4 s, spacing 8 s, at most 12 sections"
                .into();
        }
        if self.algorithm == Algorithm::Spectral {
            return format!(
                "{} · Groups {} · Minimum section {} s · Graph at most 300 nodes",
                self.algorithm.name(),
                self.groups,
                self.minimum_seconds
            );
        }
        format!(
            "{} · Sensitivity {} · Minimum section {} s · Context {} s",
            self.algorithm.name(),
            self.sensitivity,
            self.minimum_seconds,
            self.context_seconds
        )
    }
}

#[cfg(test)]
#[path = "../../tests/section_detection/settings.rs"]
mod tests;
