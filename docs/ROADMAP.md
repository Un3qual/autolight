# Autolight roadmap

[The current handoff](NOW.md) owns the selected batch. The product is a macOS Rust/GPUI workspace for reviewing song analysis and authoring editable lighting-design annotations. Visual legibility and responsive timeline interaction are acceptance criteria.

## Delivered in the GPUI restart

- Immutable audio imports, waveform and spectrogram navigation, frame-aligned seeking, playback-follow and a post-mixer scope and meter.
- Point/range cues, keyboard and clipboard workflows, a searchable annotation browser, contextual controls and chronological undo/redo.
- Editable beat grid, detection and snapping, reviewable audio-derived curves, scored events, sections and regions, and filtered/accepted suggestions with provenance.
- Compatible nested processing, HPSS, four stem models, visual parametric EQ with live audition, shared numeric processing, and headless application and playback boundaries.
- Focused timeline performance, bounded worker and cache lifetimes, and thirteen measured simplifications. [Verification and decisions](evidence/README.md)

## Proposals

[Node processing with independent timeline lanes](design/node-processing.md) is available for a design decision. The current tree remains the implemented model. Event Combination has been discussed and remains unselected.

## Deferred

Project saving and processing presets, checkpoint distribution, metronome and cue-range looping remain deferred. Additional platforms and any processing changes will need a selected batch and platform-specific verification.
