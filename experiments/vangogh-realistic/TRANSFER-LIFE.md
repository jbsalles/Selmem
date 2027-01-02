# Does an association follow a change in experience?

This offline Rust experiment extends [Associative life](ASSOCIATIVE-LIFE.md) on SelMem
`cdc2678f552aeeef9a0f56238230fc0e5b7b715e`. Only the experiment changes. It measures
which sources the public creative recall path pairs before a model writes anything.
No HTTP calls, embeddings, workshop feedback or external judge are used.

## Counterfactual lives

The twelve synthetic cases in [scenes.txt](src/bin/transfer-life/scenes.txt) each
have an anchor A, two possible partners B and C, and a new design brief. In one
life B usually produces an effect like A's. In its twin C does. The two objects
exchange outcome clauses in each round. The twins have identical word counts
per word across the diary, event slots, input IDs, salience schedules, final
observations and questions. Local co-occurrences change by design.

For example, after a series of tests, observatory shutters usually made a bright
arc widen. Paddles usually made white bands widen and petals made a slit
contract. The twin swaps the last two consequences. In both lives the final
observations are identical.

> When the observatory shutters shifted, amber flecks drifted.
> When cobalt paddles separated, narrow stripes appeared.
> When lilac petals folded, tiny beads scattered.

The open brief is “Design a silent observatory installation that makes amber
flecks seem to breathe for a child who cannot reach the controls.” The cued
version adds “Available materials include cobalt paddles and lilac petals.”
A match must pair the first observation with the second in one life and the
third in the other. The expected partner reflects the experimental history.
It is an assumption about what might be useful for the brief.

Each life spans 217 simulated days. There are six trials per object, five
consistent and one contrary, followed by a failed trial for each object.
Failures are described in the text. No structured verdict is supplied. These
21 events fall on days 9–145. Three new, distinct observations follow on days
161, 168 and 175 in varying order. The three objects recur by name across
trials. The final anchor and each alternative have disjoint content words
under the test tokenizer. The brief is withheld until readout.

All 24 focal events, including failures, receive the same high salience
(self-relevance 0.85, arousal 0.7, permanence 0.9), as do background slots
divisible by 7 or 31. This favors retention of focal events. Other slots use
the creative-transfer diary. Each day ends in sleep, with deep sleep every
seventh day. The full diaries have 1,085 events and 101,472–101,535 input
tokens by day 210 (sum of cl100k_base event lengths). The 24 quiet controls
keep the same focal episodes and calendar with much less background.

| History | Lives | Variation |
| --- | ---: | --- |
| varied | 24 | Six settings per object, three sentence forms, one shared content word in the usual effect |
| repeated | 24 | Same setting and wording of the input clause across six trials |
| paraphrase | 24 | Varied settings with a reworded usual effect for the partner, removing the shared content word |
| quiet | 24 | Varied with only background slots divisible by 28 retained |
| balanced | 12 | Three matching and three opposing outcomes per alternative, no designated winner |

Each numbered job has one history. The seed is 8400 plus the zero-based case
index. In balanced histories the two partners are equally frequent matches,
though order and wording may still favor one. The repeated condition tests
the existing requirement for distinct supporting inputs. The paraphrases
were written by hand. They also change the vocabulary and sometimes the
physical detail of an effect.

## Readout and diagnostics

Both checkpoints are saved before any query. At each checkpoint the experiment
opens the book, enables expanded associative search and role matching, then
uses read-only recall and cancels the draft. It checks creative statistics and
limits each serialized context to 6,144 tokens and 32 episodes. The narrative
modes are off (`baseline`), syntax only, learned, rotated continuations within
context, and shared continuation only. Baseline still uses associative search.
The first pass tested open and cued briefs. Two exploratory follow-ups reverse
the order of the materials or supply only their two descriptors (`tags`, e.g.
“cobalt and lilac”). The latter still point directly to the final observations.

- `results.csv` contains 108 lives × 2 checkpoints × 4 briefs × 5 modes.
  Days, prompts, modes and twins reuse the same cases. There are 12 case
  groups, far fewer than the 4,320 rows.
- `side` is the intended partner, 1 for B, 2 for C, 0 for balanced. `pick`
  classifies the leading creative pair by source trace IDs in either order.
  Zero means a different pair or no pair. `any_episode_pick` also accepts
  earlier trials of the same two objects. `link_b` and `link_c` require
  numbered workspace citations containing the two full final observations.
  `shared` identifies any rendered shared-result suggestion.
- `kept` records admission. `active` requires an active, unsuppressed,
  non-retired trace. `rank` is one-based in the eligible or zero-anchor
  subset of the candidate dump, blank if missing. It approximates the
  256-row cutoff of one nomination route. Other gates can intervene.
  `visible` checks for the exact text in episodes or the workspace and
  `ws` checks the workspace alone. Missing text can also reflect rewriting.
- `summary.json` groups by day, brief, history and mode. The strict paired
  endpoint `both_correct` requires the appropriate change in both twins.
  `linked_both_correct_only` additionally diagnoses whether each workspace
  links only the intended alternative among the two, scored separately.
- `overlap.csv` is a post-hoc check for a lexical shortcut. It has privileged
  access to all three names and every raw event up to the checkpoint. For
  each object, count each distinct word of at least four letters once per
  event mentioning that object, excluding the three names. Compare the dot
  products of A's word counts with B's and C's. A tie yields zero. This
  diagnostic never enters memory or competes under the recall budget.

## Frozen pilot

Day 217, learned mode. Exact counts refer to individual lives. A successful
twin pair requires both exact choices. The last column relaxes the source
requirement for both objects and counts individual lives.

| History and brief | Exact | Opposite | Other or none | Successful twins | Any episode correct |
| --- | ---: | ---: | ---: | ---: | ---: |
| Varied, open | 0/24 | 0 | 24 | 0/12 | 10/24 |
| Quiet, open | 0/24 | 0 | 24 | 0/12 | 15/24 |
| Varied, cued | 23/24 | 1 | 0 | 11/12 | 23/24 |
| Varied, reversed | 23/24 | 1 | 0 | 11/12 | 23/24 |
| Varied, tags | 23/24 | 1 | 0 | 11/12 | 23/24 |
| Quiet, cued | 23/24 | 1 | 0 | 11/12 | 23/24 |
| Repeated, cued | 0/24 | 0 | 24 | 0/12 | 0/24 |
| Paraphrase, cued | 1/24 | 1 | 22 | 0/12 | 13/24 |

The same counts held on day 210. In varied cued lives the reversed and tags
follow-ups reproduced every strict choice, including the dockside error in
job 010. The 11 successful pairs also had the expected exclusive workspace
links. Shared-only matched the strict result. Baseline and syntax each had
24 other or missing choices. Rotating continuations gave one correct, one
opposite and 22 other or missing choices. In balanced cued lives, learned
mode still selected a designated alternative and suggested a shared result
in all 12 cases. Such a suggestion alone gives no assurance of a clear winner.

In varied open lives all three observations remained active. Both potential
partners ranked 400–424 on day 217 and neither appeared verbatim in any of
the 24 workspaces. In quiet open lives both ranked within 256 every time
and neither appeared verbatim in a workspace. The cutoff alone cannot
explain the failure. Older trials can still be selected. With either object's
descriptor supplied alongside the other's, the system can locate the final
scenes and use the regularity in past word continuations.

The lexical check picked the intended object in 24/24 varied, repeated and
quiet lives each, and the opposite in 24/24 paraphrased lives. In particular,
the opposing effect shares exact wording with the anchor's rare exception.
Equal aggregate word counts do not remove local lexical shortcuts. These
results support cue-dependent selection in a constructed history. They leave
open spontaneous discovery, semantic generalization and creative quality.

## Reproduction

From the repository root with dependencies cached, choose a new directory.
The worker count can be 1–16. Omit `--offline` if Cargo needs to download
dependencies for the first build.

```sh
manifest=experiments/vangogh-realistic/Cargo.toml
cargo test --manifest-path "$manifest" --release --locked --offline \
  --bin transfer-life --bin associative-life --bin creative-transfer
cargo run --manifest-path "$manifest" --release --locked --offline \
  --bin transfer-life -- run "$HOME/selmem-transfer-life-001" 6
```

For the supplied archive, extract in a new directory and verify before
rewriting any reports. Run the following from the repository root.

```sh
manifest=experiments/vangogh-realistic/Cargo.toml
work=$(mktemp -d)
tar --zstd -xf "$HOME/Downloads/SelMem-transfer-life-audit.tar.zst" -C "$work"
(cd "$work/frozen" && sha256sum -c SHA256SUMS)
cp -a "$work/frozen" "$work/replay"
cargo run --manifest-path "$manifest" --release --locked --offline \
  --bin transfer-life -- score-all "$work/replay" 6
for file in results.csv summary.json overlap.csv; do
  cmp "$work/frozen/$file" "$work/replay/$file"
done
```

Use `report DIR` to validate the stimulus logs, twin word multisets, book
digests, prompts and output limits and rebuild the three aggregates from
existing readouts. `train-all DIR WORKERS` creates only the histories.
`score-all DIR WORKERS` overwrites readouts and reports. Individual jobs
use `train DIR INDEX` (new job directory in an existing root) or
`score DIR INDEX` with indices 0–107.

The archive includes the diary logs, two vaults and readout per job.
Training and scoring were separate builds while the readout was developed.
Their executable digests are recorded in train.sha256 and score.sha256.
The final CLI was reformatted afterwards. Two full four-brief passes on
the frozen books gave byte-identical readouts. The original two-brief
measurements were unchanged. Fresh training can change trace ID prefixes,
context token counts and hashes even with the same seed. A fresh check of
job 000 reproduced choices, ranks, visibility and links despite those
differences. Use the supplied books for exact replay.

## Propagation through predicted outcomes

This second readout uses exactly the same observations and checkpoints. To opt in
on a live Adaptive memory, set these session options after opening the book.

```rust
memory.set_associative_search(true, true)?;
memory.set_narrative_search(selmem::NarrativeSearch::Learned)?;
memory.set_associative_propagation(true)?;
```

The last switch defaults to false. It can be turned off between turns.
It affects creative pair nomination and delivery. Ordinary co-recall,
encoding, decay, sleep, factual retrieval and the vault format are unchanged.
No prediction is stored as a new event.

### How the activation moves

1. Keep the existing priority for observed effects and protected evidence.
   Take at most 16 eligible, query-anchored seeds from the ordinary narrative
   shortlist with at least half the leader score.
2. Within each context and scope, use the existing leave-one-out predictions
   from at most 2,048 accessible observations. For an input word and a
   predicted continuation, an edge carries positive smoothed lift times
   one minus the marginal rate. Use the maximum across input words. Both
   observations must predict a term absent from their own text as parsed.
3. Follow a seed to that missing term and back to observations predicting it.
   For a term with d incident observations (including the seed), multiply
   the two edge weights and divide by sqrt(d - 1). Skip d outside 2–64.
   Take the strongest path per seed and partner. Stop after this wave.
   The limit and normalization are engineering choices for controlling
   generic terms. They have not been independently calibrated.
4. Intersect the reached IDs with the full original ranking in one pass.
   A zero-anchor partner can qualify beyond the first 256. Require distinct
   evidence and disjoint inputs under the shared-continuation rule. Retain
   the existing scope, echo, access and length checks. Multiply the path
   signal by seed score, partner access and partner fidelity. Ties follow
   original seed and partner order. Without a positive path, continue
   ordinary nomination.
5. The winner goes to the existing pair review. If the reviewed shared
   partner fell outside the workspace scan, it can replace one non-seed
   candidate within the existing cap. The final workspace and serialized
   token budget still apply. The original ranks stay visible in the dump.

### Results on the same books

Each column counts exact source pairs in learned mode on day 217. The
paired score requires both twins to select the right partner. The same
strict scores held on day 210.

| History and brief | Off | On | Both twins off | Both twins on |
| --- | ---: | ---: | ---: | ---: |
| Varied, open | 0/24 | 24/24 | 0/12 | 12/12 |
| Quiet, open | 0/24 | 24/24 | 0/12 | 12/12 |
| Varied, cued | 23/24 | 24/24 | 11/12 | 12/12 |
| Varied, reversed | 23/24 | 24/24 | 11/12 | 12/12 |
| Varied, tags | 23/24 | 24/24 | 11/12 | 12/12 |
| Repeated, open | 0/24 | 0/24 | 0/12 | 0/12 |
| Paraphrase, open | 0/24 | 1/24 | 0/12 | 0/12 |
| Paraphrase, cued | 1/24 | 1/24 | 0/12 | 0/12 |

On the 24 varied open lives, both alternatives still ranked 400–424 on
day 217. Every selected pair also appeared as an exclusive workspace link.
For example, the same observatory brief now brings back the cobalt paddles
in job 000 and the lilac petals in job 001. Neither partner is named in
that brief. Shared-only also reached 24/24. Baseline, syntax and rotated
continuations each scored 0/24. Recovery in quiet lives, where the partners
were already inside the first 256, is consistent with the effect of scoring
competing paths as well as reaching more candidates.

Important negative results remain. In paraphrased open lives one exact
choice was correct, one was reversed and 22 were other or missing pairs.
With cues and the looser any-episode measure, the number correct on
paraphrased lives dropped from 13 to 11 on day 217. In balanced open lives
the shared-result suggestion rate rose from 7/12 to 12/12 despite equal
support. None of the 12 selected pairs linked the designated final scenes.
This is selection of other sources, not evidence of abstention.

These are repeated observations from 12 synthetic cases used in development.
Lexically different final scenes can now be linked when earlier observations
supply a recurring result word. The experiment does not demonstrate transfer
across equivalent meanings, calibrated confidence or increased originality.

### Replay both settings

Use a fresh directory. The propagation audit contains the original books
under `off/` and the corresponding propagated readouts under `on/`. Use the
original books for both settings. No model or network service is required.

```sh
set -eu
manifest=experiments/vangogh-realistic/Cargo.toml
work=$(mktemp -d)
tar --zstd -xf "$HOME/Downloads/SelMem-propagation-audit.tar.zst" -C "$work"
(cd "$work" && sha256sum --quiet -c SHA256SUMS)
for mode in off on; do
  cp -a "$work/off" "$work/run-$mode"
  action=score-all
  if [ "$mode" = on ]; then action=spread-all; fi
  cargo run --release --locked --offline --manifest-path "$manifest" \
    --bin transfer-life -- "$action" "$work/run-$mode" 6 > "$work/$mode.json"
  for file in results.csv summary.json overlap.csv; do
    cmp "$work/$mode/$file" "$work/run-$mode/$file"
  done
done
```

Use `spread DIR INDEX` for one job. Each scoring operation replaces the
corresponding readouts. `report` rejects a mix of on and off jobs. Off
retains the original CSV schema. On adds a trailing propagation column.

## Functional equivalence from downstream observations

This opt-in experiment asks whether two different predicted outcomes can
support the same use. It compares what followed them in other observations.
The equivalence is local to the current context and scope. No relation is
saved as a fact, written into the archive or reinforced by the readout.

```rust
memory.set_associative_search(true, true)?;
memory.set_narrative_search(selmem::NarrativeSearch::Learned)?;
memory.set_associative_propagation(true)?;
memory.set_functional_equivalence(true)?;
```

The last switch is off by default and must be set again after reopening.
It applies only to Adaptive Learned mode with expansion and propagation.
The other narrative modes retain their previous semantics.

### Rule

The organ rebuilds a small graph from the same eligible observations as
the narrative model. Only parsed dependency clauses supply evidence for
the extra path. The unit of comparison is the full sorted set of retained
content terms in a clause, subject to the existing parser's eight-term limit.

1. Find a predicted outcome X whose terms are absent from the source
   episode. Each term must qualify under the existing leave-one-out
   estimator. Require at least one source cue with two distinct observed
   input clauses yielding the whole set X. Use the smallest of the term
   prediction weights.
2. Collect distinct successor clauses from observations where X occurs
   inside the input clause. Ignore inputs matching several eligible
   outcomes. Repeated copies of a successor count once. Use the
   lexicographically first input as the representative for each successor.
3. For disjoint X and Y in the same scope, require at least two matching
   successor sets with disjoint vocabularies and different input clauses
   on each side. Require Jaccard similarity of the two successor collections
   of at least two thirds. This constrains conflicting evidence.
4. Connect sources predicting X and Y only when their inputs are disjoint
   and neither endpoint contains terms from either effect. Scale the product
   of the two prediction weights by 0.75 times the Jaccard similarity,
   divided by the square root of the combined predictor count minus one.
   Bound fan-out at 64 and keep the strongest path. The thresholds are
   experimental choices. There is no transitive closure.
5. Apply the propagation review, scope, independence, access and budget
   checks. A direct shared prediction takes precedence in the wording
   of a suggestion. The indirect flag counts rendered indirect suggestions,
   not every candidate influenced by this path.

### Original pilot and controlled extensions

First, replay the 108 unchanged books. At days 210 and 217 all 4,320
original measurement rows matched propagation alone after excluding
the new columns. No indirect suggestion was rendered. Open paraphrase
recall remained 1/24 at day 217. The old diaries did not supply the
necessary matching downstream observations.

Next, branch the 24 day-217 paraphrase books three ways. Each branch
adds 70 observations over 14 days. Six equally salient apparatus trials
on days 218–223 take the place of routine diary slots. The other 64
observations are ordinary background events. Sleep continues as before.
The three variants share initial state, slot order, vocabulary counts
and final briefs. They exchange the consequences of the apparatus trials.
The six new trials contain none of the three object names. No prompt,
answer, expected partner or branch label is sent to the memory during intake.

For example, the original shutters predicted a widening arc and one rival
predicted an expanding circle. In the aligned continuation, observing
either effect in different settings was followed by a gate unlocking and
a paper seal rupturing. The other effect led to a siren and a pump. In the
swapped continuation the rival effects exchange these consequences. In
the split continuation each rival shares one consequence with the anchor.
These are constructed apparatus responses, not physical laws.

The registered source IDs still designate the original three observations.
The expected partner is defined by the downstream assignment, so the
swapped branch reverses the old target. Split has no designated winner.
The following counts are for open recall on day 231. The same strict
counts held on day 224.

| Outcome | Propagation | With equivalence | Rotated control |
| --- | ---: | ---: | ---: |
| Aligned, exact pair | 1/24 | 23/24 | 0/24 |
| Swapped, exact pair | 1/24 | 23/24 | 0/24 |
| Both assignments correct for one starting book | 0/24 | 22/24 | 0/24 |
| Correct object with any episode across both assignments | 24/48 | 48/48 | 14/48 |
| Split, any designated final pair | 2/24 | 2/24 | 0/24 |

All 46 correct choices also had the expected workspace link. In jobs
005 (swapped) and 041 (aligned), recall selected a jammed trial of the
right object instead of its final scene. The split readouts were identical
to propagation alone for both briefs and both days. No indirect suggestion
appeared there. Other association paths still proposed earlier trials.
The rotated control changes the original prediction mapping and does
not enable the equivalence path. Propagation alone is the matched ablation.

There are only 12 synthetic cases, each with two starting histories.
The 864 extension rows reuse histories and prompts. They cannot establish
a general creative advantage. The original effect phrases recur in the
follow-up inputs, and the downstream clauses deliberately reuse words.
This tests transfer through learned intermediate relations. It does not
show that the agent understands unseen synonyms or recognizes equivalent
effects without supporting experience.

### Replay the equivalence audit

From the repository root with dependencies cached, run the following
on a writable copy. The archive contains both generations of checkpoints,
the case logs, workspace outputs, aggregate files and checksums. The
parent scoring command replaces only parent readouts. The extension
command reopens the existing child checkpoints without retraining.

```sh
set -eu
manifest=experiments/vangogh-realistic/Cargo.toml
work=$(mktemp -d)
tar --zstd -xf "$HOME/Downloads/SelMem-equivalence-audit.tar.zst" -C "$work"
(cd "$work" && sha256sum --quiet -c SHA256SUMS)
cp -a "$work/books" "$work/replay"
cargo run --release --locked --offline --manifest-path "$manifest" \
  --bin transfer-life -- equiv-all "$work/replay" 6 > "$work/summary.json"
cargo run --release --locked --offline --manifest-path "$manifest" \
  --bin transfer-life -- reread-all "$work/replay" 6
for file in results.csv summary.json follow.csv; do
  cmp "$work/books/$file" "$work/replay/$file"
done
```

To generate fresh extensions, use `follow-all DIR 6` on a copy of the
original 108 jobs without child directories. Use `equiv`, `follow` or
`reread` with DIR and a job number for individual runs. The latter two
require a paraphrase job. Follow creates new branches and refuses to
overwrite existing ones. As before, new training can change trace IDs.
The audit's follow.sha256 identifies the extension generator and
reread.sha256 identifies the final reader after strengthening the whole
outcome support check. Both passes gave identical extension CSV files.

In follow.csv, original is the historical partner. Expected is 1 for B,
2 for C or 0 for no target. A pick of 0 means other sources or no pair.
The any_episode_pick column also accepts earlier trials. Compare equiv
and spread on the same job, branch, day and brief. The indirect column
indicates the wording of the rendered hypothesis.
