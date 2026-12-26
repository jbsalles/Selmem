def validhash: type == "string" and test("^[0-9a-f]{64}$");
def nat: type == "number" and . >= 0 and . == floor;
def unit: type == "number" and . >= 0 and . <= 1;
def avg(f): (map(f) | add / length * 1000 | round / 1000);
def n(f): map(select(f)) | length;
def refs: {A:"A",B:"A",C:"B",D:"C",E:"D",F:"D",G:"F",I:"G",H:"I"};
def ok:
  (.arm | type=="string") and refs[.arm] == .reference and
  (.query|nat) and .query>=1 and .query<=30 and
  .budget==16000 and (.tokens|nat) and .tokens<=.budget and
  (.hops|length)==4 and all(.hops[];nat) and (.hops|add)==.items and .pool>=.items and
  (.eligible|nat) and .eligible>=.hops[0] and
  all((.direct_hits,.pool,.narrative_tokens,.added,.removed);nat) and
  all((.context_sha256,.order_sha256,.direct_order_sha256,.set_sha256);validhash) and
  (.jaccard|unit) and (.cross_brief_jaccard|unit) and
  (.effects | all((.matched_facets,.requested_facets,.readings,.combinations,.abstractions,
    .identity_cues,.supported,.counterpoints);nat) and
    .matched_facets<=.requested_facets and .requested_facets<=9 and .identity_cues<=.supported and
    .combinations<=6 and .identity_cues<=4 and .readings<=2*.matched_facets) and
  ((.arm|test("^[DEFGHI]$")) or .effects.readings==0) and
  ((.arm|test("^[FGHI]$")) or .effects.abstractions==0) and
  ((.arm|test("^[GHI]$")) or .effects.combinations==0) and
  ((.arm|test("^[EHI]$")) or (.effects.supported==0 and .effects.identity_cues==0));
if .protocol!="lifetime-creative-focus-v1" or .tokenizer!="cl100k_base" or
   (.rows|length)!=270 or (.rows|unique_by([.query,.arm])|length)!=270 or
   (all(.rows[]; ok)|not) or (.rows|group_by(.arm)|map(.[0].arm))!=(refs|keys)
then error("invalid focus experiment or incomplete grid") else .rows end
| group_by(.query) | map(INDEX(.[]; .arm)) as $grid
| if all($grid[];
    . as $q | all(.[]; . as $r | $q[$r.reference] as $base |
      .items-.added == $base.items-.removed and .added <= .items and
      ((.set_sha256==$base.set_sha256) == (.added+.removed==0)) and
      .eligible==$q.A.eligible and .effects.requested_facets==$q.A.effects.requested_facets)
    and .C.pool==.D.pool and .C.pool==.F.pool and .C.pool==.G.pool and .E.pool==.H.pool)
  then . else error("inconsistent pool or pair") end
| (["arm","vs","text_changed","set_changed","order_only","direct_order_changed","mean_jaccard",
    "between_briefs","items","narrative_tokens","direct_hits","facet_hits","readings","patterns",
    "pairs","identity_notes","counterpoints","briefs_with_pairs","briefs_with_identity_notes"],
  (["A","B","C","D","E","F","G","I","H"][] as $arm
   | refs[$arm] as $ref
   | [$grid[] | .[$arm] + {base:.[$ref]}]
   | [$arm,$ref,n(.context_sha256!=.base.context_sha256), n(.set_sha256!=.base.set_sha256),
      n(.set_sha256==.base.set_sha256 and .order_sha256!=.base.order_sha256),
      n(.direct_order_sha256!=.base.direct_order_sha256),avg(.jaccard),avg(.cross_brief_jaccard),
      avg(.items),avg(.narrative_tokens),avg(.direct_hits),avg(.effects.matched_facets),
      avg(.effects.readings),avg(.effects.abstractions),avg(.effects.combinations),
      avg(.effects.identity_cues),avg(.effects.counterpoints),n(.effects.combinations>0),n(.effects.identity_cues>0)]))
| @tsv
