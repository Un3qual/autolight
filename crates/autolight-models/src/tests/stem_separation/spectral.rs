use super::*;

#[test]
fn rectangular_and_hann_transforms_reconstruct_stereo_with_a_partial_tail() {
    for model in [Model::ScnetSmall, Model::ScnetLarge, Model::BsRoformer] {
        let mut transform = Transform::new(model);
        let length = model.chunk();
        let mut audio = vec![0.0; length * 2];
        for channel in 0..2 {
            for frame in 0..length - 333 {
                audio[channel * length + frame] =
                    ((frame as f32 * 0.037).sin() + channel as f32 * 0.25) * 0.5;
            }
            audio[channel * length] = 0.75;
            audio[channel * length + length - 334] = -0.75;
        }
        let mut spectrum = vec![0.0; transform.spectrum_len()];
        let (mean, std) = transform.encode_into(&audio, &mut spectrum).unwrap();
        if matches!(model, Model::ScnetSmall | Model::ScnetLarge) {
            // Isolate reconstruction from SCNet's deliberate normalization epsilon.
            for value in &mut spectrum {
                *value = *value * (std + 1e-5) + mean;
            }
        }
        let predicted = spectrum.repeat(model.stems().len());
        let mut stems = Vec::new();
        transform
            .decode_into(&predicted, 0.0, 1.0, &[], &mut stems)
            .unwrap();
        for stem in stems {
            for channel in 0..2 {
                for frame in 0..length {
                    assert!(
                        (stem[frame * 2 + channel] - audio[channel * length + frame]).abs() < 2e-5,
                        "{model:?}: channel {channel}, frame {frame}"
                    );
                }
            }
        }
    }
}

#[test]
fn htdemucs_zero_spectrum_padding_retains_edge_window_energy() {
    let mut transform = Transform::new(Model::HtDemucs);
    let length = Model::HtDemucs.chunk();
    let mut spectra = vec![0.0; transform.spectrum_len() * 4];
    for stem in 0..4 {
        for channel in 0..2 {
            for frame in 0..transform.frames {
                // A DC coefficient of sqrt(4096) decodes to a unit-valued window.
                spectra[stem * transform.spectrum_len() + transform.index(channel, 0, 0, frame)] =
                    64.0;
            }
        }
    }
    let mut stems = Vec::new();
    transform
        .decode_into(&spectra, 0.0, 1.0, &vec![0.0; length * 2 * 4], &mut stems)
        .unwrap();
    for stem in stems {
        for channel in 0..2 {
            // At sample zero only two nonzero spectra contribute: window sum 1,
            // but all four (including the padded spectra) supply weight sum 1.5.
            assert!((stem[channel] - 2.0 / 3.0).abs() < 1e-6);
            // The last sample uses retained windows at indices 3499 and 2475;
            // positive padded frames add indices 1451 and 427 to the denominator.
            // Their squared-window sum is 1.5, giving this analytic edge value.
            assert!((stem[(length - 1) * 2 + channel] - 0.7279583).abs() < 1e-6);
            // Interior windows supply numerator 2 and squared-window sum 1.5.
            assert!((stem[100 * 1024 * 2 + channel] - 4.0 / 3.0).abs() < 1e-6);
        }
    }
}

#[test]
fn transform_silence_and_recovery_do_not_retain_prior_chunks() {
    for model in Model::ALL {
        let mut transform = Transform::new(model);
        let length = model.chunk();
        let alternating: Vec<_> = (0..length * 2)
            .map(|sample| if sample % 2 == 0 { 1.0 } else { -1.0 })
            .collect();
        let mut spectrum = vec![0.0; transform.spectrum_len()];
        transform.encode_into(&alternating, &mut spectrum).unwrap();
        let silent = vec![0.0; length * 2];
        let spectra = vec![0.0; transform.spectrum_len() * 4];
        let time = if model == Model::HtDemucs {
            vec![0.0; length * 2 * 4]
        } else {
            Vec::new()
        };
        let mut stems = vec![vec![7.0; length * 2]; 4];
        assert!(
            transform
                .decode_into(&spectra[..1], 0.0, 1.0, &time, &mut stems)
                .is_err()
        );
        transform
            .decode_into(&spectra, 0.0, 1.0, &time, &mut stems)
            .unwrap();
        assert!(stems.iter().flatten().all(|sample| *sample == 0.0));
        assert!(transform.encode_into(&silent[..1], &mut spectrum).is_err());
        assert!(transform.encode_into(&silent, &mut [0.0]).is_err());
        let (mean, std) = transform.encode_into(&silent, &mut spectrum).unwrap();
        assert!(spectrum.iter().all(|value| *value == 0.0));
        assert_eq!(mean, 0.0);
        assert_eq!(
            std,
            if matches!(model, Model::ScnetSmall | Model::ScnetLarge) {
                0.0
            } else {
                1.0
            }
        );
    }
}
