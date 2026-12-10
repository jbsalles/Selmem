use crate::core::model::{AxiomLayer, Mood};
use crate::core::store::MemoryStore;
use crate::encode::EncodeInput;

/// Living identity colors a new event before the salience gate.
pub fn paint(store: &mut MemoryStore, mood: &Mood, input: &mut EncodeInput<'_>) {
    let axioms = store.living_axioms();
    if axioms.is_empty() {
        input.valence = (input.valence + 0.15 * mood.valence).clamp(-1.0, 1.0);
        input.arousal = (input.arousal + 0.08 * mood.arousal).clamp(0.0, 1.0);
        paint_latent(store, input);
        input.self_congruence = measure_congruence(store, input.schema.as_deref(), input.valence);
        return;
    }

    let event = input.event.to_lowercase();
    let mut pull_v = 0.0;
    let mut pull_d = 0.0;
    let mut pull_s = 0.0;
    let mut schema_hit: Option<String> = None;
    let mut hits = 0.0;

    for a in axioms {
        let w = match a.layer {
            AxiomLayer::Trait => 1.0,
            AxiomLayer::Belief => 0.7,
            AxiomLayer::Motif => 0.35,
        } * a.strength.max(0.15);
        let stmt = a.statement.to_lowercase();
        let schema = a.schema.as_deref().unwrap_or("");
        let related = schema_or_key(&event, schema, &stmt);
        if !related {
            continue;
        }
        hits += w;
        pull_v += w * a.valence;
        if a.valence < -0.2 {
            pull_d += w * 0.35;
        }
        pull_s += w;
        if schema_hit.is_none() && !schema.is_empty() {
            schema_hit = Some(schema.to_string());
        }
    }

    if hits > 0.0 {
        let v = pull_v / hits;
        input.valence = (0.65 * input.valence + 0.35 * v).clamp(-1.0, 1.0);
        input.disgust = (input.disgust + pull_d / hits.max(1.0)).clamp(0.0, 1.0);
        input.self_relevance = (input.self_relevance + 0.15 * pull_s.min(1.0)).clamp(0.0, 1.0);
        input.goal_align = (input.goal_align + 0.2 * pull_s.min(1.0)).clamp(0.0, 1.0);
        input.paint_from = Some("axiom".into());
        if input.schema.is_none() {
            input.schema = schema_hit;
        }
    }

    input.valence = (input.valence + 0.12 * mood.valence).clamp(-1.0, 1.0);
    input.arousal = (input.arousal + 0.08 * mood.arousal).clamp(0.0, 1.0);

    paint_latent(store, input);
    input.self_congruence = measure_congruence(store, input.schema.as_deref(), input.valence);
}

/// Does this hour describe the living self? Schema axioms only. No axiom +
/// a charged valence cannot sit anywhere → low congruence.
pub fn measure_congruence(store: &MemoryStore, schema: Option<&str>, valence: f32) -> f32 {
    let mut n = 0u32;
    let mut acc = 0.0f32;
    if let Some(s) = schema {
        for a in store.living_axioms() {
            if a.schema.as_deref() == Some(s) {
                n += 1;
                acc += a.valence;
            }
        }
    }
    if n == 0 {
        return if valence.abs() >= 0.40 { 0.22 } else { 0.50 };
    }
    let identity_v = acc / n as f32;
    let align = (identity_v * valence).clamp(-1.0, 1.0);
    (0.50 + 0.50 * align).clamp(0.0, 1.0)
}

/// Scene forgotten, charge still pulls the next event.
fn paint_latent(store: &mut MemoryStore, input: &mut EncodeInput<'_>) {
    use crate::core::model::TraceStatus;
    let event = input.event.to_lowercase();
    let mut related: Vec<_> = store
        .traces
        .values()
        .filter(|t| {
            if t.suppressed
                || t.channel.verbatim()
                || t.status != TraceStatus::Latent
                || crate::core::self_model::facets_conflict(
                    &t.personal.scope_facets,
                    &input.personal.scope_facets,
                )
            {
                return false;
            }
            let schema = t.schema.as_deref().unwrap_or("");
            schema_or_key(&event, schema, &t.core) || schema_or_key(&event, schema, &t.gist)
        })
        .collect();
    if !related.is_empty() {
        related.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        let n = related.len() as f32;
        let pull_v: f32 = related.iter().map(|t| t.valence).sum();
        let pull_d: f32 = related.iter().map(|t| t.disgust).sum();
        input.valence = (0.7 * input.valence + 0.3 * (pull_v / n)).clamp(-1.0, 1.0);
        input.disgust = (input.disgust + 0.25 * (pull_d / n)).clamp(0.0, 1.0);
        input.paint_from = Some("latent".into());
    }
}

/// A newly admitted experience can bring back one closely related latent core.
pub(crate) fn reactivate_latent(
    store: &mut MemoryStore,
    trigger_id: &str,
    event: &str,
    cue_schema: Option<&str>,
) {
    use crate::core::model::{now_secs, TraceStatus};
    let Some(trigger) = store.traces.get(trigger_id) else {
        return;
    };
    if trigger.source == "talk"
        || trigger.channel.verbatim()
        || trigger.suppressed
        || trigger.personal.evidence == crate::SelfEvidence::Interpretation
        || trigger.personal.role != crate::SelfRole::Episode
    {
        return;
    }
    let related = store
        .traces
        .values()
        .filter_map(|t| {
            if t.suppressed
                || t.channel.verbatim()
                || t.status != TraceStatus::Latent
                || t.core.is_empty()
                || t.personal.evidence == crate::SelfEvidence::Interpretation
                || (t.source == trigger.source && t.observation_id == trigger.observation_id)
                || crate::core::self_model::facets_conflict(
                    &t.personal.scope_facets,
                    &trigger.personal.scope_facets,
                )
            {
                return None;
            }
            let prior_schema = t.schema.as_deref();
            if cue_schema
                .zip(prior_schema)
                .is_some_and(|(source, prior)| source != prior)
            {
                return None;
            }
            let same_schema = cue_schema.is_some() && cue_schema == prior_schema;
            let (shared, total) = crate::recall::retrieve::topic_overlap(event, &t.core);
            (shared >= 2 && (same_schema || 2 * shared >= total)).then_some((
                shared,
                same_schema,
                t.created_at,
                t.id.as_str(),
            ))
        })
        .max()
        .map(|(_, _, _, id)| id.to_owned());
    if let Some(id) = related {
        let t = store.traces.get_mut(&id).unwrap();
        if t.gist != t.core {
            t.embedding.clear();
        }
        t.gist = t.core.clone();
        t.status = TraceStatus::Cold;
        t.last_recalled_at = Some(now_secs());
        t.access = t.access.max(0.22);
        t.rehearsals = t.rehearsals.saturating_add(1);
        t.detach_strikes = 0;
    }
}

fn schema_or_key(event: &str, schema: &str, statement: &str) -> bool {
    if !schema.is_empty() && event.contains(&schema.to_lowercase()) {
        return true;
    }
    let keys = [
        "fidél", "loyal", "stayed", "abandon", "parti", "left", "trahi", "betray", "humili",
        "confian", "trust", "pluie", "rain", "aimer", "love", "peur", "fear", "honte", "shame",
    ];
    keys.iter()
        .any(|k| event.contains(k) && (statement.contains(k) || schema.contains(k)))
}
