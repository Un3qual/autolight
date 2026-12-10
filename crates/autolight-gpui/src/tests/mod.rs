//! Cross-feature application integration checks; local suites attach to feature owners.
//! These scenarios cross native/document/processing boundaries; `support` holds fixtures.
pub(crate) mod support;

// Source selection, publication/currentness, cached analysis and annotation history.
#[path = "processing/analysis_inputs.rs"]
mod analysis_inputs_tests;

// Native history across document edits, gestures, controls, jobs and source restoration.
#[path = "app/history_ui.rs"]
mod history_ui_tests;

// Row menus and tree moves validated against completed results and descendant inputs.
#[path = "layers/layer_parenting.rs"]
mod layer_parenting_tests;

// Nested producers, detector families, cue acceptance and frozen history.
#[path = "processing/nested_analysis.rs"]
mod nested_analysis_tests;

// Nested source lineage, publication races, binding revisions and resource lifetimes.
#[path = "processing/nested_audio.rs"]
mod nested_audio_tests;

// Tree geometry, inspector selection, listening repair and import failure recovery.
#[path = "layers/nested_ui.rs"]
mod nested_ui_tests;

// Mounted curve/event lifecycle, inspector controls and annotation acceptance.
#[path = "processing/onset_parent_ui.rs"]
mod onset_parent_ui_tests;

// Paired rail/timeline layout, toolbar actions, listening and processing presentation.
#[path = "app/presentation_ui.rs"]
mod presentation_ui_tests;

// Live inspector gestures through scheduling, cached results and rendered controls.
#[path = "processing/live_settings_ui.rs"]
mod live_settings_ui_tests;

// Cross-library decode -> waveform/detail -> deterministic onset analysis.
#[path = "app/audio_import.rs"]
mod audio_import_tests;

// Ignored cross-feature release probes; preserve their explicit opt-in resource boundary.
#[path = "app/followup_performance.rs"]
mod followup_performance;

// Scoped invalidation through native navigation, authored edits and child controls.
#[path = "app/refresh.rs"]
mod refresh_tests;
