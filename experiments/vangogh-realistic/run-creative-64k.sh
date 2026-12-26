#!/usr/bin/env bash
# No network, key, generation, replay, state migration or writes to Lifetime.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
vg=experiments/vangogh-realistic
root=${LIFETIME_ROOT:-"$vg/results/lifetime-001"}
out=${CREATIVE64_RUN:-"$vg/results/creative-64k-001"}
lab=$vg/creative-64k
die() { echo "$*" >&2; exit 1; }
digest() { sha256sum < "$1" | cut -d' ' -f1; }
[[ $# -eq 0 ]] || die 'Usage: bash experiments/vangogh-realistic/run-creative-64k.sh'
for tool in jq sha256sum tar; do command -v "$tool" >/dev/null || die "Missing $tool"; done
[[ ! -e $out && ! -L $out ]] || die "Output exists. Choose a fresh CREATIVE64_RUN."
for file in replay/{memory.sqlite,summary.json,identity.json} corpus/stream-mixed.jsonl; do
    [[ -s $root/$file ]] || die "Missing $root/$file. Set LIFETIME_ROOT to the original run."
done
db=$root/replay/memory.sqlite
for suffix in -wal -journal -shm; do
    [[ ! -e $db$suffix ]] || die 'Close the SQLite writer. Never delete sidecars.'
done
expected=99209884d0628be932ab9907659e28b0fd7938cabad18d0b7e99240e655365be
[[ $(digest "$db") == "$expected" ]] || die 'Wrong Lifetime snapshot.'
briefs=$(digest "$lab/briefs.txt")
[[ $briefs == 9314adbcbb214a1bee3f5062eb8edf177e77b0d8180f48b926a1840b1fc39318 ]] ||
    die 'Expected the original Creative 30 briefs.'
command -v cargo >/dev/null || die 'Missing Cargo.'
unset GROK_API_KEY XAI_API_KEY OPENAI_API_KEY
export CARGO_NET_OFFLINE=true
mkdir -p "$(dirname "$out")"
opts=(--release --offline --locked --manifest-path "$vg/Cargo.toml" --bin recall-lab)
cargo test --release --offline --locked --lib recall::retrieve::context:: -- --test-threads=1
cargo test "${opts[@]}" sweep:: -- --test-threads=1
cargo run "${opts[@]}" -- "$root/replay" "$out" sweep
m=$out/metrics
jq -e --arg h "$expected" '.mode=="sweep" and .actor_calls==0 and .source_sha256==$h' "$m/input.json" >/dev/null
jq -e '.mode=="sweep" and .source_unchanged==true' "$m/complete.json" >/dev/null
jq -e --arg h "$briefs" '.briefs_sha256==$h' "$m/sweep.json" >/dev/null
jq -er -f "$lab/summary.jq" "$m/sweep.json" > "$m/summary.tsv"
[[ $(digest "$db") == "$expected" ]] || die 'Original SQLite changed during sweep.'
tar -czf "$out/creative-64k-metrics.tar.gz" -C "$m" input.json complete.json sweep.json summary.tsv
awk -F '\t' 'NR==1 || $2==64000' "$m/summary.tsv"
echo "Aggregate diagnostics and hashes only: $out/creative-64k-metrics.tar.gz"
echo "Private context blocks remain in $out/private/"
