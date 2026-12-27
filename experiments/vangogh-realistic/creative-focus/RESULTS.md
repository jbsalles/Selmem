# Creative Focus · 540 responses on one memory

**Full Creative Focus did not show a reliable advantage over enriched
recursive recall.** It scored higher on 11 of 30 briefs with each model.
Only four of those wins occurred on the same briefs.

This comparison asks whether changing recall *within SelMem* improves a
creative response. All three conditions use the same [Lifetime 001](../LIFETIME.md)
snapshot. The earlier [Grok-56 pilot](../GROK-56.md) included raw BM25 and
no-memory controls. This experiment includes neither.

## What changed

- **A** uses enriched recursive recall.
- **C** conditions both initial selection and associative propagation on the brief.
- **H** adds tentative readings, relational abstraction, recombination,
  identity weighting and counterpoints to C.

The [offline run](README.md) prepared nine variants. We selected A, C and H
for generation on the same [30 briefs](../creative-64k/briefs.txt).
The 90 memory blocks matched across models by SHA-256 and token count.
Their mean lengths were 15,798, 15,807 and 15,805 tokens respectively,
under a 16,000-token memory ceiling measured with `cl100k_base`.

Each model contributed three answers per brief and condition, giving
90 answers per row below. GPT-5.4 used randomized rounds across all three
conditions. Grok 4.3 reused 90 previously generated A answers and interleaved
C and H. All Grok answers were scored together again. This leaves a possible
generation-time difference for the Grok control.

## Ratings

| Model | Arm | Mean / 5 | Originality | Specificity | Feasibility | Compliance | Hard violations | Over 180 words |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| GPT-5.4 | A | 3.653 | 2.53 | 4.88 | 3.52 | 3.68 | 15 | 34 |
| GPT-5.4 | C | 3.622 | 2.51 | 4.88 | 3.51 | 3.59 | 15 | 27 |
| GPT-5.4 | H | 3.583 | 2.50 | 4.87 | 3.40 | 3.57 | 20 | 33 |
| Grok 4.3 | A | 3.197 | 2.74 | 4.22 | 2.90 | 2.92 | 28 | 0 |
| Grok 4.3 | C | 2.986 | 2.60 | 3.96 | 2.62 | 2.77 | 23 | 0 |
| Grok 4.3 | H | 3.033 | 2.63 | 3.98 | 2.73 | 2.79 | 27 | 0 |

One AI reviewer scored anonymous answers in separate sessions for each
generator. The reviewer knew the generator and froze the scores before
seeing the condition key. The four [rating axes](../creative-30/README.md#blind-review)
each range from 1 to 5 and carry equal weight. For writing, feasibility
covers narrative coherence. All answers count. A hard violation flags a
material breach of the brief without a second numerical penalty.

The shared length instruction was audited separately by counting whitespace
groups containing a letter or digit. GPT averaged 172 words and Grok 76.
GPT reached the maximum specificity score on 236 of 270 answers. Length,
the specificity ceiling and separate review sessions limit comparisons of
absolute scores across generators.

## Paired results

We averaged the three draws in each cell before comparing conditions.
The unit of analysis is a brief. Wins and losses refer to the first arm.

| Model | Contrast | Mean difference / 5 | Wins | Ties | Losses | Two-sided p |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| GPT-5.4 | **H − A** | −0.069 | 11 | 3 | 16 | 0.442 |
| Grok 4.3 | **H − A** | −0.164 | 11 | 1 | 18 | 0.265 |

H − A was the primary contrast at 5% for each model. The exact sign test
excludes ties and evaluates direction. The secondary contrasts are descriptive.
C − A and H − C averaged −0.031 and −0.039 for GPT, and −0.211 and
+0.047 for Grok, respectively.
Exploratory 95% percentile bootstrap intervals for the **mean** H − A
difference were [−0.242, +0.100] for GPT and [−0.367, +0.042] for Grok,
resampling 30 paired briefs with replacement. These results leave room
for both modest gains and losses. They do not establish equivalence.

On originality alone, H − A was −0.033 for GPT and −0.111 for Grok.
The overall score favored H on both models for Q5, Q16, Q18 and Q19.
It favored A on both for ten briefs. The models disagreed on direction
for twelve briefs, with a tie on at least one model for the remaining four.

## Did different memories lead to different ideas?

The average Jaccard overlap of delivered trace IDs across different briefs
fell from 28.1% for A to 25.1% for C and 25.4% for H. That can reflect
greater specialization or simply omitted material. Within the same brief,
the three draws had similar lexical diversity across conditions.

| Model | A | C | H |
| --- | ---: | ---: | ---: |
| GPT-5.4 | 0.9681 | 0.9720 | 0.9709 |
| Grok 4.3 | 0.9866 | 0.9875 | 0.9851 |

Each value averages the three pairwise Jaccard distances between sets of
lowercased word trigrams per cell, then averages over briefs. Values near
one indicate few shared phrases. They can conceal a shared solution.
For example, all nine GPT answers to Q23 chose printing pressure as the
variable to test. On Q18, both models gained 0.83 points with H over A.
One H response from each used the performer's body to mask part of the
projection. The examples were selected after scoring.

The vocabulary and templates were developed with access to these briefs.
One history, one reviewer and three draws per cell limit generalization.
A stronger test would use unseen briefs and compare matched and shuffled
memories at the same length, with blind ratings of which operation from
the memory actually appears in the proposed solution.

## Check the primary comparison

The [aggregate data](../../evidence/creative-focus/summary.json) contain
integer sums for each axis over 90 responses. The paired arrays follow the
brief file in order, Q1 through Q30. Each entry is the H sum minus the A sum
over three draws and four axes. Divide by 12 for a brief's score difference.
From the repository root, run

```bash
jq -e -f experiments/vangogh-realistic/creative-focus/check-results.jq \
  experiments/evidence/creative-focus/summary.json
```

The check validates the totals and recomputes all arm means and the primary
sign tests. The public data support aggregate arithmetic only. Private prompts,
responses, assignment keys, reviewer notes and the SQLite snapshot are omitted.
