# Autolight

## Handoff

**Status** — Complete. All 14 [Rust complexity findings](audits/2026-12-11-rust-complexity.md) are implemented through `f9e68f06`.

**Changed**

- Curves own one typed source. Active jobs require captured origins. Tests use real checked publication and layer lifecycles. Simplified draft submission, GPUI queries, stem choices, EQ controls and PCM validation. The audit maps each finding to its commit and records source-level API changes.

**Verification**

- All [workspace gates](PROCESS.md#verification) passed. Locked release tests passed 1,202 with 44 ignored. Formatting, strict all-feature Clippy, docs, GPUI release build and diff checks passed.
- The separately selected silent native playback test passed at 96 kHz stereo, 512 frames. Zero stream errors and EQ capture drops. The unread visualizer queue dropped 20 blocks.

**Blockers** — None for this audit.

**Next batch** — No further simplification work selected. See [roadmap proposals](ROADMAP.md#proposals) for product decisions.

**Notes for the next agent**

A test that injected `NaN` directly into an Adaptive Peaks draft stalled. The committed case uses 101 percent and verifies early rejection and invalid intent. The cause of the synthetic stall and its reachability through the UI remain unverified.
