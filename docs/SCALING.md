# Adaptive retrieval and incremental persistence

This implementation separates persistence, candidate discovery and SelMem's
native memory policy. It is an initial scaling migration, not a claim that
the engine has bounded RAM or that it has been validated at a million traces.

## Modes

The Rust default is the exhaustive research reference. Enable adaptive mode:

```rust
use selmem::{EntityProfile, SelectiveMemory, ScalabilityOptions};
let mut organ = SelectiveMemory::new(EntityProfile::new("Claire"));
organ.set_scalability(ScalabilityOptions::adaptive());
```

The HTTP daemon accepts `--scaling adaptive` or `SELMEM_SCALING=adaptive`.
The options are runtime policy, not memories; reapply them after reopening.
For paired experiments, use independently created books in each mode.
Do not toggle a previously sparse book back to exact mode and call it a
historical exhaustive control: old implicit links cannot be reconstructed
as historical explicit edges.

The adaptive defaults are 128 candidates per lane, implicit schema/cue
membership, and 2,048 due traces per weather pass. These are engineering
starting points, not experimentally optimized parameters. Zero candidate
quota disables approximate recall; zero weather budget disables scheduling.

## Storage

`persist::MemoryBackend` separates SQLite and the SELMEM1 file container
from the engine. A tracked map captures touched keys, deletes and
conservative invalidation when a caller takes bulk mutable access. SQLite
uses a commit token and map generations to synchronize changed parent records
and their dependent rows in a transaction. Indexes on child ownership avoid
whole-table scans for targeted deletes. A failed transaction leaves the
pending changes intact. The first save of a new/reopened book, changed path,
or bulk replacement can require a full synchronization. Metadata is still
written as a small snapshot. The flat-file backend still writes a full snapshot.

SQLite remains a single-owner persistence format. Do not have multiple
independent live organs writing the same file. A token mismatch triggers a full
snapshot synchronization, not optimistic concurrent editing or conflict merge.
Back up existing databases before upgrading.

The public book fields are now `TrackedMap<V>` rather than raw HashMaps.
Ordinary map reads, key-specific mutations and bulk access work through the
wrapper. A caller constructing a raw HashMap can assign it with `.into()`.
Bulk mutable access intentionally invalidates the entire derived state.
Persisted record IDs must agree with their map keys.

## Candidate generation

The derived index contains only live trace representations, never sealed
archive text. Lexical postings, deterministic locality-sensitive vector
signatures (with cosine verification), personal salience, strong identity
support and bounded graph neighbors nominate candidates. Native SelMem
relevance, access, grounding, intent, scope and selection still rerank
those nominations. Practice witnesses and contrast boundaries are included.
There is no claim of HNSW-equivalent quality or guaranteed ANN recall.

Factual and marked/lineage intervention retrieval stay exhaustive, as do
small books. Direct lexical novelty can use exact token postings in adaptive
mode; semantic novelty stays an exact scan (without copying all vectors).
Multipart novelty keeps the frozen pre-event reference, and suppressed
traces no longer affect novelty. The index tracks inserts, removals,
suppression, reconstruction and bulk changes; it is rebuilt on reopen.
The vector lane indexes the stored embeddings, including the existing
engine policy for when an embedding is regenerated.

Sparse mode represents shared cue/schema groups as memberships rather than
new pairwise edges. Explicit merge edges and learned co-recall associations
remain separate; existing explicit edges are retained because their origin
cannot reliably be inferred. Legacy dense snapshots are not automatically
compacted. Sparse lineage uses current membership, not historic cue links.

## Sleep

Adaptive weather processes oldest due traces first using persisted
consolidation timestamps. Aging of anchors follows this subset.
The reconstruction pass limits examined traces and narrator rewrite attempts;
a runtime cursor rotates its scan. Established consolidation, identity,
merge and release safeguards remain in place. Schema centers group episodes
once instead of rescanning the entire book for every schema.

This is not a completely incremental sleep engine: belief/identity
consolidation, some merge/release work and access checks still scan the book.
A schedule can change the timing of forgetting, reconstruction and belief
formation, so results must not be presented as equivalent to the exhaustive
reference without paired measurements.

## Benchmark

```bash
./run.sh test --all-targets
./run.sh test --doc
./run.sh run --release --bin selmem-scale -- --mode adaptive --count 10000 --samples 5
./run.sh run --release --bin selmem-scale -- --mode exact --count 10000 --samples 5
./run.sh run --release --bin selmem-scale -- --mode adaptive --count 100000 --samples 5 --db target/scale-100k.db
```

Use a new SQLite path on each run. Optional `--sleep` times a night.
The benchmark seeds synthetic traces directly, then times cold/warm recall,
one real admission and optional initial/delta persistence and sleep. Its
hit flag is a controlled lexical witness, not a creativity or semantic
recall benchmark. Peak RSS is reported on Linux. Seeded traces do not include
large sealed archives; real archival RSS is therefore not measured by this
fixture. Run 10k and 100k before attempting 1m.

## Remaining scaling work

- Move the authoritative cold archive and inactive trace payloads off RAM,
  with explicit read-only audit access and indexed lookup by stable ID.
  The current public reference-returning archive API and direct book
  mutations need a separate API migration. SQLite open still loads the book.
- Replace the in-process vector sketch with a pluggable ANN backend if
  benchmarked recall/latency warrants it. Frequent lexical terms or large
  vector buckets may still examine many records.
- Incrementally index personal-belief/scope dependencies and schedule
  dirty consolidation groups. The archive and retrieval are intentionally
  separated before changing those mechanisms.
- Run reference vs adaptive GENESIS, contextual and Van Gogh comparisons:
  admission parity, suppression, factual retrieval, selected-ID overlap,
  identity divergence, creativity, latency, peak RSS and actual provider calls.
