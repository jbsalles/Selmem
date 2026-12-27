# Creative dynamics

The working hypothesis is that a person's prior experience changes which combinations feel surprising, and experience with the results changes which operations they try next. The four switches in `CreativeDynamics` default to false. The feature is experimental. The [540-response Creative Focus study](../experiments/vangogh-realistic/creative-focus/RESULTS.md) predates these switches.

## Host contract

```rust
use selmem::{CreativeDynamics, CreativeRequest, SelectiveMemory};

fn propose(book: &mut SelectiveMemory, brief: &str, count: impl Fn(&str) -> usize)
    -> Result<selmem::CreativePlan, String>
{
    book.set_creative_dynamics(CreativeDynamics::all())?;
    // For a pre-existing store, seed once before accepting new experiences.
    if book.creative_stats().observations == 0 && !book.store.traces.is_empty() {
        book.seed_creative_expectations()?;
    }
    let request = CreativeRequest {
        select_intent: true,
        budget: 16_000,
        ..Default::default()
    };
    Ok(book.plan_creative(brief, request, count))
}
```

Pass a counter for the actor's tokenizer. The budget covers the delivered memory block including suggestions. The host budgets the rest of the prompt. The example uses the default recursive enriched projection. The lab below also enables all Creative Focus switches and transforms.

Send `plan.output.context.text` to the actor. Keep `plan.intent` locally for attribution. It refers to the first delivered suggestion only when `select_intent` was requested. Its two note numbers are one-based. The hypothesis exposes the trace IDs, operation, ordered facets, discounted surprise, coherence, personal resonance and potential. An intent is an optional creative direction. A host should discard it if the actor chose something else.

A host that actually executed the selected operation can submit an outcome with `record_creative_result(&intent, input, context, effect, choice, excerpt)`. Use a sourced `EncodeInput::observed` with a stable trial ID, an exact excerpt, the action and observed result, and a real alternative with benefit and cost labels. `choice.accepted` reports whether the outcome justified the trade-off. The host is responsible for matching the executed operation to the intent. SelMem rechecks current support and applies the ordinary action admission checks. Only one admitted observation gives credit. The [integration test](../tests/creative_dynamics.rs) exercises both signs of feedback and a retry across a restart. Save or checkpoint the book after recording a result.

## What changes over time

| Switch | Behavior |
| --- | --- |
| `curiosity` | Explore adjacent and more distant ranks, reward differences between cue sets and reduce exploration as fatigue grows. Repeated applications of a cached idea reduce its score. |
| `subjective_surprise` | Count joint occurrences of the nine Creative Focus cues in admitted lived episodes. Measure how unexpected the second cue is given the first in this book. |
| `reinforcement` | Learn a separate reward for each of ten operations from explicit action outcomes. Planning, actor text, sleep and repeated trial IDs cannot give credit. |
| `autonomous_rumination` | On a deep night, consider a rotating window of up to 128 trace IDs after anchor updates. Retain up to eight disjoint candidate pairs. At recall, recheck both notes, the operation and the ordered cue pair before giving an incubated idea a bonus. |

The cues are change, limit, exchange, absence, evidence, rhythm, duty, feeling and form. They come from an inspectable bilingual vocabulary and trace attributes. A cue pair describes co-occurrence inside episodes. It does not estimate the probability of one event following another. Given source cue x, target y and N usable observations, the score is

```text
prior = (1 + count(y)) / (N + 2)
p = (count(x,y) + 4 * prior) / (count(x) + 4)
surprise = min(8, -log2(p)) * count(x) / (count(x) + 4)
```

An unseen source cue earns zero. The initial scan of an existing book uses eligible retained traces in batches of 256. It cannot recover forgotten history or the state before reconstruction. Aggregate counts persist after a trace disappears. No episode text enters the expectation table.

During planning, one anchor must match a functional cue in the brief. The other source must supply a distinct cue. A shared facet, shared stake or observed action relationship provides a common basis. Two notes with the same root, observation or archive cannot form a pair. This stage uses eligible active episodes and excludes verbatim, normative, suppressed and retired records. It never searches the sealed archive. Up to 32 anchors and 16 partners per anchor bound the pair search. The ordinary retrieval and projection costs are separate.

Ranking combines coherence, resonance, potential, surprise and task relevance. The operation prior updates as `r += 0.2 * (outcome - r)` with outcomes +1 or −1. Its rank multiplier is `1 + 0.6 * attempts / (attempts + 4) * r`. These constants are experimental. The score is a ranking heuristic. It has no calibrated interpretation as a creativity rating.

The planner reserves a quarter of the block initially and returns unused space to recall when the original prefix still fits. At most three distinct operations appear as imagined links. Without a qualifying pair the planner returns the full-budget projection of its current pool. Reactivation may already have changed that pool. With all switches off the ordinary control is returned. Ordinary conversation and factual recall never request this projection automatically.

## Sleep and persistence

A deep incremental night ends with one bounded `creative-rumination` unit when enabled. The anchor queue supplies the window. An interrupted writer can reopen the same working copy and continue with `sleep_step_profiled` until completion. The policy cannot change mid-night. Shallow sleep skips incubation. A forced night still runs the usual memory changes, including weathering and reconstruction.

SQLite saves the small header in metadata and journals changes to `creative_hypotheses` and `creative_trials` in the same transaction. The text vault uses a versioned optional section. Books without creative state open with the switches off. Version 1 creative books retain their policy and historical counts. Disabling a switch retains its history. Use the updated reader for new checkpoints. A maximum of 8,192 hypotheses is retained. Suppression and release discard affected hypotheses. The trial ledger stores a digest of the source and observation ID with the operation and outcome. At 16,384 entries further feedback fails explicitly to preserve retry protection.

## Original three-arm check on a copy

Close the source writer. Run from the repository root with the Van Gogh lab dependencies cached. Use a fresh destination directory. The last argument is the number of additional forced deep nights, including zero. The launcher checks the SQLite signature and refuses sidecars. Keep the entire working directory private.

```bash
cargo run --offline --locked --release \
  --manifest-path experiments/vangogh-realistic/Cargo.toml \
  --bin creative-dynamics -- \
  experiments/vangogh-realistic/results/lifetime-001/replay/memory.sqlite \
  /tmp/selmem-creative-dynamics-001 1
```

Replace the input path with `--demo` for a four-episode smoke test. The lab opens only the copy using the standard local hash embedder and rule narrator. A different embedding space may trigger reindexing on the copy. The launcher accepts other SelMem snapshots and does not certify their provenance. It runs no ingestion replay on an existing book, no external model and no simulated action outcomes.

All 30 existing briefs use the same post-night state, a ceiling of 16,000 cl100k_base tokens and three projections. `focus` is Creative Focus H alone. `awake` adds the creative planner with the incubation cache disabled. `full` also enables access to that cache. All three share ordinary sleep effects. The comparison isolates access to incubated ideas at recall. Reinforcement remains neutral on a book with no recorded trials.

Inspect `metrics.csv` for delivered notes, pairs examined, links, selected operation, incubation hit, surprise, size and timing. Timings include warm-cache effects. The console reports seeding, incremental incubation and total night time separately. The source copy in `work.sqlite` contains private memory. Coverage and reuse measure mechanism activation. Judging creative quality still requires blinded outputs, and estimating sleep overhead requires matched runs with incubation enabled and disabled.

## Six-arm incubation comparison

Use the closed **working copy from the original three-arm run** to retain its exact episodes, early hypotheses and previous night. The last argument now counts incubation cycles because of `--compare`. The output directory must be new.

```bash
cargo run --release --offline --locked \
  --manifest-path experiments/vangogh-realistic/Cargo.toml \
  --bin creative-dynamics -- --compare \
  /tmp/selmem-creative-dynamics-001/work.sqlite \
  /tmp/selmem-creative-dynamics-002 100
```

For a smoke test replace the source path with `--demo`. For a negative control keep the original input, choose another fresh destination and pass 0 cycles. With a fixed clock and deterministic retrieval, B and C should then match. Avoid using the output as the next input unless the intention is to accumulate cycles. No external model, action feedback, ingestion replay or full sleep runs on a supplied book.

| Arm | State and intervention | Primary comparison |
| --- | --- | --- |
| A | Full Creative Focus projection | Original control |
| B | Original planner with the input cache | A to B measures the original planner |
| C | Same planner after independent incubation | B to C measures the larger cache |
| D | One endpoint can retrieve the other in either direction | C to D measures reactivation |
| E | Compatible operations compete on each pair | D to E measures operation selection |
| F | Surprise combines available levels | E to F measures additional personal statistics |

The lab renders A and B before updating the copy. Then it seeds any missing feature tables, runs the requested cycles and checkpoints. C through F share that resulting state. Every brief gets the same 16,000 cl100k_base memory budget. A and B share one frozen pool per brief. C uses the standard pool. D, E and F share a reactivated pool. No brief updates learned preferences or changes the cache. Use the fixed Lifetime clock for matched comparisons on long runs. The lab accepts other snapshots without certifying provenance.

### Engine API and bounds

`CreativeDynamics` still controls learning and sleep. `plan_creative` keeps the original readout. To enable the new path for an existing book with creative dynamics enabled, call `seed_creative_levels()` once, then `incubate_creative(100)` and checkpoint the copy. For a book without functional counts, call `seed_creative_expectations()` first. Use `plan_creative_with(query, request, CreativeStrategy::all(), count)` for the F readout. The independent switches are `reactivate`, `compete` and `multilevel`. The lab uses `plan_creative_series` to share reconstruction across readouts. New creative checkpoints use version 2. Keep the original file for older readers.

* **Incubation.** Trace IDs are ordered by a stable digest once per call. Each cycle advances a rotating window by 997 positions and visits at most 1,024 IDs. Up to 512 anchors each test 16 partners. At most 64 disjoint, previously unseen pairs enter the cache per cycle. The cache holds 8,192 records. An unsupported idea expires after 128 cycles. Each successful host-confirmed use extends its lifetime by 32 cycles, up to 384 in total. Eviction at capacity favors successful and recent pairs. Incubation changes the hypothesis cache and cycle counter only. Normal deep sleep retains its cheaper schedule.
* **Reactivation.** An eligible direct seed among the first 64 must match a task cue. Either endpoint can nominate the other before reconstruction. Current eligibility, evidence independence, the original relation and cues, and the structural score gate are checked again. At most one partner per seed and twelve per query enter the direct list. A partner can be new or promoted from a later position. Each then participates in ordinary recursive retrieval. No episode is created and neither endpoint can bypass suppression.
* **Competition.** Enumerate supported alternatives on a pair. Evaluate the structural fit, task cue, potential, personal resonance, surprise and prior executed outcomes. Repeated trials damp the operation score. A shared pair bonus allows a new operation to beat the one originally incubated. The old operation receives credit only when actually used. This is a readout intervention. All four post-incubation arms use the same hypotheses.
* **Surprise.** For each source cue, estimate frequencies of target features within lived episodes using the same smoothing and confidence discount as the functional table. The other four levels describe affect (valence, arousal and disgust), experience (schema and context), identity (stake, loss, congruence and appraisal) and behavior (observed actions and outcomes). Schema, context and action labels use fixed hash buckets, so collisions are possible. Average observed features within each level, then average the available levels. Missing evidence is omitted. The resulting discounted score is a heuristic, not a joint information measure. A legacy upgrade approximates the four new histories from eligible survivors. It preserves original functional counts.

### How to read the output

`summary.txt` reports activation and context changes. `metrics.csv` contains 180 rows, keyed by brief and arm. Compare these fields before judging sample outputs.

* `triggered` counts matching hypotheses. It equals `gated + redundant + outscored + admitted`. `new_roots` and `promoted` split admissions by whether the target was already in the direct list. `reverse` counts admissions from the second endpoint. `delivered` counts admitted partners that survived packing.
* `added_vs_previous` and `removed_vs_previous` compare final sets of trace IDs. A promotion can change the order while adding no notes. Check `order_sha256` for order changes and `context_sha256` for exact text changes.
* `incubated_pair` identifies a winning direction built from a recognized cached pair. `incubated` also requires the stored operation. `incubated_candidates` counts pair winners that retained that operation before packing. `incubated_links` counts delivered suggestions retaining it. `intent_sources_sha256` compares the ordered sources of the winning direction.
* The five component columns report the selected intent only. An empty field means unavailable or disabled. A change in the internal score can leave the actor text unchanged.

Keep `work.sqlite` and `private/` local. The latter holds complete memory blocks by digest for later generation. The CSV and summary omit episode text but include linkable hashes and aggregate measurements. Report coverage separately from creative quality. Estimating the latter requires blinded judgments of generated responses.
