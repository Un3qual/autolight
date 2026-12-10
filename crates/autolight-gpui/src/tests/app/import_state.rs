use crate::tests::support::setup;
use autolight_audio::audio_import::load_audio;
use std::sync::Arc;

#[gpui_kit::test]
fn invalid_import_preserves_the_current_song(cx: &mut gpui_kit::TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("broken.mp3");
    std::fs::write(&path, b"not music").unwrap();
    let result = load_audio(
        &path,
        &crate::processing::job_progress::JobProgress::default(),
    );
    assert!(result.is_err());
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        let source = v.sources.original_source().unwrap().clone();
        let generation = v.sources.revision();
        let next = v.import.begin();
        v.finish_import(next, result.map(Arc::new), Default::default(), cx);
        assert!(Arc::ptr_eq(v.sources.original_source().unwrap(), &source));
        assert_eq!(v.sources.revision(), generation);
        assert!(v.import.error.is_some());
        assert!(!v.import.loading);
    });
}
