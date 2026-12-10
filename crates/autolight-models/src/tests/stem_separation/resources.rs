use super::{Model, artifact_digest, files, validate};

#[test]
fn resource_identity_retains_existing_provenance_digests() {
    // Independently calculated with Python hashlib from the pinned manifest.
    for (model, expected) in [
        (
            Model::ScnetSmall,
            "2813b7ef93f21dd116963e59d9279a1cad8134b543d6addb0126382d728dd236",
        ),
        (
            Model::ScnetLarge,
            "52f61144a8d8982590176a619f03bd91d0ced53ebc5fd8801c78738244d1189f",
        ),
        (
            Model::HtDemucs,
            "139d298d17ee519a0703814a1b1ca4d5c0bd5bbc1508debf6e6740300f93806a",
        ),
        (
            Model::BsRoformer,
            "45d5319302b15fa60f2b1ae180eeb65445029347ea15d863ffc1c8cc509c838b",
        ),
    ] {
        assert_eq!(artifact_digest(model), expected);
    }
}

#[test]
fn corrupt_resources_are_rejected_before_inference() {
    for (model, coreml) in Model::ALL
        .map(|model| (model, true))
        .into_iter()
        .chain([(Model::ScnetSmall, false), (Model::ScnetLarge, false)])
    {
        let dir = tempfile::tempdir().unwrap();
        let first = files(model)
            .into_keys()
            .find(|path| path.ends_with(".onnx") != coreml)
            .unwrap();
        let path = dir.path().join(first);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"corrupt model").unwrap();
        assert!(
            validate(model, dir.path(), coreml, &|| Ok(()))
                .unwrap_err()
                .contains("checksum mismatch"),
            "the corrupt first resource must fail validation before opening later files"
        );
    }
}

#[test]
fn hashing_cancels_after_a_bounded_read_and_preserves_successful_digest() {
    use std::{
        cell::Cell,
        io::{self, Read},
    };
    struct Counted<'a> {
        read: &'a Cell<usize>,
        input: io::Take<io::Repeat>,
    }
    impl Read for Counted<'_> {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            let n = self.input.read(bytes)?;
            self.read.set(self.read.get() + n);
            Ok(n)
        }
    }
    let bytes = Cell::new(0);
    let reader = Counted {
        read: &bytes,
        input: io::repeat(42).take(64 * 1024 * 1024),
    };
    let result = super::hash_reader(reader, &|| {
        if bytes.get() >= 65536 {
            Err("cancelled".into())
        } else {
            Ok(())
        }
    });
    assert_eq!(result.unwrap_err(), "cancelled");
    assert_eq!(bytes.get(), 65536);
    assert_eq!(
        super::hash_reader(&b"abc"[..], &|| Ok(())).unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    eprintln!(
        "cancelled hashing after {} of {} input bytes",
        bytes.get(),
        64 * 1024 * 1024
    );
}
