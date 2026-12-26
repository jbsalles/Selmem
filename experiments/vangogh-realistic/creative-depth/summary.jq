def check($ok; $why): if $ok then . else error($why) end;
def mean: add / length | (.*10 | round)/10;
def pct($n;$d): if $d==0 then null else (($n*1000/$d|round)/10) end;
def deep: .hops[2]+.hops[3];
def budgets: [4000,8000,16000,32000,64000];
def variants: ["balanced","combined","conditional","depth","depth_soft","full","inhibit","mixed","rich","soft"];
def ref:
    if .variant=="mixed" then "conditional" elif .variant=="balanced" then "full"
    elif .variant=="soft" then "inhibit" else "rich" end;
check(.protocol=="lifetime-creative-depth-v1" and .tokenizer=="cl100k_base"; "wrong protocol")
| .rows
| check(length==4500 and (map(.query)|unique)==[range(1;31)]; "incomplete comparison")
| check(group_by(.query)|all((map(.mode)|unique)==["associative","propagation","recursive"]); "missing mode")
| check(group_by(.query,.mode)|all((map(.budget)|unique)==budgets and
    (map(.available)|unique|length)==1 and (map(.evidence)|unique|length)==1); "pool mismatch")
| check(all(.arm==(.mode+"_"+.variant) and .reference==ref and
    (.context_sha256|test("^[0-9a-f]{64}$")) and
    .tokens>=0 and .tokens<=.budget and .narrative_tokens>=0 and
    (.hops|length)==4 and (.note_tokens|length)==4 and (.available|length)==4 and
    .items==(.hops|add) and .items==([.reasons[]]|add // 0) and
    .delivered_hits<=.matched_terms and .repeated_motifs<=.motif_occurrences and
    (.items==0 or .hops[0]>0) and (.gated==false or .items==0) and
    (.items==0)==(.tokens==0) and
    (.mode!="associative" or deep==0) and
    (.variant!="depth" or .missing_parents==0) and
    (if (.variant|IN("mixed","combined","balanced"))
     then .gated==(.evidence|IN("unanchored","unsupported")) else true end)
    and (. as $r | all(range(0;4); $r.hops[.] >= 0 and $r.hops[.] <= $r.available[.])));
    "invalid projection")
| group_by(.query,.mode,.budget)
| check(all((map(.variant)|sort)==variants); "missing or duplicate variant")
| map(
    INDEX(.variant) as $a
    | check(($a.mixed.gated or $a.mixed.context_sha256==$a.rich.context_sha256)
        and ($a.combined.gated or $a.combined.context_sha256==$a.depth_soft.context_sha256)
        and ($a.conditional.gated or ($a.mixed.gated|not)); "gate changed ordering or lost strong anchors")
    | map(. as $row | $a[.reference] as $base
        | check(.items==($base.items+.added-.removed); "invalid selection delta")
        | . + {changed:(.context_sha256!=$base.context_sha256),
               delta_tokens:(.tokens-$base.tokens), delta_deep:(deep-($base|deep)),
               reopened:($base.gated and (.gated|not))})
  )
| add
| (["arm","cap","vs","changed","gated","reopened","eligible_deep","deep_briefs","hop3_briefs",
    "mean_tokens","delta_tokens","mean_narrative","mean_items","mean_deep","delta_deep",
    "mean_deep_tokens","mean_direct_hits","mean_added","mean_removed","missing_parents",
    "motif_repeat_pct","distinct_analogy_pct"],
   (group_by(.arm,.budget)[] |
    [.[0].arm,.[0].budget,.[0].reference,(map(select(.changed))|length),
     (map(select(.gated))|length),(map(select(.reopened))|length),
     (map(select(.available[2]+.available[3]>0))|length),
     (map(select(deep>0))|length),(map(select(.hops[3]>0))|length),
     (map(.tokens)|mean),(map(.delta_tokens)|mean),(map(.narrative_tokens)|mean),
     (map(.items)|mean),(map(deep)|mean),(map(.delta_deep)|mean),
     (map(.note_tokens[2]+.note_tokens[3])|mean),(map(.delivered_hits)|mean),
     (map(.added)|mean),(map(.removed)|mean),(map(.missing_parents)|add),
     pct((map(.repeated_motifs)|add);(map(.motif_occurrences)|add)),
     pct((map(.distinct_analogies)|add);(map(.items-.hops[0])|add))]))
| @tsv
