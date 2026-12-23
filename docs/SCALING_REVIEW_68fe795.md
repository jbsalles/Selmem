# Scaling migration: review of the last four commits

Review baseline: `68fe7950bb4c4ec6a8ab62d05e7f222d0c97717a`.
The scope is the four commits after `3ad576e`, not a fresh audit of every
experiment or a new performance measurement.

## Changes reviewed

| Commit | Change | Review assessment |
| --- | --- | --- |
| [76856f2](https://github.com/jbsalles/Selmem/commit/76856f2887da51573ffb5d5db27ab069dfaa41ce) | Candidate indexing, sparse links, tracked SQLite deltas | Good separation of search from authoritative persistence. Candidate caps limit nominations, not every scan. |
| [2680ce8](https://github.com/jbsalles/Selmem/commit/2680ce8dcb1ade92238e8731e98b6279bab4c13e) | Cold pages, incremental sleep | Expensive payloads can remain on disk; transactional checkpoints provide recovery boundaries. Page-fault and cache-scan costs remain. |
| [83e5026](https://github.com/jbsalles/Selmem/commit/83e5026785e21f5b1d9d40bc1c72947db30f62a0) | Incremental self and ladder | Complete appraisal/action/scope/identity groups avoid arbitrary truncation. Group size and schedule parity still need tests at scale. |
| [68fe795](https://github.com/jbsalles/Selmem/commit/68fe7950bb4c4ec6a8ab62d05e7f222d0c97717a) | Dirty families and normalized delta checkpoints | Durable work queues and changed-key dirty scheduling are implemented. Clean rotation and independent temporal passes avoid making evolution depend only on new input. |

The archive is still separate from ordinary retrieval. The native
grounding, factual, action-evidence, and support checks remain relevant.
No new claim about creativity or personality emergence follows merely
from these storage and scheduling changes.

## Findings, ordered by priority

P1 indicates a material operational or correctness risk for large books;
P2 indicates a performance or robustness limitation. These are source
review findings, not measured runtimes.

### P1 — A bounded step is not a bounded deep night

Sources: `src/dream/incremental.rs` (`step`, phase 6),
`src/dream/rewrite.rs` (`run_report_ids`).

The legacy rewrite pass has a six-rewrite counter and, in adaptive mode,
a six-attempt guard. A resumable night visits its independent full rewrite
queue in chunks of at most six IDs. Every call creates new local counters.
Consequently an entire scheduled night can issue substantially more
narrator/scorer work than a legacy night, even if each step is small.
Retries can further enlarge the actual HTTP count. This is especially
important for remote-provider long-life experiments.

This is not a reason to gate rewriting on structural dirt. Add a persisted
whole-night attempt/HTTP policy or a rotating rumination cursor that
defers unprocessed candidates into later nights, plus separate counters
for autonomous rewrites, grounding checks and retries. The choice of
budget and scheduling semantics should be deliberate. No cognitive
budget was silently changed in the documentation patch.

### P1 — One owner and a quiescent book are required

Sources: `src/engine.rs` (`sleep_step`, `live_with`, `remember`),
`src/dream/families.rs` (`sync`),
`src/persist/sqlite.rs` (`save`).

Normal non-paged saves may fall back to a full replacement on a mismatched
commit token; paged saves reject a mismatched source. This is single-owner
persistence, not concurrent editing. Moreover, a persisted night captures
stage queues. Legacy sleep calls reject a pending night, but mutable
recall, admission, operator edits and public map mutations are not globally
blocked. For example, changing a trace after it has passed the first
catalog scan while `ready` is false can leave the partial catalog stale:
`sync` returns before readiness, and successful saves clear the journal.
Changing evidence mid-stage can also change the intended work ordering.

Keep the book quiescent throughout a pending night. As a follow-up, add a
host API guard or explicit abort/rebuild protocol, test edits after a
partial catalog checkpoint, and distinguish a failed commit from an
ordinary successful step. Reopen after an error; do not retry an already
mutated instance. Provider calls are not rolled back.

### P1 — Some ostensibly adaptive reads still hydrate cold payloads

Sources: `src/core/store.rs` (`indexed_candidates`, `axiom_available`),
`src/dream/rewrite.rs` (`skip_rewrite_legacy`),
`src/core/index.rs` (`sync`), `src/persist/sqlite.rs` (`trace_loader`).

The strong-identity candidate lane asks for all living axioms. Availability
checks can load their cold supports before selecting a bounded shortlist.
Legacy rewrite protection counts charged Selfhood neighbors by iterating
the entire trace map for an eligible unanchored episode with a schema.
Repeated calls can defeat the intended paging savings. Semantic novelty
and explicitly exhaustive retrieval remain broad reads by design.

The first derived index is also rebuilt by visiting cold projections:
each uncached projection currently invokes a loader that opens a SQLite
read transaction for one trace. This is cheaper in payload volume than
hydrating every complete trace, but it is still a per-record read/open
pattern and will be expensive at large cardinalities. Repeated reopening
can repeat that cost.

Prioritize a batched projection reader or persisted compact index, a
header-based suppression check for ordinary axiom supports, and a
schema-local rewrite guard that preserves all existing eligibility rules.
Test the resident count and exact output separately; do not weaken
identity protection to reduce page reads.

**Small correction included:** `sparse_cue_neighbors` previously read
full page payloads to reject latent, suppressed or same-schema neighbors.
The derived index already has these predicates. The correction uses its
live/schema entries and avoids full reads during filtering. A unit test
provides lazy projections and loaders that fail if a full payload is
requested; it checks same-schema, latent, suppressed and visible neighbors.
This does not change the cue order or cap.

### P2 — Delta SQL writes do not eliminate whole-book CPU work

Sources: `src/core/tracked.rs` (`evict_reads`),
`src/persist/sqlite.rs` (`save`, `page_committed`),
`src/dream/incremental.rs` (`keys`, `queue`).

Each sleep step preflights persistence and checkpoints its effects. Page
eviction iterates all cold page handles, and checkpoint paging scans
resident maps. Some metadata is still serialized in full. Temporal stages
construct sorted logical-ID lists. Even with only a few changed SQL rows,
total CPU work can grow with the size of the book, and a checkpoint loop can
multiply scan overhead. Large complete structural families are also not
bounded in size by the step argument.

Track hydrated page IDs, persist additional metadata by changed key where
measurements justify it, and instrument phase transition cost separately
from per-unit cost. Consider avoiding the redundant preflight commit only
after defining the durability contract.

### P2 — Rotation guarantees eventual review, not a short review interval

Sources: `src/dream/families.rs` (`CLEAN_FAMILIES_PER_LANE`, `select`),
`src/dream/incremental.rs` (`AUTONOMOUS_DEEP_SECS`, `prepare_queue`).

Two clean groups per executed lane per night is fair for a fixed finite
catalog, but a very large lane can wait many nights (e.g. 10,000 permanently
clean groups require about 5,000 executions of that lane for a full
rotation). Some lanes execute only on deep nights. Weather, axiom rust
and trace-local rumination are not subject to this clean-family quota.
Weather-driven signature changes can also dirty many structural groups,
so a night is not restricted to families affected by new input.

Measure revisit latency and identity stability; consider an age-aware
review budget before changing the exploratory cognitive defaults.

## Verification and recommended next checks

Published CI at the time of this review:

- [76856f2 CI](https://github.com/jbsalles/Selmem/actions/runs/51204489811):
  formatting failed before tests.
- [2680ce8 CI](https://github.com/jbsalles/Selmem/actions/runs/51208655562):
  formatting failed before tests.
- [83e5026 CI](https://github.com/jbsalles/Selmem/actions/runs/51212740239):
  the full workflow passed.
- [68fe795 CI](https://github.com/jbsalles/Selmem/actions/runs/51305252785):
  formatting, Clippy and compilation passed; test job was still in
  progress during the review. Check the linked run for the final result.

The upstream suite includes paging round-trips, stale-generation rejection,
restart after checkpoints, complete self/identity groups, dirty-family
rotation and no-new-input deep sleep. The correction in this patch is a
new regression test; it is not covered by the upstream CI results above.
The review environment did not contain a Rust toolchain, so the new patch
has not been compiled or run there.

After applying:

```bash
cargo fmt --all -- --check
./run.sh test --lib sparse_cue_filter_does_not_hydrate_rejected_or_selected_pages
./run.sh test --test paged_sleep
./run.sh test --all-targets
./run.sh test --doc
```

Next, compare independently constructed exact, adaptive and paged books at
10k, 100k and (only after measuring resource growth) 1m logical traces.
Separate cold-open/index-build cost from steady-state recall and each
sleep phase. Record peak and steady RSS, full page faults, SQL writes,
provider attempts, selected-ID overlap, factual retrieval and suppression
invariants. Replay the same longer-lived evidence histories and test
belief/trait stability and creative transfer under controlled clocks.
Do not interpret the synthetic lexical-hit fixture as proof of cognitive
equivalence.

The highest-value follow-up is to bound remote whole-night work and remove
unnecessary payload hydration without eliminating independent temporal
evolution. SQLite can remain the durable book while the candidate index
evolves separately.
