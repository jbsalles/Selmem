//! Dependency-complete work units for resumable self-model consolidation.
//! The catalog contains IDs, not copied episode payloads.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type WorkGroups = BTreeMap<String, Vec<String>>;

fn add(groups: &mut WorkGroups, key: String, id: &str) {
    groups.entry(key).or_default().push(id.to_owned());
}

fn facet_key(facet: &ContextFacet) -> String {
    format!("facet:{facet:?}")
}

pub(crate) fn episode_eligible(t: &MemoryTrace) -> bool {
    consolidation::eligible_episode(t)
}

fn bootstrap_candidate(t: &MemoryTrace) -> bool {
    t.personal.action_effect.is_none()
        && t.attribution == Attribution::Internal
        && t.stake_kind == StakeKind::Decision
        && t.bearer == Bearer::Self_
}

// The evidence list is built from every logical trace, in checkpointed
// batches. Appraisal links and scope facets may cross schema boundaries.
pub(crate) fn index_trace(groups: &mut WorkGroups, t: &MemoryTrace, scoped: bool) {
    let p = &t.personal;
    if p.role != SelfRole::Episode {
        if scoped || p.scope_parent.is_none() {
            groups.entry(format!("revision:{}", t.id)).or_default();
        }
        if p.action_effect.is_some() || p.action_learning != ActionLearning::None {
            add(groups, format!("action:{}", p.context), &t.id);
        }
        add(groups, format!("bootstrap:{}", p.context), &t.id);
        if scoped {
            let parent = p.scope_parent.as_deref().unwrap_or(&t.id);
            add(groups, format!("scope:{parent}"), &t.id);
        }
        return;
    }
    if !consolidation::eligible_episode(t) {
        return;
    }
    for id in p.appraisal.supports.iter().chain(&p.appraisal.contradicts) {
        add(groups, format!("revision:{id}"), &t.id);
    }
    if p.action_effect.is_some() {
        add(groups, format!("action:{}", p.context), &t.id);
    }
    if scoped && observed_action(t) {
        for facet in &p.scope_facets {
            add(groups, facet_key(facet), &t.id);
        }
    }
    if bootstrap_candidate(t) {
        if let Some(schema) = t.schema.as_ref().filter(|s| !s.is_empty()) {
            add(groups, format!("bootstrap:{schema}"), &t.id);
        }
    }
}

fn episodes(store: &MemoryStore, ids: &[String]) -> Vec<MemoryTrace> {
    let unique: BTreeSet<_> = ids.iter().collect();
    let mut traces: Vec<_> = unique
        .into_iter()
        .filter_map(|id| store.traces.get(id))
        .filter(|t| consolidation::eligible_episode(t))
        .cloned()
        .collect();
    // The full consolidation pass visits the same core/id order. Independent
    // observation roots therefore pick the same representative.
    traces.sort_by(|a, b| {
        let ca = if a.core.is_empty() { &a.gist } else { &a.core };
        let cb = if b.core.is_empty() { &b.gist } else { &b.core };
        ca.cmp(cb).then(a.id.cmp(&b.id))
    });
    traces
}

fn scoped_episodes(
    store: &MemoryStore,
    members: &[String],
    groups: &WorkGroups,
) -> Vec<MemoryTrace> {
    let mut ids = BTreeSet::new();
    for t in members.iter().filter_map(|id| store.traces.get(id)) {
        ids.extend(t.personal.support_ids.iter().cloned());
        ids.extend(t.personal.counter_ids.iter().cloned());
        // Scope recovery deliberately uses all observations of a facet, even
        // in a different schema or context. Missing evidence is not inferred.
        if t.personal.scope_parent.is_some() {
            if let Some(facet) = t.personal.scope_facets.first() {
                if let Some(matches) = groups.get(&facet_key(facet)) {
                    ids.extend(matches.iter().cloned());
                }
            }
        }
    }
    episodes(store, &ids.into_iter().collect::<Vec<_>>())
}

pub(crate) fn process(
    store: &mut MemoryStore,
    key: &str,
    stage: usize,
    groups: &WorkGroups,
    profile: &EntityProfile,
    narrator: &dyn Narrator,
    embedder: &dyn Embedder,
    scorer: &dyn PropositionScorer,
    scope_count: &mut usize,
) {
    let members = groups.get(key).map(Vec::as_slice).unwrap_or_default();
    match stage {
        1 => {
            let id = key.strip_prefix("revision:").expect("revision key");
            let valid = store.traces.get(id).is_some_and(|t| {
                t.personal.role != SelfRole::Episode
                    && (store.contextual_scope.enabled || t.personal.scope_parent.is_none())
            });
            if valid {
                let episodes = episodes(store, members);
                consolidation::revise_proposition(store, id, &episodes);
            }
        }
        2 => {
            let episodes = episodes(store, members);
            let mut props: Vec<_> = members
                .iter()
                .filter(|id| {
                    store
                        .traces
                        .get(*id)
                        .is_some_and(|t| t.personal.role != SelfRole::Episode)
                })
                .cloned()
                .collect();
            // The context includes all actions and facets. Practice may compare
            // different facets of the same action and sees newly formed beliefs.
            let created = action_effect::consolidate_ids(
                store,
                &episodes,
                embedder,
                Some(profile),
                Some(&props),
            );
            props.extend(created);
            practice::consolidate_ids(store, &episodes, embedder, Some(profile), Some(&props));
        }
        3..=5 => {
            if !store.contextual_scope.enabled {
                return;
            }
            let episodes = scoped_episodes(store, members, groups);
            match stage {
                3 => scope::update_scope(store, &episodes, scorer, Some(members)),
                4 => {
                    scope::recover_scope(store, &episodes, scorer, Some(members));
                    *scope_count += members
                        .iter()
                        .filter_map(|id| store.traces.get(id))
                        .filter(|t| {
                            !t.personal.retired
                                && t.personal.scope_parent.is_some()
                                && matches!(
                                    t.personal.scope_status,
                                    ScopeStatus::Candidate
                                        | ScopeStatus::Conditional
                                        | ScopeStatus::Conflicted
                                )
                        })
                        .count();
                }
                5 => {
                    let capacity = 32usize.saturating_sub(*scope_count);
                    let created = scope::propose_scope(
                        store,
                        &episodes,
                        embedder,
                        scorer,
                        Some(members),
                        Some(capacity),
                    );
                    *scope_count += created;
                }
                _ => unreachable!(),
            }
        }
        6 => {
            let context = key.strip_prefix("bootstrap:").expect("bootstrap key");
            let episodes = episodes(store, members);
            let group = episodes.iter().filter(|t| bootstrap_candidate(t)).collect();
            consolidation::bootstrap_group(
                store,
                context.to_owned(),
                group,
                narrator,
                embedder,
                scorer,
                Some(members),
            );
        }
        _ => unreachable!(),
    }
}
