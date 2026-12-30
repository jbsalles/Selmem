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
