# Memory context defaults and controlled rerun

Structured memory delivery and the experience-use contract are now the default
for new/opened organs and empty runtime configuration:

```ini
memory_context=structured
memory_use=experience
```

No configuration edit is needed when these keys are absent. Explicit settings
and `SELMEM_MEMORY_CONTEXT` / `SELMEM_MEMORY_USE` environment values still take
precedence. Remove old `legacy` overrides if you want the new defaults. Restart
rebuilt chat/daemon binaries to adopt them.

## Organ interface

The HTTP mouth receives already selected lived episodes with attribution,
channel, fidelity, confidence and affect; existing allowed living axioms with
layer, strength and provenance; existing co-recall edges among delivered
scenes; and current organ affect. Missing eligible content stays empty.
External observations are never promoted into the agent's autobiography.
Motifs remain motifs. The adapter never opens the sealed archive.

The English contract invites relevant use of fallible experience. It does not
prescribe creativity, an emotion, a personality or an answer. Its text and the
shared data guide are in `data/memory-context-*.txt`.

Runtime cuts remain independent:

```ini
memory_context_episodes=true
memory_context_dispositions=true
memory_context_associations=true
memory_context_affect=true
memory_context_words=600
```

The structured packet has at most four already supplied episodes, four combined
dispositions/context statements, six selected pairwise edges, and 32 displayed
support IDs per disposition with an explicit full count. Narrative and statement
text shares the word budget (32–4000); per-item limits are 160 and 80 words.
JSON metadata is additional input, so this is not a token or monetary ceiling.
Truncation is flagged. Text within the budget retains its existing wording.
Disabling episodes also removes association endpoints. The existing association
reconstruction switch remains required. Affect cuts remove both episode and
current-state affect. Nonfinite numeric metadata renders as JSON null.

`open_mouth` and `speak` infer reply intent from the request.
`open_mouth_with_intent` and `open_mouth_in_context_with_intent` give the
caller direct control when a request is ambiguous.

| `RecallIntent` | Delivered memory |
| --- | --- |
| `Factual` | Retained evidence with source, attribution, evidence kind and storage time. Complete passages are selected for the budget. Caller-attested facets exclude episodes with a known incompatible value. |
| `Decision` | Lived accounts and the applicable self view, including revisable preferences grounded in observed choices. |
| `Creative` | Source episodes and a tentative analogy. A second source can show a limit, a complementary practice, or a distant lived detail that can shape a new idea. |
| `FactualCreative` | Factual evidence first. Recognizable requests have separate retrieval queries for the facts and proposal. A source analogue uses spare space and is marked `use: analogy`. |

For creative use, the typed `goal` facet can match the outcome of an attested
`ActionEffect` across settings. For example `recognition_at_multiple_distances`
matches `recognition at multiple distances`. The source supplies its own
constraints, action and observed effect. SelMem ranks these analogies by the
available observed outcomes for the same action and original scope. Repeated
matching outcomes raise the score and other outcomes lower it. An expectation
acquired through co-recall adds a small bonus while its foundations are
available. Setting `memory_context_dispositions=false` removes that bonus for
the comparison arm. For repeated cases the analogy reports the number of
matching outcomes among the distinct available observation keys. The count
describes the source scope and the proposed application stays tentative.

During sleep, a grounded action expectation can acquire a contrasting trial.
The linked trial must attest the same action and application, differ in one
recorded condition, and report a different outcome. During creative recall,
the host can pass a shared functional `need` facet such as
`recognition_at_multiple_scales` to find a learned practice across domains.
Record the same facet on the trials. The request can describe a new domain
without naming the original action or outcome. An explicit `goal` still filters
by effect. When a matching contrast is retained, SelMem favors it as the second
source and suggests comparing a different approach under a known limiting
condition. The paired observation supports a hypothesis about transfer.

Use `record_action_choice` for an executed decision with a viable alternative.
It stores the observed action and outcome plus the trade-off's `benefit`,
`cost`, `alternative`, and whether the result justified the cost (`accepted`).
Sleep learns a preference when at least two independent accepted choices in
the same application and scope outnumber rejected choices in that direction
and accepted choices in the opposite direction. A decision context can show
the preference and supporting trace IDs. Creative recall can favor supporting
examples in a matching scope. Recall rechecks the available trials, and sleep
can revise the preference as new results arrive. `memory_context_dispositions=false`
omits learned preferences and structural transfer cues for a comparison arm.

Creative use keeps one source per attested action, outcome and scope, giving a
different practice a chance to enter the same budget. A comparison links two
complete sources through `trace_id` and `related_trace_id`. Both must remain
available in the final packet for the comparison to be delivered. Mixed
requests reserve their budget for facts first and can add an analogue and its
contrast within the remaining space.

Creative use enables the separate interpretation field in structured delivery.
Setting `memory_context_separate_interpretation=true` also enables it for
decision requests. A complete, relevant interpretation must fit alongside the
source episode. The serialized token cap can drop the interpretation first.

A stored revision can help its source enter creative recall even when the
episode's original wording shares little with the request. Structured creative
recall can also include a `creative_pair` of complete source IDs. The second
source comes from a shortlist of up to four accessible observations with
distinct provenance. Salience and lexical distance give unusual episodes a
chance to enter. The local selector favors an attested action and effect or an
explicit method in the retained passage. When multiple candidates fit the
memory caps, a compatible HTTP narrator can compare them in one added call.
The review can decline all candidates. An accepted choice includes a real
phrase from each episode and two proposed actions that differ depending on
the second detail. Only the selected sources enter the reply context.
When the request supplies few retrieval cues, two lived
observations can provide material for exploration. The response can use a
specific detail from each to propose one feasible application. Each episode's
evidence and the new application retain separate attribution. The pair takes
space within the existing episode and word budget. Set
`memory_context_creative_pairs=false` for an episode-relevance control.

Options are supplied at runtime. Both normal speak and the daemon use the same
packet frozen by `open_mouth`. The low-level `remember_with` API still exposes
explicit recall biases for experiments.

Compatible HTTP backends use the structured protocol. Existing custom/rule
narrators report no protocol capability and retain their historical reply path
when all components are enabled. When a component is cut they receive filtered
values, including factual passages and tentative interpretations. Model
experiments with the new contract require a compatible backend.

To audit the prepared packet without an extra reply call:

```rust
# fn inspect(organ: &mut selmem::SelectiveMemory) {
let draft = organ.open_mouth("A current question");
let narrator = organ.narrator_arc();
println!("{}", draft.delivery_audit_json(narrator.as_ref()));
println!("{}", draft.memory_reply().system_prompt());
println!("{}", draft.memory_reply().user_prompt());
organ.cancel_mouth(&draft);
# }
```

Normal recall can still perform its existing model calls/write-backs. The
adapter adds no calls. Capability/audit metadata does not prove model influence.

## Controls and compatibility

`memory_use=neutral` uses the same new base prompt and attribution guide without
the experience-use contract. This is the clean instruction control.
`memory_context=legacy` plus `memory_use=legacy` explicitly restores historical
HTTP replies. The historical prompt already asks the model to follow its
reading profile; it is not a neutral control. Component cuts require structured
format. Invalid option values fail explicitly.

These defaults change future native organ replies. Existing result files are
not edited. Older standalone experiment generators with their own final prompt
are not retroactively changed by a library default. In particular, replay-009
bypasses the organ mouth: use the new memory replay runner to evaluate the new
contract, rather than relaunching replay-009 with different config keys.

Current defaults are described here; historical patch installation notes are retained in Git history.


## Adaptive workspace

`open_mouth` and `open_mouth_readonly` share the router. A structured Experience response can include a `creative_workspace` with source IDs, text and status `hypotheses_only`. The workspace requires episodes, dispositions, associations, affect, creative pairs and reconstruction. Minimal keeps the ordinary pair and omits the workspace. Disabling creative pairs removes both paths.

The ID limit counts the union of direct episode IDs and workspace IDs. A direct source used twice occupies one slot. Both appearances still consume space in the serialized text. A request with six occupied slots can exchange up to two eligible trailing episodes. If a pair protects the last one, at most one exchange remains. If no projection fits, the primary packet stays intact.

| Setting | Standard structured delivery | Van Gogh V1 | Van Gogh V2 |
| --- | ---: | ---: | ---: |
| Distinct sources | 4 | 32 | 64 |
| Words per episode | 160 | 160 | 160 |
| Content words | 600 | 8,500 | 16,000 |
| Serialized memory tokens | No extra cap | 16,000 | 16,000 |

Both studies use `cl100k_base` for serialized memory. Instructions, the brief and output are outside the ceiling. These study settings do not expand Claire’s defaults. Inspect `draft.memory_reply().filtered_context()` for the final packet. A preferred operation exists only if its supporting workspace survived filtering.

[Worked example](https://jbsalles.github.io/Selmem/#C3c) · [Profile comparison](../experiments/vangogh-realistic/PROFILES-V2.md)

## Indexed discovery versus delivery

Adaptive candidate discovery changes the shortlist, not the structured
context budget. The native ranker, evidence protections, reconstruction
and final context packing still apply. Factual, marked/lineage and small
book routes remain exhaustive. A candidate quota limits individual lanes,
not the final context word/token count or a total disk-read cap. Use
[Scaling](SCALING.md) to choose modes and compare selected-ID overlap
before attributing behavioral changes to memory context length.
