# Creative Focus · query-conditioned recall

Can the brief change which episodes reach the surface? Can two independent
experiences contribute different operations to one idea? This experiment
measures recall and delivery on Lifetime 001. It cannot establish a creative
advantage or stylistic individuality without blinded evaluation of outputs.

The [blind comparison of 540 responses](RESULTS.md) covers A, C and H with
GPT-5.4 and Grok 4.3. The local launcher below prepares the memory blocks
only. The [numeric release](../../evidence/creative-focus/summary.json) lets
you check the primary comparison without generating new responses.

A separate [creative dynamics lab](../../../docs/CREATIVE_DYNAMICS.md) reuses the 30 briefs to check subjective surprise, curiosity and access to incubated ideas on a disposable working copy. It leaves the published conditions unchanged.

## Run locally

Close the Lifetime writer. Run the following from the repository root with
the same cached Rust dependencies as [Creative Depth](../creative-depth/README.md).

```bash
bash experiments/vangogh-realistic/run-creative-focus.sh
```

The launcher runs the context tests and a disposable SQLite test before
opening a verified copy. It requires the exact original 11,151 events,
8,966 traces, 903 nights and 30 briefs. The input directory defaults to
`experiments/vangogh-realistic/results/lifetime-001` and contains
`replay/memory.sqlite` and `replay/summary.json`. Set `LIFETIME_ROOT`
to relocate it. Set `FOCUS_RUN` to a fresh output directory for another run.
Keep the source closed and keep all sidecars intact. No ingestion, sleep,
checkpoint or actor runs on the Lifetime snapshot. Cargo runs offline.

The default output is `experiments/vangogh-realistic/results/creative-focus-001`.
Only share `creative-focus-metrics.tar.gz`. The unredacted context blocks
remain under `private/<context_sha256>.txt` for later paired generation.
Never upload that directory or an interrupted run's working database.

## Design

For each brief, open five independent reads of the snapshot. Use the same
512 candidates per lane, 12,500 episode ceiling, recursive structural search,
enriched parent-first presentation and 16,000 cl100k_base token ceiling as
the prior recursive_rich control. All added instructions consume this budget.
Each rendering rechecks the full joined text and requires every parent to
precede its children. The 270 rows are paired projections of 30 briefs.

| Arm | Compare with | Change |
| --- | --- | --- |
| A | Prior recursive_rich | All new switches off |
| B | A | Condition eligible direct candidates on the task before selecting seeds |
| C | B | Condition neighbor scores before branching at each recursive hop |
| D | C | Add tentative task readings to retained material |
| E | D | Add personal relevance, live identity cues and counterpoints |
| F | D | Derive transferable relations from actual parent and child pairs |
| G | F | Combine complementary operations from independent roots |
| I | G | Add personal relevance and live identity cues alone |
| H | I | Add counterpoints, yielding the complete condition |

C, D, F and G share a frozen pool. E and H share another. E versus H
measures the combined contribution of abstraction and recombination with
identity and divergence enabled. H versus A measures the complete change.
A separate generative comparison can reuse the old A answers only if model,
prompt, parameters and context hashes still match.

## Mechanisms

The opt-in API is `SelectiveMemory::focused_creative_pool`, followed by
`FocusedPool::render`. Existing recall calls keep their original behavior.
All calculations are local to the query. No hypothesis enters learning.

- Compute nine functional cue families using a fixed, English-oriented
  vocabulary, typed stakes, loss, absence, observed effects and affect.
  Scores combine cue coverage, limited lexical overlap and intensity.
  The vocabulary is a heuristic. Negated terms may still contribute.
- Apply gains after native access checks, before redundancy selection and
  branching. Keep the first four seeds and new lexical evidence. When a
  grounded cue exists, drop at most one fifth of redundant, unmatched seeds.
  A dropped seed can still qualify independently through an association.
  The discovery index and native access gates remain unchanged.
- Prefer complementary transitions on up to three recursive hops. This
  intervention uses the recursive control's search, separate from the
  existing convergent propagation experiment.
- Suggest at most two readings per matched cue. Infer distinct relations
  from actions, outcomes, absence, costs, stakes, affect and shared cues.
  Pair up to six disjoint note pairs with distinct root observations and
  distinct operations. Hypotheses cite local note numbers. No prompt text
  is copied into a trace, and verbatim material receives no new interpretation.
- Personal weighting combines current belief or trait support (45%),
  self-relevance (35%) and self-congruence (20%). The extra identity signal
  respects the self-cue switch. Only live support permits a personal note,
  at most four per block. The ordinary recursive control already has access
  to identity links. The contrast estimates the extra weighting and cues.
- Divergence can prioritize opposing tones or counterexamples at every
  fifth candidate position when available. It cannot guarantee that one
  in five delivered episodes will oppose the dominant reading.

## Checks and interpretation

The launcher pins the SHA-256 digest of the 30 original control rows.
Recompute the digest from the earlier metrics with

```bash
jq -er '.rows|map(select(.arm=="recursive_rich" and .budget==16000))|sort_by(.query)[]|[.query,.tokens,.context_sha256]|@tsv' depth.json | sha256sum
```

A mismatch prevents packaging. `metrics/focus.json` contains per-brief
counts and hashes without narratives, source IDs or identity statements.
`summary.tsv` reports changed text, changed membership and changed order
at fixed membership. Compare direct order and coverage before interpreting
any gains. Jaccard uses delivered trace IDs. The within-brief score compares
an arm to its reference. The cross-brief score averages over the other 29
briefs in that arm. Two empty sets score one. Lower overlap may reflect
specificity or simply lost material. Inspect narrative token volume,
direct hits, facet coverage and counterpoints together. Support counts
reflect enabled identity weighting. Zero additions may indicate an inactive
mechanism. The vocabulary and templates were developed with access to
these briefs. Reserve unseen briefs for any confirmatory test.
