#!/usr/bin/env bash
# SelMem Lifetime 001 / Profiles V2. Run with Bash on the host that prepared
# /tmp/selmem-profiles-002. No SQLite, Cargo, retrieval or new message generation.
# Modes: check (default), run, status, export. A run resumes the same journal.
# Maximum one paid attempt per planned cell. Failed or ambiguous calls are
# recorded as missing and never resent. Do not remove the journal to resume.
set +x
set -euo pipefail
umask 077
die() { printf '%s\n' "$*" >&2; exit 1; }
key_value=${GROK_API_KEY:-${XAI_API_KEY:-}}
unset GROK_API_KEY XAI_API_KEY OPENAI_API_KEY
mode=${1:-check}
cap=${MAX_HTTP_CALLS:-270}
[[ $# -le 1 && $mode =~ ^(check|status|run|export)$ ]] || die 'Use check, status, run or export.'
[[ $cap =~ ^[1-9][0-9]{0,2}$ ]] && (( cap <= 270 )) || die 'MAX_HTTP_CALLS must be in 1..270.'
for tool in jq sha256sum flock od tar mktemp cmp; do
    command -v "$tool" >/dev/null || die "Missing $tool"
done
root=${PROFILES_V2_RUN:-/tmp/selmem-profiles-002}
[[ -d $root && -O $root && ! -L $root ]] || die 'Set PROFILES_V2_RUN to your existing private V2 run directory.'
cd -- "$root"
[[ -d private && ! -L private && -d metrics && ! -L metrics ]] || die 'Expected original V2 private/ and metrics/ directories.'
plan=private/plan.json
metrics=metrics/profiles.json
plan_sha=52634c77ce9a0ae48bb47ae776128df0ce0fbef835ffb77c0342906553a000df
metrics_sha=a299dd1655c5141c811509a10a83042c99d3ccb9767c204db1c8eb6011d39302
digest() { sha256sum < "$1" | cut -d' ' -f1; }
verify() {
    [[ -s $1 && -f $1 && ! -L $1 && $(digest "$1") == "$2" ]] || die "Missing or changed file: $1"
}
verify "$plan" "$plan_sha"
verify "$metrics" "$metrics_sha"
out=grok-4.3
if [[ ! -e $out ]]; then mkdir "$out"; fi
[[ -d $out && -O $out && ! -L $out ]] || die 'Unsafe output directory.'
exec 9<"$out"
flock -n 9 || die 'Another process holds this run.'
tmp=$(mktemp -d "$out/.check.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
# Validate all planned cells and exact V2 row bindings before asking for a key.
jq -er --slurpfile metrics "$metrics" --arg sha "$plan_sha" '
    $metrics[0] as $m | . as $jobs |
    if ($m.protocol == "lifetime-profiles-v2" and $m.private_plan_sha256==$sha
      and $m.http_calls==0 and $m.planned_generations==270 and ($m.rows|length)==90
      and ($m.rows|map(.tokens)|add)==993416 and ($m.rows|all(.tokens>0 and .tokens<=16000))
      and length==270 and (map([.round,.brief,.arm])|unique|length)==270
      and all(.[]; . as $j |
        (.round==1 or .round==2 or .round==3) and (.brief>=1 and .brief<=30)
        and (.arm=="adaptive" or .arm=="minimal" or .arm=="raw_bm25")
        and (.file|test("^[0-9a-f]{64}\\.json$"))
        and (.messages_sha256|test("^[0-9a-f]{64}$"))
        and (.context_sha256|test("^[0-9a-f]{64}$"))
        and ([$m.rows[]|select(.brief==$j.brief and .arm==$j.arm and .context_sha256==$j.context_sha256)]|length)==1)
      and (group_by(.brief,.arm)|all((map([.file,.messages_sha256,.context_sha256])|unique|length)==1)))
    then $jobs|unique_by(.brief,.arm)[]|[.brief,.file,.messages_sha256,.context_sha256]|@tsv
    else error("Invalid V2 assignment") end
' "$plan" > "$tmp/inputs"
# Read the original serialized arrays. The SHA of the pretty JSON is stored
# in the plan. The file name itself is a hash of the compact representation.
while IFS=$'\t' read -r q file messages_hash context_hash; do
    verify "private/$file" "$messages_hash"
    # jq 1.7 index() returns byte offsets, whereas string slices count
    # Unicode code points. Split on the sentinel and preserve any repeats
    # inside the memory, including embedded or trailing newlines.
    jq -ejr '
        if length==2 and .[0].role=="system" and .[1].role=="user" then
            .[1].content | select(startswith("Brief\n")) |
            split("\n\nMemory\n") | select(length>=2) |
            .[1:] | join("\n\nMemory\n")
        else error("bad messages") end
    ' "private/$file" > "$tmp/context" || die "Invalid V2 message for brief $q ($file)"
    [[ -s $tmp/context && $(digest "$tmp/context") == "$context_hash" ]] ||
        die "V2 context mismatch for brief $q ($file). No request sent."
    jq -ec --argjson q "$q" '
        .[1].content | split("\n\nMemory\n")[0] | ltrimstr("Brief\n") |
        select(length>0) | {q:$q,text:.}
    ' "private/$file" >> "$tmp/briefs" || die "Invalid V2 brief $q ($file)"
done < "$tmp/inputs"
jq -es 'group_by(.q) | length==30 and all(length==3 and (map(.text)|unique|length)==1)' "$tmp/briefs" >/dev/null || die 'Inconsistent brief text.'
# Random labels stay local. Keep V2 order, including the rotation within each
# round. Use a distinct identifier for every independent sample.
if [[ ! -e $out/key.json ]]; then
    [[ ! -e $out/attempts && ! -e $out/binding ]] || die 'Missing original mapping. Restore it before resuming.'
    od -An -v -w12 -tx1 -N3240 /dev/urandom | tr -d ' ' > "$tmp/ids"
    jq -e --rawfile ids "$tmp/ids" --slurpfile briefs "$tmp/briefs" '
      ($ids|split("\n")|map(select(length>0))) as $labels |
      ($briefs|map({key:(.q|tostring),value:.text})|from_entries) as $qs |
      to_entries | map(.key as $k | .value + {id:$labels[$k],query:.value.brief,
        prompt:$qs[(.value.brief|tostring)]})' "$plan" > "$tmp/key"
    mv "$tmp/key" "$out/key.json"
fi
jq -e --slurpfile p "$plan" '
    length==270 and (map(.id)|unique|length)==270 and
    all(.[]; (.id|test("^[0-9a-f]{24}$")) and .query==.brief and (.prompt|length>0)) and
    (map(del(.id,.query,.prompt))==$p[0])
' "$out/key.json" >/dev/null || die 'Mapping and V2 plan differ.'
settings='{"model":"grok-4.3","reasoning_effort":"none","temperature":0.7,"max_completion_tokens":640}'
printf '%s\n' "$plan_sha" "$(digest "$out/key.json")" "$settings" > "$tmp/binding"
if [[ ! -e $out/binding && ! -e $out/attempts ]]; then
    mv "$tmp/binding" "$out/binding"
else
    cmp -s "$tmp/binding" "$out/binding" || die 'Run binding changed. Stop before sending.'
fi
journal=$out/attempts
mkdir -p "$journal"
jq -er '.[]|[.id,.round,.file,.messages_sha256]|@tsv' "$out/key.json" > "$tmp/queue"
valid() {
    [[ -s $1.json && -f $1.http && $(<"$1.http") == 200 ]] &&
    jq -es 'length==1 and (.[0].choices[0] |
        .finish_reason=="stop" and (.message.content|type=="string" and test("\\S")))' "$1.json" >/dev/null 2>&1
}
count=0
used=0
good=0
while IFS=$'\t' read -r id round file messages_hash; do
    ((++count))
    base=$journal/$count
    if [[ -f $base.id ]]; then
        [[ $(<"$base.id") == "$id" ]] && (( count == used+1 )) || die "Journal mismatch at $count."
        ((++used))
        if valid "$base"; then ((++good)); else echo "Unresolved attempt $count (will not resend)." >&2; fi
    elif [[ -e $base.json || -e $base.http ]]; then
        die "Missing marker at $count. Check the original journal."
    fi
done < "$tmp/queue"
shopt -s nullglob
markers=("$journal"/*.id)
(( count==270 && ${#markers[@]}==used )) || die 'Unknown journal entries or bad queue.'
echo "Profiles V2 | Grok 4.3 | 90 verified inputs x 3 rounds | 2,980,248 memory tokens (cl100k_base)"
echo "Valid answers $good/270 | attempts $used/270 | cumulative limit $cap"
if [[ $mode == check || $mode == status ]]; then exit 0; fi
if [[ $mode == run && $used -lt $cap ]]; then
    command -v curl >/dev/null || die 'Missing curl.'
    if [[ -z $key_value && -t 0 ]]; then
        read -rsp 'xAI API key (hidden): ' key_value
        echo >&2
    fi
    [[ $key_value =~ ^[a-zA-Z0-9._~-]+$ ]] || die 'Set GROK_API_KEY or XAI_API_KEY locally.'
    count=0
    while IFS=$'\t' read -r id round file messages_hash; do
        ((++count))
        if (( count <= used )); then continue; fi
        if (( used >= cap )); then break; fi
        base=$journal/$count
        cp -- "private/$file" "$tmp/messages"
        verify "$tmp/messages" "$messages_hash"
        # Preserve the frozen V2 system and user messages byte for byte.
        { printf '%s,"messages":' "${settings%\}}"; cat "$tmp/messages"; printf '}\n'; } > "$tmp/request"
        jq -e '(.messages|length)==2 and .model=="grok-4.3"' "$tmp/request" >/dev/null
        printf '%s\n' "$id" > "$tmp/reserved"
        ln "$tmp/reserved" "$base.id" || die 'Attempt already reserved.'
        rm "$tmp/reserved"
        ((++used))
        echo "Round $round/3 | Grok $used/270 | HTTP $used/$cap"
        if ! printf 'Authorization: Bearer %s\n' "$key_value" |
          curl --disable --silent --show-error --fail-with-body --connect-timeout 20 \
            --max-time 300 --retry 0 --proto '=https' --header @- \
            --header 'Content-Type: application/json' --data-binary "@$tmp/request" \
            --output "$base.json" --write-out '%{http_code}' \
            https://api.x.ai/v1/chat/completions > "$base.http"; then
            die "Stopped at $used (HTTP $(<"$base.http")). Inspect $PWD/$base.json privately. Re-running continues at the next cell."
        fi
        valid "$base" || die "Incomplete answer at $used. Check $PWD/$base.json privately before resuming."
        ((++good))
    done < "$tmp/queue"
fi
unset key_value
echo "Valid answers $good/270 | attempts $used/270"
if [[ $mode == run && $used -lt 270 ]]; then
    echo 'Paused at the requested limit. Run again with a higher limit (at most 270) to continue.'
    exit 0
fi
((good>0)) || die 'No complete answer available for export.'
# Export complete answers only, in blind order. Never include request files,
# account metadata, the mapping, model reasoning or memory blocks.
: > "$tmp/answers"
for ((i=1;i<=used;i++)); do
    base=$journal/$i
    if valid "$base"; then
        jq -ec --arg id "$(<"$base.id")" '{id:$id,answer:.choices[0].message.content}' "$base.json" >> "$tmp/answers"
    fi
done
mkdir "$tmp/blind"
jq -en --slurpfile key "$out/key.json" --slurpfile answers "$tmp/answers" --argjson n "$good" '
    ($answers|map({key:.id,value:.answer})|from_entries) as $a |
    [$key[0][] | select($a[.id]!=null) | {id,query,brief:.prompt,answer:$a[.id]}] |
    if length==$n then sort_by(.query,.id) else error("inconsistent export") end
' > "$tmp/ballot"
for n in {1..10}; do
    printf -v part 'part-%02d.json' "$n"
    jq -e --argjson n "$n" '
        {protocol:"lifetime-profiles-v2-blind",items:map(select(((.query-1)/3|floor)==($n-1)))}
    ' "$tmp/ballot" > "$tmp/blind/$part"
done
tar -czf "$tmp/blind.tar.gz" -C "$tmp" blind
target=$out/grok-blind-$good.tar.gz
mv "$tmp/blind.tar.gz" "$target"
echo "Blind export: $PWD/$target"
echo "Keep $PWD/$out/key.json private until ratings are fixed."
if ((good!=270)); then echo 'Partial export. Failed and unsent cells are absent.' >&2; fi
