# Read one line per job, in delivery order. IDs are independent of order.
($briefs | split("\n") | map(rtrimstr("\r")) | map(select(length>0))) as $texts
| [inputs | split("\t") | {id:.[0],draw:(.[1]|tonumber),query:(.[2]|tonumber),
      arm:.[3],tokens:(.[4]|tonumber),context_sha256:.[5],brief:$texts[(.[2]|tonumber)-1]}]
| if length==270 and ($texts|length)==30 and ($texts|unique|length)==30 and
     all((.id|test("^[0-9a-f]{20}$")) and .tokens>0 and .tokens<=16000 and
         (.context_sha256|test("^[a-f0-9]{64}$"))) and
     (map(.id)|unique|length)==270 and
     (map(.draw)==[range(0;270)|1+(./90|floor)]) and
     (group_by(.draw)|all((sort_by(.query,.arm)|
       map([.query,.arm,.tokens,.context_sha256]|@tsv)|join("\n")+"\n")==$manifest))
  then . else error("invalid assignment or missing job") end
