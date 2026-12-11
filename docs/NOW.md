# Autolight

## Handoff

**Status** — In progress. [Rust complexity follow-up](audits/2026-12-11-rust-complexity.md)

**Changed**

- Findings 4 and 13. Workers move EqControl through the existing bounded queues. PcmReader now compares the expected domain in both audio and playback. The raw WaveformSource comparison had no other workspace callers and was removed.

**Verification**

- Locked release audio and playback suites passed 182 tests with four ignored, including typed domain mismatches, endpoint seeking, supersession, retirement and callback allocation checks.

**Blockers** — None.

**Next batch** — Limit fixture dependencies and distinguish local currentness from retained handle validation.

**Notes for the next agent**

Preserve the [checked publication contract](ARCHITECTURE.md#document-and-processing) and serialized provenance. Use the [workspace gates](PROCESS.md#verification) before closing the follow-up.
