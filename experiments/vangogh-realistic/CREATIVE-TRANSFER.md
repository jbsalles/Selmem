# Creative Transfer pilot

This standalone experiment targets SelMem e45c540. It uses the existing experimental crate and lockfile, public engine calls and disposable text snapshots. No real diary, Lifetime database, external narrator or Ollama service is needed. All cases, observations and constraints are synthetic and English-language.

## Run

Use Linux with a recent stable Rust (1.89 or newer for file locking), the repository's SQLite link dependency (libsqlite3-dev on Debian), curl and a trusted private output directory on local storage. From the repository root in Bash:

```bash
set -e
umask 077
cd experiments/vangogh-realistic
cargo test --release --locked --bin creative-transfer
cargo build --release --locked --bin creative-transfer
bin="$PWD/target/release/creative-transfer"
vec="$HOME/.cache/selmem/potion-8m"
run="$HOME/selmem-transfer-001"
"$bin" fetch "$vec"
"$bin" prepare "$run" "$vec"
"$bin" status "$run"
```

If CARGO_TARGET_DIR is set, point bin to that release directory. Only fetch needs network after compilation. It downloads the two pinned [potion-base-8M](https://huggingface.co/minishlab/potion-base-8M/tree/bf8b056651a2c21b8d2565580b8569da283cab23) files (about 30 MB, MIT) and verifies SHA-256. Preparation checks them again and makes zero API calls. Re-run the same prepare command after an interruption. Completed lives are checkpointed. Preserve the executable and directory. Different binaries cannot resume partial preparation, and the runner checks the source version and frozen plan digest before collection. Never edit the generated files in place.

Inspect diagnostics.json before spending money. Each row gives the admission IDs for the two slots, retained diary count, stream digest, route, episode count, token volume and delivery indicators by arm. A SelMem slot hit means a contributing episode ID was delivered in the episodes or workspace. A raw hit means the corresponding sentence was packed. Neither proves the idea survived reconstruction or was used. Identical readouts make attribution to incubation impossible in those cells. Keep all cases in the denominator regardless of diagnostics.

### Paid collection

Only run contacts xAI. It sends synthetic context, the brief and on revisions the corresponding first answer to the Grok chat completions endpoint. Model grok-4.3, temperature 0.7, reasoning effort none, 640 completion tokens, English, 180 words. Each command limits new attempts, not the lifetime spend. First check a small batch, then finish the same plan.

```bash
read -rsp 'xAI key: ' GROK_API_KEY
echo
export GROK_API_KEY
"$bin" run "$run" 2
"$bin" status "$run"
"$bin" run "$run" 502
unset GROK_API_KEY
"$bin" export "$run"
```

XAI_API_KEY is an alternative. The command accepts either key from the environment, with GROK_API_KEY taking precedence. The run is single-writer. Each attempt is reserved before HTTP and saved atomically with the request digest, answer, model, finish reason and usage when available. Completed jobs are skipped. To resume, run the same command with the desired new attempt cap, at most 504 for the pilot. An interrupted or failed reservation halts automatic progress. Check the provider and cost before explicitly reissuing one possibly billed request with `"$bin" run "$run" 1 retry`. Then resume normally. Never delete reservations. Nonempty truncated outputs count as returned, including their constraints and limitations. Missing answers prevent final scoring.

### Blind evaluation

Only share blind.json and rubric.md with at least two independent judges. The export suppresses profiles, histories, source notes, hashes of prompts, model metadata and the answer key. A revision includes the initial draft for the fixation judgment. A repeated draft can reveal pairing in the extended mode. Judges fill separate copies using consistent mechanism labels per brief. Keep the whole run private. After both ballots are frozen:

```bash
"$bin" score "$run" "$HOME/judge-1.json" "$HOME/judge-2.json"
cat "$run/report.json"
```

Use more judge paths for additional ratings. The scorer validates IDs, field types, unchanged prompts and answers, and requires complete ballots. Independent review is a property of the review process and cannot be verified from filenames.

## Protocol fixed before any generation

The pilot uses twelve design briefs in src/bin/creative-transfer/cases.txt. Each block contains a brief, a second constraint, two potential analogies, two neutral counterparts and two misleading observations. The candidate principles are examples. Judges never see a purported correct answer.

| Life | First slot | Second slot |
| --- | --- | --- |
| A | source 1 | source 2 |
| B | source 1 | neutral 2 |
| C | neutral 1 | source 2 |
| D | neutral 1 | neutral 2 |
| E (extended) | misleading 1 | misleading 2 |

Each brief has its own seeded routine stream. Four siblings share background events, daily timing and salience. Each receives five daily observations over 210 days (over 100,000 cl100k_base tokens), ordinary sleep and a forced deep night every seventh night. Two distant experiences are each repeated six times at 21-event intervals in varying diary surroundings, beginning at zero-based events 350 and 840. The other 1,038 events are distractors. Short topic cues are shared across counterfactuals and occur on distractors too. Source repetition and lexical overlap make this a cued transfer assay. It does not measure uncued discovery from a single exposure. Templates limit ecological validity. Some direction words and contexts recur across cases.

The first readout precedes exposure of the organ to the commission. Then the commission and additional constraint enter every history. Seven nights and 35 fresh background observations precede revision. There are five extra incubation cycles before each checkpoint. The actor sees its own initial draft on revision. It never trains the organ. Contexts are prepared in advance because the intervening experiences do not depend on generated prose. The test addresses readout and incubation, not learning from a verified physical outcome. A constraint may leave a draft intact. Only blocked drafts contribute to breakthrough and fixation rates.

* Adaptive and Minimal read the same Adaptive history. Minimal changes the readout policy only.
* Uncached uses the same Adaptive policy. On a disposable v3 text snapshot the harness removes only creative-hypothesis rows and updates the header count. Both variants reload through the same engine, and the harness verifies counts and clock equality. Earlier sleep effects persist. This measures access to incubated associations at retrieval.
* BM25 uses the repository index over raw observations. Hybrid retrieves from the same raw corpus, fusing BM25 and cosine rankings with reciprocal ranks 1/(60 + rank), starting at one. Its local semantic encoder uses the pinned static embedding table, simplified lowercase ASCII WordPiece and normalized vector sums. It is a lightweight baseline, not a reproduction of every feature of the upstream tokenizer.
* One independent no-memory trajectory per brief shares the same actor instructions and own-draft revision. Do not copy it across histories for statistical testing.

All nonempty memories share a 6,144 cl100k_base token ceiling. Actual sizes, structure and compression differ. The counter estimates memory volume, not xAI billing. ID allocation includes process state in SelMem. Frozen inputs support replay, but a fresh preparation may change recall tie breaks. Execution order is randomized within initial and revision phases. The pilot has 12 × (4 × 5 + 1) = 252 initial calls and 252 revisions.

For optional calibration use a **new** directory with `"$bin" prepare "$HOME/selmem-transfer-extended" "$vec" extended`. This replaces the pilot with 708 calls. It adds history E for all five methods, an oracle with both raw source sentences per brief, and an immediate Adaptive revision for every life from the pre-delay checkpoint. The immediate and delayed versions share a first answer. Their contrast includes the recording of the commission and subsequent activity. Only the matched cache contrast isolates readout access.

## Analysis

Primary endpoint is the average judge success difference between Adaptive and hybrid RAG on the twelve revised A briefs. Success requires originality, workable mechanism, compliance and at most 180 whitespace-delimited words. A 15 percentage point improvement is a proposed practical threshold for a future replication. Twelve briefs cannot establish general superiority. Each brief counts once after averaging judges. An exact two-sided sign flip over 4,096 assignments assumes exchangeable signs under the null. All tests are exploratory, without multiplicity adjustment.

Secondary summaries cover each stage, arm and history. Report success, recombination, recovery among blocked drafts, persistent fixation among blocked drafts, and distinct successful mechanisms within briefs. A null rate indicates no denominator. History synergy equals A minus B minus C plus D, computed within brief before averaging. A difference in synergies tests sensitivity to the joint manipulation relative to hybrid retrieval. An interaction alone does not demonstrate which source the actor used. Individual mechanisms and blind judgments can disagree. Inspect the disagreement count and judge-specific reports. Reuse new lives, held-out tasks and an independent model for confirmation before making a creativity claim.
