# Lifetime recall and incremental sleep lab

This lab reads the completed Lifetime 001 run. It never invokes the history
generator, the Lifetime replay or a model service. The default experiment uses
the original 903-period state, including its detached clock, 8,966 stored
traces, 24,440 archives and 2,223 axioms. Counts are read from the local summary.

## Run

From the repository root on Linux with stable Rust, Cargo, SQLite development
files, Bash, flock and tar, close other writers to the Lifetime database and run

```bash
bash experiments/vangogh-realistic/run-recall-lab.sh
```

The launcher runs tests first. To run just one part, pass `compare` or
`profile`. A second argument overrides the default replay directory, e.g.

```bash
bash experiments/vangogh-realistic/run-recall-lab.sh compare experiments/vangogh-realistic/results/lifetime-001/replay
```

Keep memory.sqlite and summary.json together. The original final metrics and
context files in 11151-final/ enable a strict reproduction check and the old
BM25 comparison. They are optional. A metrics archive alone cannot supply
the memories. No API credentials, new corpus or replay are needed. Do not
restart the old Lifetime launcher with a newly compiled binary because its
resume check includes the executable digest.

Each invocation gets its own results/recall-lab-* directory. The launcher
uses the existing Lifetime lock when present. The binary checks for SQLite
sidecars, copies a quiescent file, verifies SHA-256, opens only the private
copy with SQLite and verifies the source again at completion. If a sidecar
is present, use a consistent, closed SQLite snapshot. Never delete WAL files
to force the check. Allow room for one working database and its journal.
A failed run can leave a private working copy in the fresh output directory.

## Creative readout

Call `book.remember_creative_adaptive(brief, max_episodes)` for a read-only
creative probe. Ordinary remember, factual questions and live writes retain
their existing policies. The returned audit has a route per episode. Keep
indirect suggestions separate from direct factual evidence. Use the existing
narrator and the caller's token counter. The default offline lab uses the
rule narrator and hash embeddings.

1. Keep the original Transfer ranking and selection as a prefix. No seed or
   no remaining slot ends the search. No fixed minimum fill is imposed.
2. Extract up to four longer non-query terms from each of the first six
   retained cores. With at least two cues, make one further Transfer search.
   Scores and access gates apply to that cue query. A trace must be eligible
   there to enter the pool. Latent and suppressed traces stay excluded.
3. Require a learned co-recall link, shared live belief or trait support,
   or two shared topical terms with a single seed. Prefer observed contrasts
   in action outcomes, different affect or different schemas when available.
   Affective opposition is not evidence of logical contradiction. Arousal
   and self-relevance only adjust ranking after the gates.
4. Greedily select by adjusted score times one minus maximum token Jaccard
   similarity to selected cores. Stop below 0.10 marginal gain, at the cap
   or on exhaustion. Deduplicate observations during expansion. These are
   exploratory settings. The details are lexical and may drift off topic.

No archive lookup is used for expansion. Co-recall depends on learned links
and enabled reconstruction. The original Lifetime history used read-only
probes, so that route may have no evidence. The second pass is optional and
can leave a small readout unchanged. When direct memories fill the budget,
some indirect episodes may never reach the packed block.

## Matched comparison

| Arm | Candidates per index lane | Expansion |
| --- | ---: | --- |
| native | 128 | Off |
| wide | 512 | Off |
| adaptive | 128 | On |
| wide_adaptive | 512 | On |

Q1–Q4 are the exact stored queries. Q1–Q2 are regression probes for drift
on factual tasks. Q3–Q4 and four new briefs test creative transfer. All
arms use identical query text, clock, read-only Transfer gates, episode
ceiling and packing. Each arm reopens the snapshot. First-arm order rotates.
One retrieval supplies all four memory budgets in cl100k_base tokens.
Timings exclude packing and report open separately. OS cache effects and
single measurements limit latency claims.

* Check native_exact_matches and checked in metrics/recall.json first.
  Full reproduction is 16/16 exact original texts, sizes and item counts.
  Investigate differences before attributing changes to the selector.
* Compare adaptive against native and wide_adaptive against wide for the
  effect of expansion. Compare wide against native for index width. Check
  eligible counts, stop reasons, packed indirect items, schema diversity,
  token use and latency. Each pass counts ranked traces after prefilters.
  Neither gate counts nor schema diversity measure answer quality.
* For a blind content review give a rater only run/private/blind-4k.json.
  It includes historical BM25 for the original prompts when available.
  Identical blocks on one query share one randomized ID. Length and writing
  style can still reveal an arm. Score relevance and complementarity from
  1 (irrelevant or redundant) to 5 (highly useful or distinct). Set
  misleading to true for a misleading source attribution or analogy.
  Use private/key.json to map each score back to every tied arm. Analyze
  per-query paired differences and report factual controls separately.
  The lab measures supplied context. Creative output needs a later actor run.

## Sleep profiling

The public `sleep_step_profiled(2048, force_deep)` returns a SleepProfile
including the original SleepStep. The normal step delegates to it. Both
durable checkpoints and all native autonomous passes remain in place.

Four separate copies start at the same final state. Advance 24 hours once
per copy after offering zero events (natural), zero (forced deep), one
(natural), or sixteen (natural). The synthetic workshop observations are
fixed and the first is shared. Check actual admissions and actual night
kind before comparing. Forced idle deep versus natural idle helps isolate
scheduling when their kinds differ. This is prospective profiling. It does
not reconstruct historical timings or the original night's workload.

metrics/nights.json aggregates per-phase steps, processed units, computation,
save, paging and total microseconds. The four JSONL files separate pre/post
work and record native counters. Compute includes queue preparation and
transitions. Save includes serialization and SQLite commit. Paging includes
post-commit eviction. Timers exclude JSON logging. Step counts matter because
some native reducers process one whole family per step. Avoid extrapolating
a single night to 50,000 events.

Only recall-metrics.tar.gz is meant for sharing. It excludes memory text,
the SQLite file, local review materials and console logs. It includes counts,
timings, source and binary digests. Check complete.json before analysis.
