#!/usr/bin/env bash
# Apply the stable formatter only to files touched by this change.
set -euo pipefail
cd "$(dirname "$0")/../.."
vg=experiments/vangogh-realistic
rustfmt --edition 2021 --config skip_children=true \
    src/lib.rs src/engine.rs src/core/index.rs src/dream/incremental.rs \
    src/recall/retrieve.rs src/recall/retrieve/{adaptive,associative,pipeline}.rs \
    "$vg"/src/bin/{lifetime,recall-lab}.rs
cargo fmt --all -- --check
cargo fmt --manifest-path "$vg/Cargo.toml" -- --check
cargo clippy --all-targets
cargo clippy --locked --manifest-path "$vg/Cargo.toml" --all-targets -- -D warnings
cargo test --lib -- --test-threads=1
cargo test --test paged_sleep -- --test-threads=1
cargo test --locked --manifest-path "$vg/Cargo.toml"
