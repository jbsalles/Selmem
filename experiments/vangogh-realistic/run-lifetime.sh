#!/usr/bin/env bash
# Run from any directory. No model credentials required.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
vg=experiments/vangogh-realistic
root=${1:-"$vg/results/lifetime-001"}
if (( $# > 1 )); then echo 'Usage: bash run-lifetime.sh [OUTPUT_ROOT]' >&2; exit 2; fi
mkdir -p "$root"
exec 9>"$root/lifetime.lock"
flock -n 9 || { echo 'Another replay holds this output directory.' >&2; exit 1; }
corpus="$root/corpus"
run="$root/replay"
opts=(--locked --release --manifest-path "$vg/Cargo.toml")
cargo test "${opts[@]}" --bin lifetime
if [[ ! -f "$corpus/manifest.json" ]]; then
    bash "$vg/fetch-sources.sh"
    cargo run "${opts[@]}" --bin selmem-vangogh-realistic -- \
        "$vg/source/vangogh/tei/2025-03-12/letters" \
        "$vg/source/locomo/data/locomo10.json" "$corpus" --mode available --seed 42
fi
cargo run "${opts[@]}" --bin lifetime -- "$corpus" "$run" 2>&1 | tee -a "$root/replay.log"
# Share metrics only. Exclude memory blocks, letters, conversations and SQLite.
(
    cd "$run"
    tar -czf ../metrics.tar.gz.tmp identity.json summary.json nights \
        *-intake/metrics.json *-final/metrics.json
)
mv "$root/metrics.tar.gz.tmp" "$root/metrics.tar.gz"
echo "Metrics: $root/metrics.tar.gz"
