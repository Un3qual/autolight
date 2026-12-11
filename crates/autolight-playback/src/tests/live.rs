use autolight_audio::eq::{
    Rolloff,
    settings::{Band, BandId, BandKind, EqSettings},
};
use std::sync::Arc;

fn one(kind: BandKind, gain: i32, q: u32, rolloff: Rolloff) -> EqSettings {
    EqSettings {
        bands: vec![Band {
            id: BandId(1),
            kind,
            enabled: true,
            frequency_millihz: 1_000_000,
            gain_millidb: gain,
            q_milli: q,
            rolloff,
        }],
        next_band_id: 2,
    }
}

#[test]
fn eq_live_owned_plans_retire_without_callback_frees_and_recover_from_backpressure() {
    use crate::live;
    let initial = one(BandKind::LowPass, 0, 707, Rolloff::Db24)
        .compile(48000)
        .unwrap();
    let (mut sender, mut receiver) = live::channel(crate::EqSessionId(7), &initial, 2).unwrap();
    for revision in 1..=2 {
        let mut settings = one(BandKind::LowPass, 0, 707, Rolloff::Brickwall);
        settings.bands[0].frequency_millihz += revision * 1000;
        let audition = settings.bands[0].audition_plan(48000).unwrap();
        sender.offer_control_at(
            7,
            revision,
            settings.compile(48000).unwrap(),
            Some(audition),
            std::time::Instant::now(),
            Arc::default(),
        );
    }
    // The queue owns the only handles; dropping one here would be a callback free.
    assert_eq!(
        crate::allocation_counter::measure(|| {
            for _ in 0..64 {
                receiver.process(0.01, 0);
                receiver.process(-0.01, 1);
            }
        }),
        0
    );
    assert_eq!(receiver.revision(), 2);
    sender.flush();
    for revision in 3..=4 {
        sender.offer(
            7,
            revision,
            one(BandKind::HighPass, 0, 707, Rolloff::Db18)
                .compile(48000)
                .unwrap(),
        );
    }
    assert_eq!(
        crate::allocation_counter::measure(|| {
            for _ in 0..64 {
                receiver.process(0.01, 0);
                receiver.process(-0.01, 1);
            }
        }),
        0
    );
    assert_eq!(receiver.revision(), 4);
    // Fill the incoming queue while both retirement slots remain occupied.
    // Sender.flush drains them on the worker before sending the next target.
    for revision in 5..=7 {
        sender.offer(
            7,
            revision,
            one(BandKind::LowPass, 0, 707, Rolloff::Db24)
                .compile(48000)
                .unwrap(),
        );
    }
    assert_eq!(
        crate::allocation_counter::measure(|| {
            for _ in 0..64 {
                receiver.process(0.01, 0);
                receiver.process(-0.01, 1);
            }
        }),
        0
    );
    sender.flush();
    for _ in 0..128 {
        receiver.process(0.01, 0);
        receiver.process(-0.01, 1);
    }
    assert_eq!(receiver.revision(), 7);
    assert_eq!(crate::allocation_counter::measure(|| drop(receiver)), 0);
    assert!(sender.abandoned());
}

#[test]
fn eq_live_stepped_and_brickwall_extreme_edits_are_bounded_without_allocations() {
    use crate::live;
    for rate in [44100, 48000, 96000] {
        for kind in [BandKind::HighPass, BandKind::LowPass] {
            let mut settings = one(kind, 0, 707, Rolloff::Db24);
            let plans: Vec<_> = [
                Rolloff::Db6,
                Rolloff::Db18,
                Rolloff::Db48,
                Rolloff::Db96,
                Rolloff::Brickwall,
            ]
            .into_iter()
            .flat_map(|slope| [1, 1000, rate / 2 - 1].map(|hz| (slope, hz)))
            .map(|(slope, hz)| {
                settings.bands[0].rolloff = slope;
                settings.bands[0].frequency_millihz = u64::from(hz) * 1000;
                let plan = settings.compile(rate).unwrap();
                assert!((plan.response_db(f64::from(hz)) + 3.0103).abs() < 0.01);
                plan
            })
            .collect();
            let (mut sender, mut receiver) =
                live::channel(crate::EqSessionId(7), &plans[0], 2).unwrap();
            let mut peak = 0.0_f32;
            for (revision, plan) in plans.iter().cycle().take(30).enumerate() {
                sender.offer_control_at(
                    7,
                    revision as u64 + 1,
                    plan.clone(),
                    Some(plan.clone()),
                    std::time::Instant::now(),
                    Arc::default(),
                );
                let allocations = crate::allocation_counter::measure(|| {
                    for i in 0..1500 {
                        let frame = revision * 1500 + i;
                        let input = (0.01
                            * (std::f64::consts::TAU * 375.0 * frame as f64 / f64::from(rate))
                                .sin()) as f32;
                        for (ch, sample) in [input, -input].into_iter().enumerate() {
                            let post = receiver.process(sample, ch);
                            let heard = receiver.heard(post, ch);
                            assert!(heard.is_finite());
                            peak = peak.max(post.abs()).max(heard.abs());
                        }
                    }
                });
                assert_eq!(allocations, 0);
            }
            assert!(peak < 0.1, "{kind:?} {rate}: peak {peak} from 0.01 input");
        }
    }
}

#[test]
fn eq_band_audition_all_types_and_rapid_edits_stay_bounded_at_supported_rates() {
    use crate::live;
    for rate in [44100, 48000, 96000] {
        let identity = EqSettings {
            bands: vec![],
            next_band_id: 1,
        }
        .compile(rate)
        .unwrap();
        for kind in BandKind::ALL {
            let (mut sender, mut receiver) =
                live::channel(crate::EqSessionId(7), &identity, 2).unwrap();
            for revision in 1..=48 {
                let mut band = one(
                    kind,
                    24000,
                    if revision % 2 == 0 { 100 } else { 20000 },
                    Rolloff::Db48,
                )
                .bands[0];
                band.frequency_millihz =
                    (20.0_f64 * 1000.0_f64.powf(revision as f64 / 48.0) * 1000.0) as u64;
                let audition = band.audition_plan(rate).unwrap();
                sender.offer_control_at(
                    7,
                    revision,
                    identity.clone(),
                    Some(audition),
                    std::time::Instant::now(),
                    Arc::default(),
                );
                assert_eq!(
                    crate::allocation_counter::measure(|| {
                        for i in 0..128 {
                            let x = (i as f32 * 0.19).sin() * 0.01;
                            let post = receiver.process(x, 0);
                            assert_eq!(post, x);
                            let heard = receiver.heard(post, 0);
                            assert!(
                                heard.is_finite() && heard.abs() < 0.25,
                                "{rate} {kind:?} {revision}: {heard}"
                            );
                            let right = receiver.process(-x, 1);
                            assert!((receiver.heard(right, 1) + heard).abs() < 1e-6);
                        }
                    }),
                    0
                );
            }
            sender.offer_control_at(
                7,
                49,
                identity.clone(),
                None,
                std::time::Instant::now(),
                Arc::default(),
            );
            for i in 0..(rate / 10) {
                let x = (i as f32 * 0.19).sin() * 0.01;
                let post = receiver.process(x, 0);
                let heard = receiver.heard(post, 0);
                if i > rate / 15 {
                    assert!((heard - x).abs() < 1e-6);
                }
                receiver.process(-x, 1);
                receiver.heard(-x, 1);
            }
        }
    }
}

#[test]
fn live_cut_drag_changes_heard_audio_before_release() {
    for kind in [BandKind::LowPass, BandKind::HighPass] {
        let mut settings = one(kind, 0, 707, Rolloff::Db24);
        settings.bands[0].frequency_millihz = if kind == BandKind::LowPass {
            4_000_000
        } else {
            100_000
        };
        let plan = settings.compile(48000).unwrap();
        let (mut sender, mut receiver) =
            crate::live::channel(crate::EqSessionId(1), &plan, 1).unwrap();
        let mut before = 0.0;
        let mut after = 0.0;
        for frame in 0..48000 {
            if frame >= 24000 && frame % 800 == 0 {
                settings.bands[0].frequency_millihz = if kind == BandKind::LowPass {
                    200_000 + (frame % 1600) * 100
                } else {
                    4_000_000 + (frame % 1600) * 100
                };
                sender.offer(1, frame / 800, settings.compile(48000).unwrap());
            }
            let input = (std::f32::consts::TAU * 1000.0 * frame as f32 / 48000.0).sin() * 0.01;
            let output = receiver.process(input, 0);
            let heard = receiver.heard(output, 0);
            sender.flush();
            if (20000..24000).contains(&frame) {
                before += heard * heard;
            }
            if (28000..32000).contains(&frame) {
                after += heard * heard;
            }
        }
        assert!(
            after < before * 0.01,
            "{kind:?}: before {before}, while dragging {after}"
        );
    }
}
