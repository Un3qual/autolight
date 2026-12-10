//! Centered, phase-preserving HPSS with a bounded spectrogram ring.
use super::{Component, Settings};
use realfft::{RealFftPlanner, num_complex::Complex};
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicBool, Ordering},
};

pub const FFT: usize = 2048;
pub const HOP: usize = 512;
const BINS: usize = FFT / 2 + 1;
pub struct Stats {
    pub working_bytes: usize,
}
struct Spectrum {
    channels: Vec<Complex<f64>>,
    magnitude: Vec<f64>,
}

fn reflect(index: i64, length: usize) -> usize {
    #[cfg(test)]
    crate::hpss_dsp_tests::REFLECTIONS.with(|n| n.set(n.get() + 1));
    let period = 2 * length as i64;
    let index = index.rem_euclid(period) as usize;
    if index >= length {
        2 * length - 1 - index
    } else {
        index
    }
}
fn median(values: &mut [f64]) -> f64 {
    let middle = values.len() / 2;
    *values.select_nth_unstable_by(middle, f64::total_cmp).1
}
pub fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Separation cancelled.".into())
    } else {
        Ok(())
    }
}
fn fill(
    window: &mut [f64],
    offset: usize,
    samples: &mut Vec<f32>,
    frames: usize,
    channels: usize,
    read: &mut impl FnMut(&mut [f32]) -> Result<(), String>,
) -> Result<(), String> {
    samples.resize(frames * channels, 0.0);
    if !samples.is_empty() {
        read(samples)?;
    }
    for (target, &value) in window[offset..].iter_mut().zip(samples.iter()) {
        if !value.is_finite() {
            return Err("Audio contains nonfinite samples".into());
        }
        *target = f64::from(value);
    }
    Ok(())
}
fn flush(
    origin: i64,
    frames: u64,
    channels: usize,
    ola: &mut [f64],
    weights: &mut [f64],
    output: &mut Vec<f32>,
    emit: &mut impl FnMut(&[f32]) -> Result<(), String>,
) -> Result<(), String> {
    output.clear();
    for (i, &weight) in weights[..HOP].iter().enumerate() {
        let frame = origin + i as i64;
        if frame >= 0 && (frame as u64) < frames {
            for channel in 0..channels {
                let value = if weight > 0.0 {
                    (ola[i * channels + channel] / weight) as f32
                } else {
                    0.0
                };
                if !value.is_finite() {
                    return Err("Separated audio exceeds the finite sample range".into());
                }
                output.push(value);
            }
        }
    }
    if !output.is_empty() {
        emit(output)?;
    }
    ola.rotate_left(HOP * channels);
    ola[(FFT - HOP) * channels..].fill(0.0);
    weights.rotate_left(HOP);
    weights[FFT - HOP..].fill(0.0);
    Ok(())
}

/// Reads exact interleaved batches and emits completed hops; caller owns the I/O.
pub fn process(
    channels: usize,
    frames: u64,
    component: Component,
    settings: Settings,
    cancel: &AtomicBool,
    mut read: impl FnMut(&mut [f32]) -> Result<(), String>,
    mut emit: impl FnMut(&[f32]) -> Result<(), String>,
) -> Result<Stats, String> {
    check_cancel(cancel)?;
    autolight_audio::validate_channels(channels)?;
    if frames == 0 || frames > (i64::MAX as u64 / 2) {
        return Err("Audio has no valid frame domain".into());
    }
    // Centered STFT spectra include the final hop; `frames` remains the PCM frame count.
    let spectrum_count =
        usize::try_from(frames / HOP as u64 + 1).map_err(|_| "Audio is too long")?;
    let time_radius = settings.time.bins() / 2;
    let frequency_radius = settings.frequency.bins() / 2;
    let mut planner = RealFftPlanner::<f64>::new();
    let forward = planner.plan_fft_forward(FFT);
    let inverse = planner.plan_fft_inverse(FFT);
    let hann: Vec<_> = (0..FFT)
        .map(|i| {
            autolight_audio::window::WindowFunction::Hann
                .coefficient(std::f64::consts::TAU * i as f64 / FFT as f64)
        })
        .collect();
    let mut window = vec![0.0; FFT * channels];
    let mut samples = Vec::with_capacity(FFT / 2 * channels);
    let initial = frames.min((FFT / 2) as u64) as usize;
    fill(
        &mut window,
        FFT / 2 * channels,
        &mut samples,
        initial,
        channels,
        &mut read,
    )?;
    let mut consumed = initial as u64;
    let mut transform = forward.make_input_vec();
    let mut frequency_buffer = forward.make_output_vec();
    let mut fft_scratch =
        vec![Complex::default(); forward.get_scratch_len().max(inverse.get_scratch_len())];
    let mut ring: VecDeque<Spectrum> =
        VecDeque::with_capacity(settings.time.bins().min(spectrum_count));
    let mut first_spectrum_index = 0;
    let mut produced_spectra = 0;
    let mut peak_spectra = 0;
    let mut masks = vec![0.0; BINS];
    let mut selection = vec![0.0; settings.time.bins().max(settings.frequency.bins())];
    let mut ola = vec![0.0; FFT * channels];
    let mut weights = vec![0.0; FFT];
    let mut output = Vec::with_capacity(HOP * channels);
    for center_spectrum in 0..spectrum_count {
        check_cancel(cancel)?;
        let right = (center_spectrum + time_radius).min(spectrum_count - 1);
        while produced_spectra <= right {
            check_cancel(cancel)?;
            let mut spectrum = Spectrum {
                channels: vec![Complex::default(); BINS * channels],
                magnitude: vec![0.0; BINS],
            };
            for channel in 0..channels {
                for i in 0..FFT {
                    transform[i] = window[i * channels + channel] * hann[i];
                }
                forward
                    .process_with_scratch(&mut transform, &mut frequency_buffer, &mut fft_scratch)
                    .map_err(|e| format!("Separation FFT failed: {e}"))?;
                spectrum.channels[channel * BINS..(channel + 1) * BINS]
                    .copy_from_slice(&frequency_buffer);
                for (magnitude, value) in spectrum.magnitude.iter_mut().zip(&frequency_buffer) {
                    *magnitude += value.norm_sqr() / channels as f64;
                }
            }
            for value in &mut spectrum.magnitude {
                *value = value.sqrt();
            }
            ring.push_back(spectrum);
            peak_spectra = peak_spectra.max(ring.len());
            produced_spectra += 1;
            if produced_spectra < spectrum_count {
                window.rotate_left(HOP * channels);
                window[(FFT - HOP) * channels..].fill(0.0);
                let count = (frames - consumed).min(HOP as u64) as usize;
                fill(
                    &mut window,
                    (FFT - HOP) * channels,
                    &mut samples,
                    count,
                    channels,
                    &mut read,
                )?;
                consumed += count as u64;
            }
        }
        let current = &ring[center_spectrum - first_spectrum_index];
        for (bin, mask) in masks.iter_mut().enumerate() {
            for (j, value) in selection[..settings.time.bins()].iter_mut().enumerate() {
                let index = reflect(
                    center_spectrum as i64 + j as i64 - time_radius as i64,
                    spectrum_count,
                );
                *value = ring[index - first_spectrum_index].magnitude[bin];
            }
            let harmonic = median(&mut selection[..settings.time.bins()]);
            let frequency_selection = &mut selection[..settings.frequency.bins()];
            if bin >= frequency_radius && bin + frequency_radius < BINS {
                frequency_selection.copy_from_slice(
                    &current.magnitude[bin - frequency_radius..=bin + frequency_radius],
                );
            } else {
                for (j, value) in frequency_selection.iter_mut().enumerate() {
                    *value = current.magnitude
                        [reflect(bin as i64 + j as i64 - frequency_radius as i64, BINS)];
                }
            }
            let percussive = median(&mut selection[..settings.frequency.bins()]);
            let maximum = harmonic.max(percussive);
            let harmonic_mask = if maximum == 0.0 {
                0.5
            } else {
                let h = (harmonic / maximum).powi(2);
                let p = (percussive / maximum).powi(2);
                h / (h + p)
            };
            *mask = if component == Component::Harmonic {
                harmonic_mask
            } else {
                1.0 - harmonic_mask
            };
        }
        for channel in 0..channels {
            for bin in 0..BINS {
                frequency_buffer[bin] = current.channels[channel * BINS + bin] * masks[bin];
            }
            inverse
                .process_with_scratch(&mut frequency_buffer, &mut transform, &mut fft_scratch)
                .map_err(|e| format!("Separation inverse FFT failed: {e}"))?;
            for i in 0..FFT {
                ola[i * channels + channel] += transform[i] * hann[i] / FFT as f64;
            }
        }
        for (weight, &value) in weights.iter_mut().zip(&hann) {
            *weight += value * value;
        }
        flush(
            center_spectrum as i64 * HOP as i64 - FFT as i64 / 2,
            frames,
            channels,
            &mut ola,
            &mut weights,
            &mut output,
            &mut emit,
        )?;
        let retain = (center_spectrum + 1).saturating_sub(time_radius);
        while first_spectrum_index < retain {
            ring.pop_front();
            first_spectrum_index += 1;
        }
    }
    let mut origin = spectrum_count as i64 * HOP as i64 - FFT as i64 / 2;
    while origin < frames as i64 {
        check_cancel(cancel)?;
        flush(
            origin,
            frames,
            channels,
            &mut ola,
            &mut weights,
            &mut output,
            &mut emit,
        )?;
        origin += HOP as i64;
    }
    check_cancel(cancel)?;
    debug_assert!(peak_spectra <= settings.time.bins());
    let working_bytes = peak_spectra
        * (BINS * channels * size_of::<Complex<f64>>() + BINS * size_of::<f64>())
        + ring.capacity() * size_of::<Spectrum>()
        + (window.capacity()
            + hann.capacity()
            + ola.capacity()
            + weights.capacity()
            + masks.capacity()
            + selection.capacity())
            * size_of::<f64>()
        + transform.capacity() * size_of::<f64>()
        + (frequency_buffer.capacity() + fft_scratch.capacity()) * size_of::<Complex<f64>>()
        + (samples.capacity() + output.capacity()) * size_of::<f32>();
    Ok(Stats { working_bytes })
}
