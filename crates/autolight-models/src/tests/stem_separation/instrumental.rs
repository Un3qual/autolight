use super::{Model, StemAudio, StemSet, pcm};
use autolight_audio::{job_progress::JobProgress, test_support::pcm_fixture};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[test]
fn instrumental_is_the_unattenuated_nonvocal_sum_with_exact_audio_domain() {
    for channels in [1, 2] {
        let (_dir, source) = pcm_fixture(channels, 4097);
        let mut stems = Vec::new();
        for (id, value) in [
            ("drums", 0.5),
            ("bass", 0.25),
            ("other", 0.75),
            ("vocals", 8.0),
        ] {
            let mut writer = pcm::PcmWriter::new(source.sample_rate, channels).unwrap();
            let samples = (0..source.frames)
                .flat_map(|_| (0..channels).map(move |ch| if ch == 0 { value } else { -value }))
                .collect::<Vec<_>>();
            writer.write(&samples).unwrap();
            stems.push(StemAudio {
                id,
                source: writer.finish(&source, source.frames).unwrap(),
            });
        }
        let set = StemSet::new(Model::ScnetSmall, "test", stems);
        assert!(set.source("instrumental").is_none());
        let output = set
            .prepare_source(
                "instrumental",
                &AtomicBool::new(false),
                &JobProgress::default(),
            )
            .unwrap();
        assert_eq!(
            (output.frames, output.sample_rate, output.channels),
            (4097, 48000, channels)
        );
        let samples = output
            .open_pcm()
            .unwrap()
            .map(Result::unwrap)
            .collect::<Vec<_>>();
        for frame in samples.chunks_exact(usize::from(channels)) {
            assert_eq!(frame[0], 1.5);
            if channels == 2 {
                assert_eq!(frame[1], -1.5);
            }
        }
        let cached = set
            .prepare_source(
                "instrumental",
                &AtomicBool::new(false),
                &JobProgress::default(),
            )
            .unwrap();
        assert!(Arc::ptr_eq(&cached, &output));
        assert!(Arc::ptr_eq(&set.source("instrumental").unwrap(), &output));
    }
}

#[test]
fn cancelled_instrumental_is_not_cached_and_a_later_request_can_succeed() {
    let (_dir, source) = pcm_fixture(1, 4097);
    let source = Arc::new(source);
    let set = StemSet::new(
        Model::HtDemucs,
        "test",
        ["drums", "bass", "other", "vocals"]
            .into_iter()
            .map(|id| StemAudio {
                id,
                source: source.clone(),
            })
            .collect(),
    );
    assert!(
        set.prepare_source(
            "instrumental",
            &AtomicBool::new(true),
            &JobProgress::default()
        )
        .is_err()
    );
    assert!(set.source("instrumental").is_none());
    assert!(
        set.prepare_source(
            "instrumental",
            &AtomicBool::new(false),
            &JobProgress::default()
        )
        .is_ok()
    );
}

#[test]
fn instrumental_rejects_mismatched_stem_domains() {
    let (_dir, source) = pcm_fixture(1, 4097);
    let (_other_dir, other) = pcm_fixture(2, 4097);
    let set = StemSet::new(
        Model::ScnetLarge,
        "test",
        vec![
            StemAudio {
                id: "drums",
                source: Arc::new(source),
            },
            StemAudio {
                id: "bass",
                source: Arc::new(other),
            },
        ],
    );
    assert!(
        set.prepare_source(
            "instrumental",
            &AtomicBool::new(false),
            &JobProgress::default()
        )
        .is_err()
    );
    assert!(set.source("instrumental").is_none());
}

#[test]
fn concurrent_instrumental_consumers_share_the_same_mix() {
    let (_dir, source) = pcm_fixture(2, 4097);
    let source = Arc::new(source);
    let set = StemSet::new(
        Model::BsRoformer,
        "test",
        ["drums", "bass", "other", "vocals"]
            .into_iter()
            .map(|id| StemAudio {
                id,
                source: source.clone(),
            })
            .collect(),
    );
    std::thread::scope(|scope| {
        let workers = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    set.prepare_source(
                        "instrumental",
                        &AtomicBool::new(false),
                        &JobProgress::default(),
                    )
                    .unwrap()
                })
            })
            .collect::<Vec<_>>();
        let outputs = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>();
        assert!(
            outputs
                .iter()
                .all(|output| Arc::ptr_eq(output, &outputs[0]))
        );
    });
}

#[test]
fn waiting_instrumental_consumer_can_cancel_before_the_other_mix_finishes() {
    let (_dir, source) = pcm_fixture(1, 4097);
    let set = StemSet::new(
        Model::ScnetSmall,
        "test",
        vec![StemAudio {
            id: "drums",
            source: Arc::new(source),
        }],
    );
    let cancel = AtomicBool::new(false);
    let progress = JobProgress::default();
    let guard = set.mix_lock.lock().unwrap();
    let (sender, receiver) = mpsc::channel();
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            sender
                .send(set.prepare_source("instrumental", &cancel, &progress))
                .unwrap();
        });
        let deadline = Instant::now() + Duration::from_secs(3);
        while progress.percent().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        let started = progress.percent().is_some();
        cancel.store(true, Ordering::Relaxed);
        let result = receiver.recv_timeout(Duration::from_secs(1));
        // Release and join even on failure, so a regression cannot hang the suite.
        drop(guard);
        worker.join().unwrap();
        assert!(started, "worker never reached the mix wait");
        assert!(
            matches!(result, Ok(Err(_))),
            "cancellation must complete while the other mix still owns the lock"
        );
    });
    assert!(set.source("instrumental").is_none());
}
