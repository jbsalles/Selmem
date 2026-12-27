# Lifetime 001 · Creative recall with Grok 4.3

**December 2026 · 56 answers · one blind AI reviewer**

Recursive recall scored higher than raw BM25 on each of six creative briefs.
The advantage was clearest in how well proposals worked within a constraint.
For originality alone, adaptive recall and the no-memory control tied for first.

[Ratings by question](../evidence/lifetime-grok-56/ratings.csv) ·
[Night timings](../evidence/lifetime-grok-56/nights.csv) ·
[How recall works](../../ARCHITECTURE.md#creative-recall-from-direct-seeds) ·
[Offline protocol](RECALL-LAB.md)

Here “Adaptive” names the lexical expansion condition in the original pilot. The [Adaptive memory profile](../../docs/CREATIVE_DYNAMICS.md#automatic-memory-profiles) came later and combines several mechanisms.

## What the model received

The [Lifetime replay](LIFETIME.md) used the available mixture of 903 letters
and LoCoMo conversations, seed 42. The final SQLite snapshot held 8,966 traces
after 11,151 events and 903 simulated nights. The lab reopened a private copy.
Raw BM25 indexed the matching attributed input stream. No historical nights
were rerun for the model comparison.

Each condition answered the same eight prompts once. Q1 and Q2 tested factual
readout. Q3–Q8 asked for a design or action. The actor used Grok 4.3 with
reasoning disabled, temperature 0.7, a 640-token completion limit and a
180-word instruction. The ceiling of 4,000 cl100k_base tokens covers notes
only. A shared ceiling allows different delivered lengths.

One AI reviewer scored anonymous answers before the condition key was opened.
All 56 full IDs, prompts, question numbers and task types matched. No two
conditions had the same memory block hash within a question. Blind labels
cannot conceal stylistic cues. The key alone cannot tell whether the seventh
condition was appended later.

## Creative results

Each answer received four 1–5 ratings. Originality measures novelty of the
central idea within that brief. Specificity measures concrete detail.
Feasibility covers practical and internal consistency. Compliance measures
respect for the instructions. The composite gives each criterion and each
brief equal weight. A hard violation flags a clear breach of a material
constraint and remains visible separately. It adds no second penalty.

| Condition | Originality | Specificity | Feasibility | Compliance | Mean | Violations | Mean memory tokens |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Recursive | 3.50 | 4.67 | 4.00 | 4.17 | **4.08** | 1/6 | 1,469 |
| Associative | 3.00 | 4.00 | 3.17 | 3.67 | 3.46 | 0/6 | 949 |
| Adaptive | 3.67 | 4.17 | 2.83 | 3.00 | 3.42 | 1/6 | 639 |
| No memory | 3.67 | 4.33 | 2.67 | 2.83 | 3.38 | 2/6 | 0 |
| Native | 3.00 | 4.00 | 3.17 | 3.17 | 3.33 | 1/6 | 341 |
| Propagation | 2.67 | 3.67 | 3.50 | 3.33 | 3.29 | 1/6 | 1,214 |
| Raw BM25 | 2.83 | 3.83 | 3.00 | 2.50 | 3.04 | 2/6 | 3,977 |

| Brief | Native | Adaptive | Associative | Recursive | Propagation | BM25 | No memory |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Q3 · Railway station at two speeds | 3.25 | 3.25 | 2.75 | **4.25** | 3.75 | 3.50 | 4.00 |
| Q4 · Reversible studio sharing | 2.75 | 4.00 | 3.00 | 3.75 | 4.00 | 2.50 | **4.25** |
| Q5 · Quarrel, no moving objects | 2.75 | 2.75 | **4.25** | 2.75 | 2.25 | 2.50 | 3.75 |
| Q6 · Orchard work in marks | **4.25** | 3.75 | 3.75 | **4.25** | 3.50 | 3.75 | 3.00 |
| Q7 · One palette, opposing theories | 3.25 | 3.00 | 3.25 | **4.50** | 2.50 | 3.50 | 2.50 |
| Q8 · Silent wait for a letter | 3.75 | 3.75 | 3.75 | **5.00** | 3.75 | 2.50 | 2.75 |

### Where the advantage comes from

- **Against BM25**, recursive recall won 6/6 by an average of 1.04 points
  using 63% fewer memory tokens. Leaving out one brief at a time gives mean
  gaps of 0.75–1.20. Both arms broke the immobility rule on Q5.
- **Against no memory**, recursive recall won 4/6. The four differences on
  Q3–Q6 sum to zero. On Q7 it used the margins of a transparent glaze to
  preserve one painter’s approach beside an opaque center. On Q8 the two
  strangers answered one another through folds until the paper resembled a
  sealed reply. Those two briefs account for the entire net gain.
- **Against one hop**, recursion won 5/6. Only the one-hop answer on Q5
  kept every object still by changing the light and shadows alone.
- **Against propagation**, recursion won 5/6. Propagation won on Q4 with a
  short trial of separate studio hours. Across Q3–Q8, 94 packed items came
  from hops two and three with recursion and 50 with propagation. Propagation
  delivered 59 items with multiple contributing parent observations across
  all depths. These counts can overlap and include repeat appearances across
  questions. Less exploration of distant memories is one possible explanation.
  The comparison also changes ranking and delivered length.

### Factual controls

Q1 asked what Theo had confirmed about money and supplies. Recursive recall
had the highest coverage (4/5). It recovered a receipt for 50 francs and
distinguished the request for paints from confirmed dispatch, but missed
Hirschig’s role. On Q2, about painters and colour, six conditions abstained.
BM25 alone attempted an extended attribution and misidentified the author of
the colour treatise. See the [letter of 23 July 1890](https://www.webexhibits.org/vangogh/letter/21/651.htm)
and the [Nelson-Atkins account of colour theory](https://nelson-atkins.org/fpc/catalogue/Post-Impressionism/738/).

Factual ratings separate evidence coverage, attribution and uncertainty.
A cautious abstention can score highly on uncertainty with low coverage.
Historical checks were partial. The exported metadata cannot distinguish
a missing memory from evidence the model received and ignored.

## Reproduce the comparison

Use the [Grok launcher](run-recall-grok.sh) with the Grok-56 implementation.
It checks the measured database digest and the original input stream.
The public score tables alone cannot reproduce the prompts. Keep the
original Lifetime directory, including its corpus and replay subdirectories.

| Run from the repository root | Effect |
| --- | --- |
| `bash experiments/vangogh-realistic/run-recall-lab.sh compare` | Offline retrieval diagnostics for eight policies, four ceilings and zero model calls |
| `bash experiments/vangogh-realistic/run-recall-lab.sh profile` | Offline reference and batched nights on separate copies |
| `bash experiments/vangogh-realistic/run-recall-grok.sh prepare56` | Freeze the seven-condition actor plan locally and inspect delivered counts |
| `bash experiments/vangogh-realistic/run-recall-grok.sh run56` | Prepare if needed, then send the briefs and selected notes to xAI for paid generation |

The first two commands use the [offline lab](RECALL-LAB.md). Its eight
policies differ from the seven actor conditions. The actor compares
`none`, `raw_bm25`, `native`, `adaptive`, `wide_associative`,
`wide_recursive` and `wide_propagation`. Native and adaptive use 128
candidates per index lane, the three structural variants use 512.
The raw baseline uses the full input stream. Q1 and Q2 deliberately probe
the same readout strategies on factual questions.

On Linux, install stable Rust with rustfmt, SQLite development files, Bash,
jq, curl with `--fail-with-body`, flock and sha256sum. The launcher formats
the touched Rust files and runs tests during initial preparation. Set
`LIFETIME_ROOT` to the existing replay’s parent if needed. Supply
`GROK_API_KEY` or `XAI_API_KEY` locally for generation. The original source
stays local, but notes can contain raw excerpts. Review corpus permissions.

A fresh run randomizes 56 requests. If a valid six-condition plan already
exists, the launcher keeps its jobs and appends eight propagation prompts.
Record this timing difference when reporting extensions. Resume with
`run56` in the same `GROK_RUN` directory. The default 56-attempt HTTP
ceiling includes earlier failures. Review the attempt journal before
increasing `MAX_HTTP_CALLS`. Never delete it to reset the count.

Give the reviewer only `grok-blind-56.json`. Freeze ratings by full ID,
then join `key-56.json`. Keep prompts, keys, model payloads and SQLite
private. In the compact ratings export, depth zero counts direct items
or raw documents. Depth one includes lexical expansion in the adaptive
condition. Only propagation reports pooled observations.

## Interpretation

This is an exploratory comparison of one model, one life, one generation per
cell and one reviewer. The winner was identified after scoring. The six
briefs cannot establish a general advantage over retrieval systems or stable
individuality. A stronger test would preselect the recursive comparison,
match delivered token counts, use new briefs, repeat generations and collect
independent ratings. The 100k ceiling belongs to the offline probe only.

### Input fingerprints

| Input | SHA-256 |
| --- | --- |
| Anonymous responses | `79aca4b630e4c7933088d00d4d1f18def80863ae048fe14f2f0590f1006f525e` |
| Frozen blind ratings | `e98063610bb56d2a8fb9f651dca6896883088e8f535ded1d5a75f0571d20d1bd` |
| Condition key | `5935f1284ba3a94b804c06823d056fd03b2cec05918a4b83deb1f0dd83859f33` |
