# Autolight

## Handoff

**Status** — In progress. [Rust audit follow-up](audits/2026-12-11-rust-review.md)

**Changed**

- Audio import hashes the validated decoder handle and retains path and identity checks. Original and processed snapshots now build lineage through one stage constructor. Serialized provenance stays compatible.

**Verification**

- 224 locked release audio and app tests passed with 3 ignored. The extended missing-lineage test passed on rerun. Workspace formatting, strict Clippy and rustdoc passed.

**Blockers** — None.

**Next batch** — Finish the workspace release tests, native playback smoke check, GPUI release build and evidence handoff.

**Notes for the next agent**

[Engineering evidence](evidence/README.md) and the [node-processing proposal](design/node-processing.md) remain available. Product scope is unchanged.
