# Lifetime 001 — offline scaling pilot

From the repository root, with stable Rust, SQLite development files, Git,
Bash, tar and flock (Linux), run

```bash
bash experiments/vangogh-realistic/run-lifetime.sh
```

The launcher runs the lifetime tests first, downloads pinned sources if
needed, prepares the corpus, runs the replay and exports metrics. Cargo
and source setup may use the network. The simulator makes no model calls.
Default output is `experiments/vangogh-realistic/results/lifetime-001`.
Pass another output root as the only argument for an independent run.
Do not commit the results or redistribute the corpus. See
[the corpus notes](README.md) for attribution and licensing.

## After the final night

Run `bash experiments/vangogh-realistic/run-profiles-v2.sh` for the [current offline comparison](PROFILES-V2.md). Keep the raw stream alongside the replay directory. The [first profile study](PROFILES.md#observed-readout) used the same saved history and 30 briefs.

Keep the original `corpus/` and `replay/` directories together. Use the
[offline recall lab](RECALL-LAB.md) for retrieval and sleep profiling.
The [Grok 4.3 pilot](GROK-56.md) separately compares 56 answers against
the completed history. Neither follow-up runs the intake loop again.
The offline replay itself still produces no model answers.

## Population and clock

The standard 10% mixture stops at 9,496 events. Use the existing
`available` recipe with seed 42 to keep all 903 letters and all available
LoCoMo sessions without replacement. The expected body volume from the
two published inventories is 1,323,748 cl100k_base tokens. Read measured
counts from identity.json. A letter can contribute many chunks. An event,
an admitted event, a stored trace and a surviving accessible memory are
distinct units. LoCoMo provides unrelated conversations, not historical
evidence of Vincent's life. No generated scenes are mixed into this pilot.

Preserve editorial order and sender/recipient on both sides. Empty names
are marked unknown in both arms and counted in the summary. One period
(one letter plus any preceding conversation blocks) advances the detached
clock by 24 hours, then runs one native incremental night. These 903 steps
do not represent actual calendar gaps. A future clock origin freezes wall
time during the simulation. The harness relies on MemoryClock's saturating
elapsed-time calculation and checks it on open. The organ uses open_paged,
adaptive retrieval, default offline interpretation, rule narration and
sleep_step(2048, false). The scheduler chooses deep nights, including
autonomous work. No forced deep sleep or manual filtering of dirty families.

## Readouts

At exactly 1,000, 5,000, 8,595 and 10,000 rows, before any sleep at that
boundary, and once after the final night, run four fixed queries. The
first two concern changing arrangements and attribution. The other two
are creative transfer tasks. Only the prefix at the cut is available to
either arm. Keep intake independent of these tasks.

* SelMem uses read-only transfer recall with an upper request of 12,500
  memories (or the original limit if larger). Native candidate selection
  can return much less. Restore the original limit before continuing.
* Raw BM25 indexes every attributed document in that same prefix using
  the existing lexical ranker. Rebuild once per cut. No dense embeddings,
  cross-encoder, synthetic padding or duplicate filling.
* Pack each ranked list under 4k, 16k, 64k and 100k token ceilings using
  whole items, then retokenize the joined block including separators.
  One retrieval per arm and query supplies all four ceilings. The repeated
  retrieval_us values in metrics.json are the same observation. These caps
  apply to memory alone and use cl100k_base, not provider billing units.

Check actual fill, including empty blocks, before interpreting any later
actor comparison. A 100k cap does not imply 100k of available memory.
The 160 context files contain source text and are for local review. There
are no actor responses, correctness scores or creativity claims in this run.

## Recovery and measurements

Repeat the same command after interruption. The launcher locks the output
root, validates the stream SHA-256 and binds the run to the executable
digest. Keep the executable unchanged. Use a fresh directory after changing
code, build options or inputs. If interrupted during initial corpus or
empty database creation, use a fresh directory. Do not mix sidecars between
databases. Use a local filesystem with durable rename and a single writer.

The SQLite clock jump is the committed intake cursor. Before any database
write for a period, persist its intake counts. If the jump did not advance,
replay only the uncommitted period. On the first sleep_step, SQLite can
commit intake before starting the first phase. An advanced clock without
a pending night or started marker means resume at that first phase. Once
the first phase commits, persist a started marker before making more steps.
The engine always has multiple stages. A pending night resumes its own
cursor. A started marker without a pending night indicates completion, even
if the process stopped before writing the night log. This protects the
event cursor, not bitwise reproducibility of reconstruction after restart.

* replay/summary.json holds totals. replay/nights/ contains intake counts
  per period, cumulative counts after sleep, and recovery markers.
* Intake time excludes probes. Sleep time includes SQLite work. Interrupted
  nights only include the last segment, flagged in partial_sleep_timings.
  CPU, BM25 construction, token packing and persistence costs differ.
  These numbers do not estimate comparative end-to-end actor latency.
* RSS and high-water marks come from Linux /proc for the whole process,
  including the corpus and BM25. They are null when unavailable. The
  high-water mark cannot recover unsampled peaks from a killed process.
  SQLite size excludes journals, result files and raw inputs.
* replay/*/metrics.json records per-query memory sizes and timings.
  metrics.tar.gz collects these measurements and run metadata without
  the memory blocks, SQLite vault or raw conversations. Review this archive
  before sharing it. replay.log contains console progress.

A completed run establishes that this particular workload finishes.
It does not establish scaling to 110,000 events or superior answers over
a hybrid RAG. Test those separately.
