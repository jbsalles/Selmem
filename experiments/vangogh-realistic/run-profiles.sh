#!/usr/bin/env bash
# Frozen Lifetime comparison only. No replay or provider access.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
vg=experiments/vangogh-realistic
root=${LIFETIME_ROOT:-"$vg/results/lifetime-001"}
out=${PROFILES_RUN:-"/tmp/selmem-profiles-001"}
die() { echo "$*" >&2; exit 1; }
[[ $# == 0 ]] || die 'Usage: bash experiments/vangogh-realistic/run-profiles.sh'
for tool in jq sha256sum tar flock cargo; do
    command -v "$tool" >/dev/null || die "Missing $tool"
done
[[ ! -e $out && ! -L $out ]] || die 'Choose a fresh PROFILES_RUN. Existing runs are kept.'
for file in replay/{memory.sqlite,summary.json,identity.json} corpus/stream-mixed.jsonl; do
    [[ -s $root/$file ]] || die "Missing $root/$file. Point LIFETIME_ROOT to the original Lifetime 001 run."
done
if [[ -f $root/lifetime.lock ]]; then
    exec 9<"$root/lifetime.lock"
    flock -n 9 || die 'Another process holds the Lifetime lock.'
fi
db=$root/replay/memory.sqlite
for suffix in -wal -journal -shm; do
    [[ ! -e $db$suffix ]] || die 'Close the SQLite writer. Never delete sidecars.'
done
expected=99209884d0628be932ab9907659e28b0fd7938cabad18d0b7e99240e655365be
digest() { sha256sum < "$1" | cut -d' ' -f1; }
[[ $(digest "$db") == "$expected" ]] || die 'Not the original Lifetime 001 memory.sqlite.'
stream=$root/corpus/stream-mixed.jsonl
raw=$(digest "$stream")
jq -e --arg h "$raw" '.stream_sha256==$h and .events==11151' "$root/replay/identity.json" >/dev/null ||
    die 'The raw BM25 stream does not match replay/identity.json.'
unset GROK_API_KEY XAI_API_KEY OPENAI_API_KEY SELMEM_API_KEY
export CARGO_NET_OFFLINE=true
opts=(--release --offline --locked --manifest-path "$vg/Cargo.toml" --bin recall-lab)
cargo test "${opts[@]}" profiles:: -- --test-threads=1
mkdir -p "$(dirname "$out")"
cargo run "${opts[@]}" -- "$root/replay" "$out" profiles
m=$out/metrics
jq -e --arg h "$expected" '.mode=="profiles" and .source_sha256==$h and .actor_calls==0' "$m/input.json" >/dev/null
jq -e '.source_unchanged and .mode=="profiles"' "$m/complete.json" >/dev/null
jq -e --arg raw "$raw" --arg plan "$(digest "$out/private/plan.json")" '
    .stream_sha256==$raw and .private_plan_sha256==$plan and .planned_generations==270
    and .http_calls==0 and .new_nights==0 and .replayed_events==0
    and (.rows|length==90) and (.pairs|length==30) and (.factual_controls|length==6)
    and ([.rows[]|[.brief,.arm]]|unique|length==90)
    and all(.rows[]; .tokens<=16000)
    and .arms.minimal.workspaces==0 and .arms.adaptive.briefs==30
    and .arms.minimal.briefs==30 and .arms.raw_bm25.briefs==30
' "$m/profiles.json" >/dev/null || die 'Incomplete comparison or invalid plan.'
[[ $(digest "$db") == "$expected" && $(digest "$stream") == "$raw" ]] || die 'Input changed during comparison.'
jq -r '(["brief","arm","route","tokens","items","workspace","operation","incubated_pair","surprise_bits","elapsed_us","context_sha256"],
        (.rows[]|[.brief,.arm,.route,.tokens,.items,.workspace,.operation,.incubated_pair,.surprise_bits,.elapsed_us,.context_sha256]))|@csv' \
        "$m/profiles.json" > "$m/metrics.csv"
jq '{arms,changed_vs_minimal,incubation,http_calls,planned_generations}' "$m/profiles.json"
tar -czf "$out/profiles-metrics.tar.gz.tmp" -C "$m" input.json complete.json profiles.json metrics.csv
mv "$out/profiles-metrics.tar.gz.tmp" "$out/profiles-metrics.tar.gz"
echo "Metrics only: $out/profiles-metrics.tar.gz"
echo "Keep $out/private/ local. No generation has been requested."
