//! Fourth night pass: motif → belief → contextual trait. Evidence is provenance,
//! never the number of copies or associative neighbors of an observation.
use crate::core::model::{new_id, now_secs, AxiomLayer, IdentityAxiom, MemoryTrace, TraceStatus};
use crate::core::store::MemoryStore;
use crate::recall::narrator::Narrator;
use std::collections::{BTreeMap, BTreeSet};

// Strings make semantic categories ordered without changing public enum APIs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Context {
    schema: String,
    stake_kind: String,
    bearer: String,
    loss_kind: String,
    attribution: String,
    subject: String,
    facets: Vec<crate::ContextFacet>,
}
type Family = (Context, String);
fn context(t: &MemoryTrace) -> Context {
    // The first annotated entity is the subject candidate. Object inventory
    // must not split otherwise equivalent observations of the same actor.
    let subject = t
        .semantic
        .entities
        .first()
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    Context {
        schema: t.schema.clone().unwrap_or_else(|| "self".into()),
        stake_kind: t.stake_kind.token().into(),
        bearer: t.bearer.token().into(),
        loss_kind: t.loss_kind.token().into(),
        attribution: t.attribution.token().into(),
        subject,
        facets: t.personal.scope_facets.clone(),
    }
}
fn family(t: &MemoryTrace) -> Family {
    (context(t), t.stake_mark.clone())
}
fn observation(t: &MemoryTrace) -> &str {
    t.observation_id.as_deref().unwrap_or(&t.id)
}
fn independent(store: &MemoryStore, ids: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut sorted = ids.to_vec();
    sorted.sort_by(|a, b| {
        let ta = &store.traces[a];
        let tb = &store.traces[b];
        // Prefer a surviving original over a merged myth; duplicates cannot
        // acquire extra weight just by being rehearsed or copied.
        (ta.status == TraceStatus::Myth)
            .cmp(&(tb.status == TraceStatus::Myth))
            .then_with(|| hour_charge(tb).total_cmp(&hour_charge(ta)))
            .then(ta.core.cmp(&tb.core))
            .then(a.cmp(b))
    });
    sorted.retain(|id| seen.insert(observation(&store.traces[id]).to_string()));
    sorted.sort_by(|a, b| {
        store.traces[a]
            .core
            .cmp(&store.traces[b].core)
            .then(store.traces[a].created_at.cmp(&store.traces[b].created_at))
            .then(a.cmp(b))
    });
    sorted
}
fn compatible_axiom(store: &MemoryStore, ax: &IdentityAxiom, key: &Family) -> bool {
    ax.schema.as_deref() == Some(key.0.schema.as_str())
        && ax.stake_mark == key.1
        && ax.stake_kind.token() == key.0.stake_kind
        && ax.bearer.token() == key.0.bearer
        && ax.loss_kind.token() == key.0.loss_kind
        && ax
            .support_trace_ids
            .iter()
            .filter_map(|id| store.traces.get(id))
            .all(|t| family(t) == *key)
}

pub fn run(store: &mut MemoryStore, _narrator: &dyn Narrator) -> Vec<IdentityAxiom> {
    crate::recall::interpretation::consolidate(store);
    let prior: Vec<_> = store.living_axioms().iter().map(|a| a.id.clone()).collect();
    let mut axioms = extract_axioms(store);
    axioms.extend(promote_traits(store));
    rust_unused(store, &prior);
    axioms
}
fn rust_unused(store: &mut MemoryStore, prior: &[String]) {
    for id in prior {
        rust_one(store, id);
    }
}

pub(crate) fn rust_one(store: &mut MemoryStore, id: &str) {
    let unused = store.axioms.get(id).is_some_and(|ax| {
        !ax.support_trace_ids
            .iter()
            .any(|id| store.traces.get(id).is_some_and(|t| t.rehearsals > 0))
    });
    if unused {
        if let Some(ax) = store.axioms.get_mut(id) {
            ax.strength = (ax.strength - 0.05).max(ax.layer.strength_floor());
        }
    }
}

fn eligible(t: &MemoryTrace) -> bool {
    !t.suppressed
        && t.personal.role == crate::SelfRole::Episode
        && !t.channel.verbatim()
        && matches!(
            t.status,
            TraceStatus::Active | TraceStatus::Cold | TraceStatus::Myth
        )
}

pub(crate) fn trace_trait_key(t: &MemoryTrace) -> String {
    format!("trait:{:?}", context(t))
}

pub(crate) fn family_key(t: &MemoryTrace) -> Option<String> {
    eligible(t).then(|| format!("family:{:?}", family(t)))
}

pub(crate) fn run_family(store: &mut MemoryStore, ids: &[String]) -> Vec<IdentityAxiom> {
    let mut groups = BTreeMap::<Family, Vec<String>>::new();
    for t in ids
        .iter()
        .filter_map(|id| store.traces.get(id))
        .filter(|t| eligible(t))
    {
        groups.entry(family(t)).or_default().push(t.id.clone());
    }
    extract_groups(store, groups)
}
fn extract_axioms(store: &mut MemoryStore) -> Vec<IdentityAxiom> {
    let mut groups: BTreeMap<Family, Vec<String>> = BTreeMap::new();
    for t in store.traces.values().filter(|t| eligible(t)) {
        groups.entry(family(t)).or_default().push(t.id.clone());
    }
    extract_groups(store, groups)
}

fn extract_groups(
    store: &mut MemoryStore,
    groups: BTreeMap<Family, Vec<String>>,
) -> Vec<IdentityAxiom> {
    let mut created = Vec::new();
    for (key, ids) in groups {
        let mut support = independent(store, &ids);
        let mut charge = schema_charge(store, &support);
        if support.len() < 2 && charge < 0.28 {
            continue;
        }
        let live_n = support
            .iter()
            .filter(|id| store.traces[*id].status != TraceStatus::Myth)
            .count();
        if live_n == 0 {
            continue;
        }
        let prev = store
            .axioms
            .values()
            .filter(|a| {
                a.layer != AxiomLayer::Trait
                    && a.superseded_by.is_none()
                    && compatible_axiom(store, a, &key)
                    && store.axiom_available(a)
            })
            .min_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)))
            .cloned();
        let mut mean_v = weighted_valence(store, &support);
        let mut revision = false;
        if let Some(old) = &prev {
            let mut known = BTreeSet::new();
            let mut generation = vec![old.id.clone()];
            let mut ancestors = BTreeSet::new();
            while let Some(id) = generation.pop() {
                if !ancestors.insert(id.clone()) {
                    continue;
                }
                if let Some(ax) = store.axioms.get(&id) {
                    known.extend(
                        ax.support_trace_ids
                            .iter()
                            .filter_map(|id| store.traces.get(id))
                            .map(|t| observation(t).to_string()),
                    );
                }
                generation.extend(
                    store
                        .axioms
                        .values()
                        .filter(|a| a.superseded_by.as_deref() == Some(&id))
                        .map(|a| a.id.clone()),
                );
            }
            let contrary: Vec<_> = support
                .iter()
                .filter(|id| {
                    let t = &store.traces[*id];
                    !known.contains(observation(t))
                        && old.valence * t.valence < 0.0
                        && t.valence.abs() >= 0.2
                })
                .cloned()
                .collect();
            let flipped =
                old.valence * mean_v < 0.0 || (old.valence.abs() < 0.15 && mean_v.abs() >= 0.30);
            // Strong beliefs resist one contrary episode, but three independent
            // charged observations can revise them. Replaying the night cannot.
            revision = (old.strength < 0.36 && flipped)
                || (contrary.len() >= 3
                    && schema_charge(store, &contrary) >= old.strength.max(0.45));
            if revision && !contrary.is_empty() {
                support = contrary;
                charge = schema_charge(store, &support);
                mean_v = weighted_valence(store, &support);
            }
            if !revision {
                let agreeing: Vec<_> = support
                    .iter()
                    .filter(|id| old.valence * store.traces[*id].valence >= 0.0)
                    .cloned()
                    .collect();
                let agreeing_charge = schema_charge(store, &agreeing);
                if let Some(ax) = store.axioms.get_mut(&old.id) {
                    for id in &agreeing {
                        if !ax.support_trace_ids.contains(id) {
                            ax.support_trace_ids.push(id.clone());
                        }
                    }
                    ax.support_trace_ids.sort();
                    if agreeing.len() >= 3
                        && agreeing_charge >= 0.45
                        && ax.layer == AxiomLayer::Motif
                    {
                        ax.layer = AxiomLayer::Belief;
                        ax.strength = ax.strength.max(AxiomLayer::Belief.strength_floor());
                    }
                }
                continue;
            }
        }
        let layer = if support.len() >= 3 && charge >= 0.45 {
            AxiomLayer::Belief
        } else {
            AxiomLayer::Motif
        };
        let first = &store.traces[&support[0]];
        let ax = IdentityAxiom {
            id: new_id("ax"),
            statement: stake_axiom(store, &key.0.schema, &key.1, &support, mean_v),
            support_trace_ids: support,
            valence: mean_v,
            strength: (0.22 + charge).clamp(layer.strength_floor(), layer.strength_cap()),
            created_at: now_secs(),
            superseded_by: None,
            schema: Some(key.0.schema.clone()),
            layer,
            stake_kind: first.stake_kind,
            bearer: first.bearer,
            loss_kind: first.loss_kind,
            stake_mark: key.1,
        };
        if revision {
            if let Some(old) = prev.and_then(|p| store.axioms.get_mut(&p.id)) {
                old.superseded_by = Some(ax.id.clone());
            }
        }
        store.add_axiom(ax.clone());
        created.push(ax);
    }
    created
}
fn live_belief_context(store: &MemoryStore, belief: &IdentityAxiom) -> Option<Context> {
    if belief.layer != AxiomLayer::Belief
        || belief.strength < 0.45
        || !store.axiom_available(belief)
    {
        return None;
    }
    let ctx = context(store.traces.get(belief.support_trace_ids.first()?)?);
    (belief.support_trace_ids.len() >= 3
        && belief.support_trace_ids.iter().all(|id| {
            store
                .traces
                .get(id)
                .is_some_and(|t| t.status != TraceStatus::Latent && context(t) == ctx)
        }))
    .then_some(ctx)
}

fn trait_context(store: &MemoryStore, axiom: &IdentityAxiom) -> Option<Context> {
    let source = store.traces.get(axiom.support_trace_ids.first()?)?;
    let ctx = context(source);
    (axiom.schema.as_deref()?.strip_prefix("contextual:") == Some(ctx.schema.as_str())
        && axiom
            .support_trace_ids
            .iter()
            .all(|id| store.traces.get(id).is_some_and(|t| context(t) == ctx)))
    .then_some(ctx)
}

pub(crate) fn is_contextual_trait(axiom: &IdentityAxiom) -> bool {
    axiom.layer == AxiomLayer::Trait
        && axiom
            .schema
            .as_deref()
            .is_some_and(|s| s.starts_with("contextual:"))
}

fn sign(valence: f32) -> i8 {
    if valence > 0.2 {
        1
    } else if valence < -0.2 {
        -1
    } else {
        0
    }
}

// Use catalog schema metadata to reject unrelated beliefs before reading a
// single support. Check the actual support context afterward as before.
fn support_schema_matches(store: &MemoryStore, id: &str, schema: &str) -> bool {
    if let Some(header) = store.traces.page_header(id) {
        return header.schema.as_deref().unwrap_or("self") == schema;
    }
    store
        .traces
        .get(id)
        .is_some_and(|t| t.schema.as_deref().unwrap_or("self") == schema)
}

// Check the derivation against current belief versions. Suppression and
// forgetting can make a trait unavailable before another deep night.
pub(crate) fn contextual_trait_available(store: &MemoryStore, axiom: &IdentityAxiom) -> bool {
    let Some(ctx) = trait_context(store, axiom) else {
        return false;
    };
    let parents = store
        .axioms
        .values()
        .filter(|belief| {
            belief.layer == AxiomLayer::Belief
                && belief.strength >= 0.45
                && belief
                    .support_trace_ids
                    .first()
                    .is_some_and(|id| support_schema_matches(store, id, &ctx.schema))
                && live_belief_context(store, belief).as_ref() == Some(&ctx)
        })
        .collect::<Vec<_>>();
    if parents
        .iter()
        .any(|parent| sign(parent.valence) != sign(axiom.valence))
    {
        return false;
    }
    let supporting_parents = parents.iter().filter(|parent| {
        parent
            .support_trace_ids
            .iter()
            .any(|id| axiom.support_trace_ids.contains(id))
    });
    let parent_marks: BTreeSet<_> = supporting_parents.map(|p| &p.stake_mark).collect();
    parent_marks.len() >= 2
        && axiom
            .support_trace_ids
            .iter()
            .all(|id| parents.iter().any(|p| p.support_trace_ids.contains(id)))
}

pub(crate) fn trait_key(store: &MemoryStore, axiom_id: &str) -> Option<String> {
    let axiom = store.axioms.get(axiom_id)?;
    live_belief_context(store, axiom).map(|ctx| format!("trait:{ctx:?}"))
}

pub(crate) fn run_trait_group(store: &mut MemoryStore, ids: &[String]) -> Vec<IdentityAxiom> {
    let mut groups = BTreeMap::<Context, Vec<IdentityAxiom>>::new();
    for axiom in ids.iter().filter_map(|id| store.axioms.get(id)) {
        if let Some(ctx) = live_belief_context(store, axiom) {
            groups.entry(ctx).or_default().push(axiom.clone());
        }
    }
    promote_groups(store, groups)
}

fn promote_traits(store: &mut MemoryStore) -> Vec<IdentityAxiom> {
    let mut groups: BTreeMap<Context, Vec<IdentityAxiom>> = BTreeMap::new();
    for axiom in store.axioms.values() {
        if let Some(ctx) = live_belief_context(store, axiom) {
            groups.entry(ctx).or_default().push(axiom.clone());
        }
    }
    promote_groups(store, groups)
}

fn promote_groups(
    store: &mut MemoryStore,
    groups: BTreeMap<Context, Vec<IdentityAxiom>>,
) -> Vec<IdentityAxiom> {
    let mut out = Vec::new();
    for (ctx, mut beliefs) in groups {
        if beliefs.len() < 2
            || beliefs
                .iter()
                .any(|b| sign(b.valence) != sign(beliefs[0].valence))
        {
            continue;
        }
        beliefs.sort_by(|a, b| a.stake_mark.cmp(&b.stake_mark).then(a.id.cmp(&b.id)));
        let mut seen = BTreeSet::new();
        let mut marks = BTreeSet::new();
        let mut support = Vec::new();
        for ax in beliefs {
            let ids = independent(store, &ax.support_trace_ids);
            let origins: Vec<_> = ids
                .iter()
                .map(|id| observation(&store.traces[id]).to_string())
                .collect();
            if marks.contains(&ax.stake_mark)
                || origins.is_empty()
                || origins.iter().any(|id| seen.contains(id))
            {
                continue;
            }
            seen.extend(origins);
            support.extend(ids);
            marks.insert(ax.stake_mark);
        }
        if marks.len() < 2 {
            continue;
        }
        support.sort_unstable();
        let v = weighted_valence(store, &support);
        let schema = format!("contextual:{}", ctx.schema);
        let previous = store
            .axioms
            .values()
            .filter(|a| {
                is_contextual_trait(a)
                    && a.superseded_by.is_none()
                    && a.schema.as_deref() == Some(schema.as_str())
                    && trait_context(store, a).as_ref() == Some(&ctx)
            })
            .map(|a| a.id.clone())
            .collect::<Vec<_>>();
        if previous.iter().any(|id| {
            let a = &store.axioms[id];
            sign(a.valence) == sign(v) && a.support_trace_ids == support
        }) {
            continue;
        }
        let first = &store.traces[&support[0]];
        let ax = IdentityAxiom {
            id: new_id("ax"),
            statement: stake_axiom(store, &schema, "", &support, v),
            support_trace_ids: support,
            valence: v,
            strength: AxiomLayer::Trait.strength_cap() * 0.72,
            created_at: now_secs(),
            superseded_by: None,
            schema: Some(schema),
            layer: AxiomLayer::Trait,
            stake_kind: first.stake_kind,
            bearer: first.bearer,
            loss_kind: first.loss_kind,
            stake_mark: String::new(),
        };
        for id in previous {
            store.axioms.get_mut(&id).unwrap().superseded_by = Some(ax.id.clone());
        }
        store.add_axiom(ax.clone());
        out.push(ax);
    }
    out
}
fn hour_charge(t: &MemoryTrace) -> f32 {
    let raw = t.valence.abs() * t.arousal.max(0.05) * t.self_relevance.max(0.05);
    if t.permanence < 0.40 {
        raw * 0.25
    } else {
        raw
    }
}
fn schema_charge(store: &MemoryStore, ids: &[String]) -> f32 {
    ids.iter().map(|id| hour_charge(&store.traces[id])).sum()
}
fn weighted_valence(store: &MemoryStore, ids: &[String]) -> f32 {
    let mut w = 0.0;
    let mut acc = 0.0;
    for id in ids {
        let t = &store.traces[id];
        let c = hour_charge(t).max(0.02);
        w += c;
        acc += c * t.valence;
    }
    if w <= 0.0 {
        0.0
    } else {
        acc / w
    }
}
fn stake_axiom(
    store: &MemoryStore,
    schema: &str,
    mark: &str,
    ids: &[String],
    valence: f32,
) -> String {
    let first = &store.traces[&ids[0]];
    let sign = if valence <= -0.2 {
        "against"
    } else if valence >= 0.2 {
        "for"
    } else {
        "under"
    };
    format!(
        "stake={} bearer={} loss={} agency={} mark={mark} n={} sign={sign} schema={schema}",
        first.stake_kind.token(),
        first.bearer.token(),
        first.loss_kind.token(),
        first.attribution.token(),
        ids.len()
    )
}
