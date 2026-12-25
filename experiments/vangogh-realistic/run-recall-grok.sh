#!/usr/bin/env bash
# Linux. Run locally on the original Lifetime directory. Never replay intake.
set -euo pipefail
set +x
umask 077
cd "$(dirname "$0")/../.."
vg=experiments/vangogh-realistic
root=${LIFETIME_ROOT:-"$vg/results/lifetime-001"}
out=${GROK_RUN:-"$vg/results/recall-grok-001"}
mode=${1:-run}
die() { echo "$*" >&2; exit 1; }
[[ $# -le 1 ]] || die 'Expected one mode'
case "$mode" in
    run|prepare) total=48; frozen=frozen; ballot=grok-blind.json; labels=key.json ;;
    run56|prepare56) total=56; frozen=frozen56; ballot=grok-blind-56.json; labels=key-56.json ;;
    *) die 'Expected run, prepare, run56 or prepare56' ;;
esac
cap=${MAX_HTTP_CALLS:-$total}
[[ $cap =~ ^[1-9][0-9]{0,3}$ ]] || die 'Invalid cumulative MAX_HTTP_CALLS'
for tool in jq sha256sum flock curl; do command -v "$tool" >/dev/null || die "Missing $tool"; done
key=${GROK_API_KEY:-${XAI_API_KEY:-}}
unset GROK_API_KEY XAI_API_KEY
if [[ $mode == run* ]]; then
    if [[ -z $key && -t 0 ]]; then
        read -rsp 'xAI API key (hidden): ' key
        echo >&2
    fi
    [[ $key =~ ^[a-zA-Z0-9._~-]+$ ]] || die 'Set XAI_API_KEY or GROK_API_KEY locally'
fi
db=$root/replay/memory.sqlite
stream=$root/corpus/stream-mixed.jsonl
for file in "$db" "$stream" "$root/replay/summary.json" "$root/replay/identity.json"; do
    [[ -s $file ]] || die "Missing $file. Set LIFETIME_ROOT to your existing Lifetime directory."
done
mkdir -p "$out"
exec 8>"$out/actor.lock"
flock -n 8 || die 'This actor run is already locked'
exec 9>>"$root/lifetime.lock"
flock -n 9 || die 'Lifetime replay is active'
digest() { sha256sum < "$1" | cut -d' ' -f1; }
for suffix in -wal -journal -shm; do
    [[ ! -e $db$suffix ]] || die 'Close the SQLite writer before using this run'
done
# Bind this run to the actual input digest in recall-lab-v2 metrics/input.json.
source_hash=99209884d0628be932ab9907659e28b0fd7938cabad18d0b7e99240e655365be
[[ $(digest "$db") == "$source_hash" ]] || die 'Not the measured Lifetime SQLite snapshot'
design=$total
if [[ $total == 48 && -e $out/frozen56 ]]; then
    die 'This directory has been extended. Use run56 or prepare56.'
fi
if [[ $total == 56 && -d $out/frozen ]]; then
    design=8
    old=$out/frozen/plan.json
    previous=$(digest "$old")
    [[ $previous == "$(cat "$out/frozen/plan.sha256")" ]] || die 'Original checksum mismatch'
    jq -e --arg h "$source_hash" '.mode=="prepare" and .source_sha256==$h' "$out/frozen/metrics/input.json" >/dev/null
    jq -e '.source_unchanged==true' "$out/frozen/metrics/complete.json" >/dev/null
    if [[ -e $out/binding ]]; then
        [[ $(cat "$out/binding") == "$previous" ]] || die 'Wrong original run binding'
    fi
fi
if [[ ! -d $out/$frozen ]]; then
    if [[ $design != 8 && -e $out/attempts ]] || [[ -e $out/binding56 ]]; then
        die 'Missing plan for prior requests'
    fi
    opts=(--release --locked --manifest-path "$vg/Cargo.toml" --bin recall-lab)
    rustfmt --edition 2021 --config skip_children=true \
        src/recall/retrieve/{pipeline,adaptive,associative}.rs "$vg"/src/bin/{recall-lab,recall_lab/actor}.rs
    cargo test --release --lib recall::retrieve::associative::tests
    cargo test "${opts[@]}"
    tmp=$(mktemp -d "$out/prepare.XXXXXXXX")
    SELMEM_GROK_DESIGN=$design cargo run "${opts[@]}" -- "$root/replay" "$tmp/frozen" prepare
    if [[ $design == 8 ]]; then
        jq -e --slurpfile prior "$old" --arg digest "$previous" '
          if (.jobs|length)==8 and all(.jobs[]; .arm=="wide_propagation") and
             ($prior[0].jobs|length)==48 and $prior[0].stream_sha256==.stream_sha256 and
             $prior[0].cap==.cap and $prior[0].protocol==.protocol
          then .jobs=($prior[0].jobs+.jobs) | .extended_from=$digest
          else error("incompatible extension") end' "$tmp/frozen/plan.json" > "$tmp/joined"
        mv "$tmp/joined" "$tmp/frozen/plan.json"
        digest "$tmp/frozen/plan.json" > "$tmp/frozen/plan.sha256"
    fi
    mv "$tmp/frozen" "$out/$frozen"
    rmdir "$tmp"
fi
flock -u 9
plan=$out/$frozen/plan.json
hash=$(digest "$plan")
[[ $hash == "$(cat "$out/$frozen/plan.sha256")" ]] || die 'Plan checksum mismatch'
jq -e --arg h "$source_hash" '.mode=="prepare" and .source_sha256==$h' "$out/$frozen/metrics/input.json" >/dev/null
jq -e '.source_unchanged==true and .mode=="prepare"' "$out/$frozen/metrics/complete.json" >/dev/null
if [[ $design == 8 ]]; then
    jq -e --arg digest "$previous" --slurpfile prior "$old" '
        .extended_from==$digest and .jobs[:48]==$prior[0].jobs' "$plan" >/dev/null
fi
jq -e --arg stream "$(digest "$stream")" --argjson n "$total" '
  .protocol=="lifetime-grok-v1" and .stream_sha256==$stream and .cap==4000 and
  (.jobs|length)==$n and ([.jobs[].id]|unique|length)==$n and
  ([.jobs[].query]|unique)==[1,2,3,4,5,6,7,8] and
  (.jobs|group_by(.query)|all(
     (map(.arm)|sort)==(["adaptive","native","none","raw_bm25","wide_associative"] +
        (if $n==56 then ["wide_propagation"] else [] end) + ["wide_recursive"])
     and (map(.brief)|unique|length)==1 and (map(.kind)|unique|length)==1)) and
  all(.jobs[]; (.id|test("^[0-9a-f]{20}$")) and .body.model=="grok-4.3" and
      .tokens<=4000 and (.arm!="none" or .tokens==0))' "$plan" >/dev/null || die 'Invalid frozen design'
jq '[.jobs[] | del(.body)] | sort_by(.id)' "$plan" > "$out/$labels"
echo "$total frozen prompts. Private key and context statistics in $out/$labels"
jq -r 'group_by(.query)[] | (map(select(.arm=="wide_recursive"))[0]) as $r |
    (map(select(.arm=="wide_propagation"))[0]) as $p |
    if $p then "Q\($r.query): \($p.pooled) convergent, \($p.hops[2]+$p.hops[3]) deeper, same as recursive: \($p.context_sha256==$r.context_sha256)"
    else "Q\($r.query): \($r.hops[2]+$r.hops[3]) deeper items packed, same as one hop: \($r.context_sha256 == (map(select(.arm=="wide_associative"))[0].context_sha256))" end' "$out/$labels"
[[ $mode == run* ]] || exit 0

mkdir -p "$out/attempts" "$out/answers"
cd "$out"
binding=binding
if [[ $total == 56 ]]; then binding=binding56; fi
if [[ ! -e $binding ]]; then
    if [[ -n $(ls -A attempts) || -n $(ls -A answers) ]]; then
        [[ $design == 8 && -e binding ]] || die 'Missing run binding'
    fi
    printf '%s\n' "$hash" > "$binding.tmp"
    mv "$binding.tmp" "$binding"
fi
[[ $(cat "$binding") == "$hash" ]] || die 'Refusing to mix acquisition plans'
valid() {
    jq -es 'length==1 and (.[0].choices[0] |
        .finish_reason=="stop" and (.message.content | type=="string" and test("\\S")))' "$1" >/dev/null 2>&1
}
shopt -s nullglob
prior=(attempts/*.id)
used=${#prior[@]}
for ((i=0;i<total;i++)); do
    id=$(jq -er ".jobs[$i].id" "$frozen/plan.json")
    dest=answers/$id.json
    if [[ -e $dest ]]; then
        valid "$dest" || die "Invalid cached answer $id"
        continue
    fi
    # Recover a completed response even if the previous process died before the move.
    for marker in attempts/*.id; do
        if [[ $(cat "$marker") == "$id" ]] && valid "${marker%.id}.json"; then
            mv "${marker%.id}.json" "$dest"
            break
        fi
    done
    [[ ! -e $dest ]] || continue
    ((used < cap)) || die "Cumulative cap reached. Review attempts before raising MAX_HTTP_CALLS above $used."
    jq -ec ".jobs[$i].body" "$frozen/plan.json" > request.tmp
    ((++used))
    base=attempts/$used
    (set -C; printf '%s\n' "$id" > "$base.id")
    echo "Grok $((i+1))/$total | HTTP $used/$cap"
    if ! printf 'Authorization: Bearer %s\n' "$key" | curl --disable --silent --show-error \
        --fail-with-body --connect-timeout 20 --max-time 300 --retry 0 \
        --header @- --header 'Content-Type: application/json' --data-binary @request.tmp \
        --output "$base.json" https://api.x.ai/v1/chat/completions; then
        rm -f request.tmp
        die "Request failed. Check $base.json locally. Rerun to resume."
    fi
    rm -f request.tmp
    valid "$base.json" || die "Incomplete answer. Check $base.json locally. Rerun to resume."
    mv "$base.json" "$dest"
done
unset key
jq -n --slurpfile key "$labels" '
    {protocol:"lifetime-grok-v1",items:[$key[0][] | {id,query,kind,brief}]|sort_by(.query,.id)}' > index.tmp
jq -s 'reduce .[] as $row ({}; .[$row.id]=$row.answer)' < <(
    for file in answers/*.json; do
        name=${file##*/}
        jq -c --arg id "${name%.json}" '{id:$id,answer:.choices[0].message.content}' "$file"
    done
) > texts.tmp
jq -e --slurpfile answers texts.tmp --argjson n "$total" '
    .items |= map(. + {answer:$answers[0][.id]}) |
    if (.items|length)==$n and all(.items[]; .answer!=null) then . else error("incomplete") end
' index.tmp > ballot.tmp
mv ballot.tmp "$ballot"
rm -f index.tmp texts.tmp
echo "Complete: $PWD/$ballot ($used attempts). Keep $labels private until scoring."
