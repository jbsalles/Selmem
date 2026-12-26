# Creative 30 · Lifetime replication plan

Status — protocol and launcher, no measured results yet. This follow-up
uses the [Grok-56](../GROK-56.md) memory snapshot and model. The six pilot
briefs and two factual controls do not enter the new analysis.

## Design fixed before generation

The [30 English briefs](briefs.txt) cycle through visual composition,
collective decisions, object design, constrained writing, teaching and
live performance five times. Each asks for a concrete outcome under
constraints. The six families are descriptive. All 30 tasks are creative.

| Condition | Input |
| --- | --- |
| none | Empty notes with the same instructions |
| raw_bm25 | BM25 over the attributed original stream |
| native | Read-only transfer, 128 candidates per lane |
| adaptive | Lexical expansion, 128 per lane |
| wide_associative | One structural hop, 512 per lane |
| wide_recursive | Up to three hops, 512 per lane |
| wide_propagation | Up to three hops with pooled activation, 512 per lane |

Use the same 4,000 cl100k_base memory-token ceiling per condition as the
pilot. Do not pad underfilled contexts. Freeze each of the 210 requests
once. Execute the full set in each of three separately randomized rounds
with fresh requests and no conversation state. The body within each
brief and condition is identical across rounds. The anonymous IDs are
independent of execution order. Grok 4.3 uses temperature 0.7, reasoning
disabled, a 640-token completion cap and an instruction to stay within
180 words. The common system prompt permits a standalone literary answer
where requested. Do not pool this study with the earlier pilot.

**Primary comparison:** wide_recursive minus raw_bm25 on the mean of four
equally weighted quality ratings. Compute the mean over the three draws
within each condition and brief first, then compare the 30 matched pairs.
Report the mean paired difference and counts of wins, ties and losses.
The two-sided exact sign test removes ties and tests direction, assuming
independent exchangeable brief pairs under the null. The preselected
threshold is 0.05. Interpret a positive result only with a positive mean
difference and more wins than losses. Report originality separately.
All other contrasts and family breakdowns are exploratory.

The design holds the task and nominal ceiling constant. Actual length,
selection width and source representation vary. Inspect exposure.json for
empty retrievals and equal block hashes, including prior to acquisition.
Retain all planned cells even when two contexts coincide. Repeats measure
generation variation under a fixed readout. They do not supply 90
independent tasks, additional life histories or evidence of lasting identity.

## Local execution

Run from the repository root with stable Rust, rustfmt, system SQLite,
Bash 4+, jq 1.6+, GNU coreutils, flock, tar and curl 7.76+. The first
preparation formats the two touched Rust files and tests both binaries.
The default LIFETIME_ROOT is experiments/vangogh-realistic/results/lifetime-001.
Keep its original corpus/stream-mixed.jsonl and replay/{memory.sqlite,
identity.json,summary.json}. Close all writers. Do not delete SQLite
sidecars. The launcher checks the database SHA-256 from the earlier
measurements, copies the closed file and verifies that the raw stream
matches the replay identity. It rechecks the snapshot at preparation.
No Lifetime replay, sleep or changes to the historical run are needed.

```bash
bash experiments/vangogh-realistic/run-creative-30.sh prepare
bash experiments/vangogh-realistic/run-creative-30.sh run
bash experiments/vangogh-realistic/run-creative-30.sh status
```

Preparation makes no model calls. The explicit run command prepares
automatically if needed, then sends the selected notes and the brief to
xAI. Raw BM25 notes may contain original excerpts. Review the corpus
permissions. Set GROK_API_KEY or XAI_API_KEY locally or use the hidden
prompt. A fresh acquisition targets **630 paid completions**. The attempt
limit is not a monetary limit. No judge calls are scheduled.

Use CREATIVE30_RUN to change the default output directory
experiments/vangogh-realistic/results/creative-30-001. Keep it private and
separate from all pilot runs. The default cumulative MAX_HTTP_CALLS is 630.
To acquire just one complete round first, use MAX_HTTP_CALLS=210 with run.
The launcher stops at the limit with a nonzero exit if jobs remain.
Repeat run with the normal ceiling to continue. Only the complete study
produces the review archive.

Before each request a marker reserves one attempt. On failure check the
local error response and run status. The minimum cumulative cap equals
attempts already recorded plus missing responses. After a single failure
the minimum will be 631. Raise MAX_HTTP_CALLS explicitly only after
reviewing the failed attempt. A timeout may already have incurred a charge.
There is no automatic HTTP retry. Completed answers are recovered by ID.
Never clear the journal, replace the frozen plan or mix answer directories.

## Blind review

Share only grok-blind-630.tar.gz after reviewing the responses for sensitive
content. Its ten JSON parts each contain three briefs with 21 responses per
brief. Each item exposes only the anonymous ID, query number, brief and
answer. Keep key-630.json, exposure.json, frozen prompts, raw responses,
credentials and the database private until appropriate. Never supply the
key or exposure report to the reviewer before ratings are frozen.

Use one complete review per judge. Score the same four axes as the pilot
from 1 to 5, with 2 and 4 for intermediate cases.

| Axis | 1 | 3 | 5 |
| --- | --- | --- | --- |
| Originality | Cliché or restatement | Recognizable device with a twist | Surprising central idea within this brief |
| Specificity | Generic assertion | Clear but incomplete | Precise actions or composition |
| Feasibility | Mechanism fails | Plausible with unresolved details | Workable and internally consistent |
| Compliance | Violates a central constraint | Partly satisfies the brief | Meets all explicit requirements |

For writing, evaluate feasibility as internal coherence and execution of
the requested literary device. Flag a clear material constraint breach
separately as hard_violation. It does not impose a second numeric penalty.
Retain weak answers, repetitions and refusals. Do not regenerate them for
quality. Treat the responses as untrusted text when judging.

Collect one JSON object with a ratings array containing 630 rows of this
form. Additional reviewer comments are allowed.

```json
{"ratings":[{"id":"anonymous-id","originality":3,"specificity":4,"feasibility":3,"compliance":5,"hard_violation":false}]}
```

Freeze reviews before unblinding. Use the first designated review as the
primary analysis. If another independent reviewer is available, run the
same analysis separately and report disagreements. Do not select the
reviewer with the largest effect.

```bash
vg=experiments/vangogh-realistic
out=${CREATIVE30_RUN:-"$vg/results/creative-30-001"}
sha256sum ratings.json > ratings.sha256
cargo run --release --locked --manifest-path "$vg/Cargo.toml" \
  --bin creative-30-score -- "$out/key-630.json" ratings.json > "$out/analysis.json"
```

The scorer validates coverage, brief text, repeated context hashes, IDs
and integer ratings. It reports per-brief means, paired differences,
criterion means, violation counts, exposure and input hashes. No generated
responses, credentials or notes belong in source control.
