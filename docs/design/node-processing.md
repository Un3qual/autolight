# Proposed node processing and independent output lanes

The design review recommends typed processing connections for both effects and analysis, with independent timeline output lanes and authored cue tracks. Coverage of all processing is a proposal. The current application uses the [layer tree and existing runtime](../ARCHITECTURE.md), and no implementation batch has been selected.

## Model

- A node owns typed settings and named input bindings. A binding references a stable node ID and a stable output port key. Each input takes one compatible connection. Outputs support fan-out. Reject cycles, incompatible ports and cross-song connections atomically. Deleting a producer disconnects its consumers and leaves them editable.
- Audio, Curve, Events, Regions and Grid are the port families. Operation-specific validation preserves narrower contracts, such as Adaptive Peaks requiring Onset strength and filters requiring compatible scored events. Grid is an authored source. Applying a detected grid is an explicit edit.
- HPSS exposes two audio outputs, beats exposes beats and downbeats, and stems expose named outputs from one inference set. Multiple differently configured nodes remain possible. Instrumental mixing stays lazy. A model change that removes a selected port leaves the connection unresolved until edited.
- A timeline output lane stores which output it displays, its order, height and appearance. Initially each output has at most one lane. Lane edits and node positioning leave connections intact. Authored cue tracks remain separately editable. Generated suggestions are accepted explicitly with frozen provenance and one undo step per bulk edit.

## Evaluation and listening

Keep authored settings, submitted recipes and immutable published results distinct. A run captures connection and recipe identities. Evaluate required prerequisites in dependency order, verify their identities before capture and validate currentness at publication. Expensive work remains explicit. Cancelling a consumer drops its interest while other valid consumers can finish. Keep existing executor, EQ drain and resource-retention safeguards. Materialized audio feeds analysis and listening. The selected EQ can preview against a materialized input, and arbitrary live DSP chains remain outside the first cutover.

Graph editing adds node creation, connect/reconnect, pan/zoom, selection and Run/Cancel. The inspector keeps exact entry, preview/release, accessibility and focus behavior. **Show in timeline** reveals an output and **Listen** changes transport routing for audio. Removing a lane leaves its producer and results available. Supported manual section corrections publish a new immutable result and participate in undo. Accepted cues retain their original provenance after reruns.

## Migration and acceptance

1. Prove typed validation and reuse existing processor adapters on a shared-input diamond and a Region Filter with two inputs.
2. Move the current processor and lane fixtures to independent identities. Preserve styling, graph/history semantics and the separate editable grid. Route invalidation, history and listening through the authoritative bindings and retire the old ancestry and reparenting paths.
3. Expose the graph editor and consolidate compatible multi-output operations. Exercise cancelled and late results, port loss, undo during processing, same-song cross-branch input validation and native playback/gesture behavior.

Development-time conversion is sufficient for existing sessions. Preserve backward reading and copying of old cue clipboard provenance without reinterpreting layer IDs. New graph provenance gets an explicit version. Project persistence, plugins, arbitrary graph mixing, new musical algorithms and unrestricted live processing require separate product work. Evaluate the complete replacement and its native behavior before making code-size or performance claims.
