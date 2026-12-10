use super::*;
use std::{cell::Cell, io::Cursor};

fn stereo_reader() -> autolight_audio::pcm::PcmReader<Cursor<Vec<u8>>> {
    let mut bytes = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(
        &mut bytes,
        hound::WavSpec {
            channels: 2,
            sample_rate: 8000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    for _ in 0..1841 {
        writer.write_sample(0.25_f32).unwrap();
        writer.write_sample(-0.5_f32).unwrap();
    }
    writer.finalize().unwrap();
    bytes.set_position(0);
    autolight_audio::pcm::PcmReader::new(bytes).unwrap()
}

#[test]
fn pcm_chunks_keep_the_stereo_tail_and_stop_before_reading_after_callback_failure() {
    let progress = JobProgress::default();
    let mut reader = stereo_reader();
    let mut samples = Vec::new();
    read_chunks(
        &mut reader,
        1841,
        &progress,
        || Ok(()),
        |chunk| {
            samples.extend_from_slice(chunk);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(samples.len(), 3682);
    assert!(samples.chunks_exact(2).all(|frame| frame == [0.25, -0.5]));
    assert_eq!(progress.percent(), Some(100.0));

    for cancel in [false, true] {
        let mut reader = stereo_reader();
        let progress = JobProgress::default();
        let stop = Cell::new(false);
        let result = read_chunks(
            &mut reader,
            1841,
            &progress,
            || {
                if stop.get() {
                    Err("cancelled before next read".into())
                } else {
                    Ok(())
                }
            },
            |chunk| {
                assert_eq!(chunk.len(), 1600);
                stop.set(true);
                if cancel {
                    Ok(())
                } else {
                    Err("consumer stopped".into())
                }
            },
        );
        assert_eq!(
            result.unwrap_err(),
            if cancel {
                "cancelled before next read"
            } else {
                "consumer stopped"
            }
        );
        assert_eq!(reader.next().unwrap().unwrap(), 0.25);
        assert_eq!(reader.count(), 2081);
    }
}
