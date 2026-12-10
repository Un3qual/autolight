# Development process

Start from [NOW](NOW.md). Keep one narrow active batch with its target paths, preservation requirements, verification commands and next step. Use the [roadmap](ROADMAP.md) when that batch is complete or stale. Put durable ownership and interface decisions in [architecture](ARCHITECTURE.md), and keep experiment results and their limits in [evidence](evidence/README.md).

## Verification

Use the focused crate or feature test first. At shared boundaries or an integration cutover, run the workspace gates.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --release --locked -- --test-threads=4
cargo doc --workspace --no-deps --locked
cargo build -p autolight-gpui --release --locked
git diff --check
```

- Headless app tests cover actual document and processing policy, including public consumer behavior. Ordinary playback tests use an injected mixer. GPUI tests cover controls, focus, publishing and timeline state through the test window context.
- Model tests need the pinned Beat This! assets and, on macOS, Xcode and Core ML access to temporary directories. Use explicitly named tests for the [optional stem resources and reference checks](evidence/stem-separation/README.md).
- For a silent native device check run the named `playback::tests::native_playback_boundary` test in a locked release `autolight-playback` build with `--ignored --nocapture`. Only run ignored tests whose required resources are available.
- Compare timings independently from builds and tests. Record the frozen revisions, workload, hardware, number of runs, measured boundary and preservation checks. Prefer paired release runs. CPU draw, cache readiness, digital sample delivery and native presentation are distinct observations.
- Optional tools include `bash scripts/check-dead-code.sh` for advisory reports and the GPUI `profile` feature for in-app timing captures. Run the profile build with `--profile` and use **Report timings**. [Developer scripts](../scripts/)

Close the batch with a short [handoff](templates/HANDOFF.md) in NOW and keep the result easy to verify from current source.
