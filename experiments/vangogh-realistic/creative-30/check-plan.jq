# Validate the complete crossed design before the first HTTP request.
def arms: ["adaptive","native","none","raw_bm25","wide_associative","wide_propagation","wide_recursive"];
def check($test; $msg): if $test then . else error($msg) end;
def same: unique | length == 1;
($briefs | split("\n") | map(rtrimstr("\r")) | map(select(length>0))) as $texts |
check(.protocol=="lifetime-creative-30-v1" and .stream_sha256==$stream and .cap==4000; "wrong input or protocol") |
check(($texts|length)==30 and ($texts|unique|length)==30; "invalid brief list") |
.jobs |
check(length==630 and (map(.id)|unique|length)==630; "missing jobs or duplicate ID") |
check(map(.draw)==[range(0;630)|((./210|floor)+1)]; "expected three rounds") |
check(all(.[]; (.id|test("^[0-9a-f]{20}$")) and .kind=="creative" and
    .brief==$texts[.query-1] and .tokens>=0 and .tokens<=4000 and
    (.context_sha256|test("^[a-f0-9]{64}$")) and (.hops|length)==4 and
    .body.model=="grok-4.3" and .body.reasoning_effort=="none" and
    .body.temperature==0.7 and .body.max_completion_tokens==640 and
    (.body.messages|map(.role))==["system","user"] and
    (.body.messages[1].content|fromjson|.brief)==.brief and
    (if .arm=="none" then .tokens==0 and (.body.messages[1].content|fromjson|.notes)==""
     elif .arm=="raw_bm25" then .tokens>0 else true end)); "invalid job") |
check(map(.body.messages[0])|same; "system prompt changed") |
check((map(.query)|unique)==[range(1;31)] and
    (group_by(.query,.draw)|all((map(.arm)|sort)==arms)); "missing or repeated condition") |
check(group_by(.query,.arm)|all((map(.draw)|sort)==[1,2,3] and
    (map(del(.draw,.id))|same)); "non-identical repeated requests") |
{jobs:length, rounds:3, total_memory_tokens:map(.tokens)|add,
   empty_retrievals:map(select(.draw==1 and .arm!="none" and .tokens==0))|length,
   identical_blocks:[map(select(.draw==1))|group_by(.query,.context_sha256)[]|
        select(length>1)|{query:.[0].query,arms:map(.arm)}],
   exposure:[map(select(.draw==1))|group_by(.arm)[]|
        {arm:.[0].arm, mean_tokens:(map(.tokens)|add/length),
         deep_items:(map(.hops[2]+.hops[3])|add),pooled:(map(.pooled)|add)}]}
