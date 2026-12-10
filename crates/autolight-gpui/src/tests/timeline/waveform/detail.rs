use crate::layers::LayerId;
use crate::processing::inputs::audio::{AudioInput, SourceKey, SourceSnapshot};
fn key() -> SourceKey {
    SourceKey {
        track: 1,
        provider: AudioInput::Original,
        generation: 1,
    }
}
fn snapshot(source: Arc<WaveformSource>) -> Arc<SourceSnapshot> {
    Arc::new(SourceSnapshot {
        key: key(),
        name: "Original".into(),
        source,
        separation: None,
        filter: None,
        stem: None,
        lineage: Vec::new().into(),
        applied_input: None,
    })
}
use super::*;
use autolight_audio::{
    test_support::DetailFixture as Fixture, viewport::Viewport, waveform::detail::read_tile,
};
use std::sync::Arc;

#[test]
fn retina_resolution_and_source_edges_bound_requests() {
    let file = Fixture::new(100000);
    let source = file.source();
    let view = Viewport {
        start_seconds: 0.0,
        pixels_per_second: 4096.0,
        duration_seconds: source.duration_seconds(),
    };
    assert_eq!(detail_resolution(&source, &view, 1.0), 8);
    assert_eq!(detail_resolution(&source, &view, 2.0), 4);
    let mut cache = DetailCache::default();
    cache.set_sources(vec![snapshot(source)]);
    cache.request(&view, 1000.0, 2.0);
    let load = cache.next_batch().unwrap().pop().unwrap();
    assert_eq!(load.index, 0);
    assert!(cache.next_batch().is_none());
}

#[test]
fn latest_view_replaces_pending_work_and_cached_tiles_are_reused() {
    let file = Fixture::new(100000);
    let source = file.source();
    let mut cache = DetailCache::default();
    cache.set_sources(vec![snapshot(source.clone())]);
    let mut view = Viewport::new(source.duration_seconds(), 100.0);
    view.pixels_per_second = 4096.0;
    cache.request(&view, 100.0, 2.0);
    let first = cache.next_batch().unwrap().pop().unwrap();
    view.start_seconds = 0.8;
    cache.request(&view, 100.0, 2.0);
    cache.finish(&first, read_tile(&first.source, first.index));
    let next = cache.next_batch().unwrap().pop().unwrap();
    assert_eq!(next.index, 2);
    cache.finish(&next, read_tile(&next.source, next.index));
    assert!(cache.next_batch().is_none());
    view.start_seconds = 0.0;
    cache.request(&view, 100.0, 2.0);
    assert!(cache.next_batch().is_none());
    assert_eq!(
        cache.peak(key(), 3, 1),
        Some(Peak {
            min: -0.5,
            max: 0.5
        })
    );
}

#[test]
fn source_replacement_rejects_old_tiles_and_errors_do_not_loop() {
    let first_file = Fixture::new(100000);
    let second_file = Fixture::new(20000);
    let first_source = first_file.source();
    let second_source = second_file.source();
    let mut cache = DetailCache::default();
    cache.set_sources(vec![snapshot(first_source.clone())]);
    let mut view = Viewport::new(first_source.duration_seconds(), 100.0);
    view.pixels_per_second = 4096.0;
    cache.request(&view, 100.0, 2.0);
    let old = cache.next_batch().unwrap().pop().unwrap();
    let mut replacement = snapshot(second_source);
    Arc::make_mut(&mut replacement).key.generation += 1;
    cache.set_sources(vec![replacement]);
    cache.request(&view, 100.0, 2.0);
    assert!(cache.next_batch().is_none()); // The earlier batch still owns its work.
    cache.finish(&old, read_tile(&old.source, old.index));
    assert_eq!(cache.retained_bytes(), 0);
    let current = cache.next_batch().unwrap().pop().unwrap();
    cache.finish(&current, Err("unreadable tile".into()));
    for _ in 0..10 {
        cache.request(&view, 100.0, 2.0);
        assert!(cache.next_batch().is_none());
    }
    assert_eq!(cache.error.as_deref(), Some("unreadable tile"));
}

#[test]
fn lru_evicts_old_detail_and_wide_views_do_not_thrash() {
    let file = Fixture::new(700000);
    let source = file.source();
    let mut cache = DetailCache::default();
    cache.set_sources(vec![snapshot(source.clone())]);
    let mut view = Viewport::new(source.duration_seconds(), 100.0);
    view.pixels_per_second = 4096.0;
    for index in 0..40 {
        view.start_seconds = index as f64 * 16384.0 / 48000.0;
        cache.request(&view, 100.0, 2.0);
        let load = cache.next_batch().unwrap().pop().unwrap();
        cache.finish(&load, read_tile(&load.source, load.index));
        assert!(cache.retained_bytes() <= 8 * 1024 * 1024);
    }
    assert!(cache.peak(key(), 3, 1).is_none());
    assert!(cache.peak(key(), 39 * 16384 + 3, 1).is_some());
    view.start_seconds = 0.0;
    cache.request(&view, 1_000_000.0, 2.0);
    assert!(cache.next_batch().is_none());
}

#[test]
fn revisiting_an_interior_tile_refreshes_its_lru_age() {
    let file = Fixture::new(750000);
    let source = file.source();
    let mut cache = DetailCache::default();
    cache.set_sources(vec![snapshot(source.clone())]);
    let mut view = Viewport::new(source.duration_seconds(), 100.0);
    view.pixels_per_second = 4096.0;
    for index in 0..32 {
        view.start_seconds = index as f64 * 16384.0 / 48000.0;
        cache.request(&view, 100.0, 2.0);
        let load = cache.next_batch().unwrap().pop().unwrap();
        cache.finish(&load, read_tile(&source, index));
    }
    view.start_seconds = 10.0 * 16384.0 / 48000.0;
    cache.request(&view, 100.0, 2.0);
    assert!(cache.next_batch().is_none());
    for index in 32..43 {
        view.start_seconds = index as f64 * 16384.0 / 48000.0;
        cache.request(&view, 100.0, 2.0);
        let load = cache.next_batch().unwrap().pop().unwrap();
        cache.finish(&load, read_tile(&source, index));
    }
    assert!(cache.peak(key(), 10 * 16384 + 3, 1).is_some());
}

#[test]
fn visible_rendering_separates_old_bin_transients_and_uses_retina_scale() {
    let file = Fixture::new(48000);
    let source = file.source();
    let mut cache = DetailCache::default();
    cache.set_sources(vec![snapshot(source.clone())]);
    let mut view = Viewport::new(1.0, 100.0);
    view.pixels_per_second = 4096.0;
    cache.request(&view, 100.0, 2.0);
    let load = cache.next_batch().unwrap().pop().unwrap();
    cache.finish(&load, read_tile(&source, 0));
    let mut bins = Vec::new();
    for_visible_peaks(
        key(),
        &source,
        &cache,
        &view,
        100.0,
        2.0,
        |start, end, peak| bins.push((start, end, peak)),
    );
    assert_eq!(
        bins[0],
        (
            0,
            4,
            Peak {
                min: -0.5,
                max: 0.5
            }
        )
    );
    assert_eq!(bins[1], (4, 8, Peak { min: 0.0, max: 0.0 }));
    assert_eq!(
        bins[6],
        (
            24,
            28,
            Peak {
                min: -0.25,
                max: 0.25
            }
        )
    );
    assert!(bins.len() < 400);
    bins.clear();
    for_visible_peaks(
        key(),
        &source,
        &cache,
        &view,
        100.0,
        1.0,
        |start, end, peak| bins.push((start, end, peak)),
    );
    assert_eq!(bins[0].1, 8);
    let empty = DetailCache::default();
    bins.clear();
    for_visible_peaks(
        key(),
        &source,
        &empty,
        &view,
        100.0,
        2.0,
        |start, end, peak| bins.push((start, end, peak)),
    );
    assert_eq!(bins[0].1, 64);
    assert_eq!(
        bins[0].2,
        Peak {
            min: -0.5,
            max: 0.5
        }
    );
}
#[test]
fn distinct_sources_have_distinct_tiles_under_one_budget() {
    let file = Fixture::new(750000);
    let source = file.source();
    let (_dir, tone) = crate::tests::support::pcm_fixture(1, 750000);
    let tone = Arc::new(tone);
    let mut second = snapshot(tone.clone());
    Arc::make_mut(&mut second).key.provider = AudioInput::Layer(LayerId::Audio);
    let mut cache = DetailCache::default();
    cache.set_sources(vec![snapshot(source.clone()), second.clone()]);
    let mut view = Viewport::new(source.duration_seconds(), 100.0);
    view.pixels_per_second = 4096.0;
    for index in 0..40 {
        view.start_seconds = index as f64 * 16384.0 / 48000.0;
        cache.request(&view, 100.0, 2.0);
        while let Some(batch) = cache.next_batch() {
            for load in batch {
                cache.finish(&load, read_tile(&load.source, load.index));
            }
        }
        assert!(cache.retained_bytes() <= BUDGET);
    }
    let frame = 39 * 16384 + 3;
    assert_ne!(
        cache.peak(key(), frame, 1),
        cache.peak(second.key, frame, 1)
    );
    let old = second.key;
    Arc::make_mut(&mut second).key.generation += 1;
    cache.set_sources(vec![snapshot(source), second]);
    assert!(cache.peak(old, frame, 1).is_none());
}

#[test]
fn batch6_detail_paint_resolves_a_tile_once_per_contiguous_run() {
    let file = Fixture::new(48000);
    let source = file.source();
    let mut cache = DetailCache::default();
    cache.set_sources(vec![snapshot(source.clone())]);
    let mut view = Viewport::new(1.0, 100.0);
    view.pixels_per_second = 4096.0;
    cache.request(&view, 100.0, 2.0);
    let load = cache.next_batch().unwrap().pop().unwrap();
    cache.finish(&load, read_tile(&source, 0));
    cache.tile_lookups.set(0);
    let mut peaks = Vec::new();
    for_visible_peaks(key(), &source, &cache, &view, 100.0, 2.0, |a, b, p| {
        peaks.push((a, b, p))
    });
    assert!(peaks.len() > 100);
    assert_eq!(cache.tile_lookups.get(), 1);
}

#[gpui_kit::test]
fn batch6_detail_hidden_row_retains_tiles_without_scheduling_reads(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (view, cx, _) = crate::tests::support::setup(cx);
    let file = Fixture::new(100000);
    let source = file.source();
    view.update(cx, |v, cx| {
        v.sources.set_original(1, source.clone());
        v.viewport = Viewport::new(source.duration_seconds(), v.width());
        v.viewport.pixels_per_second = 4096.0;
        v.prepare_detail(v.width(), 2.0, cx);
    });
    cx.run_until_parked();
    let tile = view.read_with(cx, |v, _| v.detail.borrow().tiles[0].1.clone());
    view.update(cx, |v, cx| {
        v.layers
            .test_records_mut()
            .iter_mut()
            .find(|r| r.id == LayerId::Audio)
            .unwrap()
            .header
            .collapsed = true;
        v.prepare_detail(v.width(), 2.0, cx);
        let mut cache = v.detail.borrow_mut();
        assert!(cache.retained_bytes() > 0);
        assert!(cache.next_batch().is_none());
    });
    view.update(cx, |v, cx| {
        v.layers
            .test_records_mut()
            .iter_mut()
            .find(|r| r.id == LayerId::Audio)
            .unwrap()
            .header
            .collapsed = false;
        v.prepare_detail(v.width(), 2.0, cx);
        let mut cache = v.detail.borrow_mut();
        assert!(cache.next_batch().is_none());
        assert!(
            cache
                .tiles
                .iter()
                .any(|(_, current)| Arc::ptr_eq(current, &tile))
        );
    });
}

#[test]
fn diagnostics_waveform_detail_acceptance_rejects_a_replaced_source() {
    let file = Fixture::new(100000);
    let source = file.source();
    let mut cache = DetailCache::default();
    cache.set_sources(vec![snapshot(source.clone())]);
    let mut view = Viewport::new(source.duration_seconds(), 100.0);
    view.pixels_per_second = 4096.0;
    cache.request(&view, 100.0, 2.0);
    let work = cache.next_batch().unwrap().pop().unwrap();
    let mut replacement = snapshot(source);
    Arc::make_mut(&mut replacement).key.generation += 1;
    cache.set_sources(vec![replacement]);
    assert!(!cache.finish(&work, read_tile(&work.source, work.index)));
}

#[test]
fn detail_batch_retires_every_read_before_admitting_more_work() {
    let file = Fixture::new(240000);
    let source = file.source();
    let mut other = snapshot(source.clone());
    Arc::make_mut(&mut other).key.provider = AudioInput::Layer(LayerId::Audio);
    let mut cache = DetailCache::default();
    cache.set_sources(vec![snapshot(source.clone()), other]);
    let mut view = Viewport::new(source.duration_seconds(), 7000.0);
    view.pixels_per_second = 4096.0;
    cache.request(&view, 7000.0, 2.0);
    let mut batch = cache.next_batch().unwrap();
    assert!(
        batch.len() > 1,
        "independent reads must share a foreground return"
    );
    assert!(batch.len() <= 8, "in-flight tile storage must stay bounded");
    let first = batch.pop().unwrap();
    cache.finish(&first, read_tile(&first.source, first.index));
    assert!(
        cache.next_batch().is_none(),
        "the remaining batch is still running"
    );
    for load in batch.into_iter().rev() {
        cache.finish(&load, read_tile(&load.source, load.index));
    }
    while let Some(batch) = cache.next_batch() {
        assert!(batch.len() <= 8);
        for load in batch {
            assert!(cache.finish(&load, read_tile(&load.source, load.index)));
        }
    }
    assert_eq!(cache.tiles.len(), 12);
    assert!(cache.retained_bytes() <= BUDGET);
}

#[test]
fn detail_batch_rejects_replaced_inputs_without_losing_other_results() {
    let file = Fixture::new(100000);
    let source = file.source();
    let mut other = snapshot(source.clone());
    Arc::make_mut(&mut other).key.provider = AudioInput::Layer(LayerId::Audio);
    let mut cache = DetailCache::default();
    cache.set_sources(vec![snapshot(source.clone()), other.clone()]);
    let mut view = Viewport::new(source.duration_seconds(), 100.0);
    view.pixels_per_second = 4096.0;
    cache.request(&view, 100.0, 2.0);
    let batch = cache.next_batch().unwrap();
    assert_eq!(batch.len(), 2);
    let mut replacement = snapshot(source);
    Arc::make_mut(&mut replacement).key.generation += 1;
    cache.set_sources(vec![replacement, other.clone()]);
    cache.request(&view, 100.0, 2.0);
    for load in batch {
        if load.key == key() {
            assert!(!cache.finish(&load, Err("obsolete source failure".into())));
        } else {
            assert!(cache.finish(&load, read_tile(&load.source, load.index)));
        }
    }
    assert!(cache.error.is_none());
    assert!(cache.peak(other.key, 3, 1).is_some());
    let batch = cache.next_batch().unwrap();
    assert_eq!(batch.len(), 1);
    cache.finish(&batch[0], Err("current source failure".into()));
    assert_eq!(cache.error.as_deref(), Some("current source failure"));
    assert!(cache.next_batch().is_none());
    assert!(cache.peak(other.key, 3, 1).is_some());
}
