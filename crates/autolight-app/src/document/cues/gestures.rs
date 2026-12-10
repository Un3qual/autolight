use super::{CueEditor, CuePart, Gesture};
use autolight_analysis::beat_grid::BeatGrid;
use std::sync::Arc;

impl CueEditor {
    pub fn begin_with_snap(
        &mut self,
        hit: Option<(u64, CuePart)>,
        seconds: f64,
        grid: Option<BeatGrid>,
    ) {
        let Some(anchor) = self.frame(seconds) else {
            return;
        };
        self.cancel();
        let selection = self.selection;
        let (id, before, part) = if let Some((id, part)) = hit {
            let Some(cue) = self.cues.iter().find(|cue| cue.id == id).cloned() else {
                return;
            };
            let part = if cue.is_point() { CuePart::Move } else { part };
            (id, Some(cue), Some(part))
        } else {
            let (start, end) = if let Some(grid) = grid {
                self.snapped_range(anchor, anchor, grid)
            } else {
                let start = anchor.min(self.frames - 1);
                (start, start + 1)
            };
            let cue = self.new_cue(start, end);
            let id = cue.id;
            Arc::make_mut(&mut self.cues).push(cue);
            (id, None, None)
        };
        self.selection = Some(id);
        self.gesture = Some(Gesture {
            id,
            before,
            part,
            anchor,
            selection,
        });
    }
    pub(super) fn snapped_range(&self, anchor: u64, frame: u64, grid: BeatGrid) -> (u64, u64) {
        let backwards = frame < anchor;
        let anchor = grid.snap_frame(anchor, self.rate, self.frames);
        let frame = grid.snap_frame(frame, self.rate, self.frames);
        if anchor != frame {
            return (anchor.min(frame), anchor.max(frame));
        }
        if backwards && anchor > 0 {
            return (
                grid.neighbor_frame(anchor, false, self.rate, self.frames),
                anchor,
            );
        }
        let next = grid.neighbor_frame(anchor, true, self.rate, self.frames);
        if next > anchor {
            (anchor, next)
        } else {
            (
                grid.neighbor_frame(anchor, false, self.rate, self.frames),
                anchor,
            )
        }
    }
    pub fn drag_to_with_snap(&mut self, seconds: f64, grid: Option<BeatGrid>) {
        self.starts.take();
        let Some(frame) = self.frame(seconds) else {
            return;
        };
        let Some(gesture) = &self.gesture else {
            return;
        };
        let range = if gesture.before.is_none() {
            grid.map(|grid| self.snapped_range(gesture.anchor, frame, grid))
        } else {
            None
        };
        let Some(cue) = Arc::make_mut(&mut self.cues)
            .iter_mut()
            .find(|cue| cue.id == gesture.id)
        else {
            return;
        };
        if let Some(before) = &gesture.before {
            if frame == gesture.anchor {
                *cue = before.clone();
                return;
            }
            let edge = |original: u64| {
                let proposed = (i128::from(original) + i128::from(frame)
                    - i128::from(gesture.anchor))
                .clamp(0, i128::from(self.frames)) as u64;
                grid.map_or(proposed, |grid| {
                    grid.snap_frame(proposed, self.rate, self.frames)
                })
            };
            match gesture.part {
                Some(CuePart::Move) => {
                    let length = before.end_frame - before.start_frame;
                    let start = edge(before.start_frame).min(self.frames - length);
                    cue.start_frame = start;
                    cue.end_frame = start + length;
                }
                Some(CuePart::Start) => {
                    cue.start_frame = edge(before.start_frame).min(before.end_frame - 1);
                }
                Some(CuePart::End) => {
                    cue.end_frame = edge(before.end_frame).max(before.start_frame + 1);
                }
                None => {}
            }
        } else if let Some((start, end)) = range {
            cue.start_frame = start;
            cue.end_frame = end;
        } else {
            cue.start_frame = gesture.anchor.min(frame).min(self.frames - 1);
            cue.end_frame = gesture.anchor.max(frame).max(cue.start_frame + 1);
        }
    }
    pub fn commit(&mut self) {
        if let Some(gesture) = self.gesture.take()
            && gesture.before.as_ref() != self.cues.iter().find(|cue| cue.id == gesture.id)
        {
            self.document_changed();
        }
    }
    pub fn cancel(&mut self) {
        if let Some(gesture) = self.gesture.take() {
            self.replace(gesture.id, gesture.before);
            self.selection = gesture.selection;
        }
    }
}
