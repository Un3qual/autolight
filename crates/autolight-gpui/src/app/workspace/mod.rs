//! Application state and initialization; behavior is implemented by the private modules below.
//! Local edits notify their entity (directly or through history_changed). Global refresh
//! bypasses retained view caches and belongs to application-wide rendering changes.
mod appearance;
mod chrome;
mod detail;
mod import;
mod keyboard;
mod menus;
mod navigation;
mod transport;
mod view;
pub use import::ImportState;
pub(crate) use keyboard::editing_bindings;
pub(crate) use menus::{Menu, Menus};

use crate::layers::{LayerId, LayerKind};
use autolight_playback::{Playback, Snapshot};

use crate::diagnostics::perf::Metrics;
use autolight_audio::viewport::Viewport;
use gpui_kit::{Bounds, Context, FocusHandle, Pixels, Window, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

gpui_kit::actions!(
    autolight,
    [
        ImportAudio,
        FitWaveform,
        TogglePlayback,
        AddCue,
        CopyCue,
        PasteCue,
        DuplicateCue,
        RenameCue,
        UndoCue,
        RedoCue,
        DeleteCue,
        Quit
    ]
);

pub struct Workspace {
    pub(crate) annotation_browser: crate::annotations::browser::Browser,
    pub history: crate::app::history::History,
    pub(crate) history_label_edit: Option<LayerId>,
    pub import: ImportState,
    pub sources: crate::processing::inputs::audio::AudioSources,
    pub audition: crate::processing::inputs::audio::AudioInput,
    pub audition_layer: Option<LayerId>,
    pub eq_band_audition: Option<(LayerId, crate::processing::eq::settings::BandId)>,
    pub live_eq: Option<(
        LayerId,
        crate::processing::inputs::audio::SourceKey,
        autolight_playback::EqSessionId,
    )>,
    pub(crate) eq_spectrum_source: crate::processing::eq::spectrum_source::State,
    pub stem_operations: crate::processing::stem_separation::Operations,
    audio_drop_files: Option<usize>,
    pub viewport: Viewport,
    pub preview_seconds: f64,
    pub scrubbing: bool,
    pub inspector: crate::annotations::cues::inspector::CueInspector,
    pub layer_name: crate::layers::name::LayerNameEditor,
    pub inline_name: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub renaming_cue: Option<u64>,
    pub rename_error: Option<String>,
    pub cue_bounds: Bounds<Pixels>,
    pub timeline_bounds: Bounds<Pixels>,
    pub inspector_bounds: Bounds<Pixels>,
    pub inspector_open: bool,
    pub(crate) rail_width: f32,
    pub(crate) resizing_rail: bool,
    pub perf: Rc<RefCell<Metrics>>,
    pub diagnostics_window: Option<gpui_kit::AnyWindowHandle>,
    pub detail: Rc<RefCell<crate::timeline::waveform::detail::DetailCache>>,
    pub playback: Playback,
    pub output_monitor: gpui_kit::Entity<crate::app::monitor::OutputMonitor>,
    pub audio: Snapshot,
    pub spectrogram: Rc<RefCell<crate::timeline::spectrogram::cache::Cache>>,
    pub spectrogram_scale: f64,
    pub follow_playback: bool,
    pub preferences: crate::app::preferences::Preferences,
    pub preference_error: Option<String>,
    pub menus: Menus,
    pub grid: autolight_analysis::beat_grid::BeatGrid,
    pub grid_analysis_layer: Option<LayerId>,
    pub layers: crate::layers::Layers,
    pub(crate) editors: crate::layers::inspector::Session,
    pub layer_edit: Option<crate::layers::edit::LayerEdit>,
    pub layer_offset: f32,
    pub(crate) rail_rows: crate::layers::panel::Rows,
    pub(crate) layer_scrollbar: crate::layers::scroll::LayerScrollHandle,
    pub reveal_layer: Option<LayerId>,
    pub event_drag: Option<crate::annotations::events::EventDrag>,
    pub layer_activity: crate::layers::activity::LayerActivity,
    pub processing_indicators: std::collections::HashSet<crate::layers::LayerId>,
    pub jobs: crate::processing::jobs::Jobs,
    pub grid_editor: crate::timeline::grid::editor::GridEditor,
    pub grid_visible: bool,
    pub snap_enabled: bool,
    pub grid_edit_mode: bool,
    pub grid_drag: Option<crate::timeline::grid::edit::GridDrag>,
    saving_theme: bool,
    quit_theme: Rc<Cell<(&'static str, u64)>>,
    monitoring_audio: bool,
    pub(crate) focus: FocusHandle,
}
impl Workspace {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        preferences: crate::app::preferences::Preferences,
    ) -> Self {
        Self::with_layers(window, cx, preferences, crate::layers::Layers::default())
    }

    pub(crate) fn with_layers(
        window: &mut Window,
        cx: &mut Context<Self>,
        preferences: crate::app::preferences::Preferences,
        layers: crate::layers::Layers,
    ) -> Self {
        cx.observe_self(|v, cx| v.reconcile_history(cx)).detach();
        let theme = preferences.load();
        let quit_theme = Rc::new(Cell::new((theme.id, 0)));
        let quit_choice = quit_theme.clone();
        let quit_preferences = preferences.clone();
        // An App-owned hook survives the last window's Workspace being released.
        // GPUI bounds shutdown polling by its SHUTDOWN_TIMEOUT.
        gpui_kit::App::on_app_quit(cx, move |cx| {
            let (id, revision) = quit_choice.get();
            let preferences = quit_preferences.clone();
            let work = cx
                .background_executor()
                .spawn(async move { preferences.save(id, revision) });
            async move {
                if let Err(error) = work.await {
                    eprintln!("{error}");
                }
            }
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.on_blur(&focus, window, |view, _, cx| {
            view.cancel_grid_drag(cx);
            view.resizing_rail = false;
            view.cancel_layer_edit();
            view.cancel_event_drag();
            view.finish_scrub();
            view.cancel_cue_gesture();
            cx.notify();
        })
        .detach();
        cx.on_focus_lost(window, |view, window, cx| {
            view.cancel_grid_drag(cx);
            view.resizing_rail = false;
            view.cancel_layer_edit();
            view.cancel_event_drag();
            view.finish_scrub();
            view.cancel_cue_gesture();
            view.focus.focus(window, cx);
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(window, |view, window, cx| {
            if !window.is_window_active() {
                view.stop_eq_band_audition();
                view.finish_eq_gesture(window, cx);
                view.cancel_grid_drag(cx);
                view.resizing_rail = false;
                view.cancel_layer_edit();
                view.cancel_event_drag();
                view.finish_scrub();
                view.cancel_cue_gesture();
                cx.notify();
            }
        })
        .detach();
        cx.observe_window_bounds(window, |view, _, cx| {
            view.stop_eq_band_audition();
            view.cancel_grid_drag(cx);
            view.resizing_rail = false;
            view.cancel_layer_edit();
            view.cancel_event_drag();
            view.cancel_cue_gesture();
            cx.notify();
        })
        .detach();
        let annotation_browser = crate::annotations::browser::Browser::new(window, cx);
        let inspector = crate::annotations::cues::inspector::CueInspector::new(window, cx);
        let layer_name = crate::layers::name::LayerNameEditor::new(window, cx);
        let inline_name = cx.new(|cx| gpui_kit::component::input::InputState::new(window, cx));
        cx.subscribe_in(&inline_name, window, |view, _, event, window, cx| {
            use gpui_kit::component::input::InputEvent;
            match event {
                InputEvent::PressEnter { .. } => {
                    view.finish_cue_rename(true, window, cx);
                }
                InputEvent::Blur => {
                    if !view.finish_cue_rename(false, window, cx) {
                        view.renaming_cue = None;
                        view.rename_error = None;
                        cx.notify();
                    }
                }
                InputEvent::Focus | InputEvent::Change => {}
            }
        })
        .detach();
        for input in [&inspector.name, &inspector.start, &inspector.end] {
            cx.subscribe_in(input, window, |view, _, event, window, cx| {
                use gpui_kit::component::input::InputEvent;
                match event {
                    InputEvent::PressEnter { .. } => view.apply_cue(window, cx),
                    InputEvent::Focus | InputEvent::Change => {
                        if view
                            .layers
                            .active_cues()
                            .and_then(|c| c.selected())
                            .is_some()
                            && !view.import.loading
                        {
                            view.follow_playback = false;
                            cx.notify();
                        }
                    }
                    InputEvent::Blur => {}
                }
            })
            .detach();
        }
        let grid_editor = crate::timeline::grid::editor::GridEditor::new(window, cx);
        let output_monitor = cx.new(|_| crate::app::monitor::OutputMonitor::default());
        cx.observe(&output_monitor, |view, _, cx| {
            if view.layers.selected.kind() == LayerKind::FrequencyFilter {
                cx.notify();
            }
        })
        .detach();
        for input in [&grid_editor.bpm, &grid_editor.first] {
            cx.subscribe_in(input, window, |view, _, event, window, cx| {
                if matches!(
                    event,
                    gpui_kit::component::input::InputEvent::PressEnter { .. }
                ) {
                    view.apply_grid(window, cx);
                }
            })
            .detach();
        }
        let mut view = Self {
            annotation_browser,
            history: Default::default(),
            history_label_edit: None,
            inspector,
            layer_name,
            inline_name,
            renaming_cue: None,
            rename_error: None,
            grid_editor,
            grid: autolight_analysis::beat_grid::BeatGrid::default(),
            grid_analysis_layer: None,
            layers,
            editors: Default::default(),
            layer_edit: None,
            layer_offset: 0.0,
            rail_rows: Default::default(),
            layer_scrollbar: crate::layers::scroll::LayerScrollHandle::default(),
            reveal_layer: None,
            event_drag: None,
            layer_activity: crate::layers::activity::LayerActivity::default(),
            processing_indicators: Default::default(),
            jobs: Default::default(),
            grid_visible: false,
            snap_enabled: false,
            grid_edit_mode: false,
            grid_drag: None,
            import: ImportState::default(),
            sources: crate::processing::inputs::audio::AudioSources::default(),
            audition: crate::processing::inputs::audio::AudioInput::Original,
            audition_layer: Some(LayerId::Audio),
            eq_band_audition: None,
            live_eq: None,
            eq_spectrum_source: Default::default(),
            stem_operations: crate::processing::stem_separation::Operations::default(),
            audio_drop_files: None,
            viewport: Viewport::new(0.0, 1.0),
            preview_seconds: 0.0,
            scrubbing: false,
            cue_bounds: Bounds::default(),
            timeline_bounds: Bounds::default(),
            inspector_bounds: Bounds::default(),
            inspector_open: true,
            rail_width: crate::layers::panel::DEFAULT_WIDTH,
            resizing_rail: false,
            perf: Rc::new(RefCell::new(Metrics::default())),
            diagnostics_window: None,
            detail: Rc::new(RefCell::new(
                crate::timeline::waveform::detail::DetailCache::default(),
            )),
            playback: Playback::default(),
            output_monitor,
            audio: Snapshot::default(),
            spectrogram: Rc::new(RefCell::new(Default::default())),
            spectrogram_scale: 1.0,
            preferences,
            preference_error: None,
            menus: Menus::default(),
            saving_theme: false,
            quit_theme,
            follow_playback: true,
            monitoring_audio: false,
            focus,
        };
        let ids: Vec<_> = view.layers.records().iter().map(|l| l.id).collect();
        for id in ids {
            if let Some(mut a) = view.layers.appearance(id).copied() {
                a.theme = theme.id;
                view.layers.set_appearance(id, a);
            }
            view.install_layer(id, None);
        }
        view.output_monitor
            .update(cx, |monitor, _| monitor.metrics = Some(view.perf.clone()));
        view.activate_layer(view.layers.selected);
        view.mount_layer_controls(view.layers.selected, window, cx);
        view
    }
}

#[cfg(test)]
#[path = "../../tests/app/workspace_ui/mod.rs"]
pub(crate) mod ui_tests;

// Cross-layer review, selection and heard-clock integration remain with Workspace.
#[cfg(test)]
#[path = "../../tests/processing/onset_ui.rs"]
mod onset_ui_tests;

#[cfg(test)]
#[path = "../../tests/processing/event_ui.rs"]
mod event_ui_tests;

#[cfg(test)]
#[path = "../../tests/processing/energy_ui.rs"]
mod energy_ui_tests;

#[cfg(test)]
#[path = "../../tests/app/audio_drop_ui.rs"]
mod audio_drop_ui_tests;

#[cfg(test)]
#[path = "../../tests/processing/section_ui.rs"]
mod section_ui_tests;

// Pipeline UI also exercises this owner's private playback-state acceptance.
#[cfg(test)]
#[path = "../../tests/processing/event_detection/workspace_ui.rs"]
pub(crate) mod event_pipeline_ui_tests;
