use super::*;
use std::io::Cursor;

#[test]
fn chunk_inputs_keep_overlap_padding_and_full_prediction_shapes() {
    use autolight_audio::test_support::AudioFixture;
    for frames in [8, 10] {
        let fixture = AudioFixture::new(44100, 2, frames, |f, c| (f + c * 10) as f32);
        let expected = [
            [0.0, 10.0, 1.0, 11.0, 2.0, 12.0, 3.0, 13.0],
            [3.0, 13.0, 4.0, 14.0, 5.0, 15.0, 6.0, 16.0],
            if frames == 8 {
                [6.0, 16.0, 7.0, 17.0, 0.0, 0.0, 0.0, 0.0]
            } else {
                [6.0, 16.0, 7.0, 17.0, 8.0, 18.0, 9.0, 19.0]
            },
        ];
        let mut call = 0;
        let mut lengths = Vec::new();
        process_chunks(
            &mut fixture.source.open_pcm().unwrap(),
            frames as u64,
            4,
            1,
            || Ok(()),
            |input, valid, stems| {
                assert_eq!(input, expected[call]);
                assert_eq!(valid, if frames == 8 && call == 2 { 2 } else { 4 });
                if call == 0 {
                    assert!(stems.is_empty());
                    *stems = vec![vec![1.0; 8]; 4];
                } else {
                    assert!(stems.iter().all(|stem| stem.len() == 8));
                    for stem in stems {
                        stem.fill(1.0);
                    }
                }
                call += 1;
                Ok(())
            },
            |stems| {
                assert!(stems.iter().flatten().all(|&v| v == 1.0));
                lengths.push(stems[0].len());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(call, 3);
        assert_eq!(
            lengths,
            if frames == 8 {
                vec![6, 6, 4]
            } else {
                vec![6, 6, 8]
            }
        );
    }
}

#[test]
fn overlapping_chunks_preserve_samples_and_partial_final_frames() {
    for frames in [1, 7, 8, 9, 19, 32] {
        let input: Vec<_> = (0..frames * 2).map(|i| i as f32 / 100.0).collect();
        let mut bytes = Vec::new();
        {
            let mut writer = hound::WavWriter::new(
                Cursor::new(&mut bytes),
                hound::WavSpec {
                    channels: 2,
                    sample_rate: 44100,
                    bits_per_sample: 32,
                    sample_format: hound::SampleFormat::Float,
                },
            )
            .unwrap();
            for sample in &input {
                writer.write_sample(*sample).unwrap();
            }
            writer.finalize().unwrap();
        }
        let mut reader = autolight_audio::pcm::PcmReader::new(Cursor::new(bytes)).unwrap();
        let mut outputs = vec![Vec::new(); 4];
        process_chunks(
            &mut reader,
            frames,
            8,
            2,
            || Ok(()),
            |chunk, _, stems| {
                stems.resize_with(4, || vec![0.0; chunk.len()]);
                for (stem, output) in stems.iter_mut().enumerate() {
                    for (out, value) in output.iter_mut().zip(chunk) {
                        *out = *value + stem as f32;
                    }
                }
                Ok(())
            },
            |stems| {
                for (out, block) in outputs.iter_mut().zip(stems) {
                    out.extend_from_slice(block);
                }
                Ok(())
            },
        )
        .unwrap();
        for (stem, output) in outputs.iter().enumerate() {
            assert_eq!(output.len(), input.len());
            for (actual, original) in output.iter().zip(&input) {
                assert!((actual - (original + stem as f32)).abs() < 1e-5);
            }
        }
    }
}

#[test]
fn nonfinite_predictions_and_cancellation_cannot_publish_audio() {
    let mut bytes = Vec::new();
    {
        let mut writer = hound::WavWriter::new(
            Cursor::new(&mut bytes),
            hound::WavSpec {
                channels: 2,
                sample_rate: 44100,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .unwrap();
        for _ in 0..16 {
            writer.write_sample(0.0_f32).unwrap();
        }
        writer.finalize().unwrap();
    }
    let mut reader = autolight_audio::pcm::PcmReader::new(Cursor::new(bytes.clone())).unwrap();
    assert!(
        process_chunks(
            &mut reader,
            8,
            8,
            2,
            || Ok(()),
            |_, _, stems| {
                *stems = vec![vec![f32::NAN; 16]; 4];
                Ok(())
            },
            |_| panic!("invalid prediction published")
        )
        .is_err()
    );
    let mut reader = autolight_audio::pcm::PcmReader::new(Cursor::new(bytes)).unwrap();
    assert!(
        process_chunks(
            &mut reader,
            8,
            8,
            2,
            || Err("cancelled".into()),
            |_, _, _| panic!("cancelled inference started"),
            |_| panic!("cancelled output published")
        )
        .is_err()
    );
}
