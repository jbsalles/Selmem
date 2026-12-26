#!/usr/bin/env bash
# No networked generation until the explicit run mode.
set -euo pipefail
set +x
umask 077
cd "$(dirname "$0")/../.."
vg=experiments/vangogh-realistic
lab=$vg/creative-30
root=${LIFETIME_ROOT:-"$vg/results/lifetime-001"}
out=${CREATIVE30_RUN:-"$vg/results/creative-30-001"}
mode=${1:-prepare}
cap=${MAX_HTTP_CALLS:-630}
die() { echo "$*" >&2; exit 1; }
[[ $# -le 1 && $mode =~ ^(prepare|run|status)$ ]] || die 'Use prepare, run or status'
[[ $cap =~ ^[1-9][0-9]{0,3}$ ]] || die 'Invalid cumulative MAX_HTTP_CALLS'
for tool in jq sha256sum flock tar; do command -v "$tool" >/dev/null || die "Missing $tool"; done
api_key=${GROK_API_KEY:-${XAI_API_KEY:-}}
unset GROK_API_KEY XAI_API_KEY
digest() { sha256sum < "$1" | cut -d' ' -f1; }
source_hash=99209884d0628be932ab9907659e28b0fd7938cabad18d0b7e99240e655365be
db=$root/replay/memory.sqlite
stream=$root/corpus/stream-mixed.jsonl
[[ $mode != status || -f $out/frozen/plan.json ]] || die 'No prepared run'
mkdir -p "$out"
exec 8>"$out/creative-30.lock"
flock -n 8 || die 'An acquisition already holds this directory'
if [[ ! -d $out/frozen ]]; then
    [[ -z $(find "$out" -mindepth 1 -maxdepth 1 ! -name creative-30.lock ! -name 'prepare.*' -print -quit) ]] ||
        die 'Use an empty CREATIVE30_RUN directory. Keep previous results intact.'
    for file in "$db" "$root/replay/identity.json" "$root/replay/summary.json" "$stream"; do
        [[ -s $file ]] || die "Missing $file. Point LIFETIME_ROOT at the original Lifetime directory."
    done
    exec 9>>"$root/lifetime.lock"
    flock -n 9 || die 'Lifetime replay is active'
    [[ $(digest "$db") == "$source_hash" ]] || die 'Wrong Lifetime snapshot'
    opts=(--release --locked --manifest-path "$vg/Cargo.toml" --bin recall-lab)
    rustfmt --edition 2021 --config skip_children=true \
        "$vg/src/bin/recall_lab/actor.rs" "$vg/src/bin/creative-30-score.rs"
    cargo test "${opts[@]}" --bin creative-30-score
    tmp=$(mktemp -d "$out/prepare.XXXXXXXX")
    SELMEM_GROK_DESIGN=30x3 cargo run "${opts[@]}" -- "$root/replay" "$tmp/frozen" prepare
    digest "$stream" > "$tmp/frozen/stream.sha256"
    digest "$lab/briefs.txt" > "$tmp/frozen/briefs.sha256"
    mv "$tmp/frozen" "$out/frozen"
    rmdir "$tmp"
    flock -u 9
fi
frozen=$out/frozen
plan=$frozen/plan.json
hash=$(digest "$plan")
[[ $hash == "$(cat "$frozen/plan.sha256")" ]] || die 'Plan checksum mismatch'
[[ $(digest "$lab/briefs.txt") == "$(cat "$frozen/briefs.sha256")" ]] || die 'Brief list changed'
jq -e --arg h "$source_hash" '.mode=="prepare" and .source_sha256==$h and .events==11151 and .traces==8966' "$frozen/metrics/input.json" >/dev/null
jq -e '.source_unchanged==true and .mode=="prepare"' "$frozen/metrics/complete.json" >/dev/null
jq -e --rawfile briefs "$lab/briefs.txt" --arg stream "$(cat "$frozen/stream.sha256")" \
    -f "$lab/check-plan.jq" "$plan" > "$out/exposure.tmp"
mv "$out/exposure.tmp" "$out/exposure.json"
jq '[.jobs[]|del(.body)]|sort_by(.id)' "$plan" > "$out/key.tmp"
mv "$out/key.tmp" "$out/key-630.json"
echo "Frozen 30 briefs × 7 conditions × 3 rounds in $out"
jq -r '"Memory tokens across 630 requests: \(.total_memory_tokens). Empty retrievals: \(.empty_retrievals)/180. Identical context groups: \(.identical_blocks|length)."' "$out/exposure.json"
cd "$out"
mkdir -p attempts answers
shopt -s nullglob
markers=(attempts/*.id)
used=${#markers[@]}
cached=(answers/*.json)
if [[ ! -e binding ]]; then
    ((used==0 && ${#cached[@]}==0)) || die 'Missing run binding'
    printf '%s\n' "$hash" > binding.tmp
    mv binding.tmp binding
fi
[[ $(cat binding) == "$hash" ]] || die 'Answers bound to a different plan'
valid() {
    jq -es 'length==1 and (.[0].choices[0] |
        .finish_reason=="stop" and (.message.content|type=="string" and test("\\S")))' "$1" >/dev/null 2>&1
}
# Recover completed bodies once, including a crash immediately before rename.
declare -A known=() attempted=()
while IFS= read -r id; do known[$id]=1; done < <(jq -r '.jobs[].id' frozen/plan.json)
for ((i=1;i<=used;i++)); do
    [[ -f attempts/$i.id ]] || die "Attempt journal gap at $i"
    id=$(<"attempts/$i.id")
    [[ $id =~ ^[0-9a-f]{20}$ && -n ${known[$id]:-} ]] || die 'Unknown job in journal'
    attempted[$id]=1
    if [[ ! -e answers/$id.json && -s attempts/$i.json ]] && valid "attempts/$i.json"; then
        mv "attempts/$i.json" "answers/$id.json"
    fi
done
cached=(answers/*.json)
for file in "${cached[@]}"; do
    id=${file##*/}; id=${id%.json}
    [[ $id =~ ^[0-9a-f]{20}$ && -n ${attempted[$id]:-} ]] && valid "$file" || die "Invalid cached answer $file"
done
done_count=${#cached[@]}
echo "Valid answers $done_count/630 | HTTP $used/$cap | minimum cumulative cap to finish $((used+630-done_count))"
[[ $mode == run ]] || exit 0
if ((done_count<630)); then
    command -v curl >/dev/null || die 'Missing curl'
    if [[ -z $api_key && -t 0 ]]; then
        read -rsp 'xAI API key (hidden): ' api_key
        echo >&2
    fi
    [[ $api_key =~ ^[a-zA-Z0-9._~-]+$ ]] || die 'Set XAI_API_KEY or GROK_API_KEY locally'
    # Materialize the queue privately and check extraction before any paid call.
    trap 'rm -f queue.tmp request.tmp' EXIT
    jq -r '.jobs[] | .id+" "+(.draw|tostring)+" "+(.body|tojson)' frozen/plan.json > queue.tmp
    [[ $(wc -l < queue.tmp) == 630 ]] || die 'Invalid queue length'
    while IFS=' ' read -r id draw body; do
        [[ ! -e answers/$id.json ]] || continue
        ((used < cap)) || die "HTTP limit reached. Still missing $((630-done_count)). Review attempts before increasing MAX_HTTP_CALLS."
        printf '%s\n' "$body" > request.tmp
        ((++used))
        base=attempts/$used
        (set -C; printf '%s\n' "$id" > "$base.id")
        echo "Round $draw/3 | Grok $((done_count+1))/630 | HTTP $used/$cap"
        if ! printf 'Authorization: Bearer %s\n' "$api_key" | curl --disable --silent --show-error \
            --fail-with-body --connect-timeout 20 --max-time 300 --retry 0 \
            --header @- --header 'Content-Type: application/json' --data-binary @request.tmp \
            --output "$base.json" https://api.x.ai/v1/chat/completions; then
            rm -f request.tmp
            die "Stopped. Inspect $base.json locally. Run status before resuming."
        fi
        rm -f request.tmp
        valid "$base.json" || die "Incomplete answer. Inspect $base.json locally. Run status before resuming."
        mv "$base.json" "answers/$id.json"
        ((++done_count))
    done < queue.tmp
    rm -f queue.tmp
fi
unset api_key
((done_count==630)) || die 'Incomplete job stream'
# Blind export excludes retrieval metadata and randomizes order within a brief by anonymous ID.
jq -s 'reduce .[] as $row ({}; .[$row.id]=$row.answer)' < <(
    for file in answers/*.json; do
        name=${file##*/}
        jq -c --arg id "${name%.json}" '{id:$id,answer:.choices[0].message.content}' "$file"
    done
) > texts.tmp
jq -e --slurpfile answers texts.tmp '
    {protocol:"lifetime-creative-30-v1",items:[.[] | {id,query,brief,answer:$answers[0][.id]}]|sort_by(.query,.id)} |
    if (.items|length)==630 and all(.items[]; .answer!=null) then . else error("missing answer") end
' key-630.json > ballot.tmp
mv ballot.tmp grok-blind-630.json
rm -f texts.tmp
mkdir -p blind
files=()
for n in {1..10}; do
    printf -v file 'blind/part-%02d.json' "$n"
    jq --argjson n "$n" '.items |= map(select(((.query-1)/3|floor)==($n-1)))' grok-blind-630.json > "$file"
    files+=("$file")
done
tar -czf blind.tmp "${files[@]}"
mv blind.tmp grok-blind-630.tar.gz
echo "Complete: $PWD/grok-blind-630.tar.gz. Keep key-630.json private until scoring."
