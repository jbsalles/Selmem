.rows
| map(select(.arm | test("^(associative|recursive|propagation)_(rich|inhibit|conditional|full)$")))
| if length != 1800 then error("missing Creative 64k controls") else . end
| sort_by(.query,.arm,.budget)[]
| [.query,.arm,.budget,.tokens,.narrative_tokens,.items,.hops[],.gated,.inhibited,.orphaned,.context_sha256]
| @tsv
