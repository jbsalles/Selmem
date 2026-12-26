#!/usr/bin/env bash
# Explicit acquisition only. No Cargo, SQLite or retrieval in this launcher.
set +x
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
vg=experiments/vangogh-realistic
lab=$vg/creative-depth-grok
briefs=$vg/creative-64k/briefs.txt
source_dir=${DEPTH_RUN:-"$vg/results/creative-depth-001"}
out=${DEPTH_GROK_RUN:-"$vg/results/creative-depth-grok-001"}
mode=${1:-prepare}
cap=${MAX_HTTP_CALLS:-270}
die() { echo "$*" >&2; exit 1; }
digest() { sha256sum < "$1" | cut -d' ' -f1; }
[[ $# -le 1 && $mode =~ ^(prepare|status|run|export)$ ]] || die 'Use prepare, status, run or export.'
[[ $cap =~ ^[1-9][0-9]{0,3}$ ]] || die 'Invalid cumulative MAX_HTTP_CALLS.'
key_value=${GROK_API_KEY:-${XAI_API_KEY:-}}
unset GROK_API_KEY XAI_API_KEY
for tool in jq sha256sum flock tar; do command -v "$tool" >/dev/null || die "Missing $tool"; done
[[ ! -L $out ]] || die 'Choose a private output directory.'
if [[ $mode == prepare ]]; then mkdir -p "$out"; fi
[[ -d $out ]] || die 'Run prepare offline first.'
exec 8>>"$out/depth-grok.lock"
flock -n 8 || die 'Another process holds this run.'
frozen=$out/frozen
if [[ ! -d $frozen ]]; then
    [[ $mode == prepare ]] || die 'Run prepare offline first.'
    [[ -z $(find "$out" -mindepth 1 -maxdepth 1 ! -name depth-grok.lock -print -quit) ]] ||
        die 'Choose a new DEPTH_GROK_RUN. Keep previous results intact.'
    for tool in od shuf paste; do command -v "$tool" >/dev/null || die "Missing $tool"; done
    manifest=$lab/contexts.tsv
    [[ $(digest "$manifest") == 2b1287191d4744c5404d3184475f7c234ea9e44de55da4aba5e291bb0214773b ]] ||
        die 'Unexpected Creative Depth manifest.'
    [[ $(digest "$briefs") == 9314adbcbb214a1bee3f5062eb8edf177e77b0d8180f48b926a1840b1fc39318 ]] ||
        die 'Expected the original Creative 30 briefs.'
    [[ -d $source_dir/private ]] || die "Missing $source_dir/private. Set DEPTH_RUN to the existing Creative Depth directory."
    tmp=$(mktemp -d "$out/prepare.XXXXXXXX")
    trap 'rm -rf -- "$tmp"' EXIT
    mkdir "$tmp/requests"
    # If the metrics are still present, also verify their correspondence to the pinned selection.
    if [[ -f $source_dir/metrics/depth.json ]]; then
        jq -er -f "$lab/select.jq" "$source_dir/metrics/depth.json" > "$tmp/selection"
        cmp -s "$manifest" "$tmp/selection" || die 'The local 16k selection differs from the analyzed run.'
        rm "$tmp/selection"
    fi
    total=0
    while IFS=$'\t' read -r q arm tokens hash; do
        file=$source_dir/private/$hash.txt
        [[ -s $file && -f $file && ! -L $file ]] || die "Missing original context Q$q $arm at $file"
        [[ $(digest "$file") == "$hash" ]] || die "Context mismatch Q$q $arm"
        request=$tmp/requests/$hash.json
        jq -enc --rawfile briefs "$briefs" --rawfile notes "$file" --argjson q "$q" \
            -f "$lab/request.jq" > "$request"
        actual=$(jq -ejr '.messages[1].content|fromjson|.notes' "$request" | sha256sum | cut -d' ' -f1)
        [[ $actual == "$hash" ]] || die "Encoding changed context Q$q $arm"
        ((total+=tokens))
    done < "$manifest"
    [[ $total == 1425344 ]] || die 'Unexpected token total.'
    # Random ballot labels, independent permutations for each of the three rounds.
    od -An -v -w10 -tx1 -N2700 /dev/urandom | tr -d ' ' > "$tmp/ids"
    for draw in 1 2 3; do
        shuf "$manifest" | awk -v d="$draw" '{print d "\t" $0}'
    done > "$tmp/order"
    paste "$tmp/ids" "$tmp/order" | jq -eRn --rawfile briefs "$briefs" \
        --rawfile manifest "$manifest" -f "$lab/key.jq" > "$tmp/key-270.json"
    rm "$tmp/ids" "$tmp/order"
    (
        cd "$tmp"
        jq -er '.[]|[.id,.draw,.context_sha256]|@tsv' key-270.json > queue.tsv
        sha256sum key-270.json queue.tsv requests/*.json > checksums
    )
    mv "$tmp" "$frozen"
    trap - EXIT
fi
cd "$out"
(cd frozen && sha256sum --quiet -c checksums) || die 'Frozen requests or key changed.'
hash=$(digest frozen/checksums)
mkdir -p attempts answers
shopt -s nullglob
markers=(attempts/*.id)
used=${#markers[@]}
cached=(answers/*.json)
if [[ ! -e binding ]]; then
    ((used==0 && ${#cached[@]}==0)) || die 'Missing plan binding.'
    printf '%s\n' "$hash" > binding.tmp
    mv binding.tmp binding
fi
[[ $(cat binding) == "$hash" ]] || die 'Wrong plan for this run.'
valid() {
    jq -es 'length==1 and (.[0].choices[0] |
        .finish_reason=="stop" and (.message.content|type=="string" and test("\\S")))' "$1" >/dev/null 2>&1
}
declare -A known=() attempted=()
while IFS=$'\t' read -r id draw block; do
    [[ $id =~ ^[0-9a-f]{20}$ && $draw =~ ^[123]$ && $block =~ ^[0-9a-f]{64}$ ]] ||
        die 'Invalid queue.'
    known[$id]=1
done < frozen/queue.tsv
[[ ${#known[@]} == 270 ]] || die 'Invalid queue length.'
for ((i=1;i<=used;i++)); do
    [[ -f attempts/$i.id ]] || die "Attempt journal gap at $i."
    id=$(<"attempts/$i.id")
    [[ $id =~ ^[0-9a-f]{20}$ && -n ${known[$id]:-} ]] || die 'Unknown job in journal.'
    attempted[$id]=1
    # A crash can occur after writing a successful response but before moving it.
    if [[ ! -e answers/$id.json && -s attempts/$i.json && -f attempts/$i.http &&
          $(cat "attempts/$i.http") == 200 ]] && valid "attempts/$i.json"; then
        mv "attempts/$i.json" "answers/$id.json"
    fi
done
cached=(answers/*.json)
for file in "${cached[@]}"; do
    id=${file##*/}; id=${id%.json}
    [[ $id =~ ^[0-9a-f]{20}$ && -n ${attempted[$id]:-} ]] && valid "$file" ||
        die "Unknown or invalid cached response $file"
done
done_count=${#cached[@]}
echo "Grok 4.3 | 90 verified contexts | 3 rounds | 4,276,032 note tokens (cl100k_base)"
echo "Valid answers $done_count/270 | attempts $used/$cap | minimum cumulative cap $((used+270-done_count))"
if [[ $mode == prepare || $mode == status ]]; then exit 0; fi
if [[ $mode == run ]] && ((done_count<270)); then
    ((used<cap)) || die 'Cumulative cap reached. Review attempts before raising MAX_HTTP_CALLS.'
    command -v curl >/dev/null || die 'Missing curl.'
    if [[ -z $key_value && -t 0 ]]; then
        read -rsp 'xAI API key (hidden): ' key_value
        echo >&2
    fi
    [[ $key_value =~ ^[a-zA-Z0-9._~-]+$ ]] || die 'Set GROK_API_KEY or XAI_API_KEY locally.'
    while IFS=$'\t' read -r id draw block; do
        [[ ! -e answers/$id.json ]] || continue
        if ((used>=cap)); then
            echo "Paused at the cumulative cap. $done_count/270 answers saved."
            exit 0
        fi
        ((++used))
        base=attempts/$used
        (set -C; printf '%s\n' "$id" > "$base.id")
        echo "Round $draw/3 | Grok $((done_count+1))/270 | HTTP $used/$cap"
        if ! printf 'Authorization: Bearer %s\n' "$key_value" | curl --disable --silent --show-error \
            --fail-with-body --connect-timeout 20 --max-time 300 --retry 0 \
            --header @- --header 'Content-Type: application/json' \
            --data-binary "@frozen/requests/$block.json" --output "$base.json" \
            --write-out '%{http_code}' https://api.x.ai/v1/chat/completions > "$base.http"; then
            die "Stopped at $base. Inspect the response privately before resuming."
        fi
        [[ $(cat "$base.http") == 200 ]] && valid "$base.json" ||
            die "Incomplete response. Inspect $base.json privately before resuming."
        mv "$base.json" "answers/$id.json"
        ((++done_count))
    done < frozen/queue.tsv
fi
unset key_value
((done_count==270)) || die 'The blind export requires all 270 answers.'
mkdir -p blind
jq -en --slurpfile key frozen/key-270.json '
    (reduce inputs as $r ({}; .[input_filename|split("/")[-1]|rtrimstr(".json")]=$r.choices[0].message.content)) as $texts |
    {protocol:"lifetime-creative-depth-grok-v1",
     items:[$key[0][] | {id,query,brief,answer:$texts[.id]}]|sort_by(.query,.id)} |
    if (.items|length)==270 and all(.items[]; .answer!=null) then . else error("missing answer") end
' answers/*.json > ballot.tmp
mv ballot.tmp grok-blind-270.json
files=()
for n in {1..10}; do
    printf -v file 'blind/part-%02d.json' "$n"
    jq -e --argjson n "$n" '.items |= map(select(((.query-1)/3|floor)==($n-1))) |
       if (.items|length)==27 then . else error("bad part length") end' grok-blind-270.json > "$file"
    files+=("$file")
done
tar -czf blind.tmp "${files[@]}"
mv blind.tmp grok-blind-270.tar.gz
echo "Complete: $PWD/grok-blind-270.tar.gz. Keep frozen/key-270.json private until ratings are fixed."
