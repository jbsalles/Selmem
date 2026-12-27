# Van Gogh • Adaptive, Minimal and raw BM25, round two

This offline experiment asks whether the revised readout changes the memory supplied to a future writer. It reuses the 30 Creative 64k briefs in their original order and two factual controls. These are development briefs. A gain in routing coverage on them says little about generalization to new tasks.

## Status

The [V1 run](PROFILES.md#observed-readout) supplies the reference. The [routing test](src/bin/profiles-v2.rs) recognizes all 30 development briefs as creative, including briefs 7, 8, 12, 18, 24 and 29. This check calls the classifier without reading the Van Gogh book. The full V2 source selection, context lengths and operation counts are pending.

[Read the architecture](../../ARCHITECTURE.md#creative-dynamics) · [Inspect the allocation code](../../src/recall/retrieve/automatic.rs)

## Run

Use the repository root with the Lifetime dependencies already cached by Cargo, plus jq, sha256sum and tar. Close any writer. Keep the original replay and its sibling corpus together.

```bash
bash experiments/vangogh-realistic/run-profiles-v2.sh
```

The default input root is `experiments/vangogh-realistic/results/lifetime-001`. For another location or a repeat, supply both paths as needed.

```bash
LIFETIME_ROOT=/path/to/lifetime-001 PROFILES_V2_RUN=/tmp/selmem-profiles-003 \
  bash experiments/vangogh-realistic/run-profiles-v2.sh
```

The launcher rejects existing output, a different SQLite digest, an incomplete lifetime, active SQLite sidecars, a changed stream or different briefs. It opens only a verified private copy with SQLite. The source and copy must both pass a final hash check. No replay, new night, checkpoint, feedback, embedding service or generation occurs. The original book and the V1 output remain in place.

## Matched design

* Start at the frozen day 903 clock with 11,151 events and 8,966 traces. Seed missing expectations and levels from retained episodes once. Run the same 100 in-memory incubation cycles as V1 before seeing a brief. Compare counts against the V1 run of 2,365 observations and 6,316 retained hypotheses. A change here would complicate attribution.
* Alternate the three readouts cyclically across briefs. Adaptive and Minimal use the same read-only turn API, router, 512 candidates per lane, 160 words per episode and structured memory format. Both allow 64 distinct episode IDs across direct episodes and the workspace, up from 32. The secondary word ceiling rises from 8,500 to 16,000. These settings apply to the experiment only.
* Raw BM25 uses the original attributed event stream, the shared Lifetime packer and the same query. The script checks the joint digest of all 30 ordered context hashes against V1. Each arm gets at most 16,000 cl100k_base tokens in its complete memory block, including JSON overhead for SelMem. Instructions, the brief and the future answer sit outside this ceiling. Shorter blocks are valid.
* Two additional factual probes require identical Adaptive and Minimal memory JSON with no creative workspace or direction. This tests routing and delivery. It cannot establish factual accuracy of a future answer.
* The 90 logical inputs are frozen in `private/`. Identical requests can share a file. The private plan references each input once per round for three counterbalanced rounds. Its 270 entries make **zero** requests. No credentials are needed. Keep this directory private.

## Interpret the results

Share only `/tmp/selmem-profiles-002/profiles-metrics-v2.tar.gz` for the default run. It contains numeric diagnostics, labels and hashes. The launcher omits memory text, provider messages, the mapping and SQLite.

| Question | Readout |
| --- | --- |
| Which previously missed briefs now route to creativity? | `summary.json` lists recovered and still noncreative briefs. Check actual workspaces and directions separately. |
| Does saturation still limit associations? | Inspect the seven V1 Adaptive rows with 32 direct episodes separately. Compare the number of sources added and removed relative to Minimal. Check `workspace_only` to count IDs outside the direct list. |
| How concentrated is the chosen operation? | Compare direction count, operation histogram and largest share with V1. Check incubation credit for the pair and for the exact operation separately. |
| Is the extra context specific to Adaptive? | `paired.csv` reports both token deltas. The summary subtracts Minimal's gain from Adaptive's. Inspect source Jaccard, latency and empty blocks alongside size. |

The [reference rows](profiles-v2/reference.jsonl) contain per-brief counts and labels from the first offline profile run. V1 had 24 creative routes, 23 workspaces, 17 directions and 5,476 mean Adaptive tokens. The seven saturated briefs added 1.71 sources on average relative to Minimal. The raw reference digest is SHA-256 over the concatenated lowercase hashes in brief order, without separators.

This is a combined change. The router and larger limits can affect both SelMem arms. The comparison cannot assign a causal effect to each of the four changes. Read the results before authorizing any writer. More tokens, more operations and more hypotheses alone do not demonstrate more creative answers.
