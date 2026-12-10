use super::*;
use crate::processing::stem_separation::{Model, StemAudio, StemSet};
use std::sync::Arc;

#[test]
fn stem_retention_deduplicates_sets_and_pcm_across_live_and_history_owners() {
    let (_a, source_a) = crate::tests::support::pcm_fixture(2, 32);
    let (_b, source_b) = crate::tests::support::pcm_fixture(2, 64);
    let a = Arc::new(source_a);
    let b = Arc::new(source_b);
    let live = Arc::new(StemSet::new(
        Model::ScnetSmall,
        "test",
        vec![
            StemAudio {
                id: "drums",
                source: a.clone(),
            },
            StemAudio {
                id: "bass",
                source: a.clone(),
            },
        ],
    ));
    let history = Arc::new(StemSet::new(
        Model::ScnetSmall,
        "test",
        vec![
            StemAudio {
                id: "drums",
                source: a.clone(),
            },
            StemAudio {
                id: "bass",
                source: b.clone(),
            },
        ],
    ));
    let snapshots = std::iter::repeat_n(&live, 100).chain(std::iter::repeat_n(&history, 100));
    let retained = retained_stems(std::iter::once(&live), snapshots, std::iter::empty());
    assert_eq!((retained.sets, retained.history_only_sets), (2, 1));
    assert_eq!(retained.pcm_bytes, (32 + 64) * 2 * 4);
    assert_eq!(retained.history_only_pcm_bytes, 64 * 2 * 4);
    assert_eq!(
        retained.waveform_bytes,
        waveform_bytes_for(&a) + waveform_bytes_for(&b)
    );
    let removed = retained_stems(
        std::iter::empty(),
        [&live, &history].into_iter(),
        std::iter::empty(),
    );
    assert_eq!(removed.history_only_pcm_bytes, removed.pcm_bytes);
    assert_eq!(removed.history_only_sets, 2);
    let cleared = retained_stems(std::iter::empty(), std::iter::empty(), std::iter::empty());
    assert_eq!(cleared.pcm_bytes, 0);
}

#[test]
fn stem_retention_excludes_audio_still_published_by_live_layers() {
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 32);
    let source = Arc::new(source);
    let set = Arc::new(StemSet::new(
        Model::ScnetSmall,
        "test",
        vec![StemAudio {
            id: "drums",
            source: source.clone(),
        }],
    ));
    let r = retained_stems(
        std::iter::empty(),
        std::iter::once(&set),
        std::iter::once(&source),
    );
    assert_eq!(
        (
            r.sets,
            r.history_only_sets,
            r.pcm_bytes,
            r.history_only_pcm_bytes
        ),
        (1, 1, 256, 0)
    );
}
