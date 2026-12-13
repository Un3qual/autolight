# Repository architecture

Autolight's main workspace is a GPUI adapter over Rust document, processing and audio owners. GPUI Kit supplies the pinned upstream GPUI stack.

## Crates

| Crate | Responsibility |
| --- | --- |
| [autolight-app](../crates/autolight-app/src/) | Authored document, history, result/provenance handles, source/currentness queries and processing job, queue and graph policy. Independent of GPUI and playback. |
| [autolight-gpui](../crates/autolight-gpui/src/) | Native workspace, window and controls, timeline and review, playback routing, executor adapters and ordered publication effects. |
| [autolight-audio](../crates/autolight-audio/src/) | Import and PCM ownership, waveform and spectrogram DSP, EQ, FFT spectra and an optional shared resampling adapter. |
| [autolight-analysis](../crates/autolight-analysis/src/) | Beat timestamps and grid fitting, Energy, onsets, balance, sections, event/region derivation and HPSS. Independent of UI, output hardware and neural model resources. |
| [autolight-models](../crates/autolight-models/src/) | Beat This! and stem inference, pinned assets, backend adapters and shared inference admission. |
| [autolight-playback](../crates/autolight-playback/src/) | Device and installed sessions, frame clock, PCM ring buffer, live EQ transitions, scope, meter and paired-spectrum capture. Depends on audio and has no UI or model dependency. |

## Document and processing

- `autolight-app::document::layers` owns authored layer data, placement, settings and cue edits. Compatible children follow their immediate parent. Region Filter can name a secondary input. Layer identities, result identities and row positions have distinct lifetimes.
- `processing::inputs::Queries` borrows the document, source catalog and jobs. The display accessor can read a retained output directly. Processing and new audition requests require current inputs. The import controller tracks request revision, loading and error, and the catalog owns the installed Original.
- A completed curve owns one `CurveSource`. Energy and Frequency Balance can share numerical features. Density retains its event snapshot and one shared ancestry record. Downstream input capture projects the serialized producer from the variant.
- Each job has a layer kind. `processing::jobs::Jobs` owns the layer worker lease, including its token, captured origin, import scope and any queued request. Keep latest intent, pending work, prepared data and progress distinct from physical worker ownership. An obsolete EQ worker drains before a replacement takes its slot. Cached analysis captures its origin on submission. EQ captures it when the pending render flushes.
- Call `Queries::check_completion` with the captured input and current import revision. Pass the returned completion and a typed `jobs::Output` or error to `Jobs::publish` in the same synchronous callback, before any edit or await. The app checks ownership and origin, selects the destination and rejects incompatible results. An obsolete owner releases its own lease. A foreign callback leaves the current lease alone.
- GPUI checks the latest queued intent and validates PCM at the resource boundary. It reconciles dependents after the complete producer and any retained stem set are installed.
- Stem consumers subscribe independently to shared inference. The stem adapter can close the inference span and continue mixing on the same lease. Publication waits for the selected audio. Removing one consumer leaves other valid consumers active. Authored, submitted and applied settings remain separate, so retained results and accepted cue provenance stay truthful.
- `document::history` groups authored gestures and pins immutable results. Native restore retires obsolete subscriptions and restores all saved nodes before deciding which newer results can be reused. Undo does not resurrect workers or device sessions. A new import resets history and source-generation-dependent caches.

## Navigation, presentation and audio

- Workspace handlers in `autolight-gpui::app::workspace` own input priority, import, transport and view composition. Timeline modules own row geometry, grid editing, waveform detail and spectrogram work. The selected inspector keeps a bounded control session with layer-specific edit targets.
- The timeline keeps coarse waveform data visible while detailed reads proceed. Spectrogram planning reuses equivalent visible demand, accounts for budgets at admission and resolves current rows at publication. Bounded FFT workers share immutable setup, and raster/atlas ownership follows separate limits. Offscreen rail work respects keyboard focus, editing and accessibility traversal.
- The playback worker captures intent before decode and rechecks source and seek revisions around preparation. An installed session owns its target and decoder. The callback uses buffered frames and lock-free queues, with retirement on a worker. The clock advances on delivered source frames. The meter measures the mixed output, and the live EQ tap supplies aligned pre/post spectra before source gain.
- Live EQ preview passes one typed control message through the bounded queue and updates the audible DSP separately from flushed renders. Downstream analysis consumes materialized output. Inspecting other EQ layers uses separate source-spectrum work. Pausing, retargeting and history restore preserve stale-data guards.
- Decoded PCM is an app-owned private snapshot. Imports preserve channel separation and frame timing. Temporary resources remain live through current readers and history, then retire when their last owner releases them.

Tests sit with the crate that owns the behavior, generally under `src/tests`. The headless app crate also has an external-consumer integration test. Native gesture, focus, publication and rendering behaviors stay in GPUI. See [verification](PROCESS.md) for commands and [evidence](evidence/README.md) for the measurement boundaries.
