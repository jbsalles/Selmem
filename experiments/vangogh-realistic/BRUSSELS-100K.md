# Van Gogh's Brussels exhibition at 100,000 memory tokens

In December 1889, Vincent submitted six works to Les Vingt. The challenge is to
rebuild the exhibition when two works become unavailable. A valid hanging has
to combine the official rail length, the original list and pairings, frame
instructions, works promised or given away, the shipment state and the artistic
aim of any substitute Bedroom. Painting choices and order are the generated
output. The widths, four-work requirement and last-minute losses are hypothetical.

## Source and cutoff

The input is the English correspondence before and including Theo's letter
of 22 December 1889 (letter 830). Use the pinned 903-letter edition and the
existing importer. Every arm starts with the same 831 letters in edition order.
The experiment uses the letters alone.

| Letter | Role in the challenge |
| --- | --- |
| 705 | Vincent's original intent for the Bedroom composition |
| 818 | The four-metre rail |
| 820 and 821 | The ensemble and formal selection |
| 824 | A different Bedroom study earmarked for the family |
| 825 | Theo's framing instructions |
| 827 and 830 | The Wheatfield moves from work in progress to received and being mounted |
| 830 | Shipment on 3 January and the drawing already given away |

Source text by Vincent van Gogh and his correspondents. English translation
from *Vincent van Gogh – The Letters*, edited by Leo Jansen, Hans Luijten and
Nienke Bakker, Amsterdam, Van Gogh Museum and Huygens ING, 2009.
See https://vangoghletters.org/vg/ and the
[pinned TEI edition](https://github.com/HuygensING/vangogh/tree/ab158199731faf965b4312ff98815f687b8a6811/tei/2025-03-12/letters).
The text data and derived prompt archive retain the source's
[CC BY-NC-SA 4.0 license](https://creativecommons.org/licenses/by-nc-sa/4.0/).
Letter bodies are normalized and excerpted. SelMem notes reconstruct selected
segments, and raw excerpts carry the letter's author, recipient and ID.

## Design

| Arm | Memory construction |
| --- | --- |
| SelMem | Replay every imported event through the native engine. Sleep every 48 events and after the final group. Reconstruct surviving non-verbatim traces with the rule narrator and retain their source lineage. Apply the shared retrieval method to these notes. |
| Raw RAG | Apply the shared retrieval method to raw letter segments with the same author, recipient and source fields. |
| Chronological extract | Take a roughly equal prefix of every letter. Allocate remaining budget to the final letter. This arm uses no task-specific query. |

The shared retrieval method fuses BM25 and TF-IDF cosine ranks across multiple
queries and boosts segments belonging to highly ranked letters. Selected
segments are arranged in edition order. A vector cache can replace TF-IDF
with a semantic encoder in both retrieval arms. The default pilot uses
lexical retrieval.
The replay skips materializing the legacy links formed by shared cues and
schemas. The shared ranker reads the surviving texts and operation lineage.

The three arms receive exactly 100,000 `cl100k_base` reference tokens of memory
per request, including source labels. Grok 4.3 gets identical instructions
within each case. The output limit is 1,800 tokens, temperature is zero and
reasoning effort is `none`.
`scores.json` records xAI's reported count for the complete input alongside
the results. The briefing and chat wrappers sit outside the reference memory
budget.

The solver exhaustively enumerates four-work orders for each counterfactual.
It checks distinct works, availability, rail length, pair adjacency and
maximum preservation of the submission. The scorer also checks frames,
shipment date, the Wheatfield's latest state and the Bedroom's artistic aim.
Source-tag coverage and citations count separately. A matching tag identifies
lineage. The corresponding text can be inspected for the underlying fact.
Use `blind.json` to judge artistic rationale with hidden arm labels
before opening the per-arm scores.

## Offline observations for the frozen pilot

The 831 letters total 1,104,757 reference body tokens. The replay admitted
4,925 of 5,013 events and yielded 637,043 body tokens in reconstructed
notes after 105 scheduled nights. Every prepared memory block, including
the three intervention blocks, independently counted to 100,000 tokens.

| Memory | Distinct letter IDs per brief | Letter 830 in the supplied text |
| --- | ---: | --- |
| SelMem | 498 | The Wheatfield mounting survives. The passage ends before the dispatch date. |
| Raw RAG | 224 | Both mounting and the 3 January dispatch survive. |
| Chronological extract | 831 | Both mounting and the 3 January dispatch survive. |

The dispatch statement is absent from the full frozen set of reconstructions.
In this replay the loss precedes context packing. Offline solver fixtures
checked collection, resumption and scoring.

An optional intervention tests the first brief with traces descended from
letter 830 removed. The placebo removes traces descended from letter 815,
a near-period letter on unrelated matters. Both contexts are repacked at
100,000 tokens. A third request restores the original context byte for byte.
The intervention is prepared only if both sources occur in the original
context. Some facts may still survive in other letters or the model's
training data. Report transitions in shipment date and Wheatfield state as well
as overall validity.

In the frozen run, the target has 20 tagged passages and the placebo has one.
Interpret any outcome in light of the difference in the amount of replaced
text.

A higher paired valid-plan count than both controls is an initial signal.
Four briefs share one history and one cutoff. Before generalizing, use
semantic retrieval, independent histories or cutoffs and repeated generations.
Publish the case matrix with the exact missed constraints, prompt counts and
source coverage. Report a tie directly if all arms solve the task.

## Recorded results

The dated follow-up `vangogh-brussels-100k-002` recorded 12 Grok 4.3 responses
across four briefs. Raw RAG completed one valid layout. SelMem and the
chronological extract completed zero. xAI reported 97,610–98,398 prompt
tokens per request. The dated replay admitted 4,925 of 5,013 events and
produced 17,967 readable entries after 105 simulated nights.

The `scores.json` export has SHA-256
`73ac12e311f54dde7f364823ae5cfc7245e6903496b2cace95f84e37efe6fc7f`.
The [source passage pilot](BRUSSELS-100K-V2.md) measures which supporting
facts survive and reach the model in a later run.

## Run the prepared pilot

From the repository root, set `GROK_API_KEY` in the environment. Use the
prepared run directory with its `plan.json` and checksum.

```bash
manifest=experiments/vangogh-realistic/Cargo.toml
run=target/vangogh-brussels-100k-001

cargo run --release --locked --manifest-path "$manifest" --bin brussels-100k -- actor "$run" 12
cargo run --release --locked --manifest-path "$manifest" --bin brussels-100k -- score "$run"
```

The actor journals each attempted HTTP request. Rerun the same command to
resume. A failed request uses one slot. Raise the cumulative cap only if
you want to allow another attempt. Check successful or failed API responses
in `raw/`, the ledger in `attempts.json`, blinded answers in `blind.json` and
the constraint report in `scores.json`. The shell needs `curl`.

With an `intervention/` subdirectory, run and score it separately by
substituting `"$run/intervention"` and cap `3`. To check the loop offline on
a separate copy of a fresh plan, pass `--mock` after the cap. This writes
solver fixtures as responses and marks the scores `mock: true`.

## Rebuild the inputs

These commands use the pinned letters from a local checkout.

```bash
manifest=experiments/vangogh-realistic/Cargo.toml
letters=experiments/vangogh-realistic/source/vangogh/tei/2025-03-12/letters
work=target/brussels-inputs
run=target/vangogh-brussels-100k-001
mkdir -p "$work"

cargo run --release --locked --manifest-path "$manifest" --bin selmem-vangogh-realistic -- export-letters "$letters" "$work/letters.json"
cargo run --release --locked --manifest-path "$manifest" --bin brussels-100k -- validate "$work/letters.json"
cargo run --release --locked --manifest-path "$manifest" --bin brussels-100k -- replay "$work/letters.json" "$work/readout.json"
cargo run --release --locked --manifest-path "$manifest" --bin brussels-100k -- plan "$work/letters.json" "$work/readout.json" "$run"
```

The existing `fetch-sources.sh` obtains the pinned TEI and the LoCoMo dataset
used by other experiments. All four preparation steps work offline once the
letters and Rust dependencies are present. Replay time grows with the store.
SelMem's virtual clock includes elapsed time as well as the scheduled jumps.
Use the archive's `readout.json` and a fresh export of the pinned letters
to reproduce the same retrieval inputs. Use fresh output files and run
directories. Compare `preflight.json` to verify corpus and solver counts.

For a semantic baseline, run
`brussels-100k embedding-inputs CORPUS.json READOUT.json OUT.json`.
The output maps SHA-256 keys to exact texts for data and queries from both
retrieval arms. Encode every text with the same configured embedding model.
Pass `--vectors CACHE.json` to the plan command with a cache of the form
`{"model":"encoder-id","vectors":{"sha256":[0.1,0.2]}}`.
Retain the cache and model version for reproduction.
