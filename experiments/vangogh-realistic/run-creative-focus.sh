#!/usr/bin/env bash
# The source is never opened by SQLite. Only the verified private copy is queried.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
vg=experiments/vangogh-realistic
lab=$vg/creative-focus
root=${LIFETIME_ROOT:-"$vg/results/lifetime-001"}
out=${FOCUS_RUN:-"$vg/results/creative-focus-001"}
die() { echo "$*" >&2; exit 1; }
digest() { sha256sum < "$1" | cut -d' ' -f1; }
[[ $# == 0 ]] || die 'Usage: bash experiments/vangogh-realistic/run-creative-focus.sh'
for tool in jq sha256sum tar; do command -v "$tool" >/dev/null || die "Missing $tool"; done
[[ ! -e $out && ! -L $out ]] || die 'Output exists. Choose a fresh FOCUS_RUN.'
db=$root/replay/memory.sqlite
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
opts=(--release --offline --locked --manifest-path "$vg/Cargo.toml" --bin recall-lab)
cargo test --release --offline --locked --lib recall::retrieve::context:: -- --test-threads=1
cargo test "${opts[@]}" focus:: -- --test-threads=1
cargo run "${opts[@]}" -- "$root/replay" "$out" focus
m=$out/metrics
jq -e --arg h "$expected" '.mode=="focus" and .actor_calls==0 and .source_sha256==$h' "$m/input.json" >/dev/null
jq -e '.mode=="focus" and .source_unchanged==true' "$m/complete.json" >/dev/null
jq -e --arg h "$briefs" '.briefs_sha256==$h' "$m/focus.json" >/dev/null
jq -er -f "$lab/summary.jq" "$m/focus.json" > "$m/summary.tsv"
reference=$(jq -er '.rows|map(select(.arm=="A"))|sort_by(.query)[]|[.query,.tokens,.context_sha256]|@tsv' \
    "$m/focus.json" | sha256sum | cut -d' ' -f1)
[[ $reference == 6a4e8eaa5ba2ab5c06a9a1675c44f7df008a9f5c75d4f004b64d0a8b8cde69c2 ]] ||
    die "Old recursive_rich 16k controls changed ($reference). Inspect before comparing."
printf '%s\n' "$reference" > "$m/reference.sha256"
[[ $(digest "$db") == "$expected" ]] || die 'Original SQLite changed during comparison.'
tar -czf "$out/creative-focus-metrics.tar.gz" -C "$m" input.json complete.json focus.json summary.tsv reference.sha256
cat "$m/summary.tsv"
echo "Verified 30 reference blocks. Metrics only in $out/creative-focus-metrics.tar.gz"
echo "Private context blocks remain in $out/private/"
