# Does an agent learn which associations to try?

Offline extension of [Creative Transfer](CREATIVE-TRANSFER.md) at 62012be. This experiment uses the existing Rust engine, including its creative planner, ten operations and trial ledger. It changes no engine settings for reinforcement, no retrieval code, no co-recall flags and no storage format. No model, network service, vector download or API key is used by the experiment.

## Running

Use a fresh private output directory on Linux. Allow about 1.2 GiB for text checkpoints. From the repository root with the dependencies already cached, run

```bash
set -e
umask 077
cd experiments/vangogh-realistic
cargo test --release --locked --offline --bin associative-life --bin creative-transfer
cargo run --release --locked --offline --bin associative-life -- run "$HOME/selmem-associative-life-001" 4
```

The last argument sets the number of child processes. Each job isolates the engine clock and ID counter. A fresh run needs a new directory. For a single job use `job EXISTING_PARENT 0` with an unused job index from 0 to 95. To re-evaluate existing frozen books use `score DIR INDEX` and `pairs DIR INDEX`, then `report DIR` after all 96 jobs. Each command replaces the arguments following Cargo's double dash. Keep the same binary and the original snapshots. The engine includes process IDs in trace IDs, which influence the order of incubation. Starting over with the same seed can produce different prompts. The strongest comparison uses interventions on exactly the same saved book.

## Training

The 12 cases and four histories A through D use the original diary generator. A has both useful observations, B only the older one, C only the later one and D two incidental replacements. Each of the 48 streams is played under two opposing inspection rules. Both versions use five events per day, 217 days, weekly deep sleep and the original commission at day 211. The brief and its revision never enter training. The diary digest excludes the extra workshop experience.

On days 7 through 196, once a week, seven practice requests rotate four times. The learner uses `plan_creative_with` with all three strategy options and a single selected intent. If no intent is delivered, no trial or result is invented. Otherwise the workshop takes only the selected operation and the two retained source cores. It never consults a case number, life, expected solution, source slot, archive or evaluation score to grade an action.

Each core yields a 16-cell stencil. Odd alphabetic word lengths mark ink and even lengths leave a blank. Short patterns repeat. The press implements each available engine operation as a fixed transformation on these two stencils. For example abstraction keeps common marks and recombination overlays the two plates. The sparse press accepts 1–7 inked cells and the dense press accepts 9–15. Completely blank, half-full and saturated prints fail both inspections. The same operation can pass or fail depending on its sources. This artificial mapping creates an inductive bias toward some operations under each rule. It tests adaptation to consequences, not the semantic merit of an analogy.

The learner receives the measured outcome via `record_creative_result`. Only admitted trials receive credit. Its witness receives the same executed action, effect, trade-off and result via `record_action_result` without creative credit. The witness is a replay control, not a second independent policy choosing training actions. Nights and subsequent choices can amplify differences. Native trial updates concern operations in general and, when retained with the matching operation, individual cached hypotheses.

## Evaluation

After 14 and 21 days without practice, each book undergoes the original five incubation cycles and a save/load round trip. All queries are read-only with 32 episodes and a 6,144-token ceiling. Four unseen print requests per checkpoint test the planner under the learned rule. A repeated pair means the same two trace IDs in either order. The denominator includes abstentions. The second test uses the ordinary Adaptive route for the original brief on day 210 and the revised brief on day 217.

Two direct interventions use only temporary copies of the learner's own v3 text snapshots.

* `neutral` resets expected rewards per operation to zero while preserving attempts, successes, fatigue, cached hypotheses, pair outcomes and trial history.
* `no_pairs` removes application and success counts on retained hypotheses for the transfer test. This also removes the curiosity discount for repeated use. The global preferences and ledger stay intact.

The first intervention tests immediate use of a preference. The second tests the combined use of pair counters. Neither reverses effects of earlier learning on which hypotheses survived. The same-book comparisons avoid confounding by different trace IDs.

## Outputs and interpretation

* `results.csv` contains 192 rows, one per diary, inspection rule and checkpoint. The two source columns require exact sentences in delivered narratives or workspace text. Workspace coverage requires both sentences there. Link detection resolves the numbers in an explicit imagined link to both source notes, even in reverse order. A link in D connects neutral observations.
* `summary.json` reports workshop and transfer counts, including the two press rules separately. Signed workshop differences are grouped by the 12 cases. Probes, counterfactual histories, inspection rules and checkpoints from the same problem are dependent.
* `audit.json` includes the practice records, actual masks, selected sources, admissions, probes, prompt hashes, workspace texts and counters by job. Checkpoint hashes and diary digests are retained for audit.

The four workshop probes use new wording but may recall familiar traces. Workshop success only measures print acceptance under these artificial rules. Transfer links are diagnostics of delivered memory. Neither measure establishes higher originality or usefulness of generated answers.

## Paired judgment replay

This opt-in experiment asks whether knowing *which two experiences worked together* can improve subsequent choices while keeping the selected operation fixed. It reuses the 96 original learner histories and the original v3 text books. Only readout changes. Training, the witness, the sleep schedule, the available stencils and the original operation preferences are frozen. The ordinary CLI still runs the original experiment.

From this crate, point `books` to the directory containing the numbered jobs (00 through 95) from the original run. For the archived run this is the extracted `trained` directory. Each job needs its unmodified run.json, result.json and two learner vaults.

```bash
books="$HOME/trained"
out="$HOME/selmem-judgment-001"
cargo test --locked --offline --release --bin associative-life
cargo run --locked --offline --release --bin associative-life -- judge "$books" "$out"
```

The output must be new. A worker verifies the frozen book hash, replays the original prompts and requires exact agreement on their pilot diagnostics and workshop probes. It then tests two interventions on the same book. To repeat one job, pass `judge-job BOOKS OUT INDEX`, then `judge-report OUT` to aggregate the complete set. Results include all probes and workspace texts in the numbered JSON files, plus results.csv and summary.json. The summarizer rejects changes of operation or abstention on a workshop probe.

### Learning and the control

The native ledger keeps accepted or rejected outcomes by trial key and operation. It does not contain the two source IDs. Cached hypotheses remember counts only under matching operations, and they can disappear. In this pilot 968 of 1,555 executed trials used their original incubated operation. An uncached trial can still update the operation preference.

Use `set_pair_judgment(true)` before recording a new session. The last 128 admitted trials can supply pair provenance, independently of incubation. No extra text is stored. The opt-in setting and bindings are session-local. Turning it off drops bindings. On reopen use `bind_pair_trial(source, observation, ids)` in chronological order with a trusted host log of executed actions. The ledger checks the trial key and supplies the operation and verdict. It cannot verify the historical ID assignment. Never reconstruct missing bindings from an expected answer. In this replay run.json supplies those IDs. A rotated control moves whole source pairs by one place within each operation, leaving all trials and their outcomes unchanged. Repetitions and singletons can make this control partially identical to the real assignment.

During Adaptive creative recall each example requires both traces to be accessible, independently sourced and compatible in scope. Corresponding endpoints must have the same scope facets. The similarity of an exact trace is 1. Otherwise use the Jaccard similarity between sets of up to 48 core words of at least four bytes containing a letter. Require two words in common and similarity of at least 0.25. Multiply the two endpoint similarities. An unrelated partner therefore receives no credit from this term. This is a lexical approximation of resemblance. The existing per-source signal is still present in all three arms.

For joint weight w and outcomes y in {-1, +1}, multiply the ordinary score by `1 + 0.25 * sum(w*y) / (2 + sum(w))`. The two pseudo-observations shrink noisy estimates. Before an operation exists the functional proposal compares the two orientations and retains the stronger match. The planner, when free to choose a pair, keeps the winning operation and compares ordered alternatives scoring at least 80% of the leading score. It uses only trials of this operation. Existing eligibility, review and delivery checks still apply. The inspection simulator scores alternatives only after the choice. Its pass criterion, source slots, case IDs and test labels are unavailable to the ranker.

### Frozen pilot results

| Day | Original | Real pairs | Rotated pairs | Pairs changed vs original | Recovered / lost |
| --- | ---: | ---: | ---: | ---: | ---: |
| 210 | 164/384 | 181/384 | 163/384 | 114 | 17 / 0 |
| 217 | 177/384 | 193/384 | 182/384 | 104 | 16 / 0 |

Counts of changed pairs use unordered trace IDs. On day 217 only 83 choices changed the unordered stencil values. The planner abstained in 136 probes. Of the 71 remaining original failures, 32 had a passing alternative in the inspected shortlist. Real bindings recovered 16 of those. All 16 recoveries used ConstraintTransfer in the sparse workshop, from exactly the same original ordered stencil values (36014, 63095). Five reversed those values. Seven of the twelve case groups improved, five tied. The dense workshop stayed at 119/192. The repeated cases, prompts and stencils are dependent.

For the revised creative briefs, both useful sources appeared in 24/24 histories and shared a workspace in 11/24. Explicit useful links stayed at 5/24 and links in neutral histories stayed at 6/24. On day 210 useful links fell from 7 to 6. This is narrow evidence of a change in pair selection. It does not establish improved creative transfer or originality.

Day 217 also gives a diagnostic of reach. In 32 out of 71 failed non-abstaining decisions an alternative passed inspection in the fixed-operation shortlist. Of these, 17 used ConstraintTransfer and 15 used Juxtaposition. The ranker recovered 16 and zero respectively. For 11 of those 15 Juxtaposition probes, no candidate received a non-neutral multiplier. A score of one can reflect either missing evidence or balanced evidence. In the 39 other failures even perfect selection among inspected alternatives would not have sufficed. This calculation uses inspection after the choice, not an additional training signal.

## Candidate expansion and functional roles

This is a readout intervention on the same frozen learners. It does not retrain the 96 lives or change the diary, sleep, inspection rules or episode limits. The engine switches default to off, apply only to Adaptive and must be set again after reopening. For an online learner enable pair judgment before practice, then call `memory.set_associative_search(true, true)?`. A historical replay binds the recorded source IDs instead. Actions with explicit effects can also participate without workshop trials.

Run from the root with a fresh output directory and cached dependencies. The input directory must contain the numbered learner vaults, run logs and result logs from the original experiment. The supplied replay archive includes these under `trained/`.

```bash
cargo run --manifest-path experiments/vangogh-realistic/Cargo.toml \
  --locked --release --offline --bin associative-life -- \
  explore "$PWD/trained" "$PWD/search-replay"
```

All arms use the prior pair judge. Each learner is opened once per checkpoint after checking its digest. Every arm rebuilds its bindings from the same pre-commission practice. Four held-out probes and one commission are read without credit. Use `explore-job BOOKS OUT INDEX` for one missing job and `explore-report OUT` to aggregate a complete run.

| Arm | Candidate expansion | Functional roles | Trial provenance |
| --- | --- | --- | --- |
| paired | off | off | recorded |
| expanded | on | off | recorded |
| roles | off | on | recorded |
| combined | on | on | recorded |
| placebo | on | on | rotated within operation |

### What changes

The waking planner keeps the usual nominations. With expansion, a direct word match on a rendered source can anchor an additional search without a shared task facet. The planner divides at most 512 directed attempts among up to 32 anchors, preferring new cores and distinct cues after its usual partners. An attested relation has priority among extra partners when both switches are enabled. The existing winning operation constrains new competitors when a winner exists. The shortlist floor drops from 80% to 60% of the leading score. These are joint changes to generation and admission, so the expansion comparison does not isolate either one alone. The automatic recall path also samples up to 96 observations by learned cue before allocating 32 places.

The role model is rebuilt from accessible trial endpoints. It indexes each operation, source position, retained core and context against its other partners. A and B can substitute if they worked with the same independent third partner X in that position. The current and historical opposite endpoints cannot serve as X. Failures count against support and two failures cannot create a bridge. Both endpoints still need support. No transitive closure, new concept list or verbatim archive lookup is involved.

A second route uses explicit action records with observed excerpts. Two distinct actions can share an outcome or an accepted benefit and cost in the same context. An outcome matching another action also suggests a directed chain. For both switches together, a relevant anchor can nominate an active partner with zero query overlap. The pair still undergoes scope, accessibility, independence, review, evidence and budget checks. An imagined link is marked as a question and supplies no factual evidence. Free text alone is never silently converted into an attested effect.

The regression tests vary the accepted benefit with identical narratives, check a common partner with disjoint cores and remove that partner. These test mechanisms under controlled conditions. They do not measure semantic understanding of unannotated scenes.

### Diagnostics

Each CSV row covers four probes and one commission for a single learner, day and arm. `changed_pairs` compares unordered IDs where both arms made a choice. `revived` counts previous abstentions that became attempts. `examined` counts directed attempts before filtering. `shortlist` counts ordered alternatives before rendering. `unique_pairs` counts unordered trace pairs within each shortlist and `stencils` counts distinct printed results within it. These counts are summed across probes. Neither count is a count of independent ideas. `ranking_hash` fingerprints the ordered IDs and judgment multipliers, excluding raw scores. `feasible` counts probes with at least one passing print on the shortlist, regardless of the delivered choice. Inspection only runs after selection. A passing alternative need not fit the final rendering budget. `no_comparisons` and `no_hypothesis` describe overlapping subsets of abstentions.

### Frozen replay results

All 192 baseline readouts reproduce the previous pair-judgment pilot, including the previous probes and serialized workspace diagnostics after omitting the new audit fields. Each row below includes 384 workshop decisions. A and D each include 24 commission readouts.

| Day | Arm | Unordered pairs | Different prints | Feasible | Passed | Abstained | Links A | Links D |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 210 | paired | 2157 | 1010 | 185 | 181 | 164 | 6 | 6 |
| 210 | combined | 2442 | 1169 | 188 | 181 | 164 | 6 | 6 |
| 217 | paired | 2015 | 1052 | 209 | 193 | 136 | 5 | 6 |
| 217 | combined | 2581 | 1349 | 213 | 193 | 136 | 5 | 6 |

The roles-only outputs equal paired and combined equals expanded on every recorded readout, including the ordered shortlist fingerprints. Rotating provenance with both switches enabled yields 163 and 182 passes respectively. This comparison also perturbs the existing pair judge. It cannot attribute any improvement to functional roles.

Only one unordered choice changed per checkpoint. No missed inspection became a pass and no pass was lost. On day 217 three new opportunities used Juxtaposition and one used ConstraintTransfer. Of 55 failed attempts, 20 had a passing alternative, 18 of them under Juxtaposition. The other 35 had no passing alternative in the inspected shortlist. Of 136 abstentions, 16 had zero comparisons and 120 had comparisons without a surviving candidate. All abstentions were on probes one and four.

On the revised A commissions both target sentences were visible in 24/24 readouts and co-present in the workspace in 11/24. Five workspaces linked them. The generator provides ordinary diary observations without explicit action-effect annotations for those scenes. Positive unit controls do not establish that the agent infers function from such text. These are repeated measurements on related synthetic histories. No originality rating or model generation took place.

## Can ordinary narratives teach a functional analogy?

The following experiment reads the 192 pre-existing learner checkpoints. No new diary, practice, annotations, inspection rules or sleep cycles are introduced. To run from the project root after extracting the archive, set `DATA` to its absolute directory, then run

```bash
cargo test --locked --offline --lib --test functional_recall narrative
cargo run --manifest-path experiments/vangogh-realistic/Cargo.toml \
    --locked --offline --release --bin associative-life -- \
    narrative "$DATA/trained" "$DATA/replayed"
cmp "$DATA/narrative/results.csv" "$DATA/replayed/results.csv"
```

The output path must be new. For a partial run, repeat a job with `narrative-job BOOKS OUT INDEX` and aggregate with `narrative-report OUT`. The original `explore` command still runs the preceding experiment. The new comparison uses its combined arm as the reference. Each CSV row covers four probes and one commission. The arm is the unit of intervention, not an independent sample. The same 12 case families recur across histories, inspection rules and days.

### How the readout works

Use `set_narrative_search(NarrativeSearch::Learned)` to turn on the experimental readout for an Adaptive session. The default is Off. This switch is separate from the preceding pair judge and search options. No new state is persisted. Reopening or suppressing a trace changes which evidence can contribute on the next read. The model traverses the available trace collection to find up to 2,048 recent, active, accessible self observations without an explicit action effect. It uses retained claims, never the sealed archive. It deduplicates observation and archive IDs and estimates within equal contexts and equal scope facets. The traversal and repeated rebuilding add CPU cost. No large-store scaling claim is made.

A small English parser considers the first sentence only. It normalizes the order of some subordinate clauses, rejects common negations and modal markers and extracts at most eight content words per side. Sequence, contrast and dependency are syntactic cues. These rules can misread coordination, reported speech and temporal order. No physical property names, diary slots, correct answers, masks from the press or model calls enter the estimates.

For each candidate, remove its input row. For an input word x and a continuation word y, use the remaining marginal rate p(y) and counts n(x), n(x,y). The score is (n(x,y) − n(x)p(y)) / (n(x) + 2). Two paths are measured.

- A weak parallel requires similar clause structure, low token overlap and a positive score on each side. Each observed continuation score is discounted by 1 − p(y). The strongest score in each source supplies its weight. The pair uses their geometric mean. This path can reward recurrent mundane scenes.
- A shared continuation requires disjoint input vocabularies and a predicted word absent from both complete sets of extracted terms. Each input must independently predict this word with at least two supporting rows, two distinct input word sets, score above 0.15 and marginal rate below 0.5. This is a distributional proxy. A shared noun or incidental circumstance may pass. It does not establish a common physical mechanism.

A link can boost competing complementary sources. The stronger path can also nominate an active partner with zero query overlap when expansion is on. The leading anchor, scope, review, budget and final workspace gates remain in force. In the workshop a parallel can propose an analogy when ordinary operations and the typed route have no proposal. The existing two-cue and independence checks still apply. The model cannot create facts, train on its own guesses or bypass suppression.

### Controls

| Arm | Additional evidence beyond the prior combined arm |
| --- | --- |
| combined | None |
| syntax | Compatible clause structure alone, fixed weight 0.5 |
| learned | Both learned paths |
| rotated_tails | Same inputs and marginal word counts, next continuation in each context group used for training counts only |
| shared_only | Only the stronger shared-continuation path |

The rotated control preserves the displayed observations. Repeated tails can survive rotation. A narrative link in the CSV is a rendered suggestion for the leading pair. A shared continuation is a subset of those suggestions. The separate link field asks whether any rendered link cites the two designated observations. In history D the two designated observations are incidental replacements. A D link measures indiscriminate pairing, not a human judgment about art.

The shared-only arm was added after the initial four-arm readout to separate the weak and strong routes. All comparisons are exploratory. The controlled regression `narrative_partner_follows_continuations_with_the_same_bag_of_words` keeps the query, source descriptions and aggregate vocabulary fixed. It swaps which prior events were followed by flashes. The museum episode then selects bells in one history and ribbons in the other. The word “flashed” is absent from both candidates and the anchor. A one-word topic hit alone still fails the workspace gate. A factual query remains unchanged. This test checks a deliberately constructed signal.

### Frozen results

All 192 combined readouts match the previous archive, including the checkpoint hashes, probes and commission workspaces. Each cell below counts explicit links between the two designated observations out of 24 readouts. A contains both useful observations. D contains two incidental replacements.

| Arm | A day 210 | D day 210 | A day 217 | D day 217 |
| --- | ---: | ---: | ---: | ---: |
| combined | 6 | 6 | 5 | 6 |
| syntax | 7 | 8 | 6 | 8 |
| learned | 8 | 8 | 6 | 8 |
| rotated_tails | 6 | 6 | 5 | 6 |
| shared_only | 6 | 6 | 5 | 6 |

On day 217 the additional A link in the learned arm was the gallery floor commission in job 00. It paired the temporary indentation in upholstery with the change in brightness of brushed velvet. Syntax alone made the same link. Across all histories and days, the learned and syntax arms differed on the designated link flag just once, in job 44 on day 210. The learned readout rendered 47 narrative suggestions on day 210 and 48 on day 217. None used a shared continuation. The shared-only arm reproduced the combined arm in all 192 readouts.

All five arms passed 181/384 workshop probes on day 210 and 193/384 on day 217, with 164 and 136 abstentions respectively. In the learned arm the only workshop differences from combined were the preselection candidate counts for the second probe in job 93 on both days. No chosen pair or verdict changed.

The constructed histories demonstrate sensitivity to learned word continuations. The diary pilot shows no reliable discrimination of useful versus incidental relations, and no gain in workshop success. Neither metric rates the originality of a generated solution. Stronger tests would vary the surface description of the same process, include observations where a condition fails and withhold the downstream task until the readout.
