//! Parametric EQ, rendered PCM and bounded live spectrum processing.

pub mod dsp;
#[cfg(test)]
#[path = "../tests/eq/eq_dsp.rs"]
mod dsp_tests;
#[cfg(test)]
#[path = "../tests/eq/eq_io.rs"]
mod io_tests;
pub mod render;
pub mod settings;
pub mod spectrum;
pub mod spectrum_source;
#[cfg(test)]
#[path = "../tests/eq/eq_spectrum.rs"]
mod spectrum_tests;
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Rolloff {
    Db6 = 1,
    Db12 = 2,
    Db18 = 3,
    Db24 = 4,
    Db30 = 5,
    Db36 = 6,
    Db42 = 7,
    Db48 = 8,
    Db54 = 9,
    Db60 = 10,
    Db66 = 11,
    Db72 = 12,
    Db78 = 13,
    Db84 = 14,
    Db90 = 15,
    Db96 = 16,
    /// A finite, steep minimum-phase cutoff, without block-processing latency.
    Brickwall = 96,
}
impl Rolloff {
    pub const ALL: [Self; 16] = [
        Self::Db6,
        Self::Db12,
        Self::Db18,
        Self::Db24,
        Self::Db30,
        Self::Db36,
        Self::Db42,
        Self::Db48,
        Self::Db54,
        Self::Db60,
        Self::Db66,
        Self::Db72,
        Self::Db78,
        Self::Db84,
        Self::Db90,
        Self::Db96,
    ];
    /// Brickwall occupies the next control step after 96, independent of its order.
    pub const MAX_CONTROL: f32 = 102.0;
    /// Butterworth order, including the practical 96-pole Brickwall.
    pub fn pole_count(self) -> usize {
        self as usize
    }
    pub fn db_per_octave(self) -> f32 {
        self.pole_count() as f32 * 6.0
    }
    /// A uniformly stepped control coordinate, with Brickwall immediately after 96.
    pub fn control_value(self) -> f32 {
        if self == Self::Brickwall {
            Self::MAX_CONTROL
        } else {
            self.db_per_octave()
        }
    }
    /// Snap a control coordinate to the nearest whole-pole step; NaN defaults to 24.
    pub fn from_control_value(db: f32) -> Self {
        if db.is_nan() {
            return Self::Db24;
        }
        let index = (db / 6.0).round().clamp(1.0, 17.0) as usize - 1;
        Self::ALL.get(index).copied().unwrap_or(Self::Brickwall)
    }
}
pub fn frequency_bounds(rate: u32) -> Result<(f32, f32), String> {
    let nyquist = rate as f32 / 2.0;
    if nyquist <= 1.0 {
        return Err("Sample rate has no usable frequency interval".into());
    }
    // Millihertz model endpoints must also remain strictly below Nyquist in f32.
    let mut max = (f64::from(nyquist.next_down()) * 1000.0).floor() as u64;
    while max as f32 / 1000.0 >= nyquist {
        max = max.saturating_sub(1);
    }
    let max = max as f32 / 1000.0;
    if max <= 1.0 {
        return Err("Sample rate has no usable frequency interval".into());
    }
    Ok((1.0, max))
}
