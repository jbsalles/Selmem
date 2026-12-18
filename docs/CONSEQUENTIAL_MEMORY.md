# Learning from interpretation and consequences

The two changes address how SelMem uses a reconstructed experience and how an
agent’s actual results revise its preferences. This implementation uses the
existing episode, operation and self-model records in both vault formats.

## Plan and acceptance criteria

| Step | Change | Acceptance check |
|---|---|---|
| Verify a reconstruction | Deep sleep stores a material, supported emphasis as a separate reading. | Two accepted readings of the same episode produce different creative interpretations. The factual episode and archive still contain the original wording. |
| Carry a reading forward | The reading can cue its source in recall and affect admission of a related new observation. | Exchanging the reading under a matched history can change whether a later observation passes the gate. Suppression removes the cue. |
| Record consequences | The host supplies an observed action, its result and, for a trade-off, a viable alternative and a judgment of the result. | Retries use one observation identity. Two independent matching results can form an expectation before either result is recalled. |
| Reconsider a preference | Matching results support a scoped priority. Rejections and accepted opposing choices challenge it. | A tied history withholds the preference. A new majority can reverse it in the same scope. |
| Validate derived traits | The trait depends on the beliefs that cover its supporting episodes. | Split beliefs withhold the trait. Matching revisions allow a successor with the new sign. Save and reopen preserve that behavior. |
| Use the learned priority | Direct replies and the candidate selector receive the priority with its scope and support. | An applicable priority can distinguish otherwise comparable feasible answers. Factual requests omit it. |

## Reconstruction

Deep sleep uses the configured proposition scorer to check that a retelling is
supported by the frozen core. A specific, bounded change of emphasis in an
observed excerpt can create a `consolidated-interpretation` operation. The
operation records the source ID, former statement, new statement and confidence.
When a human explicitly revises the reading with `reinterpret`, subsequent
automatic rewrites defer to that reading.

Creative recall can deliver the new reading as a tentative interpretation
alongside the complete original evidence. The word and token limits still
apply. Within a creative packet, the leading episode and the source of a
qualified reading take precedence over extra episodes when the bundle fits. The
packet omits a reading whose required evidence is absent. Known scope facets
must match. Factual recall uses the frozen claim.

A matching later observed excerpt can receive up to 0.10 additional
self-relevance. The cue requires the same schema, matching explicit facets,
and at least two overlapping recall terms. SelMem records the cue on an
admitted observation. A cue never contributes a corroborating trial. It can
affect what survives, which can later affect what qualifies during consolidation.

Automatic retelling uses the existing narrator and scorer. A scorer that
abstains leaves an unverified rewrite out of this path. The default rule
narrator can also abstain. A raw gist difference alone supplies no qualification.

## Actions and preferences

Use `record_action_result` when the host can attest the result of an action this
agent executed. Supply a choice annotation when it was a trade-off.
`live_with_observed_excerpt`
records a bounded observation such as a view of a print. Public chat and
ordinary `/live` events still use their original report attribution.

The host action path retains a verified trial at admission even when it
resembles another observation. The trial still ages. A host should reuse the
same source and observation ID when retrying an event and assign another ID
only after an independent execution. Distinct outcomes for the same action and
scope count as counterexamples. A scoped expectation requires at least two
independently attested matching outcomes and a majority. The earlier co-recall
route can still qualify action-effect hypotheses from annotated excerpts.
Callers of `record_action_outcome` and `record_action_choice` use the earlier
admission and co-recall semantics.

For a trade-off, `benefit` and `cost` name the priority gained and the priority
sacrificed. `alternative` identifies a different feasible action. `accepted`
records the host’s judgment of the actual result. A repeated choice qualifies
a preference only with at least two independent accepted results and more
support than counterexamples. A confirmed contradiction receives a revision
appraisal before the next night. Learned preferences enter response selection
as scoped orientations. Their statements describe a trade-off and the grounding
check still evaluates historical claims against delivered episodes.

The legacy trait layer checks its support against current belief versions in
the same context, including known facets. A mixed or missing foundation
withholds the trait. A successor with fresh support records its link from the
earlier version through `superseded_by`. Existing vaults use their retained
support IDs for this check.

## Private HTTP interface

The private server accepts `POST /experience` with a source, stable observation
ID, context and observed event.

```json
{
  "source": "audience-study",
  "observation_id": "panel-1",
  "context": "workshop displays",
  "facets": {"lighting": "day"},
  "event": "On panel 1 I shortened the caption and visitors read it sooner.",
  "action_effect": {"action": "shorten the caption", "outcome": "visitors read it sooner"},
  "choice": {
    "benefit": "clarity",
    "cost": "detail",
    "alternative": "keep the long caption",
    "accepted": true
  }
}
```

`action_effect` and `choice` are optional on a plain verified observation. A
choice requires the action and observed result. The host can supply an exact
`excerpt` of the event of at most 48 words and 280 characters. Once an
observation is retained, an equivalent retry returns its trace ID with
`replayed` set to true. A changed claim or annotation for that identity returns
409. Admission still applies to plain observed episodes. The routes use the
private daemon’s bearer token when configured. Public demo clients cannot
submit host observations.

After separate trials, `POST /sleep` consolidates results. Submit known context
and facets with the next private `POST /turn` or `POST /speak`.

```json
{
  "text": "Which caption would you use for the next plate?",
  "intent": "decision",
  "context": "workshop displays",
  "facets": {"lighting": "day"}
}
```

Valid intents are `decision`, `creative`, `factual` and `factual_creative`.
For older text-only clients, the normal intent heuristic applies. The public
chat continues to use that heuristic. If the context is known but a required
facet is missing, the scoped preference stays unavailable.

## Verification

Run the end-to-end characterization with the Rust library and private HTTP handlers.

```bash
./run.sh test --locked --test experience_learning
```

The deterministic fixtures check source preservation, context limits,
suppression, both vault formats, observation identity, learning under matching
and conflicting conditions, and final response selection. A subsequent actor
evaluation can compare identical evidence with the reading present, exchanged
or withheld. Blind judges can score mechanism, feasibility and usefulness
separately. That evaluation is needed before attributing creative quality or
a stable behavioral signature to either change.
