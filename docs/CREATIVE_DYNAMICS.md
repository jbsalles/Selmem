# Creative dynamics

The working hypothesis is that a person's prior experience changes which combinations feel surprising, and experience with the results changes which operations they try next. The manual `CreativeDynamics::default()` mask is empty. New agents use Adaptive. The feature is experimental. The [540-response Creative Focus study](../experiments/vangogh-realistic/creative-focus/RESULTS.md) predates these switches.

## Automatic memory profiles

A new `SelectiveMemory` starts in **Adaptive**, including a new SQLite book and a fresh Claire session. Voice, temperament, the clock and the optional co-recall graph retain their own controls. An empty agent has no pairs to imagine. Learning starts at admission. Asking a question or generating a reply earns no credit.

| Profile | Runtime behavior |
| --- | --- |
| Adaptive | Allow all 23 switches. The request, admissible sources, remaining space and sleep stage decide which operations run. |
| Minimal | Use the standard recall and sleep paths, including the original structured creative pair when enabled. Pause automatic projections, creative learning and incubation. |
| Experimental | Start from the current switches. Use `set_experimental_mechanisms` for a reproducible mask or change individual switches in Claire. |

```rust
use selmem::{EntityProfile, MemoryMechanisms, MemoryProfile, SelectiveMemory};

let mut book = SelectiveMemory::new(EntityProfile::new("Claire"));
assert_eq!(book.memory_profile(), MemoryProfile::Adaptive);
let mut controls = MemoryMechanisms::all();
controls.reactivate = false;
book.set_experimental_mechanisms(controls).unwrap();
book.set_memory_profile(MemoryProfile::Minimal).unwrap();
book.set_memory_profile(MemoryProfile::Adaptive).unwrap();
```

Profile changes preserve counts, trials, memories and cached ideas. Finish a draft or incremental night first. Save the book or checkpoint a paged writer after changing settings. Reset clears experience and keeps the selected profile. The low-level `set_creative_dynamics` API selects Experimental with its original four manual switches and no automatic projection or extra incubation cycle.

### Choosing the right control

| Question | Compare | What stays shared |
| --- | --- | --- |
| Does the runtime profile change delivery? | Adaptive and Minimal through `open_mouth_readonly` | Intent rules, history, clock and configured limits |
| Does one mechanism matter? | Two Experimental masks differing in one switch | All other switches and the same frozen inputs |
| Does indexed discovery alter ranking? | Exhaustive and indexed discovery | Memory profile and final delivery limits |
| Does access to the original stream matter? | SelMem and raw BM25 | Brief and token ceiling. The source material available to each method differs. |

Source exchanges, wide expansion and the request-dependent operation bonus are specific to Adaptive. Enabling all 23 Experimental switches does not reproduce those policy choices. To compare the automatic profile with standard recall, use the [profile experiment](../experiments/vangogh-realistic/PROFILES-V2.md). For individual switch tests, keep both arms in Experimental.

### From the request to the reply

* `open_mouth` and the read-only preview infer intent with English and French cues. Use `open_mouth_with_intent` for explicit routing. Low-level `remember_with` and laboratory planners keep their explicit contracts.
* Factual, mixed factual/creative and normative requests keep their evidence paths. Mixed requests can still use their existing separate analogy. Small talk does not start a search for ideas. A recognized choice request may attach two relevant notes within 160 words and one structural hop. It never selects an imagined operation.
* A creative request can bias eligible candidates by task and personal relevance before selection. The supplementary pass reuses the turn's ranking. It can expand lexical cues locally, follow up to three structural hops, pool converging signals and reactivate a supported idea. A relevance gate, motif inhibition and depth quotas precede the focused reconstruction, abstraction, recombination and operation comparison. Weak anchors or insufficient space can yield no addition.
* The optional `memory.creative_workspace` is marked `hypotheses_only`. It carries source IDs and text. Component cuts, legacy or neutral delivery, and disabling creative pairs turn it off. This projection runs locally. The existing creative pair reviewer may still use the configured narrator.
* A delivered preferred direction is available as `MouthDraft.creative_intent`. Only the host can report a real outcome. Claire learns cues from admitted human turns at sleep. Their World wording stays fixed. The assistant's answer never supplies a training outcome.

### Adaptive creative readout

English and French rules combine the requested action with an artifact or a constrained teaching goal. The same router runs for Minimal. Choice and factual cues have precedence. A host that knows the task can still supply an explicit intent.

With the full structured Experience packet and reconstruction enabled, a pure creative turn in Adaptive also uses [functional source selection](../src/recall/retrieve/functional.rs). Minimal, Experimental, mixed requests, decisions and factual recall retain their existing selection rules. This change affects comparisons with earlier Adaptive runs even on the same book.

1. A near-copy of the request cannot seed a creative workspace. The check compares sets of at least five query tokens, requiring 80% query coverage and two-thirds source coverage. Direct transfer keeps protected effect witnesses. The original observation remains available for factual questions.
2. The [associative potential](../src/recall/retrieve/potential.rs) of a source depends on this book's accessible observation history. The automatic path uses no predefined list of actions for this adjustment. It leaves the separate nine-facet incubation planner intact.
3. Before allocating episode slots, repeated observations share one place. A first sentence of at least twelve words can identify a repeated observation despite trailing details. Explicit effect witnesses and their boundaries retain priority. Among the first 256 eligible anchored candidates, up to 32 distinct observations enter the joint search. The geometric mean of transfer scores receives a 25% bonus per additional query term covered by the companion, capped at two terms. That relevance must reach half the leading eligible score. The geometric mean of the two personal strengths then weights competition among qualifying pairs.
4. An explicit association requires distinct cues and distinct details. When the reviewed pair leads the workspace, the second note can suggest a tentative link between the two learned associations. A dynamic operation can receive preferred status alongside it only for the same sources. A read-only preview never trains the graph, beliefs, trial ledger or preferences.

#### Personal associations

The query selects which co-occurrence counts to inspect. Only retained, accessible, in-scope observations from the ranking pool contribute. Each observation ID counts once even when split into fragments. A missing ID falls back to the archive identifier or trace identifier. No sealed text is accessed. At most 32 normalized query terms and 64 terms per source are used. With indexed recall, the available population is the candidate pool. The calculation is read-only and needs no migration or separate learned dictionary.

For a query cue and a detail outside the query, hold out the candidate's entire observation. Let `N` count remaining observations, `C` those with the cue, `D` those with the detail, and `J` those with both. The strength of that link is

```text
max(0, (J - C * D / N) / (D + 2)) * sqrt(1 - J / C)
```

Missing support gives zero. The first factor discounts common background terms and small samples. The second requires the cue to occur in other contexts too. A repeated phrase that accounts for every use of its cue gains nothing. A revised interpretation can supply a cue only with independent support and a confidence discount.

The strongest association combines with the strongest decayed co-recall edge, when enabled, as `1 - (1 - association) * (1 - edge)`. Only recorded trials on retained hypotheses with both endpoints still available contribute signed feedback, `(2 * successes - attempts) / (attempts + 2)`. Positive feedback fills a fraction of the remaining headroom. Negative feedback subtracts from the score. Untried imagined links carry no trial credit. Eligibility checks exclude suppressed, retired, latent and normative sources.

For strength `p` clipped to [0, 1] and existing access `a`, the transfer multiplier becomes `a + p * (sqrt(a) - a + 0.24 * a)`. Zero strength preserves ordinary scoring. No new topic match is created. The usual access floor and final eligibility threshold still apply. The underlying decay, fidelity and sleep rules are unchanged. Inspect `draft.dump.associative_potential` for per-source cues, independent support counts and score components. The score measures personal association. It cannot establish causal relevance or the quality of a proposed solution.

The [regression tests](../tests/functional_recall.rs) cover source delivery, profile boundaries, suppression and budget cuts. Source coverage alone cannot establish an improvement in the generated proposals. Evaluate new briefs and matched controls with independent blind ratings.

Adaptive can trade at most the last third of direct episodes for additional eligible sources, one for one. It protects the leading anchors, explicit support, interpretations, pairs, associations and dependency records. An unused reservation costs nothing. New sources and their parents pass the ordinary scope and access checks. A failed projection leaves the prior context intact.

For creative requests with more than 24 source slots and more than 3,200 words available in the configured envelope, the supplementary search can consider up to twice the source cap. The renderer starts with up to 1,024 spare words and doubles the allowance while complete notes remain. After a token overflow it tries one intermediate size and retains the last valid projection. Every trial includes the full serialized memory in the token check.

Before pair deduplication, Adaptive can give each supported operation's best candidate a deterministic bonus keyed by the normalized request and operation. The bonus is bounded by 18% and shrinks with fatigue and confidence from real feedback. A candidate below 1/1.18 of the best baseline score cannot win through this bonus. Repeated previews do not train the system. Manual planners and incubation retain their own ranking.

The [Van Gogh protocol](../experiments/vangogh-realistic/PROFILES-V2.md) prepares 90 inputs. The [540-answer study](../experiments/vangogh-realistic/profiles-v2/RESULTS.md) measures originality, relevance, compliance and recurring ideas for Grok 4.3 and GPT-6 Luna.

### Reusing an existing book

A book with no creative header opens in Minimal. V1 and V2 headers map to Experimental with the original manual policy. V3 stores the profile and all switches. Switching to Adaptive needs no replay. To initialize a previously empty history from retained eligible traces, optionally call `seed_creative_expectations()` once before new input. For an older book with historical functional counts, use `seed_creative_levels()` to fill missing levels. These are explicit scans. Loading or changing profile never runs them automatically.

A deep Adaptive night runs the ordinary 128-ID pass and, with at least two IDs, one additional cycle over at most 1,024 IDs from the rotating anchor window. Both steps share the final checkpoint. Shallow sleep skips them. Experimental can disable the extra cycle separately. The [profile tests](../tests/adaptive_profiles.rs) cover Claire, delivery cuts, persistence and interrupted sleep.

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

During planning, one anchor must match a functional cue in the brief. The other source must supply a distinct cue. A shared facet, shared stake or observed action relationship provides a common basis. Two notes with the same root, observation or archive cannot form a pair. This stage uses eligible active episodes and excludes normative, suppressed and retired records. Verbatim records are excluded except for admitted human conversation when enabled. It never searches the sealed archive. Up to 32 anchors and 16 partners per anchor bound the pair search. The ordinary retrieval and projection costs are separate.

Ranking combines coherence, resonance, potential, surprise and task relevance. The operation prior updates as `r += 0.2 * (outcome - r)` with outcomes +1 or −1. Its rank multiplier is `1 + 0.6 * attempts / (attempts + 4) * r`. These constants are experimental. The score is a ranking heuristic. It has no calibrated interpretation as a creativity rating.

The planner reserves a quarter of the block initially and returns unused space to recall when the original prefix still fits. At most three distinct operations appear as imagined links. Without a qualifying pair the planner returns the full-budget projection of its current pool. Reactivation may already have changed that pool. With all switches off the ordinary control is returned. Automatic routing is described above.

## Sleep and persistence

A deep incremental night ends with one bounded `creative-rumination` unit when enabled. The anchor queue supplies the window. An interrupted writer can reopen the same working copy and continue with `sleep_step_profiled` until completion. The policy cannot change mid-night. Shallow sleep skips incubation. A forced night still runs the usual memory changes, including weathering and reconstruction.

SQLite saves the small header in metadata and journals changes to `creative_hypotheses` and `creative_trials` in the same transaction. The text vault uses a versioned optional section. Books without creative state open with the switches off. Version 1 and 2 creative books retain their policy and historical counts. Disabling a switch retains its history. Use the updated reader for new checkpoints. A maximum of 8,192 hypotheses is retained. Suppression and release discard affected hypotheses. The trial ledger stores a digest of the source and observation ID with the operation and outcome. At 16,384 entries further feedback fails explicitly to preserve retry protection.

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

`CreativeDynamics` still controls learning and sleep. `plan_creative` keeps the original readout. To enable the new path for an existing book with creative dynamics enabled, call `seed_creative_levels()` once, then `incubate_creative(100)` and checkpoint the copy. For a book without functional counts, call `seed_creative_expectations()` first. Use `plan_creative_with(query, request, CreativeStrategy::all(), count)` for the F readout. The independent switches are `reactivate`, `compete` and `multilevel`. The lab uses `plan_creative_series` to share reconstruction across readouts. New creative checkpoints use version 3. Keep the original file for older readers.

* **Incubation.** Trace IDs are ordered by a stable digest once per call. Each cycle advances a rotating window by 997 positions and visits at most 1,024 IDs. Up to 512 anchors each test 16 partners. At most 64 disjoint, previously unseen pairs enter the cache per cycle. The cache holds 8,192 records. An unsupported idea expires after 128 cycles. Each successful host-confirmed use extends its lifetime by 32 cycles, up to 384 in total. Eviction at capacity favors successful and recent pairs. Incubation changes the hypothesis cache and cycle counter only. The manual laboratory policy keeps the shorter deep-sleep schedule.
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
