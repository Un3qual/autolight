use super::State;
use crate::processing::eq::settings::EqSettings;

#[test]
fn popup_visibility_and_selection_transitions_preserve_hidden_selection() {
    let settings = EqSettings::default();
    let band = settings.bands[0];
    let mut popup = State::new(Some(band.id));
    assert!(popup.is_open());
    assert!(!popup.is_pinned());
    popup.select(band.id);
    assert!(popup.is_pinned());
    popup.hide();
    assert!(!popup.is_open());
    assert!(!popup.is_pinned());
    assert_eq!(popup.selected(), Some(band.id));
    popup.hover(band.id);
    assert!(popup.is_open());
    assert!(!popup.is_pinned());
    popup.grab(band);
    assert!(popup.is_pinned());
    assert_eq!(popup.anchor, Some(band));
    popup.hide();
    assert!(!popup.kind_open());
    assert!(popup.slope_menu().is_none());
}
