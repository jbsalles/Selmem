# Creative 64k · offline recall sweep

This experiment measures delivery capacity, selectivity and repetition. It
does not measure creative quality. It makes no requests to a model. The
[30 prompts](briefs.txt) are the same Creative 30 prompts, frozen here so
the offline experiment also works on the pre-acquisition branch.

## Run on Lifetime 001

Run from the repository root with stable Rust, cached locked dependencies
for both Cargo manifests, the SQLite development library, Bash, jq 1.6+,
GNU coreutils, awk and tar. Close all database writers first.

```bash
bash experiments/vangogh-realistic/run-creative-64k.sh
```

By default the launcher uses
`experiments/vangogh-realistic/results/lifetime-001`. Set `LIFETIME_ROOT`
for another **location of this same run**. Keep the following files together.

- `replay/memory.sqlite` with SHA-256
  `99209884d0628be932ab9907659e28b0fd7938cabad18d0b7e99240e655365be`
- `replay/summary.json` and `replay/identity.json`
- `corpus/stream-mixed.jsonl` for the attributed BM25 control

The launcher refuses sidecars, wrong snapshots and existing destinations.
Never delete SQLite sidecars to pass a check. Run tests on a disposable
fixture first, then open a verified byte copy of the closed database using
the paged backend. The lab checks the detached clock, 903 nights, 11,151
events, 8,966 traces, archive and axiom counts, and stream identity. Both
the working copy and source must retain their original hash. There is no
historical replay, sleep, ingestion or checkpoint of Lifetime. The private
scratch area needs room for a full copy plus the rendered text files.
For another run, set `CREATIVE64_RUN` to a new directory.

## Experimental design

Thirty briefs × five ceilings (4,000, 8,000, 16,000, 32,000 and 64,000
cl100k_base tokens) × 23 conditions = **3,450 measurements**. Each budget
applies only to the notes. There are no extra generations. The two
controls are empty notes and BM25 on the attributed original stream.

Each of associative, recursive and propagation has seven variants.

| Variant | Projection |
| --- | --- |
| legacy | Creative 30 readout and historical whole-item packer |
| expanded | More candidates and wider structural waves, plain narratives |
| rich | Expanded pool with reconstruction details and parent links |
| conditional | Rich plus abstention on weak direct support |
| abstract | Rich with indirect stories replaced by structural analogies |
| inhibit | Rich with repetition control |
| full | Rich with all three switches |

Keep the direct search at 512 candidates per lane, with the same access
gates and 12,500 episode ceiling. The expanded mode explores up to 48
parents per wave instead of 6, 512 structural candidates per parent
instead of 32, and up to 64 per parent/reason instead of 2. Wave limits
rise from 24/12/6 to 1024/512/256. Associative uses one wave, the other
two modes use up to three. Structural candidates still exclude latent,
suppressed, retired, normative, verbatim and non-episode traces. Each
branch retains the existing independent eligibility and observation checks.

The six expanded projections reuse a single frozen pool per brief and
mode. Prefix packing preserves complete notes, order and ancestry. It
stops at the first note that would exceed the cap, then verifies the
joined text. The legacy and BM25 controls preserve their historical
skip-to-fit behavior. This packing difference can also affect comparisons
under a tight cap. No padding, automatic switch to raw records, or attempt
to override forgetting is made to fill unused space.

## Library API

```rust,ignore
let pool = book.creative_pool(brief, 12500, selmem::CreativeMode::Recursive);
let policy = selmem::CreativePolicy::full();
let ctx = pool.render(policy, 64000, |text| bpe.encode_ordinary(text).len());
let notes = ctx.text;
```

The existing `remember_creative_with` API, factual readout and persistence
format retain their defaults. This new API is opt-in. The offline lab uses
the local hash embedder and rule narrator. A caller with custom plugins
retains its own configuration. Treat the pool and model notes as private.
Discard the pool after the query or any change to the memory state.

- **Enrichment** keeps the reconstructed narrative and separates a distinct
  retained core at fidelity ≥ 0.5, recorded action/outcome where available,
  a distinct tentative interpretation at confidence ≥ 0.5, and perspective.
  A link identifies its parent and relative time. Metadata is never stored
  back in a trace. Temporal or affective connections imply no causality.
- **Conditional recall** requires two distinct filtered prompt terms across
  direct cores, or one for a single-term prompt. Zero terms cause abstention.
  Indirect material cannot authorize its own delivery. This is a lexical
  support heuristic, not a learned estimate of creative benefit.
- **Associative abstraction** keeps direct anchors. For indirect items it
  uses closed-vocabulary relationship, relative time, affect, stake, bearer
  and loss descriptions. Observed effects can distinguish repeated actions
  with different outcomes from different actions with a common outcome.
  No child narrative, name, free-text reading or raw action is interpolated.
  This is a structural template, not anonymization of the whole prompt.
- **Inhibition** drops exact duplicates, core-term Jaccard similarity ≥ 0.72,
  or a fourth occurrence of a non-query content term of at least four
  characters. Identical abstract patterns also compete. Children of a
  skipped parent are omitted and counted separately. No long-term decay
  or suppression state changes. The thresholds are experimental.

## Read the results

The default destination is `experiments/vangogh-realistic/results/creative-64k-001`.

- `metrics/summary.tsv` contains 115 condition/budget rows. Counts such as
  gated, truncated and changed are out of 30 briefs. Changed compares an
  expanded block to legacy, rich to expanded, and the remaining ablations
  to rich at the same budget. Controls without a comparator report zero.
- `metrics/sweep.json` gives per-cell context hashes, actual token counts,
  selected items by depth, direct support, inhibited items and descendants,
  route reasons and convergent selections for the expanded arms. A zero
  policy counter on a legacy control means the policy was not applied.
  Narrative tokens sum standalone retained narratives before extra labels,
  ignoring separators and excluding replaced analogies. They distinguish
  increased story content from the cost of rendering relationships.
- `private/<sha256>.txt` stores each distinct rendered context locally.
  It may contain original correspondence or conversation excerpts.
- `creative-64k-metrics.tar.gz` includes only the input metadata, completion
  flag, detailed metrics and summary. It excludes text, the database,
  credentials, the raw stream, and trace identifiers.

Check abstention and actual volume before choosing a generation study.
A flat token curve can mean candidate exhaustion or inhibition. A larger
block alone does not establish a creative improvement. For a downstream
comparison keep matched briefs, distinguish identical blocks and measure
delivery length separately from output quality.
