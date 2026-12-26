# Creative Depth · Grok at 16,000 tokens

This is a paired continuation of [Creative Depth](../creative-depth/README.md).
It reuses the rendered texts for all 30 briefs, including Q19. No memory
lookup, replay, sleep, reordering within a block or re-tokenization takes
place. The model receives exactly the saved notes as a JSON string.

| Condition | Selection | Note tokens per round |
| --- | --- | ---: |
| recursive_rich | Original enriched prefix | 473,935 |
| recursive_depth | Reserved token shares and parent paths | 475,646 |
| recursive_depth_soft | Reservations plus soft inhibition | 475,763 |

The third condition keeps indirect narratives even when their parent is
absent. It has no conditional gate or replacement by abstract analogies.
The 16,000 limit covers notes only, as measured offline with cl100k_base.
The planned three rounds contain 4,276,032 note tokens, before instructions,
briefs and answers. Provider accounting can differ.

## Freeze locally

Use Bash 4+, jq 1.6+, GNU coreutils, awk, cmp, flock and tar on Linux.
The paid step also requires curl 7.76+ and a local xAI key. From the
repository root, run

```bash
bash experiments/vangogh-realistic/run-creative-depth-grok.sh prepare
```

By default, the source is
`experiments/vangogh-realistic/results/creative-depth-001`. Set `DEPTH_RUN`
to its actual path if moved. The original `private/<sha256>.txt` files
must be available at preparation. The metrics archive contains only their
hashes. The 90 rows in [contexts.tsv](contexts.tsv) list brief number,
arm, local note count and SHA-256, extracted from the measured run with

```bash
jq -er -f experiments/vangogh-realistic/creative-depth-grok/select.jq depth.json
```

When present, the local `metrics/depth.json` must reproduce the manifest.
The launcher verifies both the raw bytes and the notes decoded from the
actual request. Missing or changed inputs stop preparation. It then
freezes 90 requests, 270 random anonymous IDs and three independent
permutations, each visiting all 90 cells exactly once. Subsequent invocations
reuse the frozen requests. Keep the output directory private and separate
from the source. It defaults to
`experiments/vangogh-realistic/results/creative-depth-grok-001`. Use the same
`DEPTH_GROK_RUN` override on every invocation if changing this location.

## Acquire and resume

Only the explicit `run` command sends private notes and briefs to xAI.
The settings match Creative 30, with Grok 4.3, temperature 0.7, reasoning
effort none, up to 640 completion tokens and a 180-word instruction.
Each request is independent and carries no condition, draw or study ID.

```bash
runner=experiments/vangogh-realistic/run-creative-depth-grok.sh
bash "$runner" status
# Optional first round, up to 90 paid attempts
MAX_HTTP_CALLS=90 bash "$runner" run
# Continue the same run to a cumulative limit of 270
MAX_HTTP_CALLS=270 bash "$runner" run
```

Supply `XAI_API_KEY` or `GROK_API_KEY` locally or use the hidden prompt.
The default cap is 270 attempts, including failures. It does not impose
a spending limit. There are no automatic retries or judge calls. Each
attempt reserves one marker before curl starts. A failure stops the
launcher. Examine the affected attempt privately, then run `status`.
It recovers complete HTTP 200 answers and shows the minimum cumulative
limit needed to finish. A timeout may already have incurred a charge.
Only after reviewing any failed attempts, explicitly raise the cap if
needed. Never delete the markers, binding or saved answers to resume.

## Blind review and scoring

The completed run writes `grok-blind-270.tar.gz` with ten JSON parts.
Each part holds three briefs and nine answers per brief. `export` rebuilds
this archive offline. Review for sensitive content before sharing.
Keep `frozen/key-270.json`, requests, logs, raw responses and context files
private. Use the same [rubric and rating fields](../creative-30/README.md#blind-review)
as Creative 30. Collect 270 ratings before unblinding and retain all complete
responses, including repetitions, refusals and weak answers.

The primary contrast is recursive_depth minus recursive_rich on the
equally weighted mean of originality, specificity, feasibility and
compliance. The secondary contrast is recursive_depth_soft minus
recursive_depth. Report originality separately. The direct comparison of
soft inhibition plus reservations to the prefix is exploratory. Aggregate
three generations within each cell before comparing the 30 paired briefs.
Report wins, ties, losses, mean differences and the two-sided exact sign
test excluding ties. Reserve the 0.05 threshold for the primary quality
contrast. Additional tests are descriptive. This design studies complete
policies, including ordering and changes in selection. It cannot isolate
ordering alone or compare to RAG.

```bash
vg=experiments/vangogh-realistic
out=${DEPTH_GROK_RUN:-"$vg/results/creative-depth-grok-001"}
sha256sum ratings.json > ratings.sha256
cargo test --release --offline --locked --manifest-path "$vg/Cargo.toml" --bin creative-30-score
cargo run --release --offline --locked --manifest-path "$vg/Cargo.toml" \
  --bin creative-30-score -- "$out/frozen/key-270.json" ratings.json > "$out/analysis.json"
```

The scorer checks all IDs, cells, briefs, context hashes, token counts
and ratings. The 630-answer Creative 30 design remains supported.
