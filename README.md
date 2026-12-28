# SelMem

**Selective reconstructive memory for an LLM entity.** · v0.5

An LLM predicts the next token from its context. Adding facts increases coverage, but does not necessarily create divergence. Given the same context, two copies of the same model tend toward similar continuations.

SelMem studies how selection, co-recall, reconstruction and sleep can give copies of the same model different ways of interpreting experience. The creative hypothesis is that those interpretations can produce a recognizable way of solving new problems.

> Give two copies of the same model the same stream of experiences for a year. Only one retains a particular hour from the first day. **Our hypothesis is that this one hour changes which later experiences each copy remembers and which it forgets.**

Early experiments motivated this hypothesis. Whether those differences persist in behavior or lead to useful creativity remains an open question.

SelMem is a Rust library and HTTP service. It lets you compare the two agents at three points — what each stores, what each retrieves for the same question, and what each says in reply.

**[Explore the interactive architecture →](https://jbsalles.github.io/Selmem/)** · [Quick start](#quick-start) · [Code map](ARCHITECTURE.md) · [Experiments](https://jbsalles.github.io/Selmem/experiments.html)

[![SelMem architecture. Encoding, sleep and recall share a MemoryStore. Audit and persistence have separate entry points.](docs/architecture.svg)](https://jbsalles.github.io/Selmem/)

## Architecture

Each [`SelectiveMemory`](src/engine.rs) instance owns a [`MemoryStore`](src/core/store.rs) in RAM, a profile, a mood, a clock and a working conversation. The host can call the three operations independently. An agent can recall a new experience before its first sleep cycle.

| Operation | Rust | HTTP | What changes |
| --- | --- | --- | --- |
| [A · Encoding](https://jbsalles.github.io/Selmem/#A1) | `live_with` | `POST /live` | Checks the source, splits long inputs and scores each fragment. An observation can also corroborate a prior claim. |
| [B · Sleep](https://jbsalles.github.io/Selmem/#B1) | `sleep`, `sleep_deep` | `POST /sleep` | Revises beliefs and ages traces. Deep sleep can also form identity axioms, update prototypes, rewrite eligible accounts and merge episodes. |
| [C · Recall](https://jbsalles.github.io/Selmem/#C1) | `remember`, `open_mouth` | `POST /remember`, `POST /turn` | Ranks traces for the current request. Direct recall returns memories. The reply path builds a bounded context for the narrator. |

### How an interpretation changes the next decision

In a [controlled test](tests/experience_learning.rs), two instances receive the same observation. A gallery print looks different from a distance, and its colors change beside a blue panel. During deep sleep a scripted narrator emphasizes **distance** in one instance and **color** in the other.

Both then see the same sentence.

> The print blurred at a different distance.

The test gives both instances the same gist so novelty stays equal. Only the first instance finds a matching interpretation. That cue raises the admission score by at most **0.025** under the standard weights. Both scores clear the usual **0.32** threshold. Setting the threshold between the scores makes one instance keep the new event and the other reject it.

[Follow the test step by step](https://jbsalles.github.io/Selmem/#X1) · [Personal relevance](https://jbsalles.github.io/Selmem/#A2) · [Admission formula and exceptions](https://jbsalles.github.io/Selmem/#A3)

### What survives an experience

An admitted fragment takes two paths. The [live trace](https://jbsalles.github.io/Selmem/#M1) is available for recall and revision. The [archive](https://jbsalles.github.io/Selmem/#M4) preserves the admitted text and its provenance for inspection.

| Representation | Purpose |
| --- | --- |
| `reality.claim` and `core` | The retained factual claim and the reference used to check a retelling. |
| `gist` and `interpretation` | The current account and a separate reading with its own confidence. An interpretation can change while the factual claim stays intact. |
| `personal` | The [self-model](docs/TRACE_SELF_MODEL.md) records episodes, beliefs, aspirations and commitments, with their scope, support and counterexamples. |
| Access and fidelity | An often-recalled story can remain easy to find even as it loses detail. |
| `ArchiveRecord` | `audit(trace_id)` reads the original fragment. Ordinary recall works from live representations. |

The `Selfhood` channel permits narrative changes. `World` and `Log` protect the retained wording. Source, attribution and evidence status are tracked separately. Suppressing a trace excludes it from ordinary recall and future consolidation inputs. Its archived text can remain on disk. **Sealing is a rule about access. It does not encrypt or delete data.**

### How the self-model changes

A belief can have a scope. In the [exhibition label test](https://jbsalles.github.io/Selmem/#X2), the host reports that two short labels worked well in daylight. Later, two successful long labels bring the evidence to a tie and suspend the preference. A third success for long labels reverses it. The same preference does not automatically apply at night.

The host reports observed outcomes through [`record_action_result` or `POST /experience`](docs/CONSEQUENTIAL_MEMORY.md). Stable observation identifiers keep a repeated report from counting as a second trial. These verdicts come from the host. A generated suggestion alone cannot establish that it worked.

### What reaches the model

1. **Find candidates.** [Retrieval](src/recall/retrieve/) compares the query with stored cues and representations. It can score many traces locally without asking an LLM to reread the archive. Decision, factual and creative requests use different ranking rules.
2. **Select and reconstruct.** The engine favors distinct sources. It can retrieve factual evidence, check a retelling against the core or [pair experiences for creative transfer](https://jbsalles.github.io/Selmem/#C3b). Optional [co-recall associations](docs/CO_RECALL_ASSOCIATIONS.md) can influence reconstruction.
3. **Fit the context.** The default structured [`MemoryContext`](docs/MEMORY_CONTEXT_DEFAULTS.md) allows up to **4 episodes**, **160 words per episode** and **600 words of memory content** in total. Selected material can still be shortened or omitted.
4. **Reply and close.** `open_mouth` prepares a draft. The caller completes it with `close_mouth` or cancels it with `cancel_mouth`. For an isolated probe, use `open_mouth_readonly`. [Reply selection](docs/RESPONSE_SELECTION.md) is configurable.

To diagnose a missing memory, compare the ranked candidates, the selected IDs and the final context. A model can receive the right evidence and still ignore it. [Walk through the checks](https://jbsalles.github.io/Selmem/#X3).

### Memory profiles

[Follow a creative request through the architecture](https://jbsalles.github.io/Selmem/#C3c) · [Compare 540 answers by memory profile](experiments/vangogh-realistic/profiles-v2/RESULTS.md) · [Prepare the 90 contexts](experiments/vangogh-realistic/PROFILES-V2.md)

New agents and Claire start in **Adaptive**. The first admitted experiences shape personal surprise. Deep nights incubate possible associations. A creative request can bring them back as labeled suggestions when relevant and space permits. Factual requests keep their evidence path. A host-confirmed action result can update preferences.

Choose **Minimal** for standard recall and sleep or **Experimental** to set individual switches. In Claire, open **Options → Memory profile**. An existing book retains its earlier behavior until you switch. [Runtime rules, Rust examples and migration](docs/CREATIVE_DYNAMICS.md#automatic-memory-profiles).

For a request such as “Make a portrait without showing the sitter”, Adaptive can connect an episode about an absent person with a remembered routine. It checks each source, considers alternative ways to use the link and fits complete notes into the remaining budget. The narrator receives suggestions labeled `hypotheses_only`. Asking who painted the portrait takes the factual path.

For a read-only experiment, [creative recall](ARCHITECTURE.md#creative-recall-from-direct-seeds)
can follow structural links from a directly recalled episode. Recursive
recall continues from newly selected episodes. Spreading activation also
combines signals from distinct parent observations. The laboratory API exposes these
policies independently of the conversation profile.

The [creative dynamics](docs/CREATIVE_DYNAMICS.md) planner can incubate associations independently of sleep. At recall, one eligible endpoint can retrieve its partner. Competing operations and personal surprise scores influence the suggested direction. The [six-arm offline comparison](docs/CREATIVE_DYNAMICS.md#six-arm-incubation-comparison) reuses a saved SQLite book.

### Services and persistence

A fresh Rust instance uses a local `RuleNarrator` and a 96-dimensional `HashEmbedder` based on words and character sequences. The host can supply a [semantic interpreter, embedder, narrator and proposition scorer](https://jbsalles.github.io/Selmem/#S3) independently. The default `NullScorer` abstains, which limits verification of new paraphrases.

[`save()` and `open()`](https://jbsalles.github.io/Selmem/#P2) write and restore the store, profile, mood, clock and persistent settings. Paths ending in `.db`, `.sqlite` or `.sqlite3` use SQLite. Other paths use the `SELMEM1` file format. The host reconnects services after reopening. The working conversation stays out of the [snapshot](src/persist/snapshot.rs).

### Scaling and sleep scheduling

The default research path is exhaustive. Adaptive candidate discovery and
sparse cue/schema membership are opt-in. SQLite saves changed records and
their dependent rows rather than rewriting the whole book on every save.

For long-lived local agents, `SelectiveMemory::open_paged` keeps active
traces resident and loads cold, myth and latent payloads and sealed archives
on demand. SQLite remains the durable memory book, not a vector-only store.
The Rust `sleep_step` API checkpoints dependency-complete structural work
and can resume an interrupted night. Dirty families prioritize belief,
scope, identity and schema consolidation; autonomous weather, rumination,
axiom decay and periodic clean-family reviews continue without new input.
The host still initiates nights.

On the [Lifetime snapshot](docs/SCALING.md#measured-checkpoint-costs),
batching reduced three deep nights from 236–254 seconds to 50–54 seconds.
The idle light night took 31.0 seconds instead of 28.5. All four pairs
matched on the measured state projection after reopening.

[Scaling modes, recovery and benchmark commands](docs/SCALING.md) ·
[Review of the four scaling commits](docs/SCALING_REVIEW_68fe795.md)

This is not a fixed RAM or provider-call bound, nor a validated
million-trace performance claim. The exhaustive path remains available
for historical experiment reproduction.

[Implementation map](ARCHITECTURE.md) · [Parameters](PARAMETERS.md) · [Operator controls and integrity](docs/ORGAN_INTEGRITY.md) · [Normative memory](docs/NORMATIVE_MEMORY.md) · [Whitepaper](WHITEPAPER.md)

## Quick start

Use Rust 1.75 or later and the system SQLite library. The core crate has no third-party Cargo dependencies. Standalone experiments such as the [Van Gogh tools](experiments/vangogh-realistic/Cargo.toml) manage their own dependencies. [`run.sh`](run.sh) handles SQLite library paths on Linux and macOS.

From the repository root, run the [two-agent example](examples/two_entities.rs) and the test suite without a model key.

```bash
./run.sh run --release --example two_entities
./run.sh test --all-targets
./run.sh test --doc
```

### Rust API

This example uses `World` to preserve the wording of a gallery observation. Change the channel to `Selfhood` to try the personal admission rules.

```rust
use selmem::{Channel, EncodeInput, EntityProfile, SelectiveMemory};

fn main() -> std::io::Result<()> {
    let mut memory = SelectiveMemory::open("gallery.db", EntityProfile::new("Claire"))?;
    let mut event = EncodeInput::new("The print blurred at a different distance.");
    event.channel = Channel::World;

    let decision = memory.live_with(event);
    println!("Kept {} at score {:.3}", decision.kept, decision.score);

    memory.sleep();
    for episode in memory.remember("What happened to the print?") {
        println!("{}", episode.narrative);
    }
    memory.save()
}
```

For an in-memory instance, use `SelectiveMemory::new(profile)`. Calling `save()` without a path writes no file.

### Run the HTTP server

```bash
./run.sh run --release --bin selmemd -- --bind 127.0.0.1:7420 --path claire.db
```

Open [the local chat](http://127.0.0.1:7420/) or try the API from a second terminal. These examples assume a private server with no bearer token configured.

```bash
curl -sS http://127.0.0.1:7420/live \
  -H 'Content-Type: application/json' \
  -d '{"event":"The print blurred at a different distance.","channel":"world"}'

curl -sS http://127.0.0.1:7420/remember \
  -H 'Content-Type: application/json' \
  -d '{"query":"What happened to the print?"}'
```

### Conversation and sleep

`POST /turn` and `POST /speak` use the current conversation to prepare a reply. Use `POST /live` for an explicit admission decision. The [working conversation](https://jbsalles.github.io/Selmem/#S4) holds up to 80 turns.

- **Rust** — `sleep()` submits user messages for selection and clears the thread.
- **HTTP** — `POST /sleep` processes grouped user messages, advances the memory clock, consolidates, restores the turns and saves the snapshot. Use `POST /talk/clear` to clear the thread explicitly.

<details>
<summary>HTTP routes and operator controls</summary>

| Method | Route | Purpose |
| --- | --- | --- |
| GET | `/health`, `/stats` | Check service health and memory statistics. |
| GET | `/who`, `/lineage?schema=…`, `/mood` | Inspect identity axioms, their history and the current mood. |
| GET | `/book`, `/events`, `/talk` | Inspect the store, events and active conversation. |
| GET | `/audit?id=…` | Inspect the admitted text for a trace. |
| GET / POST | `/profile`, `/llm` | Inspect or change temperament, memory policy, mechanism switches and narrator settings. |
| POST | `/live`, `/experience` | Submit an event or a host-attested observation. The latter is unavailable in visitor mode. |
| POST | `/remember`, `/speak`, `/turn` | Recall memories or generate a reply. |
| POST | `/pin`, `/suppress`, `/unsuppress` | Intervene in retention or visibility. |
| POST | `/sleep`, `/talk/clear`, `/save` | Consolidate, clear the session or save the instance. |

See the [dispatcher](src/net/api/routes.rs) and [host observation handler](src/net/api/experience.rs) for request details.

</details>

### Configuration

For a remote narrator, copy [`data/config.example`](data/config.example) to `.selmem` and configure the provider locally. Keep credentials out of version control. The server reads `.selmem` or `selmem.conf` in the working directory. Select a different file with `--config` or `SELMEM_CONFIG`. Command-line flags take precedence over `SELMEM_*` environment variables, then file settings and defaults.

<details>
<summary>Runtime options</summary>

| Key | Env | Default | Role |
| --- | --- | --- | --- |
| `defaultLlm` | `SELMEM_DEFAULT_LLM` | unset | provider block used by the daemon, `grok` or `gpt` |
| `llm` | `SELMEM_LLM` | unset | chat completions URL, with `RuleNarrator` as the local fallback |
| `model` | `SELMEM_MODEL` | provider-dependent | model identifier |
| `api_key` | `SELMEM_API_KEY` | unset | `Authorization: Bearer` |
| `reasoning` | `SELMEM_REASONING` | `none` | xAI `reasoning_effort`, with `off` normalized to `none` |
| `temp` | `SELMEM_TEMP` | `0` | sampling temperature |
| `http_timeout` | `SELMEM_HTTP_TIMEOUT` | `60` | curl `--max-time` seconds |
| `embed` | `SELMEM_EMBED` | unset | embeddings URL |
| `embed_model` | `SELMEM_EMBED_MODEL` | `text-embedding-3-small` | embedding model identifier |
| `bind` | `SELMEM_BIND` | `127.0.0.1:7420` | `selmemd` listen address |
| `path` | `SELMEM_PATH` | `entity.db` | private server snapshot path |
| `name` | `SELMEM_NAME` | `Claire` | entity name |
| `profile` | `SELMEM_PROFILE` | `tender` | `tender` / `austere` |
| `token` | `SELMEM_TOKEN` | unset | HTTP bearer for the daemon |
| `ground_overlap` | `SELMEM_GROUND_OVERLAP` | profile | identity gate on `Hold` only |
| `ground_strikes` | `SELMEM_GROUND_STRIKES` | profile | misses before a pull-back |
| `narrator_firmness` | `SELMEM_NARRATOR_FIRMNESS` | profile | blend strength toward core |
| `probes` | `SELMEM_PROBES` | all / 2 if quick | how many bench questions to speak |
| `quick` | `SELMEM_QUICK` | unset | `1`/`true`/`yes` = salient only, 2 probes, one persist window |

Inspect [the configuration reader](src/config.rs) or run `./run.sh run --release --bin selmemd -- --help`. See the [deployment guide](deploy/README.md) for running the server and UI together.

</details>

## Tests and experiments

The research question is whether different histories can give two copies of the same model a recognizable way of making decisions or solving new problems. A change in the store, a change in the prompt and a change in behavior are three separate observations.

| Question | What the pilots found |
| --- | --- |
| [Do beliefs and episodes affect decisions?](experiments/genesis/CAUSAL_NATIVE_RESULTS.md) | In a synthetic, context-cued experiment, choices matched the agent’s history in 479/576 cases with full memory and 291/576 with an empty memory context. The cuts happened after selection. Beliefs had already helped choose the episodes. |
| [How much context is enough?](experiments/genesis/CONTEXTUAL_BREAKING_RESULTS.md) | In two domains, scoped beliefs reached 28/32 at 32 and 64 words and 17/32 at eight words. The shortest budget cut off the predicted action. [Earlier pilots](experiments/genesis/CONTEXTUAL_TRANSFER_RESULTS.md) include controls that matched SelMem. |
| [Can trial outcomes change a design?](experiments/ATELIER_TRANSFER_RESULTS.md) | Swapping outcomes switched the chosen device in 10/12 SelMem pairs and 12/12 BM25 pairs. [Atelier 004](experiments/atelier-recall/ATELIER-004.md#held-out-pilot-results) compares retrieval over surviving cores and raw reports. |
| [Can an agent follow remembered rules?](experiments/genesis/NORMATIVE_WIDE_RESULTS.md) | A scoped rule registry and normative composition each reached 46/48. Wide native recall reached 41/48. |

These pilots leave durable individuality, a creative advantage from reconstruction and general superiority over strong retrieval baselines open. [Browse all results](https://jbsalles.github.io/Selmem/experiments.html) or inspect the [results ledger](experiments/RESULTS.md), [creativity findings](experiments/CREATIVITY_RESULTS.md) and [evidence files](experiments/evidence/README.md).

### Van Gogh experiments

Van Gogh's correspondence gives SelMem a chronological history for testing whether
reconstructed memories can produce a recognizable creative practice. The default
corpus preparation uses **903 letters** (1,157,464 reference tokens) and adds
conversational distractors to reach 10% of the final token count.
[Lifetime 001](experiments/vangogh-realistic/LIFETIME.md) used the separate
available-noise recipe with all LoCoMo sessions (12.56% of body tokens).
[Corpus and preparation](experiments/vangogh-realistic/README.md).

| Pilot | Observed result |
| --- | --- |
| [Memory profiles · 540 answers](experiments/vangogh-realistic/profiles-v2/RESULTS.md) | On 30 briefs, both models repeated ideas more often when the memory profile stayed the same. Adaptive led raw BM25 on mean originality by 0.10 points out of 5 for Grok 4.3 and 0.24 for GPT-6 Luna. Only Luna’s 95% interval excluded zero. |
| [Creative Focus · GPT-5.4 and Grok 4.3](experiments/vangogh-realistic/creative-focus/RESULTS.md) | Across 540 responses to 30 briefs, full Creative Focus beat enriched recursive recall on 11 briefs per model. The mean differences were −0.069/5 for GPT and −0.164/5 for Grok. Neither paired sign test showed a reliable advantage. All three conditions used SelMem. |
| [Lifetime · Grok 4.3](experiments/vangogh-realistic/GROK-56.md) | One blind AI reviewer scored 42 proposals and 14 factual controls. Recursive recall led raw BM25 on all six creative briefs (4.08 vs 3.04 out of 5) and the no-memory control on four. The earlier lexical Adaptive arm and no memory tied for highest originality. [See the seven conditions](https://jbsalles.github.io/Selmem/experiments.html#lifetime-grok). |
| Memory transposition | Two histories shared 67 letters and the same fictional studio observations. Different co-recall pairings made one print placement suggest gradual revelation in one history and contrast in the other. Three of four Grok 4.3 retellings passed the automated check and survived 30 nights in storage. At day 30, the rule narrator returned the factual core on all four probes. The rejected retelling blocked collection of all 72 planned proposals. [Recall audit](experiments/VANGOGH_TRANSPOSITION_RESULTS.md). |
| Attribution | In a two-response pilot, reconstructed memory turned a technique quoted from Delacroix into a first-person recollection. The survivor summary retained the attribution. Both replies chose the same main palette. In a separate replay, changing the credit changed the first action in 2/4 briefs. Zero changed pairs met the requirement for clear feasibility on both sides in one exploratory reading. [Memory and replay results](experiments/VANGOGH_RECONSTRUCTED_RESULTS.md). |
| Brussels shipment | Across the 4,000- and 100,000-token memory budgets, seven of eight late contexts contained confirmation of receipt. Grok correctly updated the Wheatfield's custody in 0/8 late replies. [Results and cutoffs](experiments/vangogh-realistic/BRUSSELS-100K-V3.md#recorded-first-pass). |
| Posters at two viewing distances | In the first exploratory rating, the intended subjects were recognizable at both distances for 1/12 drawings with intact SelMem, 1/12 with Grok alone and 0/12 with lexical retrieval. [Visual pilots and scoring](experiments/vangogh-two-distances/README.md#pilot-results). |

Whether a retained interpretation can reliably shape useful, original designs
across new commissions remains an open question.

<details>
<summary>Protocols, additional results and reproduction</summary>

- [Experiment index](experiments/README.md) · [Reproducibility](experiments/REPRODUCIBILITY.md) · [GENESIS runner](experiments/genesis/README.md) · [Experimental protocol](experiments/genesis/protocol.md)
- [Self-model results](experiments/genesis/SELF_MODEL_RESULTS.md) · [Behavioral diagnostics](experiments/genesis/SELF_BEHAVIOR_RESULTS.md) · [Contextual pilot](experiments/genesis/SELF_MODEL_PILOT_V3.md) · [Self-bridge](experiments/genesis/SELF_BRIDGE.md) · [Preference](experiments/genesis/SELF_PREFERENCE.md) · [Emergence](experiments/genesis/SELF_EMERGENCE.md)
- [Long-history protocol](experiments/genesis/CONTEXTUAL_LONGLIFE_V4.md) · [Budget sweep data](experiments/evidence/contextual/breaking-pilot-001/curve.csv) · [LoCoMo strategy](docs/LOCOMO_STRATEGY.md)
- [Atelier recall](experiments/atelier-recall/RESULTS.md) · [Guarded creative preview](experiments/genesis/CREATIVE_PREVIEW_GUARDED.md) · [Normative pilot](experiments/genesis/NORMATIVE_PILOT_V10.md) · [Recorded answers](experiments/evidence/normative-wide-012/answers.jsonl)

Run the contextual transfer harness offline with a fresh output directory. Provider-backed runs can incur API costs.

```bash
./run.sh run --release --bin selmem-contextual-longlife -- \
  --out experiments/genesis/results/contextual-v4-new \
  --pairs 2 --distractors 240 --memory-words 64
```

</details>

## How it's built

Humans own architecture, concepts and governance. Models draft code, tests, and prose. Generated patches are reviewed.
