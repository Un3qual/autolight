use autolight_audio::source::WaveformSource;

pub(crate) fn source(name: &str) -> WaveformSource {
    autolight_audio::test_support::source_stub(name)
}
