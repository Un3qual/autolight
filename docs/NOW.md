# Autolight

## Handoff

**Status** — Compact macOS workspace complete. PR #18 review follow-up in progress.

**Changed** — Shared secondary text preserves the gray palette. Layer creation shares one record initializer. Spectral embedding, detector inputs and playback replacement now have dedicated functions. Tests name their grid and detector defaults.

**Verification** — Release tests passed for analysis, app, audio and playback (477 passed, 8 ignored) and the affected UI (118 passed, 1 ignored). Both CodeQL paths originate in opt-in model tests that read operator-specified fixtures.

**Next batch** — Finish GPUI review cleanup and run the PROCESS gates before pushing.
