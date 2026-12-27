# Adaptive, Minimal and raw BM25 on Lifetime 001 · V1

This offline comparison asks whether switching memory profiles changes what a model would receive for the same task and how much those contexts differ from raw retrieval. It measures readout on a fixed past. It cannot measure how a lifetime lived under each policy would have changed that past.

## Observed readout

The original run prepared 90 memory blocks with no model requests. Each arm saw the same 30 development briefs under a 16,000-token ceiling.

| V1 condition | Mean memory tokens | Creative routes | Workspaces | Preferred directions |
| --- | ---: | ---: | ---: | ---: |
| Adaptive | 5,476 | 24 | 23 | 17 |
| Minimal | 3,627 | 24 | 0 | 0 |
| Raw BM25 | 15,930 | — | — | — |

The two SelMem profiles produced different memory JSON on 24 briefs. Their source sets differed on 21. Both factual controls gave identical SelMem blocks and no creative direction. Raw BM25 retrieves attributed events directly from the input stream.

Of 17 preferred directions, nine reused an incubated pair and two retained the exact incubated operation. Seven were analogies, three recombinations, three constraint transfers, two perspective shifts and two abstractions. These counts describe the memory block. No writer has been evaluated on these blocks.

Seven Adaptive readouts filled all 32 direct slots. Relative to Minimal, these added 12 sources across seven briefs, or 1.71 per brief. V2 examines these same briefs separately. The [paired reference](profiles-v2/reference.jsonl) retains V1 counts and operation labels. [V2 protocol](PROFILES-V2.md) documents the larger limits, raw BM25 check and measurements.

## Prepare

The V1 launcher uses the engine in the current checkout. Running it after the routing changes tests the old limits with the updated engine. Use the saved reference for historical comparisons. To prepare the latest study, use [run-profiles-v2.sh](run-profiles-v2.sh).

Run from the repository root on Linux with Bash, Cargo, SQLite development files, flock, jq, sha256sum, tar and the existing Van Gogh lab dependencies cached.

```bash
bash experiments/vangogh-realistic/run-profiles.sh
```

The default input root is `experiments/vangogh-realistic/results/lifetime-001`. For another location or a new output directory, set both paths explicitly.

```bash
LIFETIME_ROOT=/path/to/lifetime-001 \
PROFILES_RUN=/tmp/selmem-profiles-001-repeat \
bash experiments/vangogh-realistic/run-profiles.sh
```

Close the original writer first. Keep `replay/memory.sqlite`, `replay/summary.json`, `replay/identity.json` and `corpus/stream-mixed.jsonl` together under that root. The launcher's checks reject a different database, pending SQLite sidecars, an unmatched stream or an existing output directory. Recover missing files from the original run. No source download, history construction, new night or model call occurs.

## Protocol

* Use the same [30 briefs](creative-64k/briefs.txt) as Creative Focus, unchanged. They are repeated benchmark tasks. The experiment keeps the automatic English intent classifier. The original V1 engine routed 24 briefs to Creative and six to Decision. Retain all 30 in the primary comparison. Report the two groups separately as a diagnostic.
* The original file is copied and verified by SHA-256. Only the copy is opened by SQLite. The replay clock stays at the end of period 903. The expected snapshot has 8,966 traces and 11,151 input events. No working conversation, external narrator or self-reward is used.
* Before reading any brief, initialize missing personal surprise tables from eligible surviving traces. Run 100 bounded incubation cycles once in RAM. These cycles can produce hypotheses without replaying experience, rewriting episodes, advancing time or running sleep. Record this cost separately. This approximates a warmed Adaptive book. Lost experiences and historical preferences cannot be reconstructed this way.
* Both profiles use the engine's read-only mouth, with the same 512 candidates per lane, up to 32 episodes, 160 words per episode and 8,500 memory words. The token limit applies to the complete serialized memory JSON, including metadata and any creative workspace. Compare the same engine state by switching profiles between probes. Check the clock and creative counters after every read. No changes are checkpointed.
* All three conditions have a **16,000 cl100k_base token ceiling** for memory. Actual lengths are reported. Do not pad shorter returns. Request instructions, the brief and provider overhead are outside this ceiling. Future actor messages share the same instructions and formatting, with only the memory block changed. They omit profile names. This is a comparison of delivered memory, independent of Claire's live conversation and provider-specific system prompts.

| Condition | Information available |
| --- | --- |
| Adaptive | Current runtime policy, including contextual selection and optional reactivation, projection and preferred direction. No intent is forced. |
| Minimal | Standard readout, including the original structured creative pair if selected. Automatic creative dynamics and access to incubated ideas are off. |
| raw_bm25 | Existing Lifetime BM25 over the verified input stream, with sender and recipient labels. It can retrieve events that SelMem discarded. It never searches the sealed archive. |

The three retrieval orders rotate across briefs. Two extra factual probes on Theo's arrangements and attributed ideas check the profiles for identical factual context and absence of creative directions. These checks cover six blocks outside the main 90. They do not measure factual accuracy. Different factual delivery stops preparation.

## Inspect the result

The default output is `/tmp/selmem-profiles-001`. A successful run contains `metrics/complete.json` and `profiles-metrics.tar.gz`. Only the archive is intended for sharing. It contains aggregate counters, per-brief metrics, timings and hashes. The hashes can link identical items across runs. Keep the private directory local. It contains text from the corpus, trace identifiers and frozen messages.

```bash
cd /tmp/selmem-profiles-001
jq '{arms, changed_vs_minimal, incubation}' metrics/profiles.json
jq '.pairs[] | select(.same_context)' metrics/profiles.json
jq '.rows[] | select(.arm=="adaptive" and .route!="Creative") | .brief' metrics/profiles.json
```

Read `metrics/metrics.csv` for the main 90 blocks. In `metrics/profiles.json`, compare actual lengths, empty retrievals, episode order, context equality, and the Jaccard overlap of episode and workspace source IDs between profiles. The overlap is null if both sets are empty. BM25 documents and SelMem trace IDs have different units. Per-arm timings include retrieval and rendering, with setup costs reported separately. An activated workspace can lack a selected operation. Incubated pairs and retained operations are counted separately.

Before paying for generation, check for empty arms, missing creative activations, near-identical profiles, and large length differences. An identical request has no profile-specific signal for the actor. Different contexts alone do not demonstrate creativity.

## Later evaluation

The offline run freezes a provider-neutral plan in `private/plan.json`. Its 270 entries represent 30 briefs × 3 arms × 3 independent repetitions. Each references a message array in `private/<messages_sha256>.json`. A repeated hash reuses prompt bytes only. Each planned trial remains distinct. No client executes this plan during preparation.

For a subsequent experiment, select one model and decoding configuration in advance. Use fresh conversations, keep the same response limit and randomize the anonymized answer order independently for judging. Rate constraint satisfaction, originality and feasibility separately. Record recognizable use of personal experience as a separate outcome. Compare paired brief means across the three repetitions, with uncertainty resampled over briefs. Include ties and failures. The statistical unit is the brief, giving 30 paired units.
