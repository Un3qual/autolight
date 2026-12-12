mod annotations;
mod app;
mod controls;
mod diagnostics;
pub(crate) use autolight_app::document;
mod layers;
mod processing;
mod timeline;
extern crate gpui_kit as gpui;
#[cfg(test)]
mod tests;

use crate::{
    annotations::browser as annotation_browser, app::preferences as waveform_settings,
    processing::eq,
};

use crate::app::workspace::{
    AddCue, CopyCue, DeleteCue, DuplicateCue, FitWaveform, ImportAudio, PasteCue, Quit, RedoCue,
    RenameCue, TogglePlayback, UndoCue, Workspace,
};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{
    AppContext, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowOptions, point, px, rgba, size,
};
use std::path::PathBuf;

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let profiling = args.iter().any(|arg| arg == "--profile");
    eq::live::set_profiling(profiling);
    let path = args
        .iter()
        .find(|arg| *arg != "--profile")
        .map(PathBuf::from);
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            #[cfg(feature = "profile")]
            gpui_kit::profiler::set_trace_enabled(profiling);
            Theme::change(ThemeMode::Dark, None, cx);
            Theme::update(cx, |theme| {
                theme.colors.background = rgba(0x00000000).into();
                theme.colors.secondary_active = rgba(0x474747ff).into();
                theme.font_family = ".AppleSystemUIFont".into();
            });
            cx.bind_keys([
                KeyBinding::new("cmd-o", ImportAudio, Some("Workspace")),
                KeyBinding::new(
                    "cmd-shift-a",
                    annotation_browser::ToggleAnnotationBrowser,
                    Some("Workspace"),
                ),
                KeyBinding::new("cmd-0", FitWaveform, Some("Workspace")),
                KeyBinding::new("space", TogglePlayback, Some("Workspace && !Input")),
                KeyBinding::new("cmd-q", Quit, None),
            ]);
            cx.bind_keys(crate::app::workspace::editing_bindings());
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.set_menus(vec![
                Menu {
                    name: "Autolight".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Import Audio", ImportAudio),
                        MenuItem::action("Fit Waveform", FitWaveform),
                        MenuItem::action("Play / Pause", TogglePlayback),
                        MenuItem::separator(),
                        MenuItem::action("Add Cue", AddCue),
                        MenuItem::action("Rename Cue", RenameCue),
                        MenuItem::action("Duplicate Cue", DuplicateCue),
                        MenuItem::action("Copy Cue", CopyCue),
                        MenuItem::action("Paste Cue At Playhead", PasteCue),
                        MenuItem::action("Undo Cue Edit", UndoCue),
                        MenuItem::action("Redo Cue Edit", RedoCue),
                        MenuItem::action("Delete Cue", DeleteCue),
                        MenuItem::separator(),
                        MenuItem::action("Quit Autolight", Quit),
                    ],
                },
                Menu {
                    name: "Window".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action(
                            "Annotations",
                            annotation_browser::ToggleAnnotationBrowser,
                        ),
                        MenuItem::action(
                            "Performance & Diagnostics",
                            crate::diagnostics::workspace::OpenDiagnostics,
                        ),
                    ],
                },
            ]);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1200.0), px(740.0)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Autolight".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(20.0), px(23.0))),
                }),
                window_background: WindowBackgroundAppearance::Blurred,
                window_min_size: Some(size(px(820.0), px(460.0))),
                app_id: Some("dev.autolight.gpui".into()),
                ..Default::default()
            };
            let (main_window, _) = gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| {
                    let mut workspace =
                        Workspace::new(window, cx, waveform_settings::Preferences::system());
                    workspace.perf.borrow_mut().enabled = profiling;
                    if let Some(path) = path {
                        workspace.import_path(path, cx);
                    }
                    workspace
                })
            })
            .expect("Could not open Autolight window");
            cx.on_window_closed(move |cx, closed| {
                if closed == main_window.window_id() || cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
}
