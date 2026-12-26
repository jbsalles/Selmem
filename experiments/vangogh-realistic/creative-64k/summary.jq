def check($test; $msg): if $test then . else error($msg) end;
def average: add / length;
def rounded: (.*10|round)/10;
def budgets: [4000,8000,16000,32000,64000];
def arms:
    (["none","raw_bm25"] + [
      ("associative","recursive","propagation") as $mode
      | ("legacy","expanded","rich","conditional","abstract","inhibit","full") as $v
      | $mode+"_"+$v
    ])|sort;
check(.protocol=="lifetime-creative-64k-v1"; "wrong protocol")
| .rows
| check(length==3450; "incomplete sweep")
| check((map(.query)|unique)==[range(1;31)]; "wrong briefs")
| check(group_by(.query)|all((map(.arm)|unique)==arms); "wrong arms")
| check(group_by(.query,.arm)|all((map(.budget)|sort)==budgets); "wrong budgets")
| check(all(.tokens>=0 and .tokens<=.budget and .narrative_tokens>=0 and
    (.context_sha256|test("^[0-9a-f]{64}$")) and
    .items==(.hops|add) and (.hops|length)==4 and
    .empty==(.tokens==0) and (.gated==false or .empty) and
    (if .arm=="none" then .empty elif .arm=="raw_bm25" then (.empty|not) else true end));
    "invalid context")
| check(group_by(.query,.arm)|all(
    if (.[0].arm|test("_(expanded|rich|conditional|abstract|inhibit|full)$"))
    then (sort_by(.budget)|map(.items))==(map(.items)|sort) else true end);
    "non-monotone prefix")
| . as $rows
| ($rows | group_by(.query,.budget) | map(
     INDEX(.arm) as $by |
     .[] | . as $row |
     (.arm|split("_")) as $p |
     (if $p[1]=="expanded" then "legacy" elif $p[1]=="rich" then "expanded"
      elif ($p[1]|IN("conditional","abstract","inhibit","full")) then "rich"
      else null end) as $ref |
     . + {changed:($ref!=null and .context_sha256!=$by[$p[0]+"_"+$ref].context_sha256)}
   ))
| (["arm","cap","mean_tokens","max_tokens","mean_narrative_tokens","mean_items",
    "mean_depth_2_3","gated","empty","truncated","changed","mean_inhibited","mean_orphaned"],
   (group_by(.arm,.budget)[] |
    [.[0].arm, .[0].budget, (map(.tokens)|average|rounded), (map(.tokens)|max),
     (map(.narrative_tokens)|average|rounded), (map(.items)|average|rounded),
     (map(.hops[2]+.hops[3])|average|rounded), (map(select(.gated))|length),
     (map(select(.empty))|length), (map(select(.truncated))|length),
     (map(select(.changed))|length), (map(.inhibited)|average|rounded),
     (map(.orphaned)|average|rounded)]))
| @tsv
