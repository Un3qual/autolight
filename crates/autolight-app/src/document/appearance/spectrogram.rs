use autolight_audio::spectrogram::{Channel, ComputeSettings, FFT_SIZES};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FrequencyScale {
    #[default]
    Logarithmic,
    Linear,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Palette {
    #[default]
    Inferno,
    Viridis,
    Grayscale,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DisplaySettings {
    pub scale: FrequencyScale,
    pub min_millihz: u64,
    pub max_millihz: u64,
    pub gain_db: i16,
    pub range_db: u16,
    pub palette: Palette,
}
impl DisplaySettings {
    pub const GAIN_DB: std::ops::RangeInclusive<i16> = -30..=30;
    pub const RANGE_DB: std::ops::RangeInclusive<u16> = 40..=120;
}
impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            scale: FrequencyScale::Logarithmic,
            min_millihz: 20_000,
            max_millihz: 20_000_000,
            gain_db: 0,
            range_db: 80,
            palette: Palette::Inferno,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Settings {
    pub compute: ComputeSettings,
    pub display: DisplaySettings,
}
impl Settings {
    pub fn resolved(mut self, rate: u32, channels: u16) -> Self {
        if !FFT_SIZES.contains(&self.compute.fft_size) {
            self.compute.fft_size = 2048;
        }
        if channels != 2 {
            self.compute.channel = Channel::Combined;
        }
        let nyquist = u64::from(rate) * 500;
        let d = &mut self.display;
        let minimum = if d.scale == FrequencyScale::Logarithmic {
            1000
        } else {
            0
        };
        d.max_millihz = d.max_millihz.clamp(minimum + 1, nyquist);
        d.min_millihz = d.min_millihz.clamp(minimum, d.max_millihz - 1);
        d.gain_db = d.gain_db.clamp(
            *DisplaySettings::GAIN_DB.start(),
            *DisplaySettings::GAIN_DB.end(),
        );
        d.range_db = d.range_db.clamp(
            *DisplaySettings::RANGE_DB.start(),
            *DisplaySettings::RANGE_DB.end(),
        );
        self
    }
}

#[cfg(test)]
#[path = "../../tests/document/appearance/spectrogram.rs"]
mod tests;
