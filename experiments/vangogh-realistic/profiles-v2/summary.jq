def mean: if length>0 then add/length else null end;
def stats:
  (map(.operation|select(.!=null))|group_by(.)|map({key:.[0],value:length})|from_entries) as $hist |
  ($hist|[.[]]|add // 0) as $n |
  {briefs:length,creative_routes:map(select(.route=="Creative"))|length,
   workspaces:map(select(.workspace))|length,intents:$n,
   operation_counts:$hist,distinct_operations:($hist|length),
   largest_operation_share:(if $n>0 then ([$hist[]]|max)/$n else null end),
   incubated_pairs:map(select(.incubated_pair))|length,
   incubated_operations:map(select(.incubated_operation))|length,
   mean_tokens:map(.tokens)|mean,mean_items:map(.items)|mean,
   max_tokens:map(.tokens)|max};
def comparison:
  {briefs:length,mean_added_v1:map(.v1.added)|mean,mean_added_v2:map(.added)|mean,
   mean_removed_v1:map(.v1.removed)|mean,mean_removed_v2:map(.removed)|mean,
   mean_token_delta:map(.token_delta)|mean,
   mean_minimal_token_delta:map(.minimal_token_delta)|mean,
   mean_extra_gain_over_minimal:map(.token_delta-.minimal_token_delta)|mean,
   mean_jaccard:map(.source_jaccard)|mean,
   different_contexts:map(select(.same_context==false))|length,
   different_source_sets:map(select(.added+.removed>0))|length};
if .protocol!="lifetime-profiles-v2" or .http_calls!=0 or .new_nights!=0 or .replayed_events!=0 or
   .planned_generations!=270 or (.rows|length)!=90 or (.pairs|length)!=30 or
   (.factual_controls|length)!=6 or ([.rows[]|[.arm,.brief]]|unique|length)!=90 or
   any((.rows+.factual_controls)[]; .tokens>16000 or .tokens<1) then error("incomplete or invalid V2 run") else . end |
{v1_adaptive:(.pairs|map(.v1)|stats),
 arms:(.rows|group_by(.arm)|map({key:.[0].arm,value:(stats+{mean_elapsed_ms:(map(.elapsed_us/1000)|mean),empty:map(select(.items==0))|length})})|from_entries),
 recovered_briefs:[.pairs[]|select(.recovered)|.brief],
 noncreative_briefs:[.rows[]|select(.arm=="adaptive" and .route!="Creative")|.brief],
 all:(.pairs|comparison),saturated_v1:(.pairs|map(select(.v1_saturated))|comparison),
 other_v1:(.pairs|map(select(.v1_saturated|not))|comparison),
 incubation,observations,levels,http_calls,planned_generations}
