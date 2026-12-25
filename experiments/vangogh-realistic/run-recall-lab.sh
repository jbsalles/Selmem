#!/usr/bin/env bash
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
vg=experiments/vangogh-realistic
mode=${1:-all}
replay=${2:-"$vg/results/lifetime-001/replay"}
case "$mode" in all|compare|profile) ;; *) echo 'Expected all, compare or profile' >&2; exit 2;; esac
if (( $# > 2 )); then echo 'Usage: run-recall-lab.sh [all|compare|profile] [REPLAY_DIR]' >&2; exit 2; fi
if [[ ! -s "$replay/memory.sqlite" || ! -s "$replay/summary.json" ]]; then
    echo "Missing completed Lifetime run at $replay" >&2
    exit 1
fi
# Share the Lifetime launcher's advisory lock. No write to the run directory.
if [[ -f "$replay/../lifetime.lock" ]]; then
    exec 9<"$replay/../lifetime.lock"
    flock -n 9 || { echo 'Lifetime is still running.' >&2; exit 1; }
fi
cargo test --release --lib recall::retrieve::adaptive::tests
opts=(--release --locked --manifest-path "$vg/Cargo.toml" --bin recall-lab)
cargo test "${opts[@]}"
mkdir -p "$vg/results"
root=$(mktemp -d "$vg/results/recall-lab-XXXXXXXX")
echo "Output directory: $root"
cargo run "${opts[@]}" -- "$replay" "$root/run" "$mode" 2>&1 | tee "$root/run.log"
test -s "$root/run/metrics/complete.json"
tar -czf "$root/recall-metrics.tar.gz" -C "$root/run" metrics
echo "Metrics only: $root/recall-metrics.tar.gz"
