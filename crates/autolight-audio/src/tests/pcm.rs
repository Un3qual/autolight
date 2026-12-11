use super::*;
use std::io::Cursor;

fn wav(channels: u16, samples: &[f32]) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(
        &mut bytes,
        hound::WavSpec {
            channels,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    for &v in samples {
        writer.write_sample(v).unwrap();
    }
    writer.finalize().unwrap();
    bytes.into_inner()
}
#[test]
fn checked_domain_uses_the_whole_payload_even_after_a_seek() {
    let mut pcm = PcmReader::new(Cursor::new(wav(2, &[0.0; 6]))).unwrap();
    pcm.seek(3).unwrap();
    assert!(pcm.matches_domain(48000, 2, 3));
    assert!(!pcm.matches_domain(44100, 2, 3));
    assert!(!pcm.matches_domain(48000, 1, 6));
    assert!(!pcm.matches_domain(48000, 2, 2));
    assert!(!pcm.matches_domain(48000, 2, u64::MAX));
}
#[test]
fn typed_reader_preserves_float_bits() {
    let samples = [
        0.0_f32,
        -0.0,
        -1.25,
        1.5,
        f32::from_bits(1),
        f32::MIN_POSITIVE,
    ];
    let reader = PcmReader::new(Cursor::new(wav(2, &samples))).unwrap();
    assert_eq!(
        reader.map(|v| v.unwrap().to_bits()).collect::<Vec<_>>(),
        samples.map(f32::to_bits)
    );
}

#[test]
fn typed_reader_rejects_padded_float_storage() {
    let mut bytes = wav(2, &[0.25; 4]);
    // Keep 32 valid bits but claim eight bytes per stored sample.
    bytes[28..32].copy_from_slice(&(48000_u32 * 2 * 8).to_le_bytes());
    bytes[32..34].copy_from_slice(&16_u16.to_le_bytes());
    let mut control = hound::WavReader::new(Cursor::new(bytes.clone())).unwrap();
    assert!(control.samples::<f32>().next().unwrap().is_err());
    assert!(PcmReader::new(Cursor::new(bytes)).is_err());
}

#[test]
fn typed_reader_seeks_from_real_payload_start_and_stops_at_declared_end() {
    for channels in [1, 2] {
        let samples: Vec<_> = (0..8193 * channels)
            .map(|i| (i as f32 - 123.0) * 0.001)
            .collect();
        let mut bytes = wav(channels, &samples);
        // Unknown chunk before fmt: the payload has no fixed header offset.
        bytes.splice(12..12, *b"JUNK\x02\0\0\0x\0");
        let riff = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&riff.to_le_bytes());
        bytes.extend_from_slice(&99.0_f32.to_le_bytes()); // bytes after declared audio are not samples
        assert!(hound::WavReader::new(Cursor::new(bytes.clone())).is_ok());
        let mut reader = PcmReader::new(Cursor::new(bytes)).unwrap();
        assert_eq!(reader.sample_count(), samples.len() as u64);
        assert_eq!(reader.duration(), 8193);
        for frame in [8192, 0, 4097, 1] {
            reader.seek(frame).unwrap();
            for channel in 0..channels {
                assert_eq!(
                    reader.next().unwrap().unwrap().to_bits(),
                    samples[frame as usize * channels as usize + channel as usize].to_bits()
                );
            }
        }
        reader.seek(8193).unwrap();
        assert!(reader.next().is_none());
        assert!(reader.seek(8194).is_err());
        reader.seek(0).unwrap();
        let actual = reader.map(|v| v.unwrap().to_bits()).collect::<Vec<_>>();
        assert_eq!(
            actual,
            samples.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
    }
}

#[test]
fn typed_reader_rejects_invalid_data_and_stays_stopped_after_error() {
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut reader = PcmReader::new(Cursor::new(wav(1, &[0.5, value, 0.25]))).unwrap();
        assert_eq!(reader.next().unwrap().unwrap(), 0.5);
        assert!(reader.next().unwrap().is_err());
        assert!(reader.next().is_none());
    }
    let mut bytes = wav(2, &[0.25; 8]);
    bytes.truncate(bytes.len() - 5);
    let mut reader = PcmReader::new(Cursor::new(bytes)).unwrap();
    assert!(read_samples(&mut reader, 8, |_| {}).is_err());
    assert!(reader.next().is_none());
    reader.seek(0).unwrap();
    assert_eq!(reader.next().unwrap().unwrap(), 0.25);
    for (rate, channels, bits, sample_format) in [
        (48000, 1, 16, hound::SampleFormat::Int),
        (7999, 1, 32, hound::SampleFormat::Float),
        (384001, 1, 32, hound::SampleFormat::Float),
        (48000, 3, 32, hound::SampleFormat::Float),
    ] {
        let mut bytes = Cursor::new(Vec::new());
        let writer = hound::WavWriter::new(
            &mut bytes,
            hound::WavSpec {
                channels,
                sample_rate: rate,
                bits_per_sample: bits,
                sample_format,
            },
        )
        .unwrap();
        writer.finalize().unwrap();
        bytes.set_position(0);
        assert!(PcmReader::new(bytes).is_err());
    }
}

#[test]
fn typed_reader_handles_short_and_interrupted_reads_after_header_validation() {
    use std::{
        io,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
    };
    struct Short {
        bytes: Cursor<Vec<u8>>,
        interrupt: Arc<AtomicBool>,
    }
    impl Read for Short {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            if self.interrupt.swap(false, Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let n = output.len().min(1);
            self.bytes.read(&mut output[..n])
        }
    }
    impl Seek for Short {
        fn seek(&mut self, position: io::SeekFrom) -> io::Result<u64> {
            self.bytes.seek(position)
        }
    }
    let interrupt = Arc::new(AtomicBool::new(false));
    let mut reader = PcmReader::new(Short {
        bytes: Cursor::new(wav(2, &[0.25, -0.5, 1.25, -1.5])),
        interrupt: interrupt.clone(),
    })
    .unwrap();
    interrupt.store(true, Ordering::Relaxed);
    let mut actual = Vec::new();
    read_samples(&mut reader, 4, |v| actual.push(v)).unwrap();
    assert_eq!(actual, [0.25, -0.5, 1.25, -1.5]);
    assert!(read_samples(&mut reader, 1, |_| {}).is_err());
}

#[test]
fn typed_reader_does_not_allocate_during_cached_reads_or_seeks() {
    let (_directory, source) = crate::test_support::pcm_fixture(2, 32769);
    let mut reader = source.open_pcm().unwrap();
    let mut sum = 0.0_f64;
    let operations = crate::allocation_counter::measure(|| {
        for frame in [0, 8193, 16384, 1] {
            reader.seek(frame).unwrap();
            read_samples(&mut reader, 8192, |v| sum += f64::from(v)).unwrap();
        }
    });
    assert_eq!(operations, 0);
    assert!(sum.is_finite());
    source.validate_audio(reader.get_ref().get_ref()).unwrap();
}
