use crate::{
    layers::{LayerId, LayerKind},
    processing::inputs::audio::{AudioInput, SourceKey, SourceSnapshot},
    timeline::spectrogram::{cache::*, *},
};
use autolight_audio::{test_support::AudioFixture, viewport::Viewport};
use std::sync::Arc;
use std::sync::atomic::Ordering;
fn row(f: &AudioFixture, id: LayerId, generation: u64) -> ViewRequest {
    ViewRequest {
        layer: id,
        source: Arc::new(SourceSnapshot {
            key: SourceKey {
                track: 1,
                provider: AudioInput::Original,
                generation,
            },
            name: "Test".into(),
            source: f.source.clone(),
            separation: None,
            filter: None,
            stem: None,
            lineage: vec![].into(),
            applied_input: None,
        }),
        settings: Settings {
            compute: ComputeSettings {
                fft_size: 256,
                ..Default::default()
            },
            ..Default::default()
        },
        height: 64,
        scale_bits: 1.0_f32.to_bits(),
    }
}
fn view() -> Viewport {
    Viewport {
        start_seconds: 0.0,
        pixels_per_second: 256.0,
        duration_seconds: 32.0,
    }
}

#[test]
#[ignore = "paired release spectrogram demand pricing probe"]
fn spectrogram_plan_timing() {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let fixture = AudioFixture::new(8192, 1, 500_000, |_, _| 0.0);
    for (label, count, height) in [("single", 1, 64), ("dense", 24, 1024), ("budget", 24, 4096)] {
        let rows = (0..count)
            .map(|index| {
                let mut row = row(
                    &fixture,
                    LayerId::new(LayerKind::Audio, index + 1),
                    index % 6 + 1,
                );
                row.height = height - index as u32;
                row
            })
            .collect::<Vec<_>>();
        let mut cache = Cache::default();
        let mut viewport = view();
        viewport.pixels_per_second = 55.0;
        let mut first = true;
        crate::tests::support::measure::measure(&format!("spectrogram-plan-{label}"), 500, || {
            viewport.start_seconds = if first { 11.0 } else { 17.0 };
            first = !first;
            cache.request(rows.clone(), &viewport, 700.0);
        });
        let mut digest = DefaultHasher::new();
        cache.wanted.hash(&mut digest);
        eprintln!(
            "WANTED {label} count={} ordered={:016x}",
            cache.wanted.len(),
            digest.finish()
        );
        assert!(!cache.wanted.is_empty());
    }
}

#[test]
#[ignore = "paired release spectrogram demand reuse probe"]
fn spectrogram_demand_reuse_timing() {
    let fixture = AudioFixture::new(8192, 1, 500_000, |_, _| 0.0);
    let rows = (0..24)
        .map(|index| {
            let mut row = row(
                &fixture,
                LayerId::new(LayerKind::Audio, index + 1),
                index % 6 + 1,
            );
            row.height = 1024 - index as u32;
            row
        })
        .collect::<Vec<_>>();
    for (label, pan_every) in [("steady", 0), ("mixed", 4)] {
        let mut cache = Cache::default();
        let mut viewport = view();
        viewport.start_seconds = 11.0;
        viewport.pixels_per_second = 55.0;
        let mut calls = 0_usize;
        crate::tests::support::measure::measure(
            &format!("spectrogram-demand-{label}"),
            1000,
            || {
                calls += 1;
                if pan_every > 0 && calls.is_multiple_of(pan_every) {
                    viewport.start_seconds = 28.0 - viewport.start_seconds;
                }
                cache.request(rows.clone(), &viewport, 700.0);
            },
        );
        assert!(!cache.wanted.is_empty());
    }
}

fn finish(c: &mut Cache) {
    for _ in 0..4096 {
        let mut worked = false;
        let (spectral, raster) = c.retained_bytes();
        assert!(spectral <= 64 * 1024 * 1024 && raster <= 32 * 1024 * 1024);
        if !c.drain_evicted().is_empty() {
            worked = true;
        }
        if let Some(w) = c.next_spectral() {
            let result = autolight_audio::spectrogram::read_tile(
                &w.source,
                w.key.tile_key(),
                &w.cancel,
                &w.progress,
            );
            c.finish_spectral(&w, result);
            worked = true;
        }
        if let Some(w) = c.next_raster() {
            let result = raster::render(&w.tile, w.key, w.sample_rate, &w.cancel);
            c.finish_raster(&w, result);
            worked = true;
        }
        if !worked {
            return;
        }
    }
    panic!("cache did not settle");
}
#[test]
fn spectrogram_cache_frequency_range_replacement_swaps_visible_tiles_together() {
    let f = AudioFixture::new(8192, 1, 30000, |n, _| (n as f32 * 0.1).sin());
    let mut c = Cache::default();
    let mut a = row(&f, LayerId::Audio, 1);
    c.request(vec![a.clone()], &view(), 1024.0);
    finish(&mut c);
    let old: Vec<_> = c
        .images(LayerId::Audio)
        .into_iter()
        .map(|t| t.image.id)
        .collect();
    let old_display = c.display(LayerId::Audio).unwrap();
    assert!(old.len() > 1);
    a.settings.display.min_millihz = 100_000;
    a.settings.display.max_millihz = 2_000_000;
    c.request(vec![a], &view(), 1024.0);
    let work = c.next_raster().unwrap();
    c.finish_raster(
        &work,
        raster::render(&work.tile, work.key, work.sample_rate, &work.cancel),
    );
    assert!(c.pending(LayerId::Audio));
    assert_eq!(c.display(LayerId::Audio), Some(old_display));
    assert_eq!(
        c.images(LayerId::Audio)
            .into_iter()
            .map(|t| t.image.id)
            .collect::<Vec<_>>(),
        old,
        "one completed tile must not expose a mixture of frequency ranges"
    );
    finish(&mut c);
    assert!(!c.pending(LayerId::Audio));
    let displayed = c.display(LayerId::Audio).unwrap();
    assert_eq!(displayed.min_millihz, 100_000);
    assert_eq!(displayed.max_millihz, 2_000_000);
    assert!(
        c.images(LayerId::Audio)
            .iter()
            .all(|t| !old.contains(&t.image.id))
    );
}

#[test]
fn spectrogram_cache_keeps_last_completed_view_during_rapid_settings_updates() {
    let f = AudioFixture::new(8192, 1, 30000, |n, _| (n as f32 * 0.1).sin());
    let mut c = Cache::default();
    let mut a = row(&f, LayerId::Audio, 1);
    c.request(vec![a.clone()], &view(), 1024.0);
    finish(&mut c);
    let old: Vec<_> = c
        .images(LayerId::Audio)
        .into_iter()
        .map(|t| t.image.id)
        .collect();
    a.settings.display.gain_db = 12;
    c.request(vec![a.clone()], &view(), 1024.0);
    assert!(c.pending(LayerId::Audio));
    assert!(
        old.iter()
            .all(|id| c.images(LayerId::Audio).iter().any(|t| t.image.id == *id))
    );
    let first = c.next_raster().unwrap();
    c.finish_raster(
        &first,
        raster::render(&first.tile, first.key, first.sample_rate, &first.cancel),
    );
    assert!(c.pending(LayerId::Audio));
    assert!(
        old.iter()
            .all(|id| c.images(LayerId::Audio).iter().any(|t| t.image.id == *id))
    );
    a.settings.display.gain_db = 24;
    c.request(vec![a.clone()], &view(), 1024.0);
    assert!(
        old.iter()
            .all(|id| c.images(LayerId::Audio).iter().any(|t| t.image.id == *id))
    );
    finish(&mut c);
    assert!(!c.pending(LayerId::Audio));
    assert!(
        c.images(LayerId::Audio)
            .iter()
            .all(|t| !old.contains(&t.image.id))
    );
    let completed = c.images(LayerId::Audio)[0].image.id;
    a.settings.compute.fft_size = 512;
    c.request(vec![a], &view(), 1024.0);
    assert!(
        c.images(LayerId::Audio)
            .iter()
            .any(|t| t.image.id == completed)
    );
    c.request(vec![row(&f, LayerId::Audio, 2)], &view(), 1024.0);
    assert!(c.images(LayerId::Audio).is_empty());
}
#[test]
fn spectrogram_cache_duplicate_rows_share_work_and_display_changes_reuse_spectra() {
    let f = AudioFixture::new(8192, 1, 4096, |_, _| 0.0);
    let mut c = Cache::default();
    let a = row(&f, LayerId::Audio, 1);
    let mut b = a.clone();
    b.layer = LayerId::new(LayerKind::Harmonic, 0);
    c.request(vec![a.clone(), b], &view(), 128.0);
    let w = c.next_spectral().unwrap();
    assert!(c.next_spectral().is_none());
    c.finish_spectral(
        &w,
        autolight_audio::spectrogram::read_tile(
            &w.source,
            w.key.tile_key(),
            &w.cancel,
            &w.progress,
        ),
    );
    assert!(c.next_spectral().is_none());
    finish(&mut c);
    assert_eq!(
        c.images(LayerId::Audio)[0].image.id,
        c.images(LayerId::new(LayerKind::Harmonic, 0))[0].image.id
    );
    assert_eq!(c.progress(LayerId::Audio), Some(100.0));
    let mut display = a;
    display.settings.display.gain_db = 12;
    c.request(vec![display], &view(), 128.0);
    assert!(c.next_spectral().is_none());
    assert!(c.next_raster().is_some());
}
#[test]
fn spectrogram_cache_canceled_workers_keep_slots_and_cannot_publish_when_key_returns() {
    let f = AudioFixture::new(8192, 1, 4096, |_, _| 0.0);
    let a = row(&f, LayerId::Audio, 1);
    let mut c = Cache::default();
    c.request(vec![a.clone()], &view(), 128.0);
    let old = c.next_spectral().unwrap();
    let data = autolight_audio::spectrogram::read_tile(
        &old.source,
        old.key.tile_key(),
        &old.cancel,
        &old.progress,
    )
    .unwrap();
    c.request(vec![], &view(), 128.0);
    assert!(old.cancel.load(Ordering::Relaxed));
    c.request(vec![a], &view(), 128.0);
    assert!(c.next_spectral().is_none());
    c.finish_spectral(&old, Ok(data));
    assert!(c.images(LayerId::Audio).is_empty());
    let next = c.next_spectral().unwrap();
    assert!(!std::sync::Arc::ptr_eq(&old.cancel, &next.cancel));
    c.finish_spectral(&old, Err("obsolete".into()));
    assert!(c.next_spectral().is_none());
}
#[test]
fn spectrogram_cache_failures_wait_for_retry_and_source_replacement_discards_images() {
    let f = AudioFixture::new(8192, 1, 4096, |_, _| 0.0);
    let a = row(&f, LayerId::Audio, 1);
    let mut c = Cache::default();
    c.request(vec![a.clone()], &view(), 128.0);
    let w = c.next_spectral().unwrap();
    c.finish_spectral(&w, Err("read failed".into()));
    assert_eq!(c.error(LayerId::Audio), Some("read failed"));
    assert!(!c.pending(LayerId::Audio));
    assert!(c.next_spectral().is_none());
    c.retry(LayerId::Audio);
    finish(&mut c);
    let image = c.images(LayerId::Audio)[0].image.clone();
    c.request(vec![row(&f, LayerId::Audio, 2)], &view(), 128.0);
    assert!(c.images(LayerId::Audio).is_empty());
    c.clear();
    assert!(c.drain_evicted().iter().any(|i| i.id == image.id));
    assert_eq!(c.retained_bytes(), (0, 0));
}
#[test]
fn spectrogram_cache_raster_cancellation_does_not_publish_old_display_settings() {
    let f = AudioFixture::new(8192, 1, 4096, |_, _| 0.0);
    let a = row(&f, LayerId::Audio, 1);
    let mut c = Cache::default();
    c.request(vec![a.clone()], &view(), 128.0);
    let w = c.next_spectral().unwrap();
    c.finish_spectral(
        &w,
        autolight_audio::spectrogram::read_tile(
            &w.source,
            w.key.tile_key(),
            &w.cancel,
            &w.progress,
        ),
    );
    let old = c.next_raster().unwrap();
    let raster = raster::render(&old.tile, old.key, old.sample_rate, &old.cancel).unwrap();
    let mut b = a;
    b.settings.display.palette = Palette::Viridis;
    c.request(vec![b], &view(), 128.0);
    assert!(old.cancel.load(Ordering::Relaxed));
    c.finish_raster(&old, Ok(raster));
    assert!(c.images(LayerId::Audio).is_empty());
    finish(&mut c);
    assert!(!c.images(LayerId::Audio).is_empty());
}
#[test]
fn spectrogram_cache_prioritizes_visible_work_before_adjacent_prefetch() {
    let f = AudioFixture::new(8192, 1, 60000, |_, _| 0.0);
    let a = row(&f, LayerId::Audio, 1);
    let mut c = Cache::default();
    let mut v = view();
    v.start_seconds = 2.5;
    c.request(vec![a], &v, 64.0);
    assert_eq!(c.next_spectral().unwrap().key.index, 1);
}
#[test]
fn spectrogram_cache_stationary_requests_do_not_thrash_under_many_row_pressure() {
    let f = AudioFixture::new(8192, 1, 500000, |_, _| 0.0);
    let mut c = Cache::default();
    let rows: Vec<_> = (0..24)
        .map(|i| {
            let mut r = row(&f, LayerId::new(LayerKind::Audio, i + 1), i + 1);
            r.settings.compute.fft_size = 8192;
            r.height = 4096;
            r
        })
        .collect();
    c.request(rows.clone(), &view(), 500.0);
    finish(&mut c);
    let (s, r) = c.retained_bytes();
    assert!(s <= 64 * 1024 * 1024 && r <= 32 * 1024 * 1024);
    assert!(
        rows.iter()
            .all(|r| !c.pending(r.layer) && !c.images(r.layer).is_empty())
    );
    c.drain_evicted();
    c.request(rows.clone(), &view(), 500.0);
    assert!(c.next_spectral().is_none());
    assert!(c.next_raster().is_none());
    assert!(c.drain_evicted().is_empty());
    let first_id = rows[0].layer;
    let before = c.images(first_id)[0].image.id;
    let changed: Vec<_> = rows
        .into_iter()
        .map(|mut r| {
            r.settings.display.gain_db = 12;
            r
        })
        .collect();
    c.request(changed, &view(), 500.0);
    assert!(c.next_spectral().is_none());
    finish(&mut c);
    assert_ne!(c.images(first_id)[0].image.id, before);
}
#[test]
fn spectrogram_cache_zoom_reuses_compatible_fallback_and_centers_tiles_on_hops() {
    let f = AudioFixture::new(8192, 1, 20000, |_, _| 0.0);
    let a = row(&f, LayerId::Audio, 1);
    let mut c = Cache::default();
    let mut v = view();
    v.pixels_per_second = 16.0;
    c.request(vec![a.clone()], &v, 64.0);
    finish(&mut c);
    v.pixels_per_second = 256.0;
    c.request(vec![a], &v, 64.0);
    assert!(!c.images(LayerId::Audio).is_empty());
    finish(&mut c);
    let bounds = c.images(LayerId::Audio);
    assert!(
        bounds
            .iter()
            .any(|t| (t.start_seconds + 32.0 / 8192.0).abs() < 1e-9)
    );
}

#[test]
fn batch6_spectrogram_coarse_work_reuses_complete_fine_coverage() {
    let f = AudioFixture::new(48000, 1, 262145, |n, _| (n as f32 * 0.17).sin());
    let mut request = row(&f, LayerId::Audio, 1);
    request.settings.compute = ComputeSettings::default();
    let hop = request.settings.compute.hop();
    let mut viewport = view();
    viewport.pixels_per_second = f64::from(f.source.sample_rate) / hop as f64;
    let mut cache = Cache::default();
    cache.request(vec![request.clone()], &viewport, 256.0);
    while let Some(work) = cache.next_spectral() {
        let result = work.run();
        cache.finish_spectral(&work, result);
    }
    viewport.pixels_per_second *= 0.5;
    cache.request(vec![request.clone()], &viewport, 256.0);
    let work = cache.next_spectral().unwrap();
    assert!(work.finer.is_some());
    let pooled = work.run().unwrap();
    let direct = autolight_audio::spectrogram::read_tile(
        &f.source,
        work.key.tile_key(),
        &work.cancel,
        &work.progress,
    )
    .unwrap();
    assert_eq!(pooled.powers, direct.powers);
    cache.finish_spectral(&work, Ok(pooled));
    // Source identity changes retire prepared work, even for equal-valued audio.
    let stale = cache.next_spectral().unwrap();
    Arc::make_mut(&mut request.source).key.generation = 2;
    cache.request(vec![request], &viewport, 256.0);
    assert!(stale.cancel.load(Ordering::Relaxed));
    cache.finish_spectral(&stale, stale.run());
    let replacement = cache.next_spectral().unwrap();
    assert!(replacement.finer.is_none());
}

#[test]
fn diagnostics_spectrogram_availability_counts_cold_misses_and_ready_hits() {
    let f = AudioFixture::new(8192, 1, 30000, |n, _| (n as f32 * 0.1).sin());
    let mut cache = Cache::default();
    let request = row(&f, LayerId::Audio, 1);
    cache.request(vec![request.clone()], &view(), 1024.0);
    assert!(cache.counters.counts().1 > 0);
    finish(&mut cache);
    cache.request(vec![request], &view(), 1024.0);
    assert!(cache.counters.counts().0 > 0);
    cache.clear();
    assert!(cache.counters.counts().2 > 0);
}

#[test]
fn completion_outcomes_preserve_cancelled_failed_and_late_receipts() {
    use crate::processing::jobs::Outcome;
    let fixture = AudioFixture::new(8192, 1, 30000, |n, _| (n as f32 * 0.1).sin());
    let mut cache = Cache::default();
    cache.request(vec![row(&fixture, LayerId::Audio, 1)], &view(), 1024.0);
    let work = cache.next_spectral().unwrap();
    let data = work.run().unwrap();
    let late = work.run().unwrap();
    assert_eq!(cache.finish_spectral(&work, Ok(data)), Outcome::Published);
    assert_eq!(cache.finish_spectral(&work, Ok(late)), Outcome::Discarded);
    assert_eq!(
        cache.finish_spectral(&work, Err("late error".into())),
        Outcome::Failed
    );
    assert!(cache.error(LayerId::Audio).is_none());
    cache.clear();
    cache.request(vec![row(&fixture, LayerId::Audio, 2)], &view(), 1024.0);
    let work = cache.next_spectral().unwrap();
    work.cancel.store(true, Ordering::Relaxed);
    assert_eq!(
        cache.finish_spectral(&work, Err("cancelled".into())),
        Outcome::Cancelled
    );
    assert!(cache.error(LayerId::Audio).is_none());
}

#[test]
fn spectrogram_cache_independent_sources_can_complete_out_of_order() {
    let f = AudioFixture::new(8192, 1, 4096, |n, _| (n as f32 * 0.1).sin());
    let mut c = Cache::default();
    let other = LayerId::new(LayerKind::Harmonic, 0);
    c.request(
        vec![row(&f, LayerId::Audio, 1), row(&f, other, 2)],
        &view(),
        128.0,
    );
    let first = c.next_spectral().unwrap();
    let second = c
        .next_spectral()
        .expect("another visible source must not wait for the first source's FFT");
    assert_ne!(first.key.source, second.key.source);
    assert!(
        c.next_spectral().is_none(),
        "work must stay bounded and unique"
    );
    c.finish_spectral(&second, second.run());
    let image = c.next_raster().unwrap();
    assert_eq!(image.key.spectral, second.key);
    c.finish_raster(
        &image,
        raster::render(&image.tile, image.key, image.sample_rate, &image.cancel),
    );
    assert!(!c.images(other).is_empty());
    assert!(c.images(LayerId::Audio).is_empty());
    c.finish_spectral(&first, first.run());
    finish(&mut c);
    assert!(!c.pending(LayerId::Audio) && !c.pending(other));
}

#[test]
fn spectrogram_cache_clear_cancels_every_fft_and_keeps_slots_until_retirement() {
    let f = AudioFixture::new(8192, 1, 4096, |_, _| 0.0);
    let rows = vec![
        row(&f, LayerId::Audio, 1),
        row(&f, LayerId::new(LayerKind::Harmonic, 0), 2),
    ];
    let mut c = Cache::default();
    c.request(rows.clone(), &view(), 128.0);
    let first = c.next_spectral().unwrap();
    let second = c
        .next_spectral()
        .expect("two independent requests must run");
    c.clear();
    assert!(first.cancel.load(Ordering::Relaxed) && second.cancel.load(Ordering::Relaxed));
    c.request(rows, &view(), 128.0);
    assert!(c.next_spectral().is_none());
    c.finish_spectral(&first, Err("Cancelled".into()));
    let replacement = c.next_spectral().unwrap();
    assert!(!Arc::ptr_eq(&first.cancel, &replacement.cancel));
    c.finish_spectral(&first, Err("late duplicate completion".into()));
    assert!(c.next_spectral().is_none());
    c.finish_spectral(&second, Err("Cancelled".into()));
    c.finish_spectral(&replacement, replacement.run());
    finish(&mut c);
    assert!(c.images(LayerId::Audio).len() == 1);
}
