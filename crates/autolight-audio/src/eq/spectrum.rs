use crate::window::WindowFunction;
use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex64};
use std::{ops::RangeInclusive, sync::Arc, time::Duration};
const MAX_N: usize = 32768;
const BINS: usize = 1024;
const FLOOR_DBFS: f32 = -140.0;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resolution {
    Short,
    #[default]
    Fast,
    Balanced,
    Detailed,
    Maximum,
}
impl Resolution {
    pub fn samples(self) -> usize {
        match self {
            Self::Short => 2048,
            Self::Fast => 4096,
            Self::Balanced => 8192,
            Self::Detailed => 16384,
            Self::Maximum => 32768,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Preset {
    Responsive,
    Balanced,
    Detailed,
}
impl Preset {
    pub fn apply(self, settings: &mut Settings) {
        let (resolution, attack, release, smoothing) = match self {
            Self::Responsive => (Resolution::Short, 1, 50, 30),
            Self::Balanced => (Resolution::Fast, 5, 80, 20),
            Self::Detailed => (Resolution::Detailed, 5, 80, 10),
        };
        settings.resolution = resolution;
        settings.attack_ms = attack;
        settings.release_ms = release;
        settings.smoothing_millioctaves = smoothing;
    }
    pub fn matches(self, settings: Settings) -> bool {
        let mut candidate = settings;
        self.apply(&mut candidate);
        candidate == settings
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub range_db: u16,
    pub tilt_half_db: u16,
    pub show_pre: bool,
    pub show_post: bool,
    pub resolution: Resolution,
    pub window: WindowFunction,
    pub attack_ms: u16,
    pub release_ms: u16,
    pub smoothing_millioctaves: u16,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            range_db: 90,
            tilt_half_db: 0,
            show_pre: true,
            show_post: true,
            resolution: Resolution::Fast,
            window: WindowFunction::Hann,
            attack_ms: 5,
            release_ms: 80,
            smoothing_millioctaves: 20,
        }
    }
}
impl Settings {
    pub const ATTACK_MS: RangeInclusive<u16> = 1..=500;
    pub const RELEASE_MS: RangeInclusive<u16> = 10..=2000;
    pub const SMOOTHING_MILLIOCTAVES: RangeInclusive<u16> = 0..=250;

    pub fn resolved(mut self) -> Self {
        self.range_db = self.range_db.clamp(60, 120);
        self.tilt_half_db = self.tilt_half_db.min(9);
        self.attack_ms = self
            .attack_ms
            .clamp(*Self::ATTACK_MS.start(), *Self::ATTACK_MS.end());
        self.release_ms = self
            .release_ms
            .clamp(*Self::RELEASE_MS.start(), *Self::RELEASE_MS.end());
        self.smoothing_millioctaves = self
            .smoothing_millioctaves
            .min(*Self::SMOOTHING_MILLIOCTAVES.end());
        self
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct SpectrumReading {
    pub generation: u64,
    pub sample_rate: u32,
    pub frequencies_hz: Vec<f32>,
    pub bins_dbfs: Vec<f32>,
}
impl SpectrumReading {
    pub fn faded(&self, seconds: f32) -> Option<Arc<Self>> {
        let bins_dbfs: Vec<_> = self
            .bins_dbfs
            .iter()
            .map(|db| (db - seconds * 120.0).max(FLOOR_DBFS))
            .collect();
        if bins_dbfs.iter().all(|db| *db <= FLOOR_DBFS + 0.1) {
            None
        } else {
            Some(Arc::new(Self {
                generation: self.generation,
                sample_rate: self.sample_rate,
                frequencies_hz: self.frequencies_hz.clone(),
                bins_dbfs,
            }))
        }
    }
}
pub struct Analyzer {
    rate: u32,
    settings: Settings,
    generation: u64,
    history: Vec<[f32; 2]>,
    write: usize,
    count: usize,
    fft: Arc<dyn RealToComplex<f64>>,
    window: Vec<f32>,
    normalization: f32,
    buffer: Vec<f64>,
    spectrum: Vec<Complex64>,
    scratch: Vec<Complex64>,
    power: Vec<f64>,
    frequencies: Vec<f32>,
    ranges: Vec<(usize, usize)>,
    smoothed: Vec<f64>,
    published: Option<Arc<SpectrumReading>>,
    elapsed: Duration,
    phase: Duration,
    edit_release: Duration,
    seed: bool,
    dirty: bool,
}
impl Analyzer {
    pub fn new(rate: u32) -> Self {
        let settings = Settings::default();
        let n = settings.resolution.samples();
        let fft = RealFftPlanner::new().plan_fft_forward(n);
        let buffer = fft.make_input_vec();
        let spectrum = fft.make_output_vec();
        let scratch = fft.make_scratch_vec();
        let mut analyzer = Self {
            rate,
            settings,
            generation: 0,
            history: vec![[0.0; 2]; MAX_N],
            write: 0,
            count: 0,
            fft,
            window: Vec::new(),
            normalization: 0.0,
            buffer,
            spectrum,
            scratch,
            power: vec![0.0; n / 2 + 1],
            frequencies: Vec::new(),
            ranges: Vec::new(),
            smoothed: vec![0.0; BINS],
            published: None,
            elapsed: Duration::ZERO,
            phase: Duration::ZERO,
            edit_release: Duration::ZERO,
            seed: true,
            dirty: false,
        };
        analyzer.prepare_window();
        analyzer
    }
    fn prepare_window(&mut self) {
        let n = self.settings.resolution.samples();
        self.window = (0..n)
            .map(|i| {
                let phase = std::f64::consts::TAU * i as f64 / n as f64;
                self.settings.window.coefficient(phase) as f32
            })
            .collect();
        self.normalization = 2.0 / self.window.iter().sum::<f32>();
        let max = (self.rate.max(3) as f32 / 2.0).min(20000.0);
        let min = if max > 20.0 { 20.0 } else { 1.0 };
        self.frequencies = (0..BINS)
            .map(|i| min * (max / min).powf(i as f32 / (BINS - 1) as f32))
            .collect();
        self.ranges = (0..BINS)
            .map(|i| {
                let left = if i == 0 {
                    0.0
                } else {
                    (self.frequencies[i - 1] * self.frequencies[i]).sqrt()
                };
                let right = if i == BINS - 1 {
                    max
                } else {
                    (self.frequencies[i] * self.frequencies[i + 1]).sqrt()
                };
                let start = (left * n as f32 / self.rate.max(1) as f32).ceil() as usize;
                let end = (right * n as f32 / self.rate.max(1) as f32).floor() as usize;
                (start.min(n / 2), end.min(n / 2))
            })
            .collect();
    }
    pub fn configure(&mut self, settings: Settings) {
        let settings = settings.resolved();
        if self.settings == settings {
            return;
        }
        let resize = self.settings.resolution != settings.resolution;
        let rewindow = resize || self.settings.window != settings.window;
        self.settings = settings;
        if resize {
            let n = settings.resolution.samples();
            self.fft = RealFftPlanner::new().plan_fft_forward(n);
            self.scratch = self.fft.make_scratch_vec();
            self.buffer = self.fft.make_input_vec();
            self.spectrum = self.fft.make_output_vec();
            self.power = vec![0.0; n / 2 + 1];
        }
        if rewindow {
            self.prepare_window();
            // Window changes must not carry the old window's leakage through release smoothing.
            self.seed = true;
        }
        self.dirty = true;
    }
    pub fn reset(&mut self, generation: u64) {
        self.generation = generation;
        self.count = 0;
        self.write = 0;
        self.published = None;
        self.elapsed = Duration::ZERO;
        self.phase = Duration::ZERO;
        self.edit_release = Duration::ZERO;
        self.dirty = false;
        self.seed = true;
        self.smoothed.fill(0.0);
    }
    /// Marks a live filter edit so the output display can fall promptly during retargeting.
    /// Input spectrum and ordinary release settings remain independent.
    pub fn filter_changing(&mut self) {
        // Old filtered PCM persists for one FFT window after the transition.
        // Cover that window and a settling tail without changing normal ballistics.
        self.edit_release = Duration::from_secs_f64(
            self.settings.resolution.samples() as f64 / f64::from(self.rate.max(1)),
        ) + Duration::from_millis(80);
    }
    /// Accepts finite PCM at any f32 amplitude; non-finite samples become silence.
    /// The f64 transform and power calculation cover the full finite f32 range
    /// without clipping or amplitude rescaling.
    pub fn push_frames(&mut self, frames: &[[f32; 2]], generation: u64, contiguous: bool) {
        if generation != self.generation || !contiguous {
            self.reset(generation);
        }
        for frame in frames {
            self.history[self.write] = frame.map(|v| if v.is_finite() { v } else { 0.0 });
            self.write = (self.write + 1) % MAX_N;
            self.count = (self.count + 1).min(MAX_N);
        }
        self.dirty |= !frames.is_empty();
    }
    pub fn reading(&mut self, elapsed: Duration) -> Option<Arc<SpectrumReading>> {
        self.elapsed = self.elapsed.saturating_add(elapsed);
        self.phase = self.phase.saturating_add(elapsed);
        let n = self.settings.resolution.samples();
        let cadence = Duration::from_nanos(1_000_000_000 / 60);
        if self.count < n || !self.dirty || (!self.seed && self.phase < cadence) {
            return self.published.clone();
        }
        self.power.fill(0.0);
        for channel in 0..2 {
            for (i, value) in self.buffer.iter_mut().enumerate() {
                *value = f64::from(
                    self.history[(self.write + MAX_N - n + i) % MAX_N][channel] * self.window[i],
                );
            }
            // All private buffers are allocated together from this plan. Even
            // MAX_N * f32::MAX and its squared magnitude fit comfortably in f64.
            self.fft
                .process_with_scratch(&mut self.buffer, &mut self.spectrum, &mut self.scratch)
                .expect("RealFFT buffers match the current plan");
            for (i, power) in self.power.iter_mut().enumerate() {
                let norm = if i == 0 || i == n / 2 {
                    self.normalization / 2.0
                } else {
                    self.normalization
                };
                let real = self.spectrum[i].re;
                let imaginary = self.spectrum[i].im;
                let norm = f64::from(norm);
                *power += (real * real + imaginary * imaginary) * norm * norm / 2.0;
            }
        }
        for (i, &(start, end)) in self.ranges.iter().enumerate() {
            // Narrow log intervals often contain no FFT bin: interpolate their measured power.
            // Wider intervals retain actual peaks rather than losing them during downsampling.
            let at = (self.frequencies[i] * n as f32 / self.rate.max(1) as f32)
                .clamp(0.0, (n / 2) as f32);
            let lo = at.floor() as usize;
            let hi = (lo + 1).min(n / 2);
            let interpolated =
                self.power[lo] + (self.power[hi] - self.power[lo]) * f64::from(at - lo as f32);
            let value = if start <= end {
                self.power[start..=end]
                    .iter()
                    .copied()
                    .fold(interpolated, f64::max)
            } else {
                interpolated
            };
            let ms = if value > self.smoothed[i] {
                self.settings.attack_ms
            } else if !self.edit_release.is_zero() {
                self.settings.release_ms.min(20)
            } else {
                self.settings.release_ms
            };
            let alpha = -(-self.elapsed.as_secs_f64() / (f64::from(ms) / 1000.0)).exp_m1();
            self.smoothed[i] = if self.seed {
                value
            } else {
                self.smoothed[i] * (1.0 - alpha) + value * alpha
            };
        }
        let mut bins_dbfs: Vec<_> = self
            .smoothed
            .iter()
            .map(|p| (10.0 * p.max(1e-14).log10()).max(f64::from(FLOOR_DBFS)) as f32)
            .collect();
        let width = f32::from(self.settings.smoothing_millioctaves) / 1000.0;
        if width > 0.0 {
            let sharp = bins_dbfs.clone();
            let step =
                (self.frequencies[BINS - 1] / self.frequencies[0]).log2() / (BINS - 1) as f32;
            let radius = (width / step).ceil() as usize;
            // A weighted peak envelope rounds narrow details without changing tone calibration.
            for (i, db) in bins_dbfs.iter_mut().enumerate() {
                for (j, &nearby) in sharp
                    .iter()
                    .enumerate()
                    .take((i + radius + 1).min(BINS))
                    .skip(i.saturating_sub(radius))
                {
                    let distance = (i.abs_diff(j) as f32 * step / width).min(1.0);
                    *db = db.max(nearby - 12.0 * distance * distance);
                }
            }
        }
        self.published = Some(Arc::new(SpectrumReading {
            generation: self.generation,
            sample_rate: self.rate,
            frequencies_hz: self.frequencies.clone(),
            bins_dbfs,
        }));
        self.phase = if self.seed {
            Duration::ZERO
        } else {
            Duration::from_nanos((self.phase.as_nanos() % cadence.as_nanos()) as u64)
        };
        self.edit_release = self.edit_release.saturating_sub(self.elapsed);
        self.elapsed = Duration::ZERO;
        self.seed = false;
        self.dirty = false;
        self.published.clone()
    }
}
