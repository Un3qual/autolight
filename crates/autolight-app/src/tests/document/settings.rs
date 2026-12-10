use crate::document::settings::{Settings, events::Config};
use autolight_analysis::event_detection::{DetectorKind, DetectorSettings};

#[test]
fn execution_settings_ignore_inactive_controls_without_destroying_them() {
    let mut config = Config::new(DetectorSettings::default());
    config.threshold = 73.0;
    let authored = Settings::Detector(config);
    let execution = authored.effective().unwrap();
    config.threshold = 24.0;
    assert_eq!(execution, Settings::Detector(config).effective().unwrap());
    config.detector = DetectorKind::Crossings;
    assert_ne!(execution, Settings::Detector(config).effective().unwrap());
    assert!(matches!(authored, Settings::Detector(c) if c.threshold == 73.0));
}
