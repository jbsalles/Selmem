# Creative experiments: early indications, not proof

**The project has early qualitative indications consistent with creative recombination and memory-conditioned variation. It has not demonstrated a useful creativity advantage attributable to SelMem.** Interesting outputs are a reason to test the hypothesis; they are not evidence that the same model could not produce equally good answers without memory.

## Memory profiles, December 2026

In the [memory profile study](vangogh-realistic/profiles-v2/RESULTS.md), Grok 4.3 and GPT-6 Luna produced 270 answers each. Holding the profile fixed increased the observed motif match rate by 12.4 percentage points for Grok and 7.6 for Luna compared with switching profiles. These rates pool Adaptive, Minimal and raw BM25.

Adaptive led BM25 on originality on 15 of 30 briefs for Grok and 19 for Luna. Only Luna’s mean gain had a 95% interval above zero. The difference between models was inconclusive. The same profile could also bring back the same constraint violation.

## Creative Focus, December 2026

[The 540-answer comparison](vangogh-realistic/creative-focus/RESULTS.md)
tested three SelMem variants at a 16,000-token memory ceiling. Full focus
reduced trace overlap across briefs, yet its average originality rating
was slightly lower than enriched recursive recall with both GPT-5.4
(2.50 vs 2.53) and Grok 4.3 (2.63 vs 2.74). Only four briefs favored full
focus on the overall score with both models. The study used one history
and briefs available during development.

## Lifetime creative recall, December 2026

[The 56-answer comparison](vangogh-realistic/GROK-56.md) used a completed
903-night history. Recursive recall scored 4.08/5 on six creative briefs,
above BM25 (3.04) and no memory (3.38). Its strongest ratings concerned
specificity, feasibility and compliance. On originality, adaptive recall and
no memory tied at 3.67 ahead of recursion at 3.50. Only one-hop associative
recall avoided every hard constraint violation.

This pilot measures one reviewer’s preferences across single generations.
The two factual questions stay outside the creative average.
[Per-question scores](evidence/lifetime-grok-56/ratings.csv).

## Earlier results

The earlier [Atelier and Van Gogh pilots](ATELIER_VAN_GOGH_RESULTS.md) found
fewer strict Atelier 004 transfer successes with surviving cores than with
raw reports. The Delacroix replay changed the first action on two briefs,
with zero feasible changed pairs. The transposition run reached the 30-night
memory check and collected zero creative proposals.

## What is published

[Compact exports](evidence/README.md) retain exact proposals and provenance from the four earlier lots below and the Atelier pilots. The earlier lots have an exploratory unblinded review. Atelier 002, 003 and 004 each use one assistant rater blinded to condition. Original run trees, caches, transport logs and checkpoint vaults stay in separate local archives.

| Lot | Source units and treatment | Recorded work |
| --- | --- | --- |
| creative-preview-003 | Two complete histories, 788 turns, ten nights per history, five conditions, two repeats on three tasks | 60 proposals; 887 HTTP attempts including retries |
| creative-replay-003 | Frozen selections from preview-002, guarded task-blind readout and a no-memory two-step comparator | 72 proposals; 114 attempts |
| creative-replay-004 | Same accepted readouts, structured memory delivery in final generation | 72 proposals; 72 attempts |
| memory-influence-005 | Two controlled lives, six tasks; grounding reevaluation on fixed candidate pools | 72 output rows; 33 new attempts; most prior work reused |

These are not independent confirmations. Replays share inputs; the influence lot reuses 24 direct answers, 48 pools and 48 quality results. The preview and replay condition names refer to different generation/readout protocols.

## Observed mechanisms

The fresh preview completed all planned cells. Checkpoint hashes matched and post-sleep full/direct-gist comparisons used the same selected IDs. All 887 wire requests recorded reasoning effort none. Three capacity errors were overcome. Schema validity means a proposal was collected, not that its task constraints or originality were validated.

Sleep produced the following state changes:

| History | Retained traces | Latent after sleep | Axioms after sleep |
| --- | ---: | ---: | ---: |
| conv-26 | 261 | 113 | 45 |
| conv-30 | 219 | 79 | 36 |

No co-recall links were recorded. The 81 axioms and reading profiles were excluded from generation in this controlled preview. It therefore cannot establish their creative contribution. Latency is not deletion and useful forgetting has not been demonstrated by these counts.

The guard accepted 43 trace retellings without a gist fallback. That is a fallible model provenance judgment, not independent evidence of factual preservation or creativity. Retelling compressed context: about 62 words after sleep, versus 144 for direct gists and 593 for RAG. The result cannot isolate retelling from that information change.

## Qualitative examples, with controls

The following are illustrative interpretations, not blinded rankings. Full texts and original problems are in [preview proposals](evidence/creative-preview-003/proposals.json).

| ID | Mechanism | Condition | Why inspect it / remaining weakness |
| --- | --- | --- | --- |
| C0030 | Rotate optional repair micro-actions, with an explicit stop card | Sleep + guarded retelling | Concrete participation mechanism; a parts-weight metric needs extra equipment and justification. |
| C0035 | Repeated interviews around personal artifacts, then contact exchange and a future joint activity | Sleep + guarded retelling | Links an artifact to repeated social contact; the base model may supply the same kind of idea. |
| C0045 | Replies to a story wall trigger a small meeting once a thread reaches three responses | Sleep without retelling | A plausible link from asynchronous participation to a gathering; contacting anonymous authors needs clarification. |
| C0017 | Repeated paired walks and a shared memory map | Empty context | A useful counterexample: interesting mechanisms also occur without memory. |
| C0039 | Detect deliberate drawing errors, exchange rules and redraw | Sleep + guarded retelling | Distinctive in this set, but its fit to learning a difficult practical skill is questionable. |

These examples are consistent with creative variation. They do not isolate a memory-caused mechanism, establish worldwide novelty or show average superiority over controls. Historical source dependence would require declared interventions and independent evaluation.

## Atelier 004 compares compressed and raw reports

Both BM25 arms delivered both trial reports for every layout. At the
4,096-token ceiling, the core arm used about one quarter of the memory
tokens and tied the raw-report arm at 3.58/5 for mean utility. For the
stricter test of responding to the trial while preserving the route,
the cores scored 2/6 versus 4/6 on raw reports. At 512 tokens, these
counts were 0/6 versus 3/6. The six commissions and the single blind
rating leave the 0.17-point originality difference unresolved.
[Full pilot and scored layouts](atelier-recall/ATELIER-004.md#held-out-pilot-results).

## Selection can change an answer without improving it

The influence diagnostic separates generation, anonymous task-only quality and anonymous grounding. On fixed pools, the moderate memory coefficient (0.5) changes 3/24 memory choices relative to zero. The same task-only model rates utility lower for two changes and equal for one. Across those three, originality changes once upward, once downward and once not at all. This is a measurable selection intervention with mixed outcomes, not a creativity win.

[Changed selections](evidence/memory-influence-005/changed-selections.json) and [selection audits](evidence/memory-influence-005/selection-audit.json) expose the tradeoffs. Pipeline model ratings are not independent scientific judges. A higher coefficient may produce more switches without better answers.

## Atelier 003 connects recall to a design choice

On six held-out commissions, swapping remembered outcomes produced
11/12 forward switches in SelMem proposals and 9/12 in BM25 proposals
under one blind assistant rating. Four SelMem pairs and seven BM25 pairs
also met the feasibility criterion on both sides. The review checks the
device and whether the design accounts for all supplied pieces.
Originality and effects on viewers remain open.
[Full results and scored proposals](atelier-recall/RESULTS.md).

## What would strengthen the claim

1. At least two independent, condition-blind judges rating original answers for utility, mechanism originality, feasibility and concrete constraint compliance.
2. Per-history comparisons and disagreement reports, keeping generation repeats nested within their source lives.
3. A separately declared readout comparison controlling compression and information loss on the same selected traces.
4. Source-specific and sham interventions showing that a useful mechanism depends on the history rather than the base model or task cue.
5. Fresh independent histories and model replications, with negative outcomes retained.

The 600- and 6,480-proposal longitudinal plans remain available; their scale is not a substitute for a qualified measurement. [Replay instructions](REPRODUCIBILITY.md) and [protocol index](README.md) distinguish fresh replication from exact historical resumption.

## Van Gogh attribution follow-up, November 2026

The [reconstructed-memory audit](VANGOGH_RECONSTRUCTED_RESULTS.md) compares six final memories over two historical windows. A targeted Grok 4.3 pilot supplies 240 words per condition and obtains two completed painting proposals. The survivor-summary output attributes a blue-shadow and yellow-light technique to Delacroix. The reconstructed output recalls performing it personally. Both use the same main palette. The encoded trace already lost the quotation speaker, and generation carries that error forward. The brief was selected after inspecting the failure, surrounding memory content differs, and the review was qualitative. This supplies a concrete attribution-transfer case. The creativity question remains open.

The [matched attribution replay](VANGOGH_RECONSTRUCTED_RESULTS.md#matched-attribution-replay) varied only the credit in the note. Vincent and Delacroix produced different first actions on two of four briefs. Neither different pair met the feasibility requirement in both conditions. A separate [visual study](vangogh-two-distances/README.md#pilot-results) found little dual recognition under either image feedback or a revised renderer.

## Van Gogh memory transposition, December 2026

The pilot paired the same observation with different episodes in two rehearsed
histories. One interpretation of a print emphasized gradual revelation and
the other emphasized adjacency and contrast. All three accepted
interpretations survived 30 nights in storage. The normal rule narrator
returned the factual core on each targeted trace at day 30. One rejected
retelling stopped the transfer phase before any designs were generated.
[Protocol, checkpoints and evidence limits](VANGOGH_TRANSPOSITION_RESULTS.md).

## Atelier workshop transfer, November 2026

Exchanging two remembered trial outcomes changed the enacted device in
10 of 12 matched SelMem pairs and all 12 BM25 pairs in a single blind
assistant rating. In one case, the same paper-square commission shifts
from a break in a grid to a dense arrangement at the target. This shows
transfer of a remembered result to a design choice in the versioned assay.
Originality averages 1.67/5 for SelMem with outcomes and 1.67/5 for its
prefix control. BM25 also delivers both outcomes. The pilot leaves the
creativity advantage open. [Full results and evidence](ATELIER_TRANSFER_RESULTS.md).
