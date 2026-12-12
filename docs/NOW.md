# Autolight

## Handoff

**Status** — Implementing the [defensive code and test audit](audits/2026-12-11-defensive-checks.md) from `52c98947`.

**Changed** — Findings 10 and 11. Move validation relies on sibling and ancestry rules. Input queries, recipes and dependency traversal use the borrowed record for bindings, typed results and secondary sources.

**Verification** — 103 app release tests passed, including two public consumer tests. Two ignored tests remained skipped.

**Blockers** — None.

**Next batch** — Simplify waveform span projection and check the built-in theme catalog. Finish with the [workspace gates](PROCESS.md#verification).
