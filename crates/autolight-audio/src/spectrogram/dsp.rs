use super::{Channel, FFT_SIZES, FLOOR, TILE_COLUMNS, Tile, TileKey, WindowFunction};
use crate::{job_progress::JobProgress, pcm::read_samples, source::WaveformSource};
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

struct Window {
    coefficients: Vec<f64>,
    gain: f64,
}

struct Setup {
    transform: OnceLock<Arc<dyn RealToComplex<f64>>>,
    windows: [OnceLock<Window>; 6],
}

// Only supported widths and window functions are retained. Mutable scratch stays per tile.
static SETUP: [Setup; FFT_SIZES.len()] = [const { Setup::new() }; FFT_SIZES.len()];

impl Setup {
    const fn new() -> Self {
        Self {
            transform: OnceLock::new(),
            windows: [const { OnceLock::new() }; 6],
        }
    }

    fn window(&self, function: WindowFunction, fft: usize) -> &Window {
        let index = match function {
            WindowFunction::Hann => 0,
            WindowFunction::Hamming => 1,
            WindowFunction::Blackman => 2,
            WindowFunction::Rectangular => 3,
            WindowFunction::BlackmanHarris => 4,
            WindowFunction::FlatTop => 5,
        };
        self.windows[index].get_or_init(|| {
            let coefficients: Vec<_> = (0..fft)
                .map(|i| function.coefficient(std::f64::consts::TAU * i as f64 / fft as f64))
                .collect();
            Window {
                gain: coefficients.iter().sum(),
                coefficients,
            }
        })
    }
}

/// Reuses complete finer coverage from the same source, retaining WAV domain and file checks.
/// The caller establishes source identity for the cached tiles. Incompatible or incomplete
/// coverage returns `None` so the caller can use the ordinary read path.
///
/// # Errors
/// Rejects changed/unreadable audio, mismatched PCM domains and cancellation.
pub fn pool_tiles(
    source: &WaveformSource,
    key: TileKey,
    first: &Tile,
    next: Option<&Tile>,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<Option<Tile>, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Spectrogram canceled".into());
    }
    let Some(level) = key.level.checked_sub(1) else {
        return Ok(None);
    };
    let Some(index) = key.index.checked_mul(2) else {
        return Ok(None);
    };
    let fine_key = TileKey {
        level,
        index,
        ..key
    };
    if first.key != fine_key || first.frames_per_column == 0 || first.first_frame >= source.frames {
        return Ok(None);
    }
    let needed = (source.frames - first.first_frame)
        .div_ceil(first.frames_per_column)
        .min(TILE_COLUMNS * 2) as usize;
    if first.columns + next.map_or(0, |t| t.columns) != needed {
        return Ok(None);
    }
    let reader = source.open_pcm()?;
    let pooled = first.coarsen(next, cancel)?.filter(|tile| tile.key == key);
    source.validate_audio(reader.into_inner().get_ref())?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Spectrogram canceled".into());
    }
    if pooled.is_some() {
        progress.report(1, 1);
    }
    Ok(pooled)
}

/// Reads a tile with centered FFT windows and maximum-power overview pooling.
/// Reports completed FFT window centers and observes cancellation between transforms.
///
/// # Errors
/// Rejects unsupported settings, out-of-domain coordinates, unavailable channels,
/// changed/unreadable audio, nonfinite power and canceled requests.
pub fn read_tile(
    source: &WaveformSource,
    key: TileKey,
    cancel: &AtomicBool,
    progress: &JobProgress,
) -> Result<Tile, String> {
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            Err("Spectrogram canceled".to_owned())
        } else {
            Ok(())
        }
    };
    check()?;
    let setup = FFT_SIZES
        .iter()
        .position(|&size| size == key.compute.fft_size)
        .map(|index| &SETUP[index])
        .ok_or("Invalid spectrogram FFT size")?;
    let fpc = key
        .frames_per_column()
        .filter(|&n| n > 0)
        .ok_or("Invalid spectrogram time resolution")?;
    let first = key
        .index
        .checked_mul(TILE_COLUMNS)
        .and_then(|n| n.checked_mul(fpc))
        .ok_or("Invalid spectrogram tile")?;
    if first >= source.frames {
        return Err("Spectrogram tile is beyond audio".into());
    }
    let columns = (source.frames - first).div_ceil(fpc).min(TILE_COLUMNS) as usize;
    let fft = usize::from(key.compute.fft_size);
    let bins = fft / 2 + 1;
    let channels = usize::from(source.channels);
    crate::validate_channels(channels)?;
    if source.sample_rate == 0 {
        return Err("Audio has no sample rate".into());
    }
    let channel = key.compute.channel;
    if channel != Channel::Combined && channels != 2 {
        return Err("Spectrogram channel unavailable".into());
    }
    let mut reader = source.open_pcm()?;
    let mut origin = first as i128 - (fft / 2) as i128;
    reader
        .seek(u32::try_from(origin.max(0)).map_err(|_| "Spectrogram position is too large")?)
        .map_err(|e| format!("Cannot seek spectrogram: {e}"))?;
    let Window {
        coefficients: window,
        gain,
    } = setup.window(key.compute.window, fft);
    let transform = setup
        .transform
        .get_or_init(|| RealFftPlanner::<f64>::new().plan_fft_forward(fft));
    let mut buffer = transform.make_input_vec();
    let mut spectrum = transform.make_output_vec();
    let mut scratch = transform.make_scratch_vec();
    let mut ring = vec![0.0_f32; fft * channels];
    let mut fill = |ring: &mut [f32], start: i128, frames: usize| -> Result<(), String> {
        ring.fill(0.0);
        let left = (-start).clamp(0, frames as i128) as usize;
        let available = (source.frames as i128 - start.max(0))
            .max(0)
            .min((frames - left) as i128) as usize;
        let mut offset = left * channels;
        read_samples(&mut reader, (available * channels) as u64, |sample| {
            ring[offset] = sample;
            offset += 1;
        })
    };
    fill(&mut ring, origin, fft)?;
    let hop = key.compute.hop();
    let groups = fpc / hop;
    let centers = (source.frames - first)
        .div_ceil(hop)
        .min(columns as u64 * groups);
    let mut powers = vec![FLOOR; columns * bins];
    let mut frame_power = vec![0.0_f64; bins];
    progress.report(0, centers);
    for n in 0..centers {
        check()?;
        frame_power.fill(0.0);
        let transforms = if channel == Channel::Combined {
            channels
        } else {
            1
        };
        for ch in 0..transforms {
            for i in 0..fft {
                let sample = match channel {
                    Channel::Combined => ring[i * channels + ch],
                    Channel::Left => ring[i * 2],
                    Channel::Right => ring[i * 2 + 1],
                    Channel::Mid => (ring[i * 2] + ring[i * 2 + 1]) * 0.5,
                    Channel::Side => (ring[i * 2] - ring[i * 2 + 1]) * 0.5,
                };
                buffer[i] = f64::from(sample) * window[i];
            }
            transform
                .process_with_scratch(&mut buffer, &mut spectrum, &mut scratch)
                .map_err(|e| format!("Cannot compute spectrogram FFT: {e}"))?;
            for bin in 0..bins {
                let scale = if bin == 0 || bin == fft / 2 { 1.0 } else { 2.0 };
                frame_power[bin] +=
                    spectrum[bin].norm_sqr() * (scale / *gain).powi(2) / transforms as f64;
            }
        }
        let column = (n / groups) as usize;
        for bin in 0..bins {
            let power = frame_power[bin] as f32;
            if !power.is_finite() {
                return Err("Audio exceeds the finite spectrogram range".into());
            }
            powers[column * bins + bin] = powers[column * bins + bin].max(power);
        }
        progress.report(n + 1, centers);
        if n + 1 < centers {
            let hop = hop as usize;
            ring.rotate_left(hop * channels);
            origin += hop as i128;
            fill(
                &mut ring[(fft - hop) * channels..],
                origin + (fft - hop) as i128,
                hop,
            )?;
        }
    }
    source.validate_audio(reader.into_inner().get_ref())?;
    check()?;
    Ok(Tile {
        key,
        first_frame: first,
        frames_per_column: fpc,
        columns,
        bins,
        powers,
    })
}
