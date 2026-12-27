#!/usr/bin/env bash
# The source is never opened by SQLite. Only the verified private copy is queried.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
vg=experiments/vangogh-realistic
root=${LIFETIME_ROOT:-"$vg/results/lifetime-001"}
out=${PROFILES_V2_RUN:-"/tmp/selmem-profiles-002"}
die() { echo "$*" >&2; exit 1; }
digest() { sha256sum < "$1" | cut -d' ' -f1; }
[[ $# == 0 ]] || die 'Usage: bash experiments/vangogh-realistic/run-profiles-v2.sh'
for tool in jq sha256sum tar; do command -v "$tool" >/dev/null || die "Missing $tool"; done
[[ ! -e $out && ! -L $out ]] || die 'Output exists. Choose a fresh PROFILES_V2_RUN.'
db=$root/replay/memory.sqlite
[[ -s $root/replay/identity.json && -s $root/corpus/stream-mixed.jsonl ]] || die "Missing corpus. Check LIFETIME_ROOT."
[[ -s $db && -s $root/replay/summary.json ]] || die 'Missing original replay. Check LIFETIME_ROOT.'
for suffix in -wal -journal -shm; do
    [[ ! -e $db$suffix ]] || die 'Close the SQLite writer. Never delete sidecars.'
done
expected=99209884d0628be932ab9907659e28b0fd7938cabad18d0b7e99240e655365be
[[ $(digest "$db") == "$expected" ]] || die 'Wrong Lifetime snapshot.'
briefs=$(digest "$vg/creative-64k/briefs.txt")
[[ $briefs == 9314adbcbb214a1bee3f5062eb8edf177e77b0d8180f48b926a1840b1fc39318 ]] ||
    die 'Expected the original Creative 30 briefs.'
command -v cargo >/dev/null || die 'Missing Cargo.'
unset GROK_API_KEY XAI_API_KEY OPENAI_API_KEY
export CARGO_NET_OFFLINE=true
mkdir -p "$(dirname "$out")"
opts=(--release --offline --locked --manifest-path "$vg/Cargo.toml" --bin profiles-v2)
cargo test "${opts[@]}" -- --test-threads=1
cargo run "${opts[@]}" -- "$root/replay" "$out"
m=$out/metrics
jq -e '.source_unchanged and .copy_unchanged and .http_calls==0' "$m/complete.json" >/dev/null
jq -e -f "$vg/profiles-v2/summary.jq" "$m/profiles.json" > "$m/summary.json"
jq -er '(["brief","arm","route","tokens","items","sources","workspace_only","workspace_tokens","operation",
"incubated_pair","incubated_operation","surprise_bits","elapsed_us"] as $cols |
$cols, (.rows[] as $r | [$cols[] as $k | $r[$k]])) | @csv' "$m/profiles.json" > "$m/metrics.csv"
jq -er '(["brief","v1_saturated","recovered","token_delta","minimal_token_delta","added","removed","added_delta",
"source_jaccard","changed_operation"] as $cols | $cols, (.pairs[] as $r | [$cols[] as $k | $r[$k]])) | @csv' \
    "$m/profiles.json" > "$m/paired.csv"
raw=$(jq -jr '.rows|map(select(.arm=="raw_bm25"))|sort_by(.brief)[]|.context_sha256' "$m/profiles.json" | sha256sum | cut -d' ' -f1)
[[ $raw == d6368e2413c6dafc2349e47ff4601a4248386ae07774d02b0a3fe5f532d304b7 ]] ||
    die 'Raw BM25 drifted from V1. Inspect metrics locally before making comparisons.'
[[ $(digest "$db") == "$expected" ]] || die 'Original SQLite changed.'
tar -czf "$out/profiles-metrics-v2.tar.gz" -C "$m" input.json complete.json profiles.json summary.json metrics.csv paired.csv
cat "$m/summary.json"
echo "Verified 30 BM25 controls. No HTTP calls. Share only $out/profiles-metrics-v2.tar.gz"
