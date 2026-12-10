//! Offline callback workload: `cargo bench -p autolight-audio --bench cut_throughput --locked`.
//! Reports median processing time for one second of stereo PCM, without a device.
//! Timings are diagnostic; a shared CI machine cannot enforce a playback deadline.
use autolight_audio::eq::Rolloff;
use autolight_audio::eq::dsp::Processor;
use autolight_audio::eq::settings::BandKind;
use autolight_audio::eq::settings::EqSettings;
use autolight_audio::eq::settings::MAX_BANDS;
use std::{hint::black_box, time::Instant};

fn main() {
    for rate in [48000, 96000] {
        for count in [2, MAX_BANDS] {
            for slope in [Rolloff::Db24, Rolloff::Db96, Rolloff::Brickwall] {
                let mut settings = EqSettings {
                    bands: Vec::new(),
                    next_band_id: 1,
                };
                for index in 0..count {
                    let (kind, hz) = if index % 2 == 0 {
                        (BandKind::HighPass, 40.0)
                    } else {
                        (BandKind::LowPass, 10000.0)
                    };
                    settings.add_band(kind, hz, rate).unwrap();
                    settings.bands[index].rolloff = slope;
                }
                let plan = settings.compile(rate).unwrap();
                for band in &mut settings.bands {
                    band.frequency_millihz += 5000;
                }
                let alternate = settings.compile(rate).unwrap();
                let input: Vec<_> = (0..rate)
                    .map(|frame| {
                        (0.01
                            * (std::f64::consts::TAU * 1000.0 * f64::from(frame) / f64::from(rate))
                                .sin()) as f32
                    })
                    .collect();
                for editing in [false, true] {
                    let mut times = [0; 3];
                    for elapsed in &mut times {
                        let mut processor = Processor::new(&plan, 2).unwrap();
                        let start = Instant::now();
                        let mut peak = 0.0_f32;
                        for (frame, &value) in input.iter().enumerate() {
                            if editing && frame % 256 == 0 {
                                processor.set_target(if frame % 512 == 0 {
                                    &alternate
                                } else {
                                    &plan
                                });
                            }
                            for (channel, value) in [value, -value].into_iter().enumerate() {
                                peak = peak
                                    .max(black_box(processor.process_sample(value, channel)).abs());
                            }
                        }
                        *elapsed = start.elapsed().as_micros();
                        assert!(!processor.failed() && peak < 0.1, "peak {peak}");
                    }
                    times.sort_unstable();
                    println!(
                        "{rate} Hz, {count} cuts, {slope:?}, editing={editing}: {} us / audio second",
                        times[1]
                    );
                }
            }
        }
    }
}
