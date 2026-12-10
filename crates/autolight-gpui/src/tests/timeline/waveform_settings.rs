use super::*;
pub struct Fixture(pub tempfile::TempDir);
impl Fixture {
    pub fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    pub fn prefs(&self) -> Preferences {
        Preferences::at(Some(self.0.path().join("settings/theme")))
    }
}
#[test]
fn stable_ids_round_trip_and_bad_data_falls_back_to_blue() {
    let file = Fixture::new();
    let prefs = file.prefs();
    assert_eq!(prefs.load().id, "blue");
    for id in ["rgb", "3-band", "blue"] {
        prefs.save(id, 0).unwrap();
        assert_eq!(prefs.load().id, id);
    }
    for bytes in [b"unknown".as_slice(), b"\xff\x80", &[b'x'; 300]] {
        std::fs::write(prefs.path.as_ref().unwrap(), bytes).unwrap();
        assert_eq!(prefs.load().id, "blue");
    }
}
#[test]
fn failure_preserves_existing_choice_and_disabled_persistence_is_inert() {
    let file = Fixture::new();
    let prefs = file.prefs();
    prefs.save("rgb", 0).unwrap();
    assert!(prefs.save("unknown", 0).is_err());
    assert_eq!(prefs.load().id, "rgb");
    let blocked = file.0.path().join("blocked");
    std::fs::write(&blocked, "existing").unwrap();
    assert!(
        Preferences::at(Some(blocked.join("theme")))
            .save("blue", 0)
            .is_err()
    );
    assert_eq!(std::fs::read_to_string(blocked).unwrap(), "existing");
    let target = file.0.path().join("directory");
    std::fs::create_dir(&target).unwrap();
    assert!(
        Preferences::at(Some(target.clone()))
            .save("blue", 0)
            .is_err()
    );
    assert!(target.is_dir());
    assert!(!file.0.path().read_dir().unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains(".tmp")
    }));
    let none = Preferences::at(None);
    none.save("rgb", 0).unwrap();
    assert_eq!(none.load().id, "blue");
}

#[test]
fn an_old_worker_starting_after_shutdown_cannot_overwrite_latest_choice() {
    let file = Fixture::new();
    let prefs = file.prefs();
    let old_worker = prefs.clone();
    prefs.save("3-band", 2).unwrap();
    old_worker.save("rgb", 1).unwrap();
    assert_eq!(prefs.load().id, "3-band");
}
