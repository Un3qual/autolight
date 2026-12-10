use crate::app::workspace::Menu;
use crate::{
    annotations::cues::{CueColor, CueCopy, CueEditor},
    app::workspace::{
        AddCue, CopyCue, DeleteCue, DuplicateCue, PasteCue, RedoCue, RenameCue, UndoCue, Workspace,
    },
};
use gpui_kit::{ClipboardItem, Context, Window};

const CLIPBOARD_PREFIX: &str = "autolight-cue-v1:";

impl Workspace {
    fn cue_action_ready(&self) -> bool {
        self.sources.original_source().is_some()
            && !self.import.loading
            && self.menus.root != Some(Menu::Grid)
            && !matches!(self.menus.root, Some(Menu::Audio(_)))
            && !self.cue_gesture_active()
            && self.grid_drag.is_none()
            && self.event_drag.is_none()
    }
    pub fn begin_cue_rename(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.import.loading
            || self.menus.root == Some(Menu::Grid)
            || matches!(self.menus.root, Some(Menu::Audio(_)))
            || self.event_drag.is_some()
        {
            return;
        }
        self.cancel_cue_gesture();
        if !self.finish_cue_rename(false, window, cx) {
            return;
        }
        let Some(cues) = self.layers.active_cues_mut() else {
            return;
        };
        if !cues.select(id) {
            return;
        }
        let cue = cues.selected().expect("selected cue exists");
        let name = cue.name.clone();
        let start = cues.seconds(cue.start_frame);
        let end = cues.seconds(cue.end_frame);
        self.reveal_annotation_layer(window, cx);
        if end < self.viewport.start_seconds
            || start > self.viewport.start_seconds + self.width() / self.viewport.pixels_per_second
        {
            self.viewport.follow(start, self.width());
        }
        self.cancel_grid_drag(cx);
        self.finish_scrub();
        self.follow_playback = false;
        self.renaming_cue = Some(id);
        self.rename_error = None;
        self.inline_name.update(cx, |input, cx| {
            input.set_value(name, window, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        cx.notify();
    }
    pub(crate) fn rename_cue(
        &mut self,
        _: &RenameCue,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self
            .layers
            .active_cues()
            .and_then(|c| c.selected())
            .map(|cue| cue.id)
        {
            self.begin_cue_rename(id, window, cx);
        }
    }
    pub fn finish_cue_rename(
        &mut self,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = self.renaming_cue else {
            return true;
        };
        if self.import.loading {
            self.renaming_cue = None;
            self.rename_error = None;
            self.history_changed(cx);
            return true;
        }
        let Some(cues) = self.layers.active_cues_mut() else {
            self.renaming_cue = None;
            self.rename_error = None;
            return true;
        };
        let name = self.inline_name.read(cx).value();
        match cues.rename(id, &name) {
            Ok(_) => {
                self.renaming_cue = None;
                self.rename_error = None;
                if focus {
                    self.focus.focus(window, cx);
                }
                self.history_changed(cx);
                true
            }
            Err(error) => {
                self.rename_error = Some(error.into());
                self.history_changed(cx);
                false
            }
        }
    }
    pub fn color_cue(&mut self, color: CueColor, window: &mut Window, cx: &mut Context<Self>) {
        if !self.cue_action_ready() || !self.finish_cue_rename(false, window, cx) {
            return;
        }
        if self
            .layers
            .active_cues_mut()
            .is_some_and(|c| c.set_color(color))
        {
            self.follow_playback = false;
            self.history_changed(cx);
        }
    }
    pub(crate) fn copy_cue(&mut self, _: &CopyCue, window: &mut Window, cx: &mut Context<Self>) {
        if !self.cue_action_ready() || !self.finish_cue_rename(false, window, cx) {
            return;
        }
        self.record_history(cx);
        if let Some(copy) = self.layers.active_cues().and_then(|c| c.copy_selected())
            && let Ok(metadata) = serde_json::to_string(&copy)
        {
            cx.write_to_clipboard(ClipboardItem::new_string_with_metadata(
                copy.name,
                format!("{CLIPBOARD_PREFIX}{metadata}"),
            ));
        }
    }
    pub(crate) fn paste_cue(&mut self, _: &PasteCue, window: &mut Window, cx: &mut Context<Self>) {
        if !self.cue_action_ready() || !self.finish_cue_rename(false, window, cx) {
            return;
        }
        let copy = cx.read_from_clipboard().and_then(|item| {
            let metadata = item.metadata()?;
            // A cue can include the full provenance of a deeply nested audio chain.
            serde_json::from_str::<CueCopy>(metadata.strip_prefix(CLIPBOARD_PREFIX)?).ok()
        });
        let grid = self.snap_grid(window.modifiers().alt);
        if copy.is_some() {
            self.ensure_annotation_target();
        }
        if let Some(copy) = copy
            && self
                .layers
                .active_cues_mut()
                .and_then(|c| c.paste_at(&copy, self.preview_seconds, grid))
                .is_some()
        {
            self.reveal_annotation_layer(window, cx);
            self.follow_playback = false;
            self.focus.focus(window, cx);
        } else {
            self.inspector.error = Some("Copy a cue in Autolight first.".into());
        }
        self.history_changed(cx);
    }
    pub(crate) fn duplicate_cue(
        &mut self,
        _: &DuplicateCue,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.cue_action_ready() || !self.finish_cue_rename(false, window, cx) {
            return;
        }
        let grid = self.snap_grid(window.modifiers().alt);
        if self
            .layers
            .active_cues_mut()
            .and_then(|c| c.duplicate(grid))
            .is_some()
        {
            self.reveal_annotation_layer(window, cx);
            self.follow_playback = false;
            self.focus.focus(window, cx);
            self.history_changed(cx);
        }
    }
}

impl Workspace {
    pub(crate) fn cancel_cue_gesture(&mut self) {
        if let Some(cues) = self.layers.active_cues_mut() {
            cues.cancel();
        }
    }
    pub(crate) fn cue_gesture_active(&self) -> bool {
        self.layers.active_cues().is_some_and(CueEditor::active)
    }

    pub(crate) fn add_cue(&mut self, _: &AddCue, window: &mut Window, cx: &mut Context<Self>) {
        self.add_cue_with_bypass(window.modifiers().alt, window, cx);
    }
    pub(crate) fn add_cue_with_bypass(
        &mut self,
        bypass: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.import.loading
            || self.menus.root == Some(Menu::Grid)
            || self.event_drag.is_some()
            || !self.finish_cue_rename(false, window, cx)
        {
            return;
        }
        self.reveal_annotation_layer(window, cx);
        let grid = self.snap_grid(bypass);
        if let Some(cues) = self.layers.active_cues_mut() {
            cues.add_with_snap(self.preview_seconds, grid);
        }
        self.follow_playback = false;
        self.focus.focus(window, cx);
        self.history_changed(cx);
    }
    pub(crate) fn undo_cue(&mut self, _: &UndoCue, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_eq_gesture(window, cx);
        self.stop_eq_band_audition();
        self.undo_document(false, window, cx);
    }
    pub(crate) fn redo_cue(&mut self, _: &RedoCue, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_eq_gesture(window, cx);
        self.stop_eq_band_audition();
        self.undo_document(true, window, cx);
    }
    pub(crate) fn delete_cue(
        &mut self,
        _: &DeleteCue,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.import.loading
            || self.menus.root == Some(Menu::Grid)
            || self.event_drag.is_some()
            || !self.finish_cue_rename(false, window, cx)
        {
            return;
        }
        self.follow_playback = false;
        if let Some(cues) = self.layers.active_cues_mut() {
            cues.delete_selected();
        }
        self.focus.focus(window, cx);
        self.history_changed(cx);
    }

    pub fn apply_cue(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.import.loading {
            self.follow_playback = false;
            if let Some(cues) = self.layers.active_cues_mut()
                && self.inspector.apply(cues, cx).is_ok()
            {
                self.focus.focus(window, cx);
            }
        }
        self.history_changed(cx);
    }
}
