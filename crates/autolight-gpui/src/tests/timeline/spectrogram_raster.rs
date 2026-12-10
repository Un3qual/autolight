use crate::{
    processing::inputs::audio::{AudioInput, SourceKey},
    timeline::spectrogram::{raster::RasterKey, *},
};
use std::sync::atomic::AtomicBool;
fn spectral(powers: Vec<f32>, bins: usize) -> SpectralTile {
    let key = SpectralKey {
        source: SourceKey {
            track: 1,
            provider: AudioInput::Original,
            generation: 1,
        },
        compute: ComputeSettings {
            fft_size: 256,
            ..Default::default()
        },
        level: 0,
        index: 0,
    };
    SpectralTile {
        key,
        data: autolight_audio::spectrogram::Tile {
            key: key.tile_key(),
            first_frame: 0,
            frames_per_column: 64,
            columns: powers.len() / bins,
            bins,
            powers,
        },
    }
}

fn render(t: &SpectralTile, display: DisplaySettings, height: u32) -> Vec<u8> {
    raster::render(
        t,
        RasterKey {
            spectral: t.key,
            display,
            height,
            scale_bits: 2.0_f32.to_bits(),
        },
        8192,
        &AtomicBool::new(false),
    )
    .unwrap()
    .image
    .as_bytes(0)
    .unwrap()
    .to_vec()
}
fn grayscale() -> DisplaySettings {
    DisplaySettings {
        scale: FrequencyScale::Linear,
        min_millihz: 0,
        max_millihz: 4_096_000,
        palette: Palette::Grayscale,
        ..Default::default()
    }
}
#[test]
fn spectrogram_raster_frequency_axes_are_linear_or_logarithmic() {
    let linear = DisplaySettings {
        scale: FrequencyScale::Linear,
        min_millihz: 0,
        max_millihz: 24_000_000,
        ..Default::default()
    };
    assert_eq!(raster::frequency_at(linear, 0.5), 12000.0);
    assert!((raster::frequency_at(DisplaySettings::default(), 0.5) - 632.455532).abs() < 0.001);
}
#[test]
fn spectrogram_raster_gain_and_range_control_actual_image_brightness() {
    let t = spectral(vec![1e-4; 129], 129);
    let d = grayscale();
    assert_eq!(&render(&t, d, 1)[..4], &[128, 128, 128, 255]);
    assert_eq!(
        &render(&t, DisplaySettings { gain_db: 20, ..d }, 1)[..4],
        &[191, 191, 191, 255]
    );
    assert_eq!(
        &render(&t, DisplaySettings { range_db: 40, ..d }, 1)[..4],
        &[0, 0, 0, 255]
    );
}
#[test]
fn spectrogram_raster_palette_bytes_are_bgra_and_clamped() {
    let t = spectral(vec![10.0; 129], 129);
    let inferno = render(&t, DisplaySettings::default(), 1);
    assert_eq!(&inferno[..4], &[164, 255, 252, 255]);
    assert_eq!(palette::color(Palette::Viridis, 1.0), [37, 231, 253, 255]);
    assert_eq!(palette::color(Palette::Grayscale, -1.0), [0, 0, 0, 255]);
}
#[test]
fn spectrogram_raster_frequencies_increase_upward_and_narrow_bins_survive_pooling() {
    let mut powers = vec![FLOOR; 258];
    powers[16] = 1.0;
    powers[129 + 96] = 1.0;
    let t = spectral(powers, 129);
    let bytes = render(&t, grayscale(), 8);
    let peak_y = |column: usize| (0..8).max_by_key(|&y| bytes[(y * 2 + column) * 4]).unwrap();
    assert!(peak_y(1) < peak_y(0));
    assert_eq!(bytes[(peak_y(0) * 2) * 4], 255);
    assert_eq!(bytes[(peak_y(1) * 2 + 1) * 4], 255);
    assert_eq!(bytes.len(), 2 * 8 * 4);
}
#[test]
fn spectrogram_raster_single_row_and_silence_are_valid() {
    let t = spectral(vec![FLOOR; 129], 129);
    assert_eq!(render(&t, grayscale(), 1), [0, 0, 0, 255]);
    assert!(
        raster::render(
            &t,
            RasterKey {
                spectral: t.key,
                display: grayscale(),
                height: 0,
                scale_bits: 1.0_f32.to_bits()
            },
            8192,
            &AtomicBool::new(false)
        )
        .is_err()
    );
}
#[test]
fn spectrogram_raster_fine_frequency_pixels_interpolate_between_bins() {
    let mut powers = vec![FLOOR; 129];
    powers[16] = 1.0;
    let t = spectral(powers, 129);
    let d = DisplaySettings {
        min_millihz: 520_000,
        max_millihz: 536_000,
        ..grayscale()
    };
    assert_eq!(render(&t, d, 1), [245, 245, 245, 255]);
}
#[test]
fn spectrogram_raster_cancellation_stops_work() {
    let t = spectral(vec![1.0; 129], 129);
    assert!(
        raster::render(
            &t,
            RasterKey {
                spectral: t.key,
                display: grayscale(),
                height: 32,
                scale_bits: 1.0_f32.to_bits()
            },
            8192,
            &AtomicBool::new(true)
        )
        .is_err()
    );
}
#[test]
fn spectrogram_raster_labels_fit_short_rows_and_resolved_low_rates() {
    let d = Settings::default().resolved(8000, 1).display;
    assert!((raster::frequency_at(d, 1.0) - 4000.0).abs() < 1e-6);
    assert!(raster::frequency_labels(d, 16.0).is_empty());
    let labels = raster::frequency_labels(DisplaySettings::default(), 120.0);
    assert!(labels.iter().all(|(y, _)| *y >= 4.0 && *y <= 108.0));
    assert!(labels.windows(2).all(|w| (w[0].0 - w[1].0).abs() >= 14.0));
}

#[test]
fn spectrogram_raster_matches_direct_dft_across_windows_and_display_modes() {
    // Independent DFT oracle catches transform packing, gain, channel-power and
    // centered/partial-tail mistakes at the actual rendered-pixel boundary.
    let samples: Vec<[f32; 2]> = (0..513)
        .map(|i| {
            let v = (std::f64::consts::TAU * 7.3 * i as f64 / 256.0).sin() as f32 * 0.4;
            [v, -v * 0.5 + if i == 512 { 0.2 } else { 0.0 }]
        })
        .collect();
    let f = autolight_audio::test_support::AudioFixture::new(8192, 2, samples.len(), |i, ch| {
        samples[i][ch]
    });
    for window in [
        WindowFunction::Hann,
        WindowFunction::Hamming,
        WindowFunction::Blackman,
        WindowFunction::Rectangular,
        WindowFunction::BlackmanHarris,
        WindowFunction::FlatTop,
    ] {
        let mut actual = spectral(Vec::new(), 129);
        actual.key.compute.window = window;
        actual.key.level = 2;
        actual.data = autolight_audio::spectrogram::read_tile(
            &f.source,
            actual.key.tile_key(),
            &AtomicBool::new(false),
            &crate::processing::job_progress::JobProgress::default(),
        )
        .unwrap();
        let weights: Vec<_> = (0..256)
            .map(|i| window.coefficient(std::f64::consts::TAU * i as f64 / 256.0))
            .collect();
        let gain: f64 = weights.iter().sum();
        let mut powers = vec![FLOOR; actual.data.powers.len()];
        for center in (0..samples.len()).step_by(64) {
            for bin in 0..129 {
                let mut power = 0.0;
                for ch in 0..2 {
                    let (mut real, mut imaginary) = (0.0, 0.0);
                    for (i, &weight) in weights.iter().enumerate() {
                        let frame = center as isize + i as isize - 128;
                        let sample = usize::try_from(frame)
                            .ok()
                            .and_then(|j| samples.get(j))
                            .map_or(0.0, |s| f64::from(s[ch]));
                        let phase = std::f64::consts::TAU * bin as f64 * i as f64 / 256.0;
                        real += sample * weight * phase.cos();
                        imaginary -= sample * weight * phase.sin();
                    }
                    let scale = if bin == 0 || bin == 128 { 1.0 } else { 2.0 };
                    power += (real * real + imaginary * imaginary) * (scale / gain).powi(2) / 2.0;
                }
                let index = (center / 256) * 129 + bin;
                powers[index] = powers[index].max(power as f32);
            }
        }
        let reference = SpectralTile {
            key: actual.key,
            data: autolight_audio::spectrogram::Tile {
                key: actual.data.key,
                first_frame: actual.data.first_frame,
                frames_per_column: actual.data.frames_per_column,
                columns: actual.data.columns,
                bins: 129,
                powers,
            },
        };
        for scale in [FrequencyScale::Linear, FrequencyScale::Logarithmic] {
            for palette in [Palette::Inferno, Palette::Viridis, Palette::Grayscale] {
                for height in [1, 64, 257] {
                    for (gain_db, range_db) in [(-30, 40), (-30, 120), (30, 40), (30, 120)] {
                        let display = DisplaySettings {
                            scale,
                            palette,
                            gain_db,
                            range_db,
                            min_millihz: if scale == FrequencyScale::Linear {
                                0
                            } else {
                                1000
                            },
                            max_millihz: 4_096_000,
                        };
                        let want = render(&reference, display, height);
                        let got = render(&actual, display, height);
                        assert_eq!(want.len(), got.len());
                        assert!(
                            want.iter().zip(&got).all(|(a, b)| a.abs_diff(*b) <= 1),
                            "{window:?}/{display:?}, height={height}"
                        );
                    }
                }
            }
        }
    }
}
