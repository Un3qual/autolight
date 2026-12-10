#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."

report_dir=target/dead-code
mkdir -p "$report_dir"
cargo check --workspace --all-targets --all-features --locked --message-format=json \
    > "$report_dir/cargo-diagnostics.jsonl"
npm exec --yes --package=basta@0.3.1 -- basta . \
    --ignore 'docs/**' --ignore 'scripts/**' --ignore 'target/**' \
    --rust-diagnostics "$report_dir/cargo-diagnostics.jsonl" \
    --categories all --include-tests --reporters console,json,sarif \
    --output "$report_dir"
