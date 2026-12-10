use super::*;
use crate::test_support::DetailFixture as Fixture;
use std::fs;

#[test]
fn close_transients_and_opposing_channels_survive_fine_tiles() {
    let file = Fixture::new(16417);
    let source = file.source();
    let tile = read_tile(&source, 0).unwrap();
    assert_eq!(
        tile.peak(3, 1),
        Some(Peak {
            min: -0.5,
            max: 0.5
        })
    );
    assert_eq!(tile.peak(4, 1), Some(Peak { min: 0.0, max: 0.0 }));
    assert_eq!(
        tile.peak(27, 1),
        Some(Peak {
            min: -0.25,
            max: 0.25
        })
    );
    let tail = read_tile(&source, 1).unwrap();
    assert_eq!(tail.frames, 33);
    assert_eq!(tail.peak(16416, 32), Some(Peak { min: 0.0, max: 0.0 }));
    assert_eq!(tail.peak(16417, 1), None);
    assert!(read_tile(&source, 2).is_err());
}

#[test]
fn truncated_or_missing_detail_keeps_the_error_explicit() {
    let file = Fixture::new(16417);
    let source = file.source();
    let bytes = fs::read(source.audio_path()).unwrap();
    fs::write(source.audio_path(), &bytes[..bytes.len() - 4]).unwrap();
    assert!(read_tile(&source, 1).is_err());
    fs::remove_file(source.audio_path()).unwrap();
    assert!(read_tile(&source, 0).is_err());
}

#[test]
fn same_length_overwrite_and_atomic_replacement_reject_detail() {
    for replace in [false, true] {
        let file = Fixture::new(40000);
        let source = file.source();
        let cached = read_tile(&source, 0).unwrap();
        let old = cached.peak(3, 1).unwrap();
        let mut bytes = fs::read(source.audio_path()).unwrap();
        // Change only sample payload; header, frame count, rate and channels stay identical.
        let tail = bytes.len() - 4;
        bytes[tail..].copy_from_slice(&[0xff, 0x7f, 0xff, 0x7f]);
        if replace {
            let replacement = file.0.path().with_extension("replacement");
            fs::write(&replacement, bytes).unwrap();
            fs::rename(replacement, source.audio_path()).unwrap();
        } else {
            fs::write(source.audio_path(), bytes).unwrap();
        }
        assert_eq!(cached.peak(3, 1), Some(old));
        assert!(
            read_tile(&source, 1).is_err(),
            "same-header changed WAV was accepted: replace={replace}"
        );
        let refreshed = file.source();
        assert!(read_tile(&refreshed, 1).is_ok());
    }
}
