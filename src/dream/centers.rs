//! Schema centers: one prototype per schema. Periphery falls toward it.

use crate::core::model::{
    now_secs, Attribution, Channel, DriftEvent, DriftKind, SchemaCenter, TraceStatus,
};
use crate::core::store::MemoryStore;
use crate::encode::scoring::lexical_similarity;

/// Rebuild centers from living hours and axioms. One node per schema.
pub fn refresh(store: &mut MemoryStore) {
    use std::collections::BTreeMap;
    let mut groups: BTreeMap<String, Vec<&crate::MemoryTrace>> = BTreeMap::new();
    for trace in store.traces.values() {
        if let Some(schema) = &trace.schema {
            if trace.channel != Channel::Log
                && trace.personal.role == crate::SelfRole::Episode
                && !trace.suppressed
                && trace.status != TraceStatus::Latent
            {
                groups.entry(schema.clone()).or_default().push(trace);
            }
        }
    }
    let mut strongest = BTreeMap::new();
    for axiom in store.living_axioms() {
        if let Some(schema) = &axiom.schema {
            strongest.entry(schema.clone()).or_insert(axiom);
            groups.entry(schema.clone()).or_default();
        }
    }
    let mut next = std::collections::HashMap::new();
    for (schema, hours) in groups {
        if let Some(c) = build(&schema, hours, strongest.get(&schema).copied()) {
            next.insert(schema, c);
        }
    }
    store.centers = next.into();
}

/// Refresh one complete schema. Remove stale centers only for that schema.
pub(crate) fn refresh_schema(store: &mut MemoryStore, schema: &str, ids: &[String]) {
    let next = {
        let hours: Vec<_> = ids
            .iter()
            .filter_map(|id| store.traces.get(id))
            .filter(|t| {
                t.schema.as_deref() == Some(schema)
                    && t.channel != Channel::Log
                    && t.personal.role == crate::SelfRole::Episode
                    && !t.suppressed
                    && t.status != TraceStatus::Latent
            })
            .collect();
        let ax = store
            .axioms
            .values()
            .filter(|a| a.schema.as_deref() == Some(schema) && store.axiom_available(a))
            .min_by(|a, b| {
                b.strength
                    .total_cmp(&a.strength)
                    .then(a.statement.cmp(&b.statement))
                    .then(a.created_at.cmp(&b.created_at))
                    .then(a.id.cmp(&b.id))
            });
        build(schema, hours, ax)
    };
    if let Some(center) = next {
        store.centers.insert(schema.to_string(), center);
    } else {
        store.centers.remove(schema);
    }
}

fn build(
    schema: &str,
    mut hours: Vec<&crate::MemoryTrace>,
    axiom: Option<&crate::IdentityAxiom>,
) -> Option<SchemaCenter> {
    hours.sort_by(|a, b| hub_key(b).cmp(&hub_key(a)).then_with(|| a.id.cmp(&b.id)));

    if hours.len() < 2 && axiom.is_none() {
        return None;
    }

    let hub = hours.first().copied();
    let core = if let Some(h) = hub {
        if !h.core.is_empty() {
            h.core.clone()
        } else {
            h.gist.clone()
        }
    } else {
        axiom.map(|a| a.statement.clone()).unwrap_or_default()
    };
    if core.trim().is_empty() {
        return None;
    }
    let valence = if let Some(a) = axiom {
        a.valence
    } else {
        hours.iter().map(|t| t.valence).sum::<f32>() / hours.len().max(1) as f32
    };
    let weight = hours.len() as f32 + axiom.map(|a| a.strength).unwrap_or(0.0);
    Some(SchemaCenter {
        schema: schema.to_string(),
        core,
        valence,
        weight,
        hub_id: hub.map(|t| t.id.clone()),
        axiom_id: axiom.map(|a| a.id.clone()),
    })
}

fn hub_key(t: &crate::core::model::MemoryTrace) -> (i32, i32, i32) {
    (
        (t.anchor * 1000.0) as i32,
        (t.permanence * 1000.0) as i32,
        (t.self_relevance * 1000.0) as i32,
    )
}

/// Pull faded Internal periphery onto the schema prototype. Core stays.
pub fn gravitate(store: &mut MemoryStore) -> u32 {
    gravitate_ids(store, None)
}

pub(crate) fn gravitate_ids(store: &mut MemoryStore, selected: Option<&[String]>) -> u32 {
    let mut groups = std::collections::BTreeMap::<String, Vec<String>>::new();
    let traces: Box<dyn Iterator<Item = &crate::MemoryTrace>> = match selected {
        Some(ids) => Box::new(ids.iter().filter_map(|id| store.traces.get(id))),
        None => Box::new(store.traces.values()),
    };
    for trace in traces {
        if let Some(schema) = &trace.schema {
            groups
                .entry(schema.clone())
                .or_default()
                .push(trace.id.clone());
        }
    }
    let schemas: Vec<_> = if selected.is_some() {
        groups.keys().cloned().collect()
    } else {
        let mut xs: Vec<_> = store.centers.keys().cloned().collect();
        xs.sort();
        xs
    };
    let mut n = 0u32;
    for schema in schemas {
        let (hub, proto, valence) = {
            let Some(c) = store.visible_center(&schema) else {
                continue;
            };
            (c.hub_id.clone(), c.core.clone(), c.valence)
        };
        if proto.is_empty() {
            continue;
        }
        let ids = groups.remove(&schema).unwrap_or_default();
        for id in ids {
            if hub.as_deref() == Some(id.as_str()) {
                continue;
            }
            let Some(t) = store.traces.get(&id) else {
                continue;
            };
            if t.suppressed
                || t.personal.role != crate::SelfRole::Episode
                || t.channel.verbatim()
                || t.status == TraceStatus::Latent
            {
                continue;
            }
            if t.attribution != Attribution::Internal {
                continue;
            }
            if t.fidelity >= 0.62 {
                continue;
            }
            if lexical_similarity(&t.gist, &proto) >= 0.50 {
                continue;
            }
            if let Some(t) = store.traces.get_mut(&id) {
                t.gist = proto.chars().take(280).collect();
                t.drifts.push(DriftEvent {
                    kind: DriftKind::Rewrite,
                    at: now_secs(),
                    note: "schema-center".into(),
                    fidelity_delta: -0.01,
                    valence_delta: 0.0,
                    disgust_delta: 0.0,
                });
                t.fidelity = (t.fidelity - 0.01).max(0.15);
                // Weak valence tug toward the prototype, not a overwrite.
                t.valence = 0.85 * t.valence + 0.15 * valence;
                t.clamp();
                n += 1;
            }
        }
    }
    n
}
