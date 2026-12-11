# Engineering decisions and verification

The restart carries forward the measured decisions below. Release probes compare matched workloads on macOS arm64. Tests, native smoke checks, timing probes and corpus studies establish different boundaries.

## Audio and analysis choices

| Area | Decision and evidence |
| --- | --- |
| Import and PCM | Retain Hound for WAV and use Symphonia for the other supported containers. Every accepted file has one private, validated float32 PCM time domain. Failed replacements preserve the loaded song. Retain the checked shared WAV reader. |
| FFT and sections | Keep RealFFT, per-path precision, bounded processing and exact-time framing. The accepted f32 onset migration can change choices at an exact event-spacing boundary. Synthetic DC/Nyquist section inputs can amplify roundoff in nearly empty descriptor bands. Retain vDSP for the adopted section smoothing/correlation kernels and the tested portable path. Extraction dominates complete section processing on the measured tracks. |
| Beat grid | Beat This! full was correct within 2% on 12/14 tempo cases. Full and small tied at .957 beat F1 on five held-out GTZAN clips. Full led bar F1 .851 to .806. The small corpus and imperfect bar alignment support keeping explicit review, fitted-grid validation and manual correction. |
| Onsets | Select the stereo-safe SuperFlux-style Rust implementation. It reached .876 F1 with ±50 ms matching on the limited held-out sample. Controlled tests covered hard/soft/dense attacks, silence, vibrato and opposing stereo. |
| Sections | The app's timbre/harmony path reached .545 F1 at ±3 s and .215 at ±0.5 s on the small held-out corpus. Energy, spectral and Sonara remain alternative methods. Sections require review and support explicit boundary changes. |
| Playback backend | Retain Rodio. The Kira prototype had lower isolated callback time, but needed extra ownership and adaptation for buffered seek, starvation clock, EOF replay and source-rate live EQ. |
| Stems | Keep SCNet Small as the default, with three selectable alternatives and per-model native fidelity checks. Share physical inference across valid consumers and retain lazy Instrumental mixing. [Setup, models and fidelity](stem-separation/README.md) |

## Native responsiveness and lifetimes

These are staged comparisons, each against its immediate baseline. The draw timings cover CPU work in the native app. Audio pull timing comes from observing the app's output source. Screen presentation, human gesture feel and speaker latency require separate measurements.

| Retained change or investigation | Native observation |
| --- | --- |
| Focused dense scrolling, `03d70369` | CPU draw median 25.287 → 8.896 ms, p95 27.525 → 9.349 ms. Preserve offscreen keyboard, focus and editing behavior. |
| Scoped invalidation, `96092e17` | Horizontal pan median 27.645 → 7.515 ms, pinch 27.760 → 7.307 ms and scrub 5.922 → 4.119 ms. |
| Bounded CPU scans, `22054403` | Bulk Energy/Events p95 displayed position lag 6,882.676 → 16.009 ms, with elapsed batch time 7,737.153 → 7,703.646 ms. The short cached completion burst took about one extra native frame. |
| Spectrogram worker concurrency, `fe4402d9` | Cold-seek data readiness median 45.99 → 25.01 ms at the default width and 116.71 → 66.83 ms at 8192 FFT. Reported readiness is a cache milestone. |
| Fine waveform detail, `25ad75e4` | Five-source maximum-zoom cache readiness 38.63 → 6.87 ms. At 1024 pixels/s, paired results moved in both directions. |
| Editing-session memory, `64709724` | History retained removed audio until its entries aged out. The current import was the only tracked source after pruning. All tracked PCM owners released at window teardown. Process RSS stayed above startup, with no confirmed application ownership leak. |
| Cancellation and stale results, `1e93fb99` | Two native runs exercised import during active work, independent stem consumers, branch restore and rapid EQ/spectrogram changes. Each recorded four native model opens/closes with at most one active, 39 private PCM files created and none remaining after close, and zero provider starvation or stream errors. The physical model could finish its current prediction after the logical consumer retired. |

Earlier experiments retained the bounded rail and inspector ownership, shared curve processing, and common queue with flush-only EQ. Whole-view row virtualization and an ownership redesign were rejected when the replacement could not preserve interaction or justify its cost. The compiler comparison retained the normal release profile with default CPU targeting and panic unwind. FFT and vDSP experiments used separate numerical and performance gates. These individual studies support the adopted behavior and focused kernels.

## Repository simplification audit

Each row reports a representative paired release probe from the audited change. Read the cases as separate boundaries. DSP probes reproduced the same PCM, raw FFT and Energy output bits. The output/spectrum measures preserve callback allocation-free behavior and pending/retained result semantics.

| Finding | Representative workload | Before | After |
| --- | --- | ---: | ---: |
| One checked completion and worker lease | Queued lease admission through finish | 177.295 ns | 123.774 ns |
| Capture a resolved input once | Events request admission | 401.278 ns | 372.098 ns |
| Reuse unchanged display demand | Repeated 24-row spectrogram request | 55.177 µs | 0.992 µs |
| Price visible tiles during planning | 24 rows with six source identities | 383.872 µs | 51.928 µs |
| Continue on the stem lease | Foreground mixing handoff | 5.708 µs | 4.916 µs |
| Move the displaced history snapshot | Undo and redo with 169 layers | 235.486 µs | 191.075 µs |
| Share Rubato buffering | Sonara, 22,051 → 22,050 Hz | 11.518 ms | 11.145 ms |
| Specialize capture payloads | Reader time for 49,152 samples with live EQ | 0.896 ms | 0.589 ms |
| Put playback identity on the session | Paused seek acknowledgement | 104.404 µs | 103.990 µs |
| Choose inspector action and eligibility once | Beat Filter inspector build at depth 32 | 62.101 µs | 57.657 µs |
| Read retained audio directly | Display source query at depth 64 | 6,198.166 ns | 24.792 ns |
| Share fixed Energy preparation | Frequency Balance across 72,000 bins | 1,831.962 µs | 1,340.425 µs |
| Reuse immutable FFT plans/windows | Short stereo tiles over all sizes and windows | 93.098 µs | 57.371 µs |

Accepted queued completions went from three captured-origin walks to one. Whole queued/stem timings and most full test-frame samples overlapped. The raw FFT cache increased median process high-water RSS by about 0.45 MiB in the probe. Inspector geometry, accessibility labels and stale feedback matched. A visible standard action listener gained eight allocated bytes.

The named release probes remain in the appropriate crates. Examples include `queued_lease_timing`, `queued_completion_timing`, `queued_admission_timing`, `spectrogram_plan_timing`, `spectrogram_demand_reuse_timing`, `stem_mix_handoff_timing`, `history_restore_timing`, `pcm_resample_timing`, `playback_boundary_comparison`, `playback_session_timing`, `inspector_performance`, `deep_audio_graph_comparison`, `energy_preparation_timing` and `raw_tile_setup_timing`. Run a named probe by itself in a locked release test build with `--ignored --nocapture`. Compare the workload and prerequisites before using its timing.

## Rust review follow-up

The [Rust review](../audits/2026-12-11-rust-review.md) maps the changes to their commits. These checks used an Apple M1 Max, macOS arm64 and Rust 1.95.0.

**Layer drag layout.** At `2582731a` an optimized probe compared two paths on the same tree, alternating order for 17 pairs of 500 iterations after warmup. Each moved Energy to the last child position, revealed the destination and obtained visible headers. With 128 EQ layers added as Audio children, the median was 21.742 µs per full clone and move versus 15.028 µs per header projection. With the filters in a chain and the deepest filter as destination, medians were 13.448 and 2.991 µs. The two paths returned identical headers in both cases. This measured layout preparation in isolation. The GPUI test separately counts one destination build during same-gap jitter and a second on crossing.

**Filtered cue acceptance.** Optimized app sources from `0113595c` and `b256c2aa` used the same release dependencies and the GPUI test allocator counter. Three runs per version gave the same totals. The probe prepared and accepted 10,000 distinct scored peaks through one Beat Filter, then repeated the selection. All detected times and parent indices matched. Both versions rejected a mixed valid and zero-length range batch before inserting anything.

| Operation | Allocation calls before → after | Requested bytes before → after |
| --- | --- | --- |
| First acceptance | 60,051 → 40,039 | 24,953,994 → 17,469,082 |
| Duplicate retry, zero insertions | 20,024 → 20,025 | 9,293,594 → 9,223,594 |
| Invalid range batch | 0 → 0 | 0 → 0 |

Counts include reallocations on the calling thread. The retry uses one extra allocation for the selection mask. These totals measure cumulative requests, independent of peak live memory.

**Playback.** The paused EQ probe in [finding 4](../audits/2026-12-11-rust-review.md#4-paused-eq-can-keep-the-worker-awake) observed zero extra worker publications with `05936d10` and received the latest revision on resume. At `b1b344a4` the silent native playback check passed twice on stereo output at 96 kHz with a 512-frame buffer. Both runs reported zero stream errors and zero EQ capture drops. The test leaves the visualizer unread. Its bounded capture queue dropped 22 blocks during the first run and 18 in the isolated rerun. This counter tracks visualizer data only. The smoke test covers startup, EQ changes, seek, pause and source replacement. It provides no listening or UI responsiveness assessment.

## Other GPUI architecture work

The seven-app review of OpenLogi, disktree, Zedis, Navop, Wake, Ghostex and BongoCat favored small ownership changes and existing framework controls where interaction contracts fit. It put common curve/result operations first, followed by ordinary menu activation and source-stage metadata, then restore compatibility with dedicated equivalence checks. Fixed EQ controls or capture/export-only diagnostics would change user or developer workflows. Typed detector drafts remained exploratory. These were source-based proposals, and the later audit measured its implemented changes separately. The proposed node model has its own [design note](../design/node-processing.md).

## Full records and source revisions

The integration branch carries the compact record. The original local branches retain the complete plans, reports, screenshots, raw logs and reproduction programs. In a checkout with those branches available, use these source tips to inspect the historical file trees.

| Source branch | Tip used | Contents |
| --- | --- | --- |
| `codex/gpui-timeline-restart` | `1e93fb9905caba23d406a0890cd7ce5fd432442a` | Feature development, experiments, native performance and reliability evidence |
| `codex/audit-simplification` | `9a64233c8758390bebfd1f6f5b606afb10afa6ce` | Thirteen findings, fixes, detailed measurements and final verification |
| `codex/gpui-apps-review` | `e99afd672ace2d104d6afe18517bb35dc065eb8c` | Seven-app review and proposed processing design |
