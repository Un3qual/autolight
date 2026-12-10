use super::*;

#[test]
fn spectrogram_dsp_settings_resolve_against_mono_and_supported_nyquist() {
    let mut s = Settings::default();
    for channel in [Channel::Left, Channel::Right, Channel::Mid, Channel::Side] {
        s.compute.channel = channel;
        let mono = s.resolved(8000, 1);
        assert_eq!(mono.compute.channel, Channel::Combined);
        assert_eq!(mono.display.max_millihz, 4_000_000);
        assert_eq!(s.resolved(8000, 2).compute.channel, channel);
    }
    let low_rate = s.resolved(8000, 1);
    assert_eq!(low_rate.display.scale, FrequencyScale::Logarithmic);
    assert!(low_rate.display.min_millihz < low_rate.display.max_millihz);
    assert_eq!(low_rate.display.max_millihz, 4_000_000);
}
