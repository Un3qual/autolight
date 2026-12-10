//! Keyboard routing and edit shortcuts.
use super::{
    AddCue, CopyCue, DeleteCue, DuplicateCue, PasteCue, RedoCue, RenameCue, TogglePlayback,
    UndoCue, Workspace,
};
use crate::app::workspace::Menu;
use gpui_kit::{Context, Window};

/// Startup and raw-key fallback use the same bindings and action handlers.
/// GPUI resolves registered actions before key-down capture; the fallback retains
/// repeat suppression and toolbar/menu priorities when no binding consumes a key.
pub(crate) fn editing_bindings() -> [gpui_kit::KeyBinding; 8] {
    use gpui_kit::KeyBinding;
    let context = Some("Workspace && !Input && !NumericControl");
    [
        KeyBinding::new("c", AddCue, context),
        KeyBinding::new("cmd-c", CopyCue, context),
        KeyBinding::new("cmd-v", PasteCue, context),
        KeyBinding::new("cmd-d", DuplicateCue, context),
        KeyBinding::new("f2", RenameCue, context),
        KeyBinding::new("cmd-z", UndoCue, context),
        KeyBinding::new("cmd-shift-z", RedoCue, context),
        KeyBinding::new("backspace", DeleteCue, context),
    ]
}

impl Workspace {
    pub(super) fn playback_key(
        &mut self,
        event: &gpui_kit::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape"
            && self.editors.eq.as_ref().is_some_and(|(_, e)| {
                [&e.frequency, &e.gain, &e.q]
                    .iter()
                    .any(|p| p.cancel_value_drag(window, cx))
            })
        {
            cx.stop_propagation();
            return;
        }
        if event.keystroke.key == "escape" && self.stop_eq_band_audition() {
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.eq_audition_key(event, window, cx) {
            return;
        }
        if window
            .context_stack()
            .iter()
            .any(|context| context.contains("NumericValueEdit"))
        {
            return;
        }
        if self
            .editors
            .eq
            .as_ref()
            .is_some_and(|(_, e)| e.graph_dragging())
            && event.keystroke.key == "escape"
        {
            self.cancel_eq_gesture(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.event_drag.is_some() {
            if event.keystroke.key == "escape" {
                self.cancel_event_drag();
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        if self.layer_edit.is_some() {
            if event.keystroke.key == "escape" {
                self.cancel_layer_edit();
                self.cancel_event_drag();
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        if self.annotation_browser.search_focused(window, cx)
            || self.annotation_browser.menu.is_some()
        {
            return;
        }
        let input_focused = window
            .context_stack()
            .iter()
            .any(|context| context.contains("Input") || context.contains("NumericControl"));
        if event.keystroke.modifiers.alt
            && matches!(event.keystroke.key.as_str(), "up" | "down")
            && !input_focused
            && self.renaming_cue.is_none()
            && self.layer_name.target.is_none()
            && self.menus.root.is_none()
        {
            self.layers
                .move_selected(if event.keystroke.key == "up" { -1 } else { 1 });
            self.history_changed(cx);
            cx.stop_propagation();
            return;
        }
        if self.layer_name.target.is_some() && event.keystroke.key == "escape" {
            self.layer_name.target = None;
            self.layer_name.error = None;
            self.focus.focus(window, cx);
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.renaming_cue.is_some() && event.keystroke.key == "escape" {
            self.renaming_cue = None;
            self.rename_error = None;
            self.focus.focus(window, cx);
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.grid_drag.is_some() && event.keystroke.key == "escape" {
            self.cancel_grid_drag(cx);
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.menus.root == Some(Menu::Grid) {
            if event.keystroke.key == "escape" {
                self.menus = Default::default();
                self.focus.focus(window, cx);
                cx.notify();
                cx.stop_propagation();
            }
            return;
        }
        if self.menus.root.is_some() {
            // The menu owns editing and transport keys until dismissed.
            if event.keystroke.key == "escape" {
                self.menus = Default::default();
                self.focus.focus(window, cx);
                cx.notify();
            }
            if matches!(
                event.keystroke.key.as_str(),
                "c" | "backspace" | "delete" | "escape"
            ) || event.keystroke.modifiers.platform
            {
                cx.stop_propagation();
            }
            return;
        }
        if input_focused || self.renaming_cue.is_some() || self.layer_name.target.is_some() {
            return;
        }
        // Forward Delete stays in the fallback so it observes the guards above.
        let mut keystroke = event.keystroke.clone();
        if keystroke.key == "delete" {
            keystroke.key = "backspace".into();
        }
        if let Some(binding) = editing_bindings().into_iter().find(|binding| {
            binding.match_keystrokes(std::slice::from_ref(&keystroke)) == Some(false)
        }) {
            if !event.is_held {
                window.dispatch_action(binding.action().boxed_clone(), cx);
            }
            cx.stop_propagation();
            return;
        }
        if event.keystroke.key == "escape"
            && event.keystroke.modifiers == gpui_kit::Modifiers::default()
        {
            if !event.is_held {
                if let Some(cues) = self.layers.active_cues_mut() {
                    cues.deselect();
                }
                self.layers.event = None;
                self.finish_scrub();
                self.follow_playback = false;
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        if event.keystroke.key == "space"
            && event.keystroke.modifiers == gpui_kit::Modifiers::default()
        {
            if !event.is_held {
                self.toggle_playback(&TogglePlayback, window, cx);
            }
            // Space remains the transport shortcut while a toolbar control has focus.
            cx.stop_propagation();
        }
    }
}
