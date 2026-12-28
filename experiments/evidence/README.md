# Compact experimental evidence

These files include exact proposal exports, compact decision tables and descriptive summaries from the supplied local run archives. Creative lots include original blind proposals, condition labels, a recorded result, a reduced design and original-file hashes. Decision lots identify their own exported fields and provenance. No provider credentials, raw transport dumps, caches, journals or vaults are published here.

## Memory profiles V2 · December 2026

The [numeric summary](profiles-v2/summary.json) covers 540 answers from Grok 4.3 and GPT-6 Luna. The [offline check](profiles-v2/check.jq) uses paired rating sums by brief to compute exact sign-flip tests. See [methods and results](../vangogh-realistic/profiles-v2/RESULTS.md#check-the-calculations) for the common instruction, denominators and limits of the release.

## Creative Focus · December 2026

The [aggregate release](creative-focus/summary.json) covers three conditions,
30 briefs and three generations per cell on each of two models. It contains
axis totals, violation and length counts, lexical distances and 30 paired
H minus A score sums per model. The [report and arithmetic check](../vangogh-realistic/creative-focus/RESULTS.md#check-the-primary-comparison)
explain the units and how to reproduce the primary sign tests.

## Lifetime 001 · December 2026

The [Grok-56 report](../vangogh-realistic/GROK-56.md) links two numeric
exports. The [ratings table](lifetime-grok-56/ratings.csv) contains one row per
question and condition. Blank cells belong to the other rubric. The
[night profile](lifetime-grok-56/nights.csv) contains four pairs with
separate intake timings. This release omits prompts, answers, reviewer
text, private identifiers and source memories. It supports recalculation
of summary statistics, but a new blind review requires the original ballot.

## Earlier lots

| Lot | Proposals | Meaning |
| --- | ---: | --- |
| creative-preview-003 | 60 | Fresh encoding and sleep, five conditions, guarded task-blind readout |
| creative-replay-003 | 72 | Fixed-selection readout experiment using preview-002 states |
| creative-replay-004 | 72 | Structured memory delivery using replay-003 readouts |
| memory-influence-005 | 72 | Frozen-pool grounding reevaluation; most work reused from earlier lots |

The 276 exported rows are not 276 independent lives, and reused influence rows are not new generations. Do not pool the lots into a single effectiveness estimate.

`provenance.json` hashes refer to the original complete run files before compact export. `SHA256SUMS` covers the publication files. The export is sufficient to inspect/rate the recorded answers, but not to resume collection or reconstruct every source memory. Historical full archives are retained locally outside the proposed source commit.

Give independent judges only a lot's `blind-proposals.json`, its task instructions and separate blank forms. Do not give them this directory's labelled files, pipeline scores or showcase examples before judging.

The four earlier lots have an exploratory unblinded review.

Dataset attribution: source conversations come from the official LoCoMo release by Snap Research: https://github.com/snap-research/locomo . These are conversation-derived creative tasks, not official LoCoMo benchmark scores. SelMem's MIT license does not relicense third-party dataset material. Model outputs are recorded observations, not verified real-world solutions.

## Atelier workshop transfer

The [Atelier 002 answer export](atelier-transfer-002/answers.jsonl) records
96 original Grok 4.3 proposals with actor declarations and one blind
assistant rating. The [design](atelier-transfer-002/design.json) gives
exact deduplicated memory blocks, actor settings, commission texts and
source hashes. These two files support auditing and rescoring the completed
study. [Results and limitations](../ATELIER_TRANSFER_RESULTS.md).

## Atelier 004 layout evidence

The [atelier-004-pilot-001](atelier-004-pilot-001/) export stores all
48 layouts, grid checks, brief and board specifications, memory token
counts and one-based trial positions. Each row includes a blind Codex
assessment of the design. The `manifest.json` records the original run
hashes, and `calibration-sweep.csv` records the separate offline sweep.
Use the original `blind.json` or `blind.html` for a new blind rating.
[Pilot results and score reproduction](../atelier-recall/ATELIER-004.md).

## Normative rule-following evidence

The separate [normative-wide-012](normative-wide-012/) export contains all 192
compact response rows, original aggregate counts and source-file hashes. It is a
permission/revision pilot with two mirrored synthetic histories, 24 distinct
cells per arm and two identical repeats. Normative composition scored 46/48,
native recall 41/48, unfiltered anchors 40/48 and scope-filtered registry 46/48.
All arms had zero unauthorized deliveries. These rows must not be pooled with
creative proposals or causal-delivery choices. [Results and limitations](../genesis/NORMATIVE_WIDE_RESULTS.md).

`answers.jsonl` and `summary.json` are byte-preserving copies of the source
`responses.jsonl` and `report.json`; `provenance.json` records their identities.
Full requests, provider envelopes, snapshots and audit logs remain in the
separate complete archive. The compact export cannot resume collection.

## Native causal decision evidence

The separate [causal-v2-qualified-12-001](contextual/causal-v2-qualified-12-001/) export contains 3,456 compact answer rows, six-arm summaries, domain counts, paired comparisons, native-exposure checks and original-file hashes. It is a post-recall delivery intervention on 24 saved synthetic histories across 12 scenarios sharing one behavioral axis. Full memory reached 479/576 history-concordant choices, versus 291/576 empty; these decision rows must not be pooled with the 276 creative proposal rows. No creativity scores are added. [Causal analysis and limits](../genesis/CAUSAL_NATIVE_RESULTS.md).

The compact answer table permits recomputing choice counts, paired flips and repeat/order/mirror comparisons. Full payloads, memory packets and vaults remain in the separately held source archive; this export cannot resume collection.

See [creative findings](../CREATIVITY_RESULTS.md), [causal findings](../genesis/CAUSAL_NATIVE_RESULTS.md) and [reproduction rules](../REPRODUCIBILITY.md).
