# Lifetime recall and incremental sleep lab v2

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

After applying the patch, run `bash experiments/vangogh-realistic/check-recall-v2.sh`
once before committing. This formats the touched Rust files with the local
stable toolchain and checks both Cargo manifests, the paged-sleep suite and
the isolated lab tests. It does not open your Lifetime database.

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

## Structural expansion

Use `book.remember_creative_with(query, cap, CreativeMode::Associative)`
for direct seeds plus a single structural hop. `CreativeMode::Combined`
keeps the previous lexical expansion, then adds independent links from
direct seeds only. Ordinary and factual routes are unchanged. These are
creative probes and indirect episodes are suggestions, never factual proof.

Up to six direct seeds can activate learned co-recall edges, common live
belief or trait supports, opposing belief witnesses and analogies by the
person affected, type of absence, stake, loss or affective reversal.
The latter requires opposite strong valence, similar arousal and at least
seven days of separation. It does not prove a semantic contradiction.
Feature comparisons use compact index metadata. Each seed considers up
to 32 shape matches in addition to the explicit links. This is a linear
metadata scan per seed, not a dense embedding service. The graph only
uses learned edges when associative reconstruction is enabled.

A candidate's link weight times its current access must pass the native
score gate. Suppressed, latent, retired, normative and verbatim targets
are excluded. Cap new links at two per source and reason and 24 overall.
Exclude repeated observations and duplicate cores. A missing direct seed
yields no expansion. No words or embeddings are needed for a second-hop
match. Derived features can still reflect earlier text interpretation.

## Matched comparison

| Arm | Candidates per index lane | Expansion |
| --- | ---: | --- |
| native | 128 | Off |
| wide | 512 | Off |
| adaptive | 128 | Lexical |
| wide_adaptive | 512 | Lexical |
| associative | 128 | Structural |
| wide_associative | 512 | Structural |
| combined | 128 | Lexical then structural |
| wide_combined | 512 | Lexical then structural |

Q1–Q4 are the exact stored queries. Q1–Q2 are regression probes for drift
on factual tasks. Q3–Q4 and four new briefs test creative transfer. All
arms use identical query text, clock, read-only Transfer gates, episode
ceiling and packing. Each arm reopens the snapshot. First-arm order rotates.
There are 64 retrievals and 256 packed contexts. One retrieval supplies
all four memory budgets in cl100k_base tokens.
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
* At fixed width compare associative to native, and combined to adaptive.
  Count structural, no_query_terms and no_query_or_seed_terms per budget.
  The latter two measure zero topical overlap after selection between
  the stored core (minus the correspondence header) and the query, or
  both query and source core. A lack of word overlap alone is no measure
  of quality. Check indirect coverage at 4k separately from 100k.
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

Each of four scenarios runs twice from a fresh copy. The reference method
keeps the previous scheduling. The default groups up to 256 ordered decay
keys or 32 complete ladder families within one stage, subject to the given
unit budget. It skips preparing a rewrite queue when the narrator guarantees
a no-op. Actual rumination retains its original six-trace bound. A crash
can repeat only work after the last durable step. Previous pending queues
remain readable. The clock, dirty-family and autonomous triggers are unchanged.

All eight copies start at the same final state. Advance 24 hours once
per copy after offering zero events (natural), zero (forced deep), one
(natural), or sixteen (natural). The synthetic workshop observations are
fixed and the first is shared. Check actual admissions and actual night
kind before comparing. Forced idle deep versus natural idle helps isolate
scheduling when their kinds differ. This is prospective profiling. It does
not reconstruct historical timings or the original night's workload.

metrics/nights.json aggregates per-phase steps, processed units, computation,
save, paging and total microseconds. The eight JSONL files separate pre/post
work and record native counters. Compute includes queue preparation and
transitions. Save includes serialization and SQLite commit. Paging includes
post-commit eviction. Timers exclude JSON logging. Step counts matter because
some native reducers process one whole family per step. Avoid extrapolating
a single night to 50,000 events.

Compare reference to batched only when matched_state is true. This requires
equal admissions, equal night type and matching digests after reopening.
The digest covers sorted trace content and principal numeric fields, counts
of drift and operation records, axiom content and support cores, centers,
archive count, pending count and clock. It excludes generated identifiers,
sealed text, full graph topology and scheduling metadata. It tests a logical
projection, not byte equality. Treat differences as regressions to investigate.
The reported speedup excludes intake, copying and signature checks.

Only recall-metrics.tar.gz is meant for sharing. It excludes memory text,
the SQLite file, local review materials and console logs. It includes counts,
timings, source and binary digests. Check complete.json before analysis.
