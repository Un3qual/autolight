use super::{Aggregation, Band, Config, FEATURE_COUNT, Method, Novelty, Profile, check_cancel};
use crate::{beat_grid::BeatGrid, signal_curve::SignalCurve};
use std::{
    borrow::Cow,
    sync::{Arc, atomic::AtomicBool},
};
impl Profile {
    /// Relative band power, averaged before division so quiet frames do not carry
    /// as much weight as loud frames. Independent channel powers avoid phase cancellation.
    pub fn balance(
        &self,
        config: crate::signal_descriptors::BalanceConfig,
        cancel: &AtomicBool,
    ) -> Result<SignalCurve, String> {
        let config = config.validate()?;
        check_cancel(cancel)?;
        let integrals = Integrals::new(
            &self.data.band_powers,
            self.data.step_seconds,
            self.data.duration,
        );
        let mut values = Vec::with_capacity(self.data.band_powers.len());
        for i in 0..self.data.band_powers.len() {
            if i % 256 == 0 {
                check_cancel(cancel)?;
            }
            let center = i as f64 * self.data.step_seconds + self.bin_duration(i) / 2.0;
            let half = f64::from(config.smoothing_seconds) / 2.0;
            let powers = integrals.mean(
                (center - half).max(0.0),
                (center + half).min(self.data.duration),
            );
            let total: f64 = powers.iter().sum();
            values.push(if total <= 1e-8 {
                0.0
            } else {
                (powers[config.band.index()] / total).clamp(0.0, 1.0) as f32
            });
        }
        check_cancel(cancel)?;
        SignalCurve::new(values, self.data.step_seconds, self.data.duration)
    }
    /// Returns cached mean-square amplitudes averaged across channels.
    pub fn powers(&self) -> &[f64] {
        &self.data.powers
    }
    pub fn derive(
        &self,
        config: Config,
        grid: Option<BeatGrid>,
        cancel: &AtomicBool,
    ) -> Result<SignalCurve, String> {
        check_cancel(cancel)?;
        let config = config.validate()?;
        let (period, phase) = match config.aggregation {
            Aggregation::Time => {
                let period = f64::from(config.aggregation_seconds);
                // The 50 ms UI value is f32; match the exact source hop to avoid a one-bin lag.
                (
                    if (period - self.data.step_seconds).abs() < 1e-7 {
                        self.data.step_seconds
                    } else {
                        period
                    },
                    0.0,
                )
            }
            Aggregation::Beat | Aggregation::Bar => {
                let grid = grid.ok_or("Enable a usable beat grid for beat or bar aggregation.")?;
                BeatGrid::new(grid.bpm, grid.first_beat, self.data.duration)
                    .map_err(|_| "Enable a usable beat grid for beat or bar aggregation.")?;
                (
                    60.0 / grid.bpm
                        * if config.aggregation == Aggregation::Bar {
                            BeatGrid::BEATS_PER_BAR as f64
                        } else {
                            1.0
                        },
                    grid.first_beat,
                )
            }
        };
        let novelty;
        let values: Cow<'_, [f64]> = match config.method {
            Method::Rms => Cow::Borrowed(&self.data.powers),
            Method::MomentaryLufs => self
                .data
                .momentary_lufs
                .iter()
                .map(|v| 10.0_f64.powf((f64::from(*v) + 0.691) / 10.0))
                .collect::<Vec<_>>()
                .into(),
            Method::Multiband => self
                .data
                .band_powers
                .iter()
                .map(|powers| match config.band {
                    Band::Low => powers[0],
                    Band::Mid => powers[1],
                    Band::High => powers[2],
                    Band::Weighted => powers
                        .iter()
                        .zip(config.band_weights)
                        .map(|(p, w)| p * f64::from(w))
                        .sum(),
                })
                .collect::<Vec<_>>()
                .into(),
            Method::Envelope => {
                let mut envelope = self.data.powers.first().copied().unwrap_or(0.0).sqrt();
                let mut values = Vec::with_capacity(self.data.powers.len());
                for (i, power) in self.data.powers.iter().enumerate() {
                    if i % 256 == 0 {
                        check_cancel(cancel)?;
                    }
                    let amplitude = power.sqrt();
                    let time = if amplitude > envelope {
                        config.attack_seconds
                    } else {
                        config.release_seconds
                    };
                    let width = self.bin_duration(i);
                    let coefficient = (-width / f64::from(time)).exp();
                    envelope = amplitude + coefficient * (envelope - amplitude);
                    values.push(envelope * envelope);
                }
                values.into()
            }
            Method::RhythmicActivity => {
                let floor = self.rhythmic_floor(cancel)?;
                self.data
                    .positive_flux
                    .iter()
                    .map(|v| (f64::from(*v) - floor).max(0.0))
                    .collect::<Vec<_>>()
                    .into()
            }
            Method::StructuralNovelty => {
                novelty = self.novelty(config.novelty_seconds, cancel)?;
                Cow::Borrowed(&novelty)
            }
        };
        check_cancel(cancel)?;
        let integrals = Integrals::new(
            values.as_chunks::<1>().0,
            self.data.step_seconds,
            self.data.duration,
        );
        let mut aggregated = Vec::with_capacity(values.len());
        for i in 0..values.len() {
            if i % 256 == 0 {
                check_cancel(cancel)?;
            }
            let time = i as f64 * self.data.step_seconds;
            let index = ((time - phase) / period + 1e-9).floor();
            let left = (phase + index * period).max(0.0);
            let right = (phase + (index + 1.0) * period).min(self.data.duration);
            aggregated.push(integrals.mean(left, right));
        }
        let integrals = Integrals::new(&aggregated, self.data.step_seconds, self.data.duration);
        let mut display = Vec::with_capacity(values.len());
        for i in 0..values.len() {
            if i % 256 == 0 {
                check_cancel(cancel)?;
            }
            let center = i as f64 * self.data.step_seconds + self.bin_duration(i) / 2.0;
            let half = f64::from(config.smoothing_seconds) / 2.0;
            let [value] = integrals.mean(
                (center - half).max(0.0),
                (center + half).min(self.data.duration),
            );
            let scaled = match config.method {
                Method::RhythmicActivity => value / (value + 0.1),
                Method::StructuralNovelty => value / (value + 0.15),
                Method::MomentaryLufs => (10.0 * value.max(1e-12).log10() - 0.691 + 60.0) / 60.0,
                _ => (10.0 * value.max(1e-12).log10() + 60.0) / 60.0,
            };
            display.push(scaled.clamp(0.0, 1.0) as f32);
        }
        check_cancel(cancel)?;
        SignalCurve::new(display, self.data.step_seconds, self.data.duration)
    }
    fn bin_duration(&self, i: usize) -> f64 {
        (self.data.duration - i as f64 * self.data.step_seconds).clamp(0.0, self.data.step_seconds)
    }
    pub(super) fn rhythmic_floor(&self, cancel: &AtomicBool) -> Result<f64, String> {
        check_cancel(cancel)?;
        let floor = *self.data.rhythmic_floor.get_or_init(|| {
            let mut flux = self.data.positive_flux.clone();
            let median = if flux.is_empty() {
                0.0
            } else {
                let median_index = flux.len() / 2;
                *flux.select_nth_unstable_by(median_index, f32::total_cmp).1
            };
            // Stationary fluctuations remain a baseline, rather than becoming the track maximum.
            f64::from(median) * 2.0 + 0.005
        });
        check_cancel(cancel)?;
        Ok(floor)
    }
    pub(super) fn novelty(&self, seconds: f32, cancel: &AtomicBool) -> Result<Arc<[f64]>, String> {
        check_cancel(cancel)?;
        let window = (f64::from(seconds) / self.data.step_seconds)
            .round()
            .max(1.0) as usize;
        let mut cached = self
            .novelty
            .lock()
            .map_err(|_| "Energy preparation unavailable.")?;
        check_cancel(cancel)?;
        if let Some(prepared) = &*cached
            && prepared.window == window
        {
            return Ok(prepared.values.clone());
        }
        let mut sums = Vec::with_capacity(self.data.features.len() + 1);
        let mut sum = [0.0_f64; FEATURE_COUNT];
        sums.push(sum);
        for (i, frame) in self.data.features.iter().enumerate() {
            if i % 256 == 0 {
                check_cancel(cancel)?;
            }
            let duration = self.bin_duration(i);
            for (s, value) in sum.iter_mut().zip(frame) {
                *s += f64::from(*value) * duration;
            }
            sums.push(sum);
        }
        let mut result = vec![0.0; self.data.features.len()];
        // Difference of feature means on both sides: a local contrast heuristic, not Foote's SSM kernel.
        for (i, value) in result
            .iter_mut()
            .enumerate()
            .take(self.data.features.len().saturating_sub(window) + 1)
            .skip(window)
        {
            if i % 256 == 0 {
                check_cancel(cancel)?;
            }
            let before_duration = window as f64 * self.data.step_seconds;
            let after_duration = ((i + window) as f64 * self.data.step_seconds)
                .min(self.data.duration)
                - i as f64 * self.data.step_seconds;
            let squared: f64 = (0..FEATURE_COUNT)
                .map(|band| {
                    let before = (sums[i][band] - sums[i - window][band]) / before_duration;
                    let after = (sums[i + window][band] - sums[i][band]) / after_duration;
                    (after - before).powi(2)
                })
                .sum();
            *value = ((squared / FEATURE_COUNT as f64).sqrt() - 0.04).max(0.0);
        }
        check_cancel(cancel)?;
        let values: Arc<[f64]> = result.into();
        *cached = Some(Novelty {
            window,
            values: values.clone(),
        });
        Ok(values)
    }
}

/// Integrate piecewise-constant physical values with the actual final bin duration.
struct Integrals<'a, const N: usize> {
    values: &'a [[f64; N]],
    sums: Vec<[f64; N]>,
    step: f64,
    duration: f64,
}
impl<'a, const N: usize> Integrals<'a, N> {
    fn new(values: &'a [[f64; N]], step: f64, duration: f64) -> Self {
        let mut sums = Vec::with_capacity(values.len() + 1);
        let mut sum = [0.0; N];
        sums.push(sum);
        for (i, row) in values.iter().enumerate() {
            let width = (duration - i as f64 * step).clamp(0.0, step);
            for (channel, value) in sum.iter_mut().zip(row) {
                *channel += value * width;
            }
            sums.push(sum);
        }
        Self {
            values,
            sums,
            step,
            duration,
        }
    }
    fn at(&self, time: f64) -> [f64; N] {
        let time = time.clamp(0.0, self.duration);
        let i = (time / self.step).floor() as usize;
        if i >= self.values.len() {
            return self.sums[self.values.len()];
        }
        let width = time - i as f64 * self.step;
        std::array::from_fn(|channel| self.sums[i][channel] + self.values[i][channel] * width)
    }
    fn mean(&self, left: f64, right: f64) -> [f64; N] {
        if right <= left {
            [0.0; N]
        } else {
            let end = self.at(right);
            let start = self.at(left);
            std::array::from_fn(|channel| {
                ((end[channel] - start[channel]) / (right - left)).max(0.0)
            })
        }
    }
}
