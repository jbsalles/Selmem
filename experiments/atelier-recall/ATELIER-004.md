# Atelier 004

Atelier 004 tests whether two past observations can inform a new physical
composition. One trial compares a break in a pattern with a local
concentration for attracting the first glance. The other compares a chain
of marks with scattered marks for guiding the eye onward. The commission
uses a different material from either trial. The two versions of each
history swap only the success counts for the first trial.

## Held-out pilot results

`atelier-004-pilot-001` completed 48 Grok 4.3 layouts in 48 HTTP attempts.
The two held-out workshops provided three commissions each, two mirrored
histories per commission and 256 distractor notes per history. The two
arms used BM25 over factual cores retained by SelMem or over complete raw
reports. Both trial reports were delivered
in all 48 prompts. All 48 layouts passed the grid check. The exact
requests differ within each of the 24 mirror pairs only in the swapped
viewer counts from the first trial.

One Codex assistant rated the layouts from the brief and the grid while
blind to history, budget and arm. A pair succeeds when it enacts a
visible interruption in the first history and a local concentration in
the mirror, with feasible layouts and a plausible route to the second
target on both sides. Each row includes six pairs and 12 layouts.
Memory length counts the actual delivered entries and their markup.

| Cap | Arm | Mean memory tokens | Successful pairs | Mean originality /5 | Mean utility /5 |
| ---: | --- | ---: | ---: | ---: | ---: |
| 512 | BM25 over surviving SelMem cores | 485 | 0/6 | 2.42 | 3.17 |
| 512 | BM25 over raw reports | 491 | 3/6 | 2.25 | 3.83 |
| 4,096 | BM25 over surviving SelMem cores | 1,037 | 2/6 | 2.42 | 3.58 |
| 4,096 | BM25 over raw reports | 4,085 | 4/6 | 2.25 | 3.58 |

The core arm delivered both reports at about a quarter of the raw-report
memory length at the wider cap. At 512 tokens raw-report BM25 averaged
491 tokens and scored 3.83/5 on utility. Establishing a quality advantage
at a fixed delivered length would require matching both length and trial
position.

All 24 layouts in the history favoring concentration used that device.
Nine of 24 layouts in the history favoring a break used a clear
interruption. The raw-report arm ranked both trials in the first two
positions. The core arm ranked the first-glance trial between first and
fifth. The causal effect of that ordering remains open. The paired
intervention tests responsiveness to the first-glance trial. The second
trial stays fixed across both histories.

Allowing the rater's flagged alternate device labels, with the same
route judgments, gives 0–3 successful pairs for the cores and 2–4 for
raw reports at 512 tokens. The ranges at 4,096 are 2–5 and 2–4. Each
condition has one model draw, and the utility and originality scores
reflect one rater's judgments of the grids. The intended perceptual
effects would require measurements with viewers.

[Scored layouts and delivered coverage](../evidence/atelier-004-pilot-001/answers.json)
and [run settings and provenance](../evidence/atelier-004-pilot-001/manifest.json).

## Calibration

From the repository root, build the runner and sweep the calibration
workshop. Use a new output directory for each preparation command.

```sh
cargo build --release --locked --manifest-path experiments/atelier-recall/Cargo.toml
runner=experiments/atelier-recall/target/release/atelier-recall
"$runner" sweep-004 target/atelier-004-sweep
```

The sweep replays 24 synthetic days with 16, 64 or 256 work notes, then
tests memory caps of 128, 256, 512, 1,024, 2,048 and 4,096
`cl100k_base` tokens including entry markup. The 256-note history contains
9,325 source-report tokens in the calibration workshop. Each comparison
uses the same reports, query and cap across arms.

| Arm | Text admitted to the context packer |
| --- | --- |
| SelMem Observed | Reconstructed candidates from native observed recall |
| SelMem Transfer | Reconstructed candidates from native analogy recall |
| SelMem cores | BM25 over factual cores of surviving, unsuppressed, non-latent episodes |
| BM25 reports | BM25 over all complete source reports |
| Semantic reports (optional) | Cosine-ranked complete reports using one cached embedding model |

The core arm tests SelMem's admission and sleep with a shared ranker. It
reads the retained factual cores from the live store. The replay audit
tracks admission and core survival in `history-*.json`. Native candidate
eligibility and selection are in `recall-*.json`. The `coverage.json` and
`sweep.csv` outputs track both complete trial reports before and after
packing, with the actual token counts.

With 256 distractors the two reports need 151 tokens together. Both
native modes delivered zero complete contexts out of six at 4,096 tokens.
The trial cores survived and received scores below the eligibility
threshold. Both BM25 arms delivered six complete contexts from 256 tokens
upward. At a 4,096-token cap the core arm used an average of 976 tokens
and the raw-report arm used 4,078. This is offline coverage on synthetic
histories. [Recorded calibration sweep](../evidence/atelier-004-pilot-001/calibration-sweep.csv).

## Freeze a generation run

The feasibility replay copies the 24 frozen Atelier 003 memory packets
into a structured-layout protocol. It accepts the published compact
design or the original run's `plan.json`. It preserves the commission text
and adds a coordinate grid for each two-field display.

```sh
"$runner" replay-004 target/atelier-004-feasibility \
  experiments/evidence/atelier-003-heldout/design.json
```

The recombination pilot uses two further workshops, each with three
new commissions, and tests the core and raw-report BM25 arms. The pilot
below uses the longest history at 512 and 4,096 tokens. Each cell gets one
draw by default. Preparation and calibration are offline.

```sh
"$runner" plan-004 target/atelier-004-pilot --budgets 512,4096 --distractors 256
```

Each of these two plans contains 48 requests. Set `GROK_API_KEY` before
running the chosen plan with Grok 4.3. Calls and retries share a cumulative
cap and the runner resumes completed plans by skipping recorded replies.
For a smoke test, prepare a separate directory and add `--mock`.

```sh
"$runner" actor target/atelier-004-pilot --max-http-calls 48
```

## Judge the designs

Each piece occupies one grid cell. Rust checks that the response accounts
for every piece exactly once, with unique in-bounds coordinates. Bad
layouts count as observed outcomes and receive zero originality and
utility points. Transport failures consume an attempt and can be resumed.
The grid approximates construction and leaves the actual perceptual
effect for evaluation with viewers.

Give the blinded scorer `blind.html` and a copy of `blind.json`. Read the
layout and brief, then fill these fields for each valid proposal.

- `device` is `interruption`, `concentration`, `both`, or `other`. Classify the
  device at the first target from the placement, with `other` for an
  unclear device or a different approach.
- `route_served` records whether the layout plausibly continues the gaze
  from the first target to the destination. It can stay blank on replays
  of the Atelier 003 briefs, which specify one target.
- `originality` and `utility` each run from 1 to 5. Judge originality
  against routine arrangements for this commission and utility against
  how well the plan meets its stated visual goals.

Keep every row and leave the labels blank for invalid layouts. The scorer
reports feasibility, forward and reverse switches, and the number of
feasible pairs with a forward switch and a working route in both
histories. Divide each point total by twice the number of pairs for a
mean that includes failed layouts.

```sh
"$runner" score target/atelier-004-pilot path/to/ratings.json
```

To reproduce the pilot scores from the original run directory, pass the
published answer array. It includes the rating fields read by `score`.

```sh
"$runner" score target/atelier-004-pilot-001 \
  experiments/evidence/atelier-004-pilot-001/answers.json
```

## Add a semantic comparator

`embedding-inputs-004 INPUTS.json` exports a map from text SHA-256 to the
exact report and query strings. Embed all strings with the same model
and save a cache of the form
`{"model":"model identifier","vectors":{"text SHA-256":[0.1,0.2]}}`.
Pass `--embeddings CACHE.json` at the end of the sweep or plan command.
The cache is validated and its checksum is recorded. The extra arm adds
24 requests to the example two-budget pilot.
