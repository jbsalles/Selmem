# Architecture

SelMem is a Rust memory library with a daemon, terminal client and multiple experiment adapters. The current organ includes optional cumulative observation support; earlier benchmark source hashes identify historical versions, not a frozen current organ.

| Directory | Responsibility |
| --- | --- |
| `core/` | Traces, immutable cores, provenance, profiles, working conversation, co-recall graph and bounded observation support |
| `encode/` | Interpret, validate, paint, split and select incoming experiences |
| `recall/` | Select traces, reconstruct, judge against core, ground and optionally reconsolidate |
| `dream/` | Accessibility decay, consolidation, schemas, beliefs, merging and release |
| `persist/` | MemoryBackend, flat snapshots and incremental SQLite transactions |
| `net/`, `config.rs` | Runtime interface/API and provider configuration |
| `bin/selmem-genesis/` | Positive-control and OFF/ON learning orchestration |
| `bin/selmem-locomo/` | External strategy benchmark adapter |

`engine.rs` coordinates the organ. It does not contain an experimental world or prescribed behavior. `WorkingTalk` is temporary; sleep commits recorded turns through encoding and clears the working frame.

## Records and grounding

A lived trace contains gist, core, schema, affect, confidence, accessibility and provenance. Gist can change; the core supplies a stable grounding reference. The sealed archive is an audit record and is not supplied to the narrator or consulted for runtime grounding. Grounding detects deviation from core, not objective truth about the world.

`SelectiveMemory::live_with_observed_excerpt` accepts a caller-marked passage of complete sentences from a single sourced observation. Admission evaluates the full event. An admitted trace starts with the excerpt as its gist and factual core, up to 48 words and 280 characters. Marked traces are excluded from consolidation merges. The rule narrator returns the preserved core for an eligible marked trace, and the full observation remains in the sealed archive. [Workshop transfer protocol](experiments/atelier-transfer/README.md).

An admitted episode can retain a bounded source passage around an explicit
calendar date in its factual core. The parser recognizes English and French
day–month wording and ISO dates. It preserves the original precision and
keeps the event date independent of the ingestion timestamp. Recall can
return the preserved wording when it fits the budget. The merge policy
protects distinct dated cores and source attribution.

The Brussels v2 replay enables `SelectiveMemory::with_source_passages` to
capture bounded source excerpts for transfers, dates and scoped rules.
The first admitted fragment can carry an excerpt from the whole observation
when admission splits it. Flat and SQLite snapshots persist these excerpts
with the trace. The pilot ranks them alongside reconstructed trace text.
[Brussels v2 protocol](experiments/vangogh-realistic/BRUSSELS-100K-V2.md).

State transformations carry provenance operations. Readonly recall may generate new output but must not modify the saved memory. GENESIS probes use independent snapshot clones and verify hashes.

Suppression also withholds consolidation inputs: suppressed episodes cannot supply
merge content, ladder evidence, rewrite neighbors or schema prototypes. Axioms
with suppressed support are temporarily withheld intact, preserving their support
links for unsuppression. Cached centers validate their hub and axiom before use.
This prevents new propagation; it does not undo transformations made before suppression.

Living axioms use descending strength followed by statement, creation time and ID
as deterministic ties. Schema centers and axiom-based confabulation therefore
select the strongest eligible axiom independently of HashMap iteration order.
Existing experimental evidence retains its original implementation identity.

## Independent observation support

`SelectiveMemory::set_observation_evidence(true)` enables bounded support accumulation for `EncodeInput` with a stable `source` and `observation_id`. Exact repeated propositions with new identities update an existing active trace instead of creating another trace. Repeated ingestion of the same identity and conflicting reuse of it are rejected. Recall never increments the observation count.

Near but different propositions are not positive support. An attached proposition scorer may identify a counter-observation; each alternative claim retains its own count. Unknown labels remain on the ordinary salience path. The scorer can be wrong. Distinct caller-provided identities do not themselves prove statistical independence.

Counts accompany a selected trace as labeled metadata after reconstruction, grounding and association learning. They never enter gist/core write-back and do not require archive access. Suppression/deletion of the carrier prevents rendering. GENESIS can lesion support groups independently of traces. File and SQLite snapshots preserve identities and counts.

A saturated reconstructive weight (`support_weight`) is derived only from distinct observations supporting the carrier's primary claim, never from contradictory variants retained in the same group. When `OrganCut::support_signal` is true (default; `no_support_signal()` lesions it), the weight modestly boosts recall score and injects a short strength line into the narrative. The cut does not discard groups or rewrite core/gist. The independent `OrganCut::schema_prototype` cut (or `no_schema_prototype()`) controls the optional prototype cue for Internal traces; disabling the support signal leaves that cue unchanged.

This mechanism defaults off in ordinary stores. The GENESIS learning script explicitly compares off/on with the same inputs. It does not force a decision, lower the salience threshold or declare a personality. When traces merge, the survivor receives the observation support of the absorbed trace. See the [transfer test](src/core/evidence.rs).

## Co-recall

Association learning and use during reconstruction are independent cuts. Co-recalled accepted traces strengthen links; associative cues are fallible context, not historical facts. See [CO_RECALL_ASSOCIATIONS.md](docs/CO_RECALL_ASSOCIATIONS.md). Enabling the feature does not prove it affected a particular recall.

## Creative recall from direct seeds

The host calls `SelectiveMemory::remember_creative_with(query, max_episodes, mode)`
for a read-only probe. The ordinary structured creative path can pair two
observations under its own delivery rules. This probe instead returns a list
of reconstructed memories and a `CreativeAudit`. The caller decides how much
of the list to send to a model.

```mermaid
flowchart TD
    Q[Brief] --> T[Transfer ranking and eligibility]
    T --> S[Directly selected episodes]
    S --> L[Lexical expansion]
    S --> H[Structural neighbors]
    H --> G[Access and exclusion checks]
    G --> O[One-hop ranking]
    O --> D
    G --> R[Recursive ranking]
    G --> P[Pool activation by target]
    R --> N[Select new episodes]
    P --> N
    N -->|New parents, up to three hops| H
    S --> D[Ordered IDs and routes]
    L --> D
    N --> D
    D --> M[Reconstruct and pack whole items]
```

| Rust mode | How the probe extends the direct list |
| --- | --- |
| `Lexical` | Extract detail cues from up to six direct cores and run one additional transfer search. This is the `remember_creative_adaptive` shortcut. |
| `Associative` | Take one structural hop. A link can connect traces without shared words. |
| `Combined` | Keep lexical additions, then use only direct seeds for one structural hop. |
| `Recursive` | Follow newly accepted neighbors breadth first. Each candidate is ranked by its incoming link, current access and a depth multiplier. |
| `Propagation` | Carry parent activation forward and combine distinct parent observations reaching a target in the same wave. |

The [pipeline](src/recall/retrieve/pipeline.rs) first selects eligible
transfer seeds. With no seed or no remaining slot, expansion stops.
[Structural expansion](src/recall/retrieve/associative.rs) reads compact
[index features](src/core/index.rs) such as who was affected, stakes,
losses, absence and emotional reversal. It can also use learned edges when
enabled, shared identity support and counterexamples to living beliefs.
It never uses the sealed archive to find neighbors. A structural link
suggests an analogy and cannot certify a factual claim.

### Following and pooling links

For each wave, take up to six parents. Discard latent, suppressed, retired,
verbatim, normative and non-episode targets, empty cores and already selected
observations. Talk traces also need access of at least 0.10. Apply the usual
eligibility test to link strength times current access times the depth
multiplier. At most two items per parent and reason survive, with unique
observations and trimmed cores. The three waves can add 24, 12 and 6 items,
subject to the caller's overall episode limit.

Recursive ranking uses multipliers 1, 0.8 and 0.64. Propagation keeps the
same edge gate. Direct parents start at one. Each contribution equals link
strength times target access, scaled after the first hop by 0.8 times
the parent's activation. Keep the strongest contribution per parent
observation for each target, then pool within that wave.

```text
activation = 1 - product(1 - contribution)
```

For example, contributions of 0.40 and 0.35 from distinct observations
yield 0.61, which can outrank a single 0.55 link. A second edge from the
first observation cannot add another vote. The pooled score must still
pass the eligibility test. The next wave uses newly accepted traces only.
No activation persists between queries.

`CreativeAudit.routes` records the strongest incoming route for pooled
targets. `CreativeAudit.propagation` maps each accepted structural target
to its activation and distinct parent count. The [actor packer](experiments/vangogh-realistic/src/bin/recall_lab/actor.rs)
counts depths and convergence only for items that fit the prompt.
[Measured results and limitations](experiments/vangogh-realistic/GROK-56.md).

## Creative dynamics

[MemoryProfile](src/core/creative/profile.rs) controls how the organ uses creative mechanisms. New agents and Claire start in **Adaptive**. **Minimal** pauses those mechanisms and keeps the ordinary structured pair. **Experimental** lets the host choose individual switches. The profile is independent of temperament, candidate indexing and co-recall learning.

### From a request to a delivered direction

The [turn coordinator](src/engine/mouth.rs) prepares the ranked candidates once. The [automatic pass](src/recall/retrieve/automatic.rs) uses that ranking. It runs locally on eligible structured Experience turns. The explicit laboratory API above has its own bounds.

```mermaid
flowchart TD
    Q[Request and verified scope] --> R[Infer or accept intent]
    R --> B[Rank sources and build primary context]
    B --> G{Workspace permitted?}
    G -->|No| D[Deliver primary context]
    G -->|Recognized decision| N[Try two notes within 160 words]
    G -->|Creative task| A[Check anchors and associated sources]
    A --> C[Compare supported operations]
    C --> W[Grow complete notes within budget]
    N --> F{Complete projection fits?}
    W --> F
    F -->|No| D
    F -->|Yes| H[Deliver context and labeled hypotheses]
```

1. **Route.** [English and French rules](src/recall/intent.rs) consider the action, product and constraints. A mixed request can still use a separate analogy. Factual, mixed and normative contexts bypass the workspace.
2. **Allocate.** Direct sources, eligible indirect sources and their parents share one ID limit. At most the final third of direct episodes can be exchanged. Each exchange needs a new source. Pairs, interpretation support, explicit associations and dependency records stay protected. If the projection fails, the primary context survives.
3. **Explore.** [Operation search](src/core/creative/search.rs) scores independent sources using coherence, resonance, potential, personal surprise and prior outcomes. Before pair deduplication, each operation’s strongest candidate can gain up to 18% from deterministic exploration. The exploration bonus repeats for the same request and frozen state. Confidence and fatigue reduce exploration.
4. **Deliver.** Wide creative readouts start with up to 1,024 spare words and double the allowance while complete notes remain. After an overflow the engine tries one intermediate size. The [filter](src/recall/memory_context.rs) checks the source union, content words and optional token count of the serialized memory. Only a retained preferred direction yields a feedback handle.

### What changes the book

| Stage | Persistent effect |
| --- | --- |
| Admission | Eligible episodes update personal cue statistics. These counts can survive loss of the original episode. |
| Deep sleep | After anchor updates, the ordinary rumination pass examines up to 128 IDs. Adaptive can run one additional incubation cycle over up to 1,024 IDs. Stored hypotheses reference sources and remain separate from learned co-recall edges. |
| Read-only preview | A cached pair can nominate a partner. Both endpoints must still qualify. Reading neither rewards the operation nor advances incubation. |
| Verified action | The host supplies the delivered intent and an observed outcome to [record_creative_result](src/engine/creative.rs). Source support and trial uniqueness are checked before credit. |

[SQLite](src/persist/sqlite.rs) persists the `creative_dynamics` header and changes to `creative_hypotheses` and `creative_trials` in the same checkpoint. Books without a header reopen in Minimal. Earlier v1 and v2 headers map to Experimental. The v3 header records the profile and 23 switches. Changing policy preserves prior trials and memories.

[Profile configuration and migration](docs/CREATIVE_DYNAMICS.md#automatic-memory-profiles) · [Budget examples](docs/MEMORY_CONTEXT_DEFAULTS.md#adaptive-workspace) · [Offline comparison](experiments/vangogh-realistic/PROFILES-V2.md)

## Experiments

GENESIS has one executable and shared configuration, provider, transport and snapshot code. Positive controls fix a decision oracle; learning compares external faithful history, admitted observations, native/strict recall and empty context. LoCoMo uses its own dataset adapter. Runtime memory algorithms are shared, not copied into experiment-specific organs.

## Axiom context persistence

Axiom family matching uses `stake_kind`, `bearer`, `loss_kind` and `stake_mark`. These fields are now retained in SELMEM1 (an optional `axiom_context` record with a length-prefixed mark) and SQLite. SQLite also persists the corresponding trace fields and absence; losing either side of the family comparison can cause repeated consolidation to create duplicate motifs after reopening.

The new reader accepts old files. Missing axiom context is recovered only from unanimous existing lived support, excluding traits and incomplete/mixed support. Explicitly saved empty context remains empty. No sealed archive or heuristic parsing of axiom prose is used. Legacy SQLite trace stakes use the same lived-gist fallback as legacy flat traces; original omitted annotations cannot be guaranteed recoverable. Existing historical duplicates are preserved rather than silently deleted. Updated SQLite schemas are migrated on load/save; old binaries should not be used to write the new format.

Regression coverage includes both containers, explicit empty fields, legacy loading and twenty forced-deep nights with reopening between each. The original sleep experiment remains an observation of the older codec, not evidence from the corrected engine.

## Shared experiment infrastructure (post-refactor)

`src/util/` owns the dependency-free JSON and SHA-256 implementations; both are
used by the library and experimental executables. `src/experiment_support.rs`
contains reusable journal I/O. The synthetic retention, creative replay, and
contextual transfer harnesses share source under `src/bin/shared/`. Protocols
remain separate and use their original executable entrypoints.

`engine/ingest.rs` and `engine/mouth.rs` implement the original public engine
facade; `recall/retrieve/ranking.rs` indexes evidence and scores candidates; `selection.rs` chooses traces; `pipeline.rs` reconstructs, grounds and writes back, and
`core/self_model/scope.rs` handles belief context qualification and recovery; `consolidation.rs` handles belief consolidation.
No behavioral redesign is implied by relocating these functions.

Reproducibility: the old evidence keeps its original implementation hashes.
Any run started after this refactor has a different source identity. Never
resume an interrupted historical paid run against the refactored source.

Read-only recall scaling can be measured with
`cargo run --release --bin selmem-bench-recall -- 100 500 1000`.
Report p50/p95 latency alongside stored trace/axiom counts and score hashes. A benchmark
is not evidence of an optimization until a baseline and after-run agree on
fixtures, memory counts and selected core fingerprints.

## Cold SQLite pages and resumable sleep

See [operating modes and deployment constraints](docs/SCALING.md) and
[the December scaling review](docs/SCALING_REVIEW_68fe795.md). Paging,
candidate discovery and sleep scheduling are separate policies. The HTTP
daemon's adaptive flag selects candidate/link policy and legacy sleep
budgets, not the paged/resumable Rust APIs.

The live book still contains all logical IDs. In paged mode an active trace
is resident; Cold, Myth and Latent traces have a compact catalog entry and a
lazy SQLite locator. Sealed archives also use lazy locators and are never
part of the search index. A read hydrates the complete trace (including its
operations, drifts, cues and factual passages) only when needed. A mutation
promotes it into the resident dirty book. The existing per-key SQLite journal
writes that record atomically; a successful checkpoint then makes clean
cold records eligible for eviction. Missing or externally modified disk
records are errors, never negative evidence. The opt-in mode assumes one
writer and checks the database generation on page faults and commits.

The derived index initially scans cold trace projections (not the drift or
operation history, except legacy interpretation recovery) and is rebuilt on
reopen. Projections
never enter the lived book or the archive. They include lexical tokens,
reported subjects, approximate vector signatures and group membership.
Paged vector lookup limits the signature shortlist before exact cosine
reranking; the final SelMem ranker still judges the actual trace. Factual
and intervention retrieval stay exhaustive. Lexical novelty uses exact
token sets, not approximate nearest-neighbor recall.

Use the Rust API (no external crate or service):

```rust
use selmem::{EntityProfile, SelectiveMemory};

let mut organ = SelectiveMemory::open_paged("memory.db", EntityProfile::new("Claire"))?;
organ.live("A curator returned an invaluable sketch.");
organ.checkpoint_paged()?; // transaction, then evict cold values
let _memories = organ.remember("the sketch");
loop {
    let step = organ.sleep_step(256, true)?; // force deep only when starting
    if step.completed { break; }
}
# Ok::<(), std::io::Error>(())
```

For remote embedding spaces use `open_paged_with_embedder` with the same
backend; a coordinate-space change still necessarily reindexes the book.
Reapply the desired narrator, scorer and runtime policy before resuming.
Legacy SQLite files without a commit token must be opened and saved once
in the normal mode before being opened paged. File snapshots remain
supported; paging itself is SQLite-only. `TrackedMap::try_get` exposes
fallible page reads; legacy borrowed getters fail-stop on I/O errors.
`resident_len` reports materialized records, not the logical key count.

A night is now explicitly resumable through `sleep_step`. The current
phase, queue, offset, initial latent set and pending-night IDs are saved in
the same SQLite commit as the changes. Reopen and call again to continue.
The deep timestamp and consumed pending IDs advance only after the final
phase. An unfinished night cannot be overlapped by the legacy `sleep` or
`sleep_deep` calls. On a checkpoint error reopen the database to resume
from the last committed state. Do not change the profile, cut, embedder or
narrator mid-cycle if reproducibility matters.

The profiled entry point `sleep_step_profiled` separates phase work from
saving and paging. The standard step shares that scheduler. It can group up
to 256 ordered identity decay keys or 32 complete ladder families within
one stage, subject to the work budget. A narrator that guarantees a no-op
can skip building the rewrite queue. Active narrative rewriting still
uses at most six traces per invocation. [Timings and recovery](docs/SCALING.md#measured-checkpoint-costs).

### Dirty structural families and independent temporal evolution

The first incremental night builds a dependency catalog in trace batches.
Later nights maintain it from the existing trace/axiom mutation journals,
including direct edits, suppression, release, merges and changes caused by
sleep itself. The catalog retains only family keys, IDs and lane-specific
signatures; it never includes sealed archive text. A clock timestamp alone
does not invalidate a self belief.

A family is scheduled when its membership or relevant evidence changes.
Revisions follow the original appraisal links, scoped recovery follows
shared facets across schemas, and amendments or loss of supporting
observations invalidate dependent propositions and axioms. Action groups
also respond to time-due evidence and changes in the bounded co-recall
graph. Complete dependency groups are loaded, not truncated samples.
Centers and merging use separately consumed schema dirt. Identity extraction
and contextual trait promotion use their respective family queues;
pre-existing living axioms still rust every deep night. Scope siblings
share the original global capacity limit, including clean families.

Dirty scheduling is not a gate on drift. Weather still visits all due
traces, and confabulation, gravitational rewriting, narrative rewriting,
release and final anchors retain their independent trace queues. A deeply
idle organ is eligible for a deep night after seven simulated days, even
without new experiences; the host must still call `sleep_step`.
Each structural lane also revisits two clean families per night via a
persistent round-robin cursor, so a clean family is never permanently
excluded. These two scheduling constants are exploratory defaults, not
calibrated biological parameters. Runtime profile, organ cut, contextual
scope and scorer-name changes invalidate the catalog; use
`store.invalidate_family_schedule()` after changing a custom narrator or
same-name scorer's behavior. Reapply runtime policy consistently on reopen.

### Normalized, transactional checkpoints

SQLite checkpoint version 3 stores the phase and offset in a scalar header;
the queue, original latent/pending lists, and temporary group members live
in separate rows. A queue is written only on entry to a new stage. Changed
groups append only new members; existing rows are not rewritten per step.
Persistent family owner records and dirty flags are written by changed
key. The selection that consumes dirty flags, its scheduled queue, trace
and axiom effects, and the checkpoint cursor commit in the same SQLite
transaction. On a failed checkpoint reopen the original database rather
than retrying the in-memory mutated book.

Version 1 and 2 checkpoint blobs are read and upgraded into rows on the
next save; an already-running legacy night finishes in its original
mode. The schema migration is additive. Complete a scheduled SQLite
night before exporting to the file snapshot backend. Exhaustive
`sleep` and `sleep_deep` retain their existing research semantics.

### Scaling limits

This is dependency-bounded, not fixed-size, work: a very large family
or high-fan-out evidence group may still materialize many traces. First
catalog construction and reopening its compact metadata are linear;
postings, associations and queues retain linear or graph-dependent
memory cost. Temporal weather and deep rumination still have independent
book-wide scheduling. The resumable weather phase uses all due IDs, not
the legacy adaptive weather quota. Rewrite batches have a local budget,
not a whole-night provider-call ceiling. The scheduled protocol protects
durable memory effects, not exactly-once remote inference. Other metadata (observation evidence, association
graph, pending-night list) still has its existing serialization cost,
although unchanged metadata rows are no longer rewritten. Exact retrieval,
bulk mutation and reindexing may also load the book. This is not a hard
RAM cap or a claim of constant-time sleep. Keep the book quiescent
throughout a resumable night; ingest new events, run mutable recall and make
operator edits after it completes. The host must enforce this contract:
the legacy sleep entry points reject overlap, but arbitrary public map
mutations are not locked out.
Incremental bootstrap can revisit all eligible contexts over successive
nights, while exhaustive mode retains its legacy per-night cap. Retain
exhaustive mode for historical experiment reproduction.

Regression checks: `cargo fmt --all -- --check`,
`cargo test --lib --test paged_sleep --test contextual_beliefs --test organ_invariants`,
followed by `cargo test --all-targets`. Measure logical count,
`resident_len`, RSS, cold-start index cost, first/repeated recall and
phase checkpoint latency separately before claiming a scaling improvement.

An offline synthetic cold-storage probe is available with
`cargo run --release --bin selmem-scale -- --mode paged --count 10000 --samples 5 --db /tmp/selmem-paged-probe.db --sleep`.
Use a fresh filename. It prints per-phase resident counts and elapsed
times. Its process peak RSS includes fixture seeding; use a separate
reopen process to measure cold-open peak memory alone.
