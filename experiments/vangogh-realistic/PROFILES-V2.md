# Van Gogh • Memory profiles V2

The offline launcher prepares 90 contexts from the 30 Creative 64k development briefs and checks two additional factual controls. The [routing test](src/bin/profiles-v2.rs) recognizes all 30 briefs as creative. This check calls the classifier without reading the Van Gogh book.

## Status

Grok 4.3 and GPT-6 Luna each answered the 30 briefs under three conditions in three rounds. The [540-answer report](profiles-v2/RESULTS.md) includes the shared system instruction used for generation. Use that instruction with the frozen user inputs when replicating the study.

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

The launcher rejects existing output, a different SQLite digest, an incomplete lifetime, active SQLite sidecars, a changed stream or different briefs. It opens only a verified private copy with SQLite. The source and copy must both pass a final hash check. No replay, new night, checkpoint, feedback, embedding service or generation occurs. The original book remains in place.

## Matched design

* Start at the frozen day 903 clock with 11,151 events and 8,966 traces. Seed missing expectations and levels from retained episodes once. Run 100 in-memory incubation cycles before seeing a brief. Record the observation and retained hypothesis counts.
* Alternate the three readouts cyclically across briefs. Adaptive and Minimal use the same read-only turn API, router, 512 candidates per lane, 160 words per episode and structured memory format. Both allow 64 distinct episode IDs across direct episodes and the workspace. The secondary ceiling is 16,000 words. These settings apply to the experiment only.
* Raw BM25 uses the original attributed event stream, the shared Lifetime packer and the same query. The script checks the joint digest of all 30 ordered context hashes against the frozen reference. Each arm gets at most 16,000 cl100k_base tokens in its complete memory block, including JSON overhead for SelMem. Instructions, the brief and the future answer sit outside this ceiling. Shorter blocks are valid.
* Two additional factual probes require identical Adaptive and Minimal memory JSON with no creative workspace or direction. This tests routing and delivery. It cannot establish factual accuracy of a future answer.
* The 90 logical inputs are frozen in `private/`. Identical requests can share a file. The private plan references each input once per round for three counterbalanced rounds. Its 270 entries make **zero** requests. No credentials are needed. Keep this directory private.

## Interpret the results

Share only `/tmp/selmem-profiles-002/profiles-metrics-v2.tar.gz` for the default run. It contains numeric diagnostics, labels and hashes. The launcher omits memory text, provider messages, the mapping and SQLite.

| Question | Readout |
| --- | --- |
| Which briefs route to creativity? | Check routing, delivered workspaces and preferred directions separately. |
| Does saturation limit associations? | Inspect the direct episode count, sources added and removed relative to Minimal, and IDs found only in the workspace. |
| How concentrated is the chosen operation? | Inspect direction count, operation histogram and largest share. Check incubation credit for the pair and for the exact operation separately. |
| How much context reaches each writer? | Check token counts alongside overlap between source sets, latency and empty blocks. |

The launcher uses [reference rows](profiles-v2/reference.jsonl) for offline checks. The raw reference digest is SHA-256 over the concatenated lowercase hashes in brief order, without separators.

Routing, source allocation, exploration and progressive expansion can all affect what the model sees. The comparison cannot assign a causal effect to each mechanism. The [answer ratings](profiles-v2/RESULTS.md) measure how the writers used these contexts.
