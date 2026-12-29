# Scaling the memory organ

SelMem separates durable storage, candidate discovery, and the cognitive
policy that selects, reconstructs, forgets and consolidates lived memories.
SQLite is the authoritative local book, not a RAG pipeline. Search never
indexes the sealed verbatim archive. Replacing SQLite with a vector search
service would not by itself solve persistence, identity or sleep costs.

The December 2026 scaling changes introduce adaptive retrieval, sparse
relationships, incremental SQLite writes, cold payload paging, resumable
sleep and persistent dependency scheduling. These are engineering mechanisms,
not evidence of semantic equivalence, a creativity advantage, or bounded
memory at a million traces.

## Operating modes

| API / policy | Retrieval | Persistence and sleep |
| --- | --- | --- |
| `new` / `open` (defaults) | Exhaustive research reference | In-memory payloads; SQLite delta saves or full SELMEM1 snapshots; legacy `sleep` / `sleep_deep` |
| `set_scalability(ScalabilityOptions::adaptive())` | Indexed ordinary recall; sparse new cue/schema links | Legacy sleep uses a bounded weather subset and a rotating rewrite scan |
| `open_paged` / `open_paged_with_embedder` | Adaptive by default | SQLite cold pages and an independent organ clock; ordinary saves or commit-and-evict checkpoints |
| `sleep_step(units, force_deep)` on a SQLite path | Current retrieval policy | Durable scheduled night, independent of the legacy weather quota; checkpoints also enable paging |

The default Rust mode is exhaustive. The private HTTP daemon accepts
`--scaling adaptive` or `--scaling paged` (`SELMEM_SCALING`). Paged mode
opens a SQLite book, supplies the configured embedder at open, and commits
and re-pages at the end of `/turn`. Use distinct books for reference and
adaptive experiments. The resumable night API is available to Rust hosts.
The runtime scaling options are not memory content; reapply custom options on
reopen. Switching a sparse book back to exact does not recover its missing
historical explicit edges.

Adaptive defaults: 128 candidates per lane, implicit shared-schema and
shared-cue membership, and 2,048 due traces per **legacy** weather pass.
A zero candidate quota means exhaustive candidate discovery; a zero legacy
weather budget means exhaustive weather, not disabled aging.

## Cold payloads and transaction boundaries

`MemoryBackend` separates SQLite from the flat SELMEM1 container.
`TrackedMap<V>` records key-specific mutations and deletions independently
for persistence and the derived search index. Bulk mutable operations
conservatively invalidate the whole map. Map keys must match record IDs.

A paged open keeps active traces, axioms, centers, graphs and compact
metadata in memory. Opening streams the page headers for Cold, Myth and
Latent traces from SQLite. Their full gist, vectors, cues, factual passages, operations
and drift history are loaded on demand. Sealed archives use a SQLite-backed
map with a logical count. Opening does not create per-archive locators.
Audit looks up the requested archive ID or release provenance in SQLite.
An explicit archive listing enumerates IDs on demand. A generation-stamped
archive ID high-water mark protects ID allocation. Older books supply it
by streaming IDs from SQLite.

A read may cache a value. A mutation promotes it into the dirty resident
map. Successful checkpoints commit the mutation before evicting non-active
traces and archives. `evict_cold_reads()` drops immutable caches and keeps
unsaved edits. `resident_len()` counts materialized records including read
caches. `len()` counts logical IDs.

An unloaded locator uses a fixed-size slot for its payload. The payload is
allocated when a read caches it. After paging is established, eviction
visits the payloads cached by reads.
Checkpoints re-page trace keys committed since the last checkpoint,
including keys committed by ordinary `save()` calls. The archive map resets
its read cache and keeps its committed count. The first checkpoint and a
bulk map replacement can inspect all resident records.

SQLite synchronizes changed parent records and their dependent rows in
one transaction. Unchanged metadata values are not rewritten; several
whole-map metadata values still require serialization. New databases,
ordinary non-paged reopens, changed paths or bulk replacements can require
full synchronization. SELMEM1 remains a full snapshot format.

Use a single owner of a database. Paged reads on cache misses and paged
saves check the original path and commit generation. A missing registered
trace row or a stale generation is an error. Point lookups may return an
absent archive ID.
`TrackedMap::try_get` exposes fallible reads; legacy borrowed getters
fail-stop on disk errors. Normal non-paged saves may fall back to a full
replacement on a token mismatch: this is **not** concurrent conflict
resolution. Back up historical databases and avoid old writers.

Legacy SQLite databases without a commit token need one ordinary open/save
before paged open. Use the same embedder coordinate space at reopen;
changing it can require a whole-book reindex.

## Candidate generation and memory delivery

Indexed recall uses lexical postings, deterministic locality-sensitive
vector signatures, personal salience, strong identity support and graph
neighbors to nominate candidates. Paged SQLite books keep lexical postings
and vector buckets on disk as compact blocks of trace slots. A writable open
prepares the derived tables once for a legacy book. It streams trace projections in batches of up to
512 rows. Indexed operations after reopening read compact metadata for
schema and cue membership, affect, subjects and structural recall. They
query postings for the current text and embedding. Exact cosine on the
shortlist reads embeddings before full candidate payloads are fetched.

The postings and trace rows share a transaction and a generation marker.
A checkpoint updates changed trace IDs. Recall before a checkpoint takes
edits, suppressions and deletions from the live store into account. A
durable generation written by an older binary triggers a rebuild on the
next paged open. The in-memory adaptive mode retains its in-process index.
SelMem's native ranking, grounding, intent, scope and context budgets
determine what reaches the actor.

In paged mode, ordinary factual recall uses an exact lexical superset of
the traces with a positive topic anchor and includes explicit records for
parent resolution. It does not impose a candidate quota on this path.
Marked and lineage intervention retrieval retain their exhaustive reference
path. Adaptive lexical novelty uses exact token sets. Semantic novelty still
scans stored vectors. Multipart novelty keeps a frozen pre-event reference.
The index tracks mutation, reconstruction, suppression and removal.

Sparse relationships replace new pairwise common-cue/schema edges with
membership indexes. Explicit merge edges and learned co-recall remain
separate. Existing dense edges are retained because their origin cannot
be reliably inferred; old books are not automatically compacted.

The candidate quota is not a hard cap on all scan, page-read or actor
work. Large postings, vector buckets, identity-support checks,
association scans and exhaustive routes can still be expensive.

## A resumable night

```rust
use selmem::{EntityProfile, SelectiveMemory};

fn run_night() -> std::io::Result<()> {
    let mut organ =
        SelectiveMemory::open_paged("memory.db", EntityProfile::new("Claire"))?;
    // Reconnect the narrator, scorer and matching embedding service if used.
    if !organ.sleep_in_progress() {
        organ.live("A curator returned an invaluable sketch.");
        organ.checkpoint_paged()?;
    }
    loop {
        let step = organ.sleep_step(256, false)?;
        if step.completed {
            break;
        }
    }
    Ok(())
}
```

A new night chooses shallow/deep from the ordinary evidence trigger,
an explicit force flag, or autonomous deep eligibility. A pending night
resumes its persisted phase and kind; `force_deep` does not replace it.
The host supplies positive work units, calls until `completed`, and keeps
the book quiescent between steps. Units bound trace scans; a structural
reducer handles a complete dependency family even if it is large.
Keep the same profile, clock policy, organ cut and services across a night.
Do not mix legacy sleep calls, new events, mutable recall, or operator
edits into an unfinished night.

Each step commits previously admitted work, runs its next unit, and commits
the effects and cursor together. On failure reopen the database to resume
from the durable cursor rather than retrying the mutated in-memory organ.
This does not make external narrator/scorer requests exactly-once: a
request made before a failed commit may be repeated.

### Dirty families are not a drift gate

The first incremental night builds a compact dependency catalog in trace
batches. Thereafter, new evidence, changes in relevant signatures,
suppression, release, merges and direct tracked changes invalidate
affected families. Revision groups follow appraisal links. Scope recovery
can follow facets across schemas; action groups account for time-due
evidence and active co-recall. Ladder families, contextual trait groups,
schema centers and merge groups have separate queues. Complete group
membership and the global scope capacity are preserved.

Dirty work is consumed when assigned to a durable stage queue. Changed
members can requeue work. Each executed structural lane additionally
revisits two clean families per night using a persisted round-robin cursor.
Changing the runtime profile, cut, scope setting or scorer name invalidates
the catalog. Explicitly call `store.invalidate_family_schedule()` after
changing a custom narrator or the behavior of a same-name scorer.

Weather and due-anchor aging use the complete due set for the started
night, not merely dirty families and not the legacy 2,048-trace quota.
Deep nights retain independent confabulation, gravitational and narrative
rewrite passes. Living axioms still rust; release and anchor passes
remain scheduled independently. An idle nonempty book becomes eligible
for deep sleep after seven simulated days since the previous deep night
(or oldest retained trace before the first deep night). The host must
still call sleep: there is no background worker and no guarantee that
each eligible trace will be rewritten.

`sleep_step` is bounded/resumable work, not necessarily a bounded whole
night. Narrative rewriting uses batches of at most six IDs; the rewrite
budget is local to each invocation, not a persistent whole-night provider
call limit. A full incremental deep night can do more remote work than
one legacy deep night. Weather can itself dirty structural dependencies.

### Normalized checkpoint persistence

Version 3 stores the phase, offset and other scalar progress in a header;
queues, initial latent/pending IDs and temporary group members occupy
separate SQLite rows. A new stage replaces its queue; group appends write
new members only. Family owner records and dirty flags use changed-key
synchronization. Queue selection, dirty consumption, trace/axiom effects
and cursor advancement commit together. The deep date and consumed pending
IDs advance only when the night completes.

Checkpoint versions 1 and 2 are read and upgraded on save; an already
running legacy night finishes in its original scheduling mode. Schema
migration is additive. Finish a scheduled night before exporting to the
flat-file backend.

## Measured checkpoint costs

The [Lifetime lab](../experiments/vangogh-realistic/RECALL-LAB.md) reopened
a private copy of the same 8,966-trace database for each schedule and case.
Each trial advanced the clock by 24 hours. Durations exclude intake, copying
and signature checks. [Exact timings in microseconds](../experiments/evidence/lifetime-grok-56/nights.csv).

| Case | Reference | Batched | Steps before → after | Reference / batched |
| --- | ---: | ---: | ---: | ---: |
| Idle, light | 28.48 s | 31.05 s | 18 → 18 | 0.92× |
| Idle, forced deep | 235.90 s | 49.78 s | 4,097 → 62 | 4.74× |
| One admission, deep | 253.85 s | 54.38 s | 4,099 → 62 | 4.67× |
| Sixteen admissions, deep | 251.71 s | 54.33 s | 4,123 → 63 | 4.63× |

In the last case, saving fell from 195.11 to 11.12 seconds, accounting for
93% of the elapsed reduction. Grouping up to 256 ordered decay keys or 32
complete families reduces checkpoint frequency. The scheduler skips rewrite
queue preparation only when the narrator guarantees no change. Autonomous
aging and reviews continue. Use `sleep_step_profiled` to separate computation,
checkpoint and paging costs.

All four pairs matched on admissions, night kind and the lab's logical
signature after reopening. The signature omits full graph topology,
sealed text, generated identifiers and scheduling metadata. One pair per
case gives no variance estimate. The light night was slower. These timings
do not estimate historical replay duration or latency with a remote narrator.

## Validation and known scaling limits

```bash
./run.sh test --all-targets
./run.sh test --doc
./run.sh run --release --bin selmem-scale -- --mode exact --count 10000 --samples 5
./run.sh run --release --bin selmem-scale -- --mode adaptive --count 10000 --samples 5
./run.sh run --release --bin selmem-scale -- --mode paged --count 10000 --samples 5 --db target/scale-paged-10k.db --sleep
```

Use a new database path for every run. Repeat with 100,000 traces after the
10,000-trace probe; attempt 1 million only after measuring resource growth.
The synthetic harness seeds traces directly, times cold/warm recall,
admission, persistence and optional sleep, and reports phase times and
resident counts in paged mode. Its hit flag is a controlled lexical
witness, not a semantic or creative benchmark. Linux peak RSS includes
seeding, and the fixture lacks realistic sealed archives. Measure a separate
reopen process to isolate cold-open RSS.

Remaining bottlenecks include:

- Initial index migration, compact recall metadata and family catalog loading.
  Logical IDs, family dependencies and active trace payloads are still resident.
- Semantic novelty, exhaustive recall, identity-support checks, and some
  rewrite guards can still hydrate broad portions of the book.
- Temporal queues and whole metadata serialization still involve linear work.
  Large dependency families may need substantial RAM.
- The two-clean-family review quota trades structural review frequency for
  cost. A rare clean family in a very large lane may wait many nights.
- There is no measured guarantee yet of exact/adaptive parity or of
  improved long-run creativity and identity. Retain the exhaustive baseline.

### Single-book scale target

Fifty times the Lifetime 001 snapshot is roughly 450,000 retained traces
and 1.2 million sealed archives. Use 500,000 traces and 1.2 million archives
as the product benchmark, with a second run at 1 million traces for headroom.
Measure the first turn after reopening, steady-state admission and recall,
memory use and the age of pending maintenance work. Include old facts with
later corrections and varied access states in the fixture.

For this target, bound the cache for recall payloads. Index the next
maintenance due time
and checkpoint autonomous work by cursor. Keep checking factual, suppression
and long-lived creative recall against the research reference.

For paired GENESIS, contextual and Van Gogh runs, record admission parity,
suppression/factual retrieval, selected-ID overlap, belief/scope revisions,
identity divergence, creative outputs, per-phase latency, peak RSS and
actual HTTP attempts (including retries). See the
[architecture](../ARCHITECTURE.md#cold-sqlite-pages-and-resumable-sleep) and
[four-commit review](SCALING_REVIEW_68fe795.md) for implementation details
and follow-up priorities.
