# Autolight

## Handoff

**Status** — In progress. [Rust audit follow-up](audits/2026-12-11-rust-review.md)

**Changed**

- Cue review uses selected indices, counts each distinct identity once, and preserves equal-time events with different names or ends. Prepared origins move into the editor after atomic validation. Playback, region lookup, cancellation and stem admission fixes are committed.

**Verification**

- The equal-time subset regression failed before the fix. Locked release headless tests passed (94), plus GPUI duplicate review and 100,000-event acceptance tests.

**Blockers** — None.

**Next batch** — Move checked publication into the headless app and align Density eligibility with demand.

**Notes for the next agent**

[Engineering evidence](evidence/README.md) and the [node-processing proposal](design/node-processing.md) remain available. Product scope is unchanged.
