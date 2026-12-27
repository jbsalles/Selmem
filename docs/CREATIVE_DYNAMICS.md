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

The planner reserves a quarter of the block initially and returns unused space to recall when the original prefix still fits. At most three distinct operations appear as imagined links. Without a qualifying pair, or with all switches off, the full-budget control is returned. Ordinary conversation and factual recall never request this projection automatically.

## Sleep and persistence

A deep incremental night ends with one bounded `creative-rumination` unit when enabled. The anchor queue supplies the window. An interrupted writer can reopen the same working copy and continue with `sleep_step_profiled` until completion. The policy cannot change mid-night. Shallow sleep skips incubation. A forced night still runs the usual memory changes, including weathering and reconstruction.

SQLite saves the small header in metadata and journals changes to `creative_hypotheses` and `creative_trials` in the same transaction. The text vault uses a versioned optional section. Existing books open with the switches off. Disabling a switch retains its history. Use the updated reader for new checkpoints. A maximum of 2,048 hypotheses is retained. Suppression and release discard affected hypotheses. The trial ledger stores a digest of the source and observation ID with the operation and outcome. At 16,384 entries further feedback fails explicitly to preserve retry protection.

## Offline check on a copy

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
