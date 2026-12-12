# Autolight

## Handoff

**Status** — Implementing the [defensive code and test audit](audits/2026-12-11-defensive-checks.md) from `52c98947`.

**Changed** — Built-in waveform mappings now own span bounds. The renderer scales those spans directly and the catalog tests check ordered normalized geometry.

**Verification** — 71 GPUI release tests passed covering waveform painting, themes, layer moves and graph freshness.

**Blockers** — None.

**Next batch** — Keep live EQ ordering in the sender and simplify the PCM buffer cap. Finish with the [workspace gates](PROCESS.md#verification).
