//! Shared scenes, readable PCM, metadata-only sources and controlled job timing.
//! Scene installers publish prepared results without the full worker-input checks;
//! tests of stale/cancelled publication use the real completion routes instead.
/// Readable mono/stereo PCM and an owned directory retained by the caller.
pub(crate) use autolight_audio::test_support::pcm_fixture;

mod curves;
mod energy;
mod events_ui;
mod gate;
pub(crate) mod measure;
mod nested_audio;
mod task;
mod workspace;
pub(crate) use curves::{
    OnsetFixture, add_under, import_tone, install_energy_scene, install_event_scene,
    install_strength_scene, onset_settings, pick,
};
pub(crate) use energy::{install_energy_steps, install_grid_energy, install_region_steps};
pub(crate) use events_ui::{
    assert_cue_clipboard, assert_event_row_geometry, assert_nested_event_clipboard,
    assert_pending_event_row, duplicate_then_edit_original,
};
pub(crate) use gate::{Gate, Wait};
pub(crate) use nested_audio::pair;
pub(crate) use task::Task;
pub(crate) use workspace::{metadata_source, readable_source, setup, setup_with_preferences};

/// Builds current EQ bands directly, using exact model frequencies.
pub(crate) fn eq_settings(
    bands: &[(crate::processing::eq::settings::BandKind, u64)],
) -> crate::processing::eq::settings::EqSettings {
    let mut settings = crate::processing::eq::settings::EqSettings {
        bands: Vec::new(),
        next_band_id: 1,
    };
    for &(kind, millihz) in bands {
        settings
            .add_band(kind, millihz as f32 / 1000.0, 48000)
            .unwrap();
        settings.bands.last_mut().unwrap().frequency_millihz = millihz;
    }
    settings
}

pub(crate) mod source_graph;
