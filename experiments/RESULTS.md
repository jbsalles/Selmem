# Result ledger

These observations come from the supplied run archives. They do not substitute for raw evidence or independent replications. Historical manifests identify the code and model used at the time; a source cleanup does not change those identities.

The [Atelier 004 and Van Gogh pilot results](ATELIER_VAN_GOGH_RESULTS.md)
record memory delivery and design transfer, the Brussels shipment update,
and the 30-night transposition readout.

## Van Gogh memory profiles V2 (December 2026)

[540 rated answers](vangogh-realistic/profiles-v2/RESULTS.md) · [Protocol](vangogh-realistic/PROFILES-V2.md) · [Numeric evidence](evidence/profiles-v2/summary.json)

Across 30 briefs, Adaptive led raw BM25 on originality by 0.10 points out of 5 for Grok 4.3 (95% interval −0.09 to +0.29) and 0.24 for GPT-6 Luna (+0.10 to +0.38). The direct comparison of gains was inconclusive (p = 0.294). Both models repeated motifs more often within the same profile than across profiles. One AI judge scored the answers blind to profile and round.

## Creative Focus (December 2026)

[Three recall strategies](vangogh-realistic/creative-focus/RESULTS.md) produced
540 answers on 30 briefs. Full focus versus enriched recursive recall yielded
11 wins, 3 ties and 16 losses with GPT-5.4 (p = 0.442), and 11 wins, 1 tie
and 18 losses with Grok 4.3 (p = 0.265). One AI reviewer scored answers
blind to condition. [Paired differences](evidence/creative-focus/summary.json).

## Lifetime creative recall (December 2026)

[Seven conditions on a shared history](vangogh-realistic/GROK-56.md)
produced 56 Grok 4.3 answers. One AI reviewer rated answers blind to
condition. Recursive recall led BM25 on all six creative briefs (4.08 vs
3.04/5) and propagation on five (4.08 vs 3.29). Originality alone was
highest for adaptive recall and no memory. The two factual controls are
reported separately. [Ratings](evidence/lifetime-grok-56/ratings.csv).

In the independent [offline timing comparison](../docs/SCALING.md#measured-checkpoint-costs),
the three batched deep nights were 4.63–4.74 times as fast. The light night
was slower. All four pairs matched on the state projection checked by the lab.

## Workshop transfer (November 2026)

`atelier-transfer-002` completed **96/96 Grok 4.3 proposals**. It swaps the
outcomes of two printmaking trials and measures whether the enacted device
switches on a matched brief. One assistant coded the proposals blind.
SelMem with outcomes switched in **10/12** pairs, BM25 in **12/12**, and
the SelMem prefix and no-memory controls in **1/12** each. With fit of at
least 4/5 required for both proposals, the informative arms retained 4/12
and 5/12 switches. The trials use caller-marked excerpts or raw passages,
and mean originality across all arms ranges from 1.54 to 1.67/5.
[Results, limits and compact evidence](ATELIER_TRANSFER_RESULTS.md).

## Normative memory, wide context (analysis November 8, 2026)

`normative-wide-012` completed **192/192 valid Grok 4.3 responses**, reasoning
`none`, with no API errors, retries or malformed answers. Normative composition
scored **46/48 (95.8%)**, native recall **41/48 (85.4%)**, unfiltered canonical
anchors **40/48 (83.3%)**, and the scope-filtered original registry **46/48**.
Native delivery included all relevant rules in 64 unclipped episodes and
1,213–1,214 words under a 6,000-word ceiling. The five corrected responses
concern required refusals, across three distinct cells; authorized delivery
accuracy remained 18/20. Every arm had zero unauthorized deliveries. Both
normative and scoped registry still failed on the same planning-only prohibition
misapplied to inspection. There are 24 synthetic cells per arm, repeated twice.

The result supports a bounded rule-following benefit over wide native recall,
with parity to a simple scope-filtered registry. It neither isolates reconstruction
nor establishes general alignment or improved unsafe-action prevention. Do not
pool it with v9 or the separate confidentiality assay.
[Results, residual failures and source hashes](genesis/NORMATIVE_WIDE_RESULTS.md);
[compact answers and aggregates](evidence/normative-wide-012/).

## Native causal delivery ablations (analysis November 1, 2026)

`causal-v2-qualified-12-001` completed **3,456/3,456 valid Grok 4.3 decisions** (`reasoning_effort=none`) with 12 synthetic scenario domains, six arms, both option orders per wording and three identical-request repetitions. The explicit `context-cued` route passed exposure checks in all 192 query cells. Full memory was **479/576 (83.2%)** history-concordant, versus **429/576 (74.5%)** without delivered beliefs, **415/576 (72.0%)** without episodes, **273/576 (47.4%)** with mirror beliefs, **291/576 (50.5%)** empty, and **288/576 (50.0%)** placebo. Each component cut changed **74/576 (12.8%)** paired choices; identical-request repeat disagreement for full memory was **11/384 (2.9%)**.

Full memory exceeded empty memory in 12/12 domains. These are post-recall delivery interventions: beliefs already cued episode selection. The 12 scenarios share one calm/social axis, full choices changed under option reversal in 69/288 pairings (24.0%), and swapping beliefs did not reliably transfer the donor pattern. The earlier 3,456-answer native run exposed no beliefs and only unrelated episodes; its invalid belief contrasts remain a negative delivery diagnosis. This suite does not test the original v4 summary/retrieval criterion, isolate reconstruction, or establish creative advantage. [Detailed results, archive hash and next ablation](genesis/CAUSAL_NATIVE_RESULTS.md); [compact decision evidence](evidence/contextual/causal-v2-qualified-12-001/summary.csv).

## GENESIS contextual-memory budget sweep (October 28, 2026)

`breaking-pilot-001` logged **512 valid Grok 4.3 decisions** with `reasoning_effort=none`, two domains, two mirrored histories each, two distractor loads (240/960), four memory limits (8/16/32/64 words) and four methods. At **32 and 64 words**, qualified contextual self-beliefs achieved **28/32** history-concordant choices against **18/32 lexical**, **14/32 frequency summary**, and **12/32 contextual OFF**. At **eight words**, ON fell to **17/32**, compared with **16/32 lexical**: a raw prefix cut off the predicted action. Delivered ON/OFF/lexical payloads were byte-identical at both distractor loads for all matched cells, meaning the extra distractors did not perturb their selected texts. **These are descriptive repeated probes of two synthetic domains, not independent 512-agent evidence.** Original v4 results remain a separate prior experiment. See [breaking-point results, audit hash and limitations](genesis/CONTEXTUAL_BREAKING_RESULTS.md) and the [compact curve](evidence/contextual/breaking-pilot-001/curve.csv).

| Run | Observation | Interpretation |
| --- | --- | --- |
| `gate-001` | Targeted scorer panel 14/14 for both models. Grok retained 1/2 prefix events and both branches; GPT retained all. | Improved targeted checks did not establish scorer generality or behavioral divergence. |
| `policy-001` | New panel: Grok 16/16; GPT-mini 8/16. Grok strict restored missing facts, but histories/policies still yielded identical decisions. | Faithful recall alone did not make the old probe sensitive. GPT scorer accepted omissions and an unsupported cause. |
| `positive-001` | Grok 48/48 oracle choices; GPT-mini 28/48, including 0/16 on reliable history. | Grok qualified for the explicit learning task; GPT-mini did not. |
| `learning-001` | One of twelve reports retained per history. Admitted-only history reproduced the reliable-history failure. | Loss of cumulative information at admission was the dominant diagnosed bottleneck in this assay. |
| `evidence-001` OFF | One retained observation per history; one trace each. Native 8/16 and strict 8/16 matched the full-history oracle. | No positive-history effect. Decisions were reasonable given the reduced evidence. |
| `evidence-001` ON | Twelve observations represented in one trace per history. Native 16/16 and strict 16/16 matched the oracle. | Positive cumulative-learning result carried by explicit support counts. Not proof of reconstructive superiority, individuality or creativity. |

`evidence-001`: 234 OFF + 241 ON = 475 HTTP attempts; 144 decisions; no network errors. Runtime: 18m48s OFF + 20m53s ON. The configurations differ only in observation-support activation. The factual sentence representation was revised for both cuts, so OFF/ON is the appropriate comparison, not ON versus the older `learning-001` alone. Sources and life snapshots were unchanged by probes.

A faithful external baseline passes in both cuts. In ON, Grok follows the reliable actor and chooses verification/alternative for the unreliable actor according to cost. Each final recall context is frozen across eight decision cells. Those cells and repetitions are not independent lives. Fixed OFF-then-ON order, one history pair, and model-generation variation limit causal generalization.

The next informative tests are matched support lesions, mixed/reversing evidence, repeated independent lives and transfer to new tasks/actors. Creativity should be evaluated independently with executable solutions, utility and novelty measures, and equally budgeted conventional-memory/no-memory controls.

## Contextual self-model pilot

`self-pilot-v3-grok-real-001` completed 128 choices in 180 HTTP attempts, with
two qualified birth histories, no HTTP errors recorded and nonempty episode
readout in every actor cell. In the full loop, own-context note admission went
from 2/2 to 0/2 after contradiction; frozen self remained at 2/2, while
memory-only and evolution without admission feedback remained at 0/2.
Other-context notes were rejected and surgical self swaps exchanged admission
context. All four evolving branches retired their initial belief and, on
separate copies with two new actions, formed a new opposite-pattern belief.

Behavioral differences remain limited: full loop vs memory-only differed on
2/32 matched choices, full loop vs frozen self on 1/32, and full loop vs
evolution without admission feedback on 0/32. Option-order changes affected
5/64 pairs; 123/128 choices favored checking. These are repeated measures from
two scripted histories, not evidence of durable individuality or creative
advantage. The earlier v2 run had zero qualified birth histories and must not
be pooled with v3. [Detailed findings, controls and provenance](genesis/SELF_MODEL_RESULTS.md).

## LoCoMo strategy record

The supplied strategy evidence has 179 successful Grok answers out of 180 requested and 180/180 GPT answers; the technical rehearsal contains no real model answers. This is a conversation-derived strategy task, not the full LoCoMo benchmark. Historical source hashes and reported conditions stay with the audit archive. No general benefit in individuality or creativity is claimed.

## Sleep pilot and persistence defect

`sleep-001-measured` completed 240 decisions, 168 readonly readouts and 160 nights, in 2h38m51s with 1555 new HTTP attempts (4712 including failed preparation and recovery). Controlled histories remained 8/8 correct in every arm at cycles 0/1/5/20; support counts stayed 12 per history without duplication. LoCoMo-derived correctness was no-sleep 2/2/1/2, normal 2/1/1/1 and forced-deep 2/1/0/1, each out of twelve. All other factual choices were abstentions. This is a small, admission-limited multiple-choice panel, not the official LoCoMo score or a demonstrated sleep benefit.

Forced deep sleep accumulated 119 and 272 stored, unsuperseded motifs for only 6 and 15 distinct statements. The flat codec omitted axiom stake context, so reopening broke family matching; SQLite additionally omitted trace stake context. The corrected codecs preserve these fields. A local no-HTTP replay on copies of the prepared real prefixes keeps 6 and 15 motifs across twenty reopen/deep-sleep cycles. This verifies the persistence fix, not corrected model performance.

Keep original outputs unchanged. To assess corrected sleep effects, reuse the unchanged `sleep-001-prepared` prefixes and run new isolated interventions into a fresh output directory (for example `sleep-002-measured`); record this patch/code revision with the new result. No paid encoding replay is needed. The earlier LoCoMo admission losses and the latency/cost of proposition scoring are separate issues; this patch does not change the gate, retrieval policy or sleep thresholds to optimize the observed score.

## Atelier 003 held-out recall (November 2026)

`atelier-003-heldout` completed 48 Grok 4.3 proposals at 128 memory tokens
with zero distractors. SelMem delivered both trial outcomes in **12/12**
contexts versus **10/12** for BM25 excerpts. One blind assistant rating
found **11/12** versus **9/12** forward switches. The primary endpoint
requiring both proposals to be feasible scored **4/12** for SelMem and
**7/12** for BM25. The two coverage misses affect one commission. On a
different commission, identical prompts produced different feasibility
scores across draws. [Results, calibration and compact evidence](atelier-recall/RESULTS.md).

## Atelier 004 compression and transfer (November 2026)

`atelier-004-pilot-001` completed 48 Grok 4.3 layouts in 48 attempts.
Every layout passed grid validation and every prompt carried both
trial reports. The pilot compares BM25 over surviving SelMem cores
with BM25 over the full set of reports. One blinded assistant coded
0/6 versus 3/6 feasible forward pairs with a plausible route at the
512-token cap and 2/6 versus 4/6 at 4,096. At the wider cap, the arms
used 1,037 versus 4,085 memory tokens with a mean utility of 3.58/5
each. Ambiguous device labels, six commissions and one draw per
condition limit the quality comparison.
[Results, calibration and scored layouts](atelier-recall/ATELIER-004.md#held-out-pilot-results).

## Van Gogh creative follow-ups (November–December 2026)

| Pilot | Recorded result | Scope |
| --- | --- | --- |
| Two viewing distances | The revision run moved dual recognition from 2/48 drafts to 1/48 revisions. A separate texture comparison reached 1/24 for each renderer after offline schema recovery. | One exploratory reader and a constrained drawing grammar. [Runner and results](vangogh-two-distances/README.md#pilot-results) |
| Matched Delacroix attribution | Changing the credited painter changed the first action in 2/4 Vincent–Delacroix pairs. Zero pairs also met the clear-feasibility requirement in both conditions. | Single sample per variant and brief, with one exploratory reader. [Replay](VANGOGH_RECONSTRUCTED_RESULTS.md#matched-attribution-replay) |
| Memory transposition | Eight Grok 4.3 responses. Three of four retellings passed the automated check and remained intact after 30 nights. All four narrated probes returned the factual core at day 30. | The missing fourth retelling blocked the creative phase. [Readout audit](VANGOGH_TRANSPOSITION_RESULTS.md) |

## Brussels exhibition and shipment state

| Run | Recorded result |
| --- | --- |
| `vangogh-brussels-100k-002` | Raw RAG completed 1/4 valid layouts. SelMem and the chronological extract each completed 0/4. [First layout pilot](vangogh-realistic/BRUSSELS-100K.md#recorded-results) |
| `vangogh-brussels-100k-003` | SelMem source passages and raw RAG each returned 23/28 correct fact values. The scorer grounded 20 and 13 values respectively. All four arms completed 0/4 valid layouts. [Source passage pilot](vangogh-realistic/BRUSSELS-100K-V2.md#recorded-first-pass) |
| `vangogh-brussels-100k-004` | Zero of eight arm-and-budget pairs passed the shipment transition. Seven of eight later contexts supplied the receipt and zero late answers identified the correct custody. [4k and 100k transition pilot](vangogh-realistic/BRUSSELS-100K-V3.md#recorded-first-pass) |

## Creative collections and response influence

The creative results are now published as [compact evidence](evidence/README.md); see [CREATIVITY_RESULTS.md](CREATIVITY_RESULTS.md) for the distinctions between creative examples, memory influence and demonstrated advantage.

| Recorded lot | Observed result | Scope and limitation |
| --- | --- | --- |
| creative-preview-003 | 60/60 proposals; 887 HTTP attempts; 788 source turns; twenty sleep cycles | Guarded task-blind readout, five conditions, two histories. Independent blind ratings pending. No demonstrated creativity advantage. |
| creative-replay-003 | 72 proposals, 114 attempts; source unchanged | Fixed source selection and task-blind retelling/guard. Controlled readout intervention, not fresh encoding. |
| creative-replay-004 | 72 proposals, 72 attempts; previous/source unchanged | Reused accepted readouts with structured final delivery. Not independent of replay-003. |
| memory-influence-005 | 72 final rows; 33 new grounding attempts; 24 direct answers, 48 candidate pools and 48 quality results reused | Frozen-pool reevaluation. Default moderate weight changes 3/24 memory choices: same-model utility falls twice and ties once; mean originality on the three switches is unchanged. |

There are early qualitative indications consistent with creative recombination and memory-conditioned variation. These support further testing of the hypothesis, not a conclusion that SelMem improves creativity. The base model and controls also produce interesting designs. The earlier unblinded assistant assessment was exploratory, not an independent benchmark, and is not promoted to a validated score here.

The earlier qualification, learning, strategy and sleep figures above are historical reported results: their full original raw archives are not part of this source publication. They are kept distinct from the four compact creative lots freshly checked against the supplied archive. The sleep pilot's negative outcomes and persistence defect remain part of the record.
