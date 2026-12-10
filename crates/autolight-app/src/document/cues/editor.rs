use super::{Cue, CueColor, CueCopy, CueEditor};
use autolight_analysis::beat_grid::BeatGrid;
use std::sync::Arc;

impl CueEditor {
    #[cfg(test)]
    pub(crate) fn document_revision(&self) -> u64 {
        self.revision
    }
    pub(crate) fn snapshot(&self) -> Self {
        Self {
            selection: self.selection,
            revision: self.revision,
            ..self.fork()
        }
    }
    pub(crate) fn restore_navigation(&mut self, current: Option<&Self>) {
        if let Some(current) = current {
            self.next_id = self.next_id.max(current.next_id);
            self.selection = current
                .selection
                .filter(|id| self.cues.iter().any(|c| c.id == *id));
        }
    }
    pub fn initialize_format(&mut self, frames: u64, rate: u32) {
        if self.rate == 0 {
            self.frames = frames;
            self.rate = rate;
        }
    }
    pub fn new(frames: u64, rate: u32) -> Self {
        Self {
            frames,
            rate,
            ..Self::default()
        }
    }
    pub fn fork(&self) -> Self {
        Self {
            frames: self.frames,
            rate: self.rate,
            next_id: self.next_id,
            cues: self.cues.clone(),
            ..Self::default()
        }
    }
    pub fn shares_items(&self, other: &Self) -> bool {
        self.rate == other.rate && Arc::ptr_eq(&self.cues, &other.cues)
    }
    pub fn items(&self) -> &[Cue] {
        &self.cues
    }
    pub fn selected_id(&self) -> Option<u64> {
        self.selection
    }
    pub fn selected(&self) -> Option<&Cue> {
        self.cues.iter().find(|cue| Some(cue.id) == self.selection)
    }
    pub fn seconds(&self, frame: u64) -> f64 {
        frame as f64 / self.rate.max(1) as f64
    }
    pub fn latest_start(&self, seconds: f64) -> Option<f64> {
        // Build once after edits; playback never scans every authored annotation per frame.
        let starts = self.starts.get_or_init(|| {
            let mut starts: Vec<_> = self.cues.iter().map(|cue| cue.start_frame).collect();
            starts.sort_unstable();
            starts
        });
        starts
            .partition_point(|frame| self.seconds(*frame) <= seconds)
            .checked_sub(1)
            .map(|i| self.seconds(starts[i]))
    }
    pub fn active(&self) -> bool {
        self.gesture.is_some()
    }
    pub(super) fn frame(&self, seconds: f64) -> Option<u64> {
        (self.frames > 0 && self.rate > 0 && seconds.is_finite()).then(|| {
            (seconds * self.rate as f64)
                .round()
                .clamp(0.0, self.frames as f64) as u64
        })
    }
    pub(super) fn new_cue(&mut self, start_frame: u64, end_frame: u64) -> Cue {
        self.starts.take();
        self.accepted_events.take();
        self.next_id += 1;
        Cue {
            id: self.next_id,
            name: format!("Cue {}", self.next_id),
            color: CueColor::default(),
            start_frame,
            end_frame,
            provenance: None,
        }
    }
    pub(super) fn replace(&mut self, id: u64, replacement: Option<Cue>) {
        self.starts.take();
        self.accepted_events.take();
        match (self.cues.iter().position(|cue| cue.id == id), replacement) {
            (Some(index), Some(cue)) => {
                if self.cues[index] != cue {
                    Arc::make_mut(&mut self.cues)[index] = cue;
                }
            }
            (Some(index), None) => {
                Arc::make_mut(&mut self.cues).remove(index);
            }
            (None, Some(cue)) => {
                let index = self.cues.partition_point(|existing| existing.id < id);
                Arc::make_mut(&mut self.cues).insert(index, cue);
            }
            (None, None) => {}
        }
    }
    pub(super) fn document_changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.starts.take();
        self.accepted_events.take();
    }
    pub fn add_with_snap(&mut self, seconds: f64, grid: Option<BeatGrid>) -> Option<u64> {
        let frame = self.frame(seconds)?;
        self.cancel();
        let length = (u64::from(self.rate) * 2).min(self.frames);
        let start = frame.min(self.frames - length);
        let (start, end) = if let Some(grid) = grid {
            self.snapped_range(start, start + length, grid)
        } else {
            (start, start + length)
        };
        let cue = self.new_cue(start, end);
        self.selection = Some(cue.id);
        Arc::make_mut(&mut self.cues).push(cue);
        self.document_changed();
        self.selection
    }
    pub fn add_point(&mut self, seconds: f64, grid: Option<BeatGrid>) -> Option<u64> {
        let frame = self.frame(seconds)?;
        let frame = grid.map_or(frame, |grid| grid.snap_frame(frame, self.rate, self.frames));
        self.cancel();
        let cue = self.new_cue(frame, frame);
        self.selection = Some(cue.id);
        Arc::make_mut(&mut self.cues).push(cue);
        self.document_changed();
        self.selection
    }
}

impl CueEditor {
    pub fn deselect(&mut self) {
        self.cancel();
        self.selection = None;
    }
    pub fn select(&mut self, id: u64) -> bool {
        self.cancel();
        if self.cues.iter().any(|cue| cue.id == id) {
            self.selection = Some(id);
            true
        } else {
            false
        }
    }
    pub fn rename(&mut self, id: u64, name: &str) -> Result<bool, &'static str> {
        if self.active() {
            return Err("Finish the drag before editing.");
        }
        let name = valid_name(name)?;
        let index = self
            .cues
            .iter()
            .position(|cue| cue.id == id)
            .ok_or("Select a cue first.")?;
        if self.cues[index].name == name {
            return Ok(false);
        }
        name.clone_into(&mut Arc::make_mut(&mut self.cues)[index].name);
        self.document_changed();
        Ok(true)
    }
    pub fn set_color(&mut self, color: CueColor) -> bool {
        if self.active() {
            return false;
        }
        let Some(index) = self
            .cues
            .iter()
            .position(|cue| Some(cue.id) == self.selection)
        else {
            return false;
        };
        if self.cues[index].color == color {
            return false;
        }
        Arc::make_mut(&mut self.cues)[index].color = color;
        self.document_changed();
        true
    }
    pub fn copy_selected(&self) -> Option<CueCopy> {
        if self.active() {
            return None;
        }
        let cue = self.selected()?;
        Some(CueCopy {
            name: cue.name.clone(),
            color: cue.color,
            duration_frames: cue.end_frame - cue.start_frame,
            rate: self.rate,
            point: cue.is_point(),
            provenance: cue.provenance.clone(),
        })
    }
    pub fn duplicate(&mut self, grid: Option<BeatGrid>) -> Option<u64> {
        if self.active() {
            return None;
        }
        let copy = self.copy_selected()?;
        let end = self.selected()?.end_frame;
        let start = grid.map_or(end, |grid| {
            let nearest = grid.snap_frame(end, self.rate, self.frames);
            if nearest < end {
                grid.neighbor_frame(end, true, self.rate, self.frames)
            } else {
                nearest
            }
        });
        self.paste_at(&copy, self.seconds(start), None)
    }
    pub fn paste_at(
        &mut self,
        copy: &CueCopy,
        seconds: f64,
        grid: Option<BeatGrid>,
    ) -> Option<u64> {
        let frame = self.frame(seconds)?;
        valid_name(&copy.name).ok()?;
        if copy.rate == 0
            || (copy.duration_frames == 0 && !copy.point)
            || (copy.point && copy.duration_frames != 0)
        {
            return None;
        }
        let length = if copy.point {
            0
        } else {
            ((u128::from(copy.duration_frames) * u128::from(self.rate) + u128::from(copy.rate) / 2)
                / u128::from(copy.rate))
            .clamp(1, u128::from(self.frames)) as u64
        };
        let start = grid
            .map_or(frame, |grid| grid.snap_frame(frame, self.rate, self.frames))
            .min(self.frames - length);
        self.cancel();
        let mut cue = self.new_cue(start, start + length);
        copy.name.trim().clone_into(&mut cue.name);
        cue.color = copy.color;
        cue.provenance = copy.provenance.clone();
        self.selection = Some(cue.id);
        Arc::make_mut(&mut self.cues).push(cue);
        self.document_changed();
        self.selection
    }
    pub fn delete_selected(&mut self) {
        self.cancel();
        if let Some(id) = self.selected().map(|cue| cue.id) {
            self.replace(id, None);
            self.selection = None;
            self.document_changed();
        }
    }
    pub fn edit_selected(
        &mut self,
        name: &str,
        start: f64,
        end: f64,
    ) -> Result<bool, &'static str> {
        if self.active() {
            return Err("Finish the drag before editing.");
        }
        let index = self
            .cues
            .iter()
            .position(|cue| Some(cue.id) == self.selection)
            .ok_or("Select a cue first.")?;
        let point = self.cues[index].is_point();
        let name = valid_name(name)?;
        let end = if point { start } else { end };
        if !start.is_finite()
            || !end.is_finite()
            || start < 0.0
            || (end * self.rate as f64).round() > self.frames as f64
            || (if point { start > end } else { start >= end })
        {
            return Err("Times must be inside the audio, with end after start.");
        }
        let start_frame = self.frame(start).ok_or("No audio loaded.")?;
        let end_frame = self.frame(end).ok_or("No audio loaded.")?;
        if !point && start_frame >= end_frame {
            return Err("A cue needs at least one audio frame.");
        }
        let cue = &self.cues[index];
        if cue.name == name && cue.start_frame == start_frame && cue.end_frame == end_frame {
            return Ok(false);
        }
        let cue = &mut Arc::make_mut(&mut self.cues)[index];
        name.clone_into(&mut cue.name);
        cue.start_frame = start_frame;
        cue.end_frame = end_frame;
        self.document_changed();
        Ok(true)
    }
}

pub(super) fn valid_name(name: &str) -> Result<&str, &'static str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        Err("Use a cue name of 1–80 characters.")
    } else {
        Ok(name)
    }
}
