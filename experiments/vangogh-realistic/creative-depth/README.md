# Creative Depth · paired offline comparison

How many distant episodes actually fit at a fixed budget? Does softer
inhibition preserve useful paths at the expense of repetition? Can a weak
lexical match be supported by a relation requested in the brief?

See [Creative Focus](../creative-focus/README.md) for the follow-up on task-conditioned selection and reconstruction at 16,000 tokens.

## Run

Close the Lifetime writer. From the repository root, with the same cached
Cargo dependencies and tools as [Creative 64k](../creative-64k/README.md),
run

```bash
bash experiments/vangogh-realistic/run-creative-depth.sh
```

By default the launcher uses `experiments/vangogh-realistic/results/lifetime-001`.
Set `LIFETIME_ROOT` to the location of that same run if necessary. Only
`replay/memory.sqlite` and `replay/summary.json` are needed. The launcher
checks the snapshot and brief hashes, runs Rust tests including a disposable
SQLite fixture, then uses the existing recall lab's copy and verification
path. SQLite opens the private copy. The lab checks the detached clock,
903 nights, 11,151 events and 8,966 stored traces. It checks both database
hashes after the read. No historical replay, ingestion, nights, checkpoint
or provider calls on Lifetime. Never remove sidecars to pass a guard.

Allow room for a database copy and private text blocks in a fresh directory
(default `experiments/vangogh-realistic/results/creative-depth-001`, override
with `DEPTH_RUN`). Keep `private/` local. Only `creative-depth-metrics.tar.gz`
is intended for sharing. It contains aggregate counts, identifiers for the
experimental conditions, hashes and diagnostics. It excludes prompts,
trace IDs, text, SQLite and credentials.

## Design

Use the same [30 briefs](../creative-64k/briefs.txt), three modes
(associative, recursive and propagation) and five note ceilings (4,000,
8,000, 16,000, 32,000 and 64,000 cl100k_base tokens). Each of the 90
retrievals uses 512 candidates per lane and a 12,500 episode limit.
Freeze the authorized pool once per brief and mode and project all ten
arms at every ceiling. The 4,500 rows are repeated measurements on 30
briefs. The unit of comparison is the brief. The previous BM25 and empty
controls are unchanged and outside this within-SelMem comparison.

| Arm | Policy | Paired reference |
| --- | --- | --- |
| rich | Original enriched prefix | Self |
| inhibit | Original hard inhibition | rich |
| conditional | Original lexical gate | rich |
| full | Original lexical gate, hard inhibition and abstraction | rich |
| depth | Reserve capacity for later hops | rich |
| soft | Penalize repeated motifs and allow detached delivery | inhibit |
| mixed | Admit independently supported weak anchors | conditional |
| depth_soft | Reservations and soft inhibition | rich |
| combined | All three with enriched stories | rich |
| balanced | All three with indirect stories replaced by analogies | full |

The launcher compares 1,800 original projections to the frozen Creative 64k
run. The reference is SHA-256 over sorted TSV from `reference.jq`, including
the hashes of the complete joined contexts, token counts, hops and filtering
decisions. To reproduce it from the previous archive, run

```bash
jq -er -f experiments/vangogh-realistic/creative-depth/reference.jq sweep.json | sha256sum
```

Expected digest `c8a8afabb02ed9b28e73bd4a9cd31ffe6e2d3d38746220aeedabec544cd47721`.
A mismatch stops packaging. Inspect local outputs before attributing changes
to a policy.

## Projection rules

`CreativePool::render_balanced(DepthPolicy, budget, count)` is opt-in. The
default policy reproduces rich rendering. Existing recall and persistence
interfaces keep their behavior. The pool is built before projection, so no
policy can add a latent, suppressed or otherwise ineligible episode.

- **Depth.** Reserve 25% for direct anchors, 30% for hop one, 25% for hop
  two and 20% for hop three. These are experimental shares. Where parents
  are mandatory, try the paths to the deepest candidates first, charging
  every ancestor to its own level. Redistribute unused capacity in ranking
  order. Fit whole notes and recheck the final joined string. Reservations
  are targets. An unavailable branch cannot be manufactured.
- **Soft inhibition.** Rank by original position plus a penalty in steps
  of max(1, floor(pool size / 32)). Count previous occurrences in pool
  order. Use the largest off-query core term count (length at least four,
  capped at 16), eight steps per exact repeated narrative or replacement
  analogy (up to four repeats), and four steps for term Jaccard at least
  0.72 with any of the preceding 32 episodes. No permanent exclusion.
  A direct note must start the block. When the parent has not been emitted,
  use an indirect label and a self-contained analogy instead of a dangling
  number. The parent can appear later. Traversal stays unchanged.
- **Mixed gate.** Retain the original distinct-term threshold. With one
  hit in a longer brief, require a separate English cue for contrast,
  affect, absence or stakes and a compatible first-hop edge from the
  matching direct anchor. For example, an affective reversal can support
  a request for contrast. A single word cannot supply both signals.
  Zero hits always abstain. Cue matching is a heuristic and does not
  resolve negation or establish emotional understanding.

## Read the results

Start with `metrics/summary.tsv`. Each row pairs the same 30 briefs at one
cap and mode. Inspect `metrics/depth.json` for individual cases. The
`evidence` field is the mixed gate diagnostic for the pool, even in arms
that do not use that gate. Use `gated` for the actual decision.

1. Compare recursive depth to rich at 16k and 64k. Check `deep_briefs`
   against `eligible_deep`, then `mean_deep_tokens`, `mean_direct_hits`,
   narrative volume and total tokens. One-hop associative is a negative
   control for manufactured depth. Only the joined count is exact for
   the final context. Per-hop note costs exclude separators.
2. Compare soft to inhibit. Check added and removed episode counts, deep
   coverage and repeated motifs together. The repetition rate pools excess
   off-query core term occurrences divided by all such occurrences across
   the 30 selections. Distinct analogy percentage uses unique analogy
   strings within each selection divided by indirect episodes, pooled
   across briefs. Timing differences count as distinct strings.
   `missing_parents` counts delivered children whose parent is absent
   from the final block. Old `orphaned` counts rejected candidates.
3. Compare mixed to conditional. Inspect every reopened case privately.
   The original gate closed on only one brief (Q19), so this sample cannot
   estimate the general false-positive rate. Check combined against
   depth_soft for gate effects, then balanced against full at equal caps.
   An unchanged hash means identical text. A changed hash can also reflect
   a change in ordering alone.

Higher coverage and reduced repetition are delivery diagnostics. They
cannot establish creative quality. Review the trade-offs before selecting
conditions for a separate blinded generation experiment.
