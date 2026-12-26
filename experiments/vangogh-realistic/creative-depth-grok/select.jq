# The local notes identified here never belong in the repository.
def check($test; $msg): if $test then . else error($msg) end;
def arms: ["recursive_depth","recursive_depth_soft","recursive_rich"];
check(.protocol=="lifetime-creative-depth-v1" and .tokenizer=="cl100k_base"
    and .briefs_sha256=="9314adbcbb214a1bee3f5062eb8edf177e77b0d8180f48b926a1840b1fc39318"
    and (.rows|length)==4500; "wrong Creative Depth input")
| [.rows[] | select(.budget==16000 and (.arm as $arm | arms|index($arm)!=null))]
| sort_by(.query,.arm)
| check(length==90 and (map(.query)|unique)==[range(1;31)] and
    (group_by(.query)|all(map(.arm)==arms)); "missing or repeated cell")
| check(all(.mode=="recursive" and .gated==false and .tokens>0 and .tokens<=16000
    and (.context_sha256|test("^[0-9a-f]{64}$"))) and
    (map(.context_sha256)|unique|length)==90; "invalid notes")
| .[] | [.query,.arm,.tokens,.context_sha256] | @tsv
