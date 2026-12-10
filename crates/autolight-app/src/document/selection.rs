use crate::document::layers::LayerId;
use std::{ops::Range, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
pub struct EventSelection {
    pub layer: LayerId,
    pub run: u64,
    pub anchor: usize,
    // Disjoint sorted ranges keep even a whole song's selection small.
    pub ranges: Arc<Vec<Range<usize>>>,
}
impl EventSelection {
    pub fn single(layer: LayerId, run: u64, index: usize) -> Self {
        Self {
            layer,
            run,
            anchor: index,
            ranges: Arc::new(std::iter::once(index..index + 1).collect()),
        }
    }
    pub fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.ranges.iter().flat_map(|r| r.clone())
    }
    pub fn count(&self) -> usize {
        self.ranges.iter().map(|r| r.end - r.start).sum()
    }
    pub fn contains(&self, index: usize) -> bool {
        let i = self.ranges.partition_point(|r| r.end <= index);
        self.ranges.get(i).is_some_and(|r| r.start <= index)
    }
    pub fn visible<'a>(
        &'a self,
        events: &'a [f32],
        start: f64,
        pps: f64,
        width: f64,
    ) -> impl Iterator<Item = (usize, f64)> + 'a {
        let left = events.partition_point(|t| f64::from(*t) < start);
        let right = events.partition_point(|t| f64::from(*t) <= start + width / pps);
        let mut bucket = None;
        self.ranges
            .iter()
            .flat_map(move |r| r.start.max(left)..r.end.min(right))
            .filter_map(move |i| {
                let x = (f64::from(events[i]) - start) * pps;
                let next = (x / 4.0).floor() as i64;
                if bucket == Some(next) {
                    return None;
                }
                bucket = Some(next);
                Some((i, x))
            })
    }
    pub fn replace_range(&mut self, range: Range<usize>, additive: bool) {
        let ranges = Arc::make_mut(&mut self.ranges);
        if !additive {
            ranges.clear();
        }
        if range.is_empty() {
            return;
        }
        ranges.push(range);
        ranges.sort_unstable_by_key(|r| r.start);
        ranges.dedup_by(|later, earlier| {
            if earlier.end >= later.start {
                earlier.end = earlier.end.max(later.end);
                true
            } else {
                false
            }
        });
    }
    pub fn toggle(&mut self, index: usize) {
        if !self.contains(index) {
            self.replace_range(index..index + 1, true);
        } else {
            let ranges = Arc::make_mut(&mut self.ranges);
            let i = ranges.partition_point(|r| r.end <= index);
            let range = ranges[i].clone();
            let pieces = [range.start..index, index + 1..range.end];
            let pieces =
                &pieces[usize::from(range.start == index)..2 - usize::from(index + 1 == range.end)];
            ranges.splice(i..=i, pieces.iter().cloned());
        }
        self.anchor = index;
    }
}
