# Parameters

These are exploratory engineering settings, not fitted psychological constants. Source definitions in `src/core/profile.rs` and `src/core/evidence.rs` are authoritative.

| Setting | Observer default | Meaning |
| --- | --- | --- |
| `encode_threshold` | 0.32 | Admission of a new lived trace |
| `w_arousal`, `w_novelty`, `w_self` | 0.25, 0.15, 0.25 | Salience contributions |
| `w_utility`, `w_goal`, `w_redundancy` | 0.15, 0.10, 0.20 | Utility/goal contribution and redundancy penalty |
| `decay_lambda` | 0.08 | Accessibility decay |
| `rehearsal_boost` | 0.18 | Rehearsal accessibility contribution |
| `detail_rehearsal_gain` | 0.35 | Effect of rehearsal count on the lifetime of episodic detail |
| `fidelity_loss_on_recall` | 0.04 | Fidelity cost of an actual change to the reconsolidated gist |
| `reconsolidation_eta` | 0.25 | Rewrite strength |
| `mood_blend` | 0.08 | Mood update strength |
| `max_recall` | 4 | Selected trace limit |
| `merge_similarity` | 0.32 | Consolidation candidate similarity |
| `ground_min_overlap`, `ground_strikes` | 0.18, 3 | Identity overlap and miss hysteresis |
| `narrator_firmness` | 0.55 | Core pull-back strength |

Tender and austere are starting profiles, not learned personalities; their new-trace thresholds are 0.28 and 0.40. Other defaults differ; see source rather than mixing profile settings.

The detail lifetime includes the factor
`1 + detail_rehearsal_gain × ln(1 + rehearsals)`. Set the gain on the
organ's profile before sleep. The vault and SQLite formats persist it.
The [studio calibration](experiments/vangogh-realistic/MEMORY-TRANSPOSITION.md#retention-calibration)
measures the effect on ordinary recall after 30 nights.

Accessibility decays independently of episodic detail. Its exposure is the
integrated idle-time hazard, with a 30% continuing rate. Salience, arousal,
permanence, anchoring and stake change the effective rate. The primary episode
delivered in a completed reply earns one rehearsal per elapsed day. A fresh
episode can reactivate one latent core with sufficiently specific overlap and
compatible observed facets. Released episodes remain in the
sealed archive. Unpinned World and Log records also cool while retaining their
wording. Registered normative records and pinned records receive retention
protection.

## Observation support

Ordinary stores default disabled. Enable via `set_observation_evidence(true)` with stable `source` and `observation_id`; GENESIS accepts the global `.selmem` key `observation_evidence=true` and learning's explicit on/off cut. The paired script overrides that setting in each arm.

Limits: 128 representative groups, 64 identified observations per group, eight claim variants, 1024 UTF-8 bytes per claim/source/identity. Capacity rejects extra untracked support rather than evict identities and recount replays. Exact additional primary-claim observations increase carrier anchor by `0.02*(1-anchor)`; counter-observations do not become positive support. Near candidates require lexical overlap at least 0.70 and a contradictory scorer label; at most three groups are considered. No salience threshold is lowered by the update path.

**Reconstructive signal (v0.5+).** Only distinct observations matching a group's primary claim produce a saturated weight `support_weight` (log1p, capped at 0.75). Contradictory claims remain recorded separately and never increase this positive weight. When `OrganCut::support_signal` is true (default), this weight modestly boosts recall score (`× (1 + 0.22·w)`) and injects a short “Support strength” line into the narrative for the mouth. Groups and the labeled count metadata are never removed by the cut; this is a pure signal lesion. The schema prototype has an independent `OrganCut::schema_prototype` switch (default true; `no_schema_prototype()` disables it). Core and gist remain untouched.

## Automatic memory profiles

| Control | Value | Effect |
| --- | --- | --- |
| `MemoryProfile` | Adaptive for new books | Enables 23 conditional switches. Minimal pauses them. Experimental accepts a custom mask. |
| Decision workspace | Up to 2 notes and 160 spare words | Recognized choices only. No preferred operation. |
| Creative exchange | At most the last third of direct episodes | Protected sources keep their slots. A new source must qualify before any exchange. |
| Wide automatic readout | More than 24 slots and more than 3,200 configured words | Adaptive can search up to twice the source cap. The first allowance is at most 1,024 spare words. |
| Operation exploration | Up to 18% extra weight | Deterministic per request and operation. Lower with fatigue or confidence. |
| Deep incubation | Up to 128 IDs, then one cycle over up to 1,024 IDs | The separate offline protocol schedules 100 cycles in memory. |

[Runtime rules](docs/CREATIVE_DYNAMICS.md) · [Context accounting](docs/MEMORY_CONTEXT_DEFAULTS.md#adaptive-workspace)

## Manual creative readout

The [structural policies](ARCHITECTURE.md#following-and-pooling-links)
use up to six parents per wave and 24, 12 and 6 new items across three
waves. Recursive depth weights are 1, 0.8 and 0.64. Propagation attenuates
each later parent signal by 0.8 before pooling. These are implementation
constants. The caller supplies the episode cap.

The [Lifetime actor pilot](experiments/vangogh-realistic/GROK-56.md) used
128 or 512 candidates per lane, an episode request of at least 12,500 and
a separate 4,000-token delivery ceiling. These experiment settings leave
the default structured context unchanged.

## Co-recall and runtime

`associations_learn` and `associations_reconstruct` are independent boolean settings. Enabling either alone is not evidence of an associative effect. Provider model, keys, requested temperature/reasoning and HTTP timeout use `.selmem`. Experimental calls cap actual HTTP attempts including retries. Keys are not written into manifests.

Current GENESIS lives use one simulated hour per input, no sleep within twelve inputs and native reconstruction during intake. Final native/strict probes are separate readout interventions. These choices isolate short-term learning and are not optimized lifetime durations.

### Expanded memory delivery (opt-in)

`memory_context_tokens` adds a ceiling on serialized memory, using the configured
token counter (default: conservative UTF-8 bytes). `memory_context_max_episodes`
and `memory_context_episode_words` expand the episode count and per-episode length.
`memory_context_words` remains an independent ceiling and now accepts up to 64000.
See [configuration, accounting limits and the budget sweep](experiments/genesis/CONTEXT_BUDGET_SWEEP.md).


## Scaling and durable sleep (engineering controls)

| Control | Default / adaptive value | Scope |
| --- | --- | --- |
| `ScalabilityOptions::candidates_per_lane` | 0 / 128 | Zero is exhaustive; adaptive candidates are reranked natively. This is not a total work limit. |
| `sparse_links` | false / true | Represent new cue/schema groups as membership rather than pairwise edges. |
| `weather_budget` | 0 / 2048 | Legacy sleep only; zero is exhaustive. The resumable phase schedules all due IDs. |
| `sleep_step(units, force_deep)` | Host chooses (e.g. 256) | Trace-sized work budget; a structural reducer processes one complete family. Rewrite chunks use at most six IDs. |
| Autonomous deep eligibility | 7 simulated days | Scheduled sleep only; host invocation required. |
| Clean-family rotation | 2 per executed lane per night | Persistent round-robin in addition to dirty families. |

These settings affect timing, cost and potentially the learned state;
they are not fitted cognitive constants. Runtime policies must be restored
when reopening. See [Scaling](docs/SCALING.md) for mode selection and limits.
