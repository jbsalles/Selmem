//! Automatic projection reuses the turn's ranking. No second narrator,
//! embedding pass, rehearsal, or feedback from the agent's own reply.
use super::{
    adaptive, associative, context::focus::Frame, select_transfer, topic_relevance, ScoredTrace,
};
use crate::core::creative::{activate, eligible};
use crate::recall::memory_context::CreativeWorkspace;
use crate::{
    CreativeAudit, CreativeFocus, CreativeIntent, CreativeMode, CreativePool, CreativeRequest,
    CreativeRoute, CreativeStrategy, CreativeTransform, DepthPolicy, FocusedPool, MemoryContext,
    MemoryContextOptions, RecallIntent, RecalledMemory, SelectiveMemory,
};
use std::collections::BTreeSet;

fn words(text: &str) -> usize {
    text.split_whitespace().count()
}

fn decision(query: &str) -> bool {
    let q = query.trim().to_lowercase();
    [
        "should i ",
        "should we ",
        "which would ",
        "which option ",
        "choose ",
        "help me choose ",
        "what should ",
        "where should ",
        "pick one ",
        "how should ",
        "que devrais",
        "dois-je ",
        "aide-moi à choisir",
        "choisis ",
        "quelle option ",
        "où devrais",
        "comment choisir",
    ]
    .iter()
    .any(|prefix| q.starts_with(prefix))
}

impl SelectiveMemory {
    pub(crate) fn automatic_recall(
        &mut self,
        query: &str,
        scope: &[crate::ContextFacet],
        dump: &super::RetrievalDump,
        context: &mut MemoryContext,
        o: &MemoryContextOptions,
    ) -> Option<CreativeIntent> {
        let s = self.memory_mechanisms();
        if !self.cut.reconstruct
            || !context.allows_workspace(o)
            || !(s.selection
                || s.lexical
                || s.associative
                || s.reconstruct
                || s.reactivate
                || s.recombine
                || s.abstract_relations)
        {
            return None;
        }
        let creative = match context.intent? {
            RecallIntent::Creative => true,
            RecallIntent::Decision if decision(query) => false,
            _ => return None,
        };
        let base = context.filtered(o);
        let adaptive = creative && self.memory_profile() == crate::MemoryProfile::Adaptive;
        let store = &self.store;
        let mut profile = self.profile.clone();
        let source_cap = if o.max_episodes == 4 {
            o.max_episodes.min(profile.max_recall)
        } else {
            o.max_episodes
        };
        let limit = if adaptive {
            source_cap
        } else {
            source_cap.min(if creative { 24 } else { 2 })
        };
        if limit < 2 {
            return None;
        }
        let expand = adaptive && source_cap > 24 && o.words > 3200;
        let slots = if adaptive && source_cap == o.max_episodes {
            exchangeable(&base, dump)
        } else {
            Vec::new()
        };
        let budget = o
            .words
            .min(64000)
            .saturating_sub(base.content_words)
            .min(if expand {
                64000
            } else if creative {
                3200
            } else {
                160
            });
        if budget < 32 {
            return None;
        }
        profile.max_recall = if expand {
            2 * source_cap
        } else if creative {
            24
        } else {
            8
        };
        let focus = CreativeFocus {
            selection: s.selection,
            propagation: s.propagation,
            identity: s.identity,
            divergence: creative && s.divergence,
        };
        let frame = Frame::new(query, focus, self.cut.self_cues);
        let brief = adaptive.then(|| crate::encode::scoring::token_set(query));
        let allowed = |id: &str| {
            store.traces.get(id).is_some_and(|t| {
                eligible(store, &profile, t)
                    && !brief
                        .as_ref()
                        .is_some_and(|q| super::functional::echo(q, t))
                    && !crate::core::self_model::facets_conflict(&t.personal.scope_facets, scope)
                    && !t.core.trim().is_empty()
                    && words(&t.gist) <= o.episode_words
            })
        };
        // A reviewed partner can lack lexical relevance to the brief. Only
        // admit the partner of a grounded, delivered action. The ordinary
        // access, suppression, scope and delivery checks below still apply.
        let search = &store.creative.search_options;
        let narrative = adaptive
            .then(|| crate::core::creative::narrative::Model::build(store, &profile))
            .flatten();
        let bridge = base.creative_pair.as_ref().and_then(|[a, b]| {
            (adaptive
                && search.expand
                && allowed(a)
                && allowed(b)
                && dump
                    .candidates
                    .iter()
                    .any(|r| r.trace_id == *a && r.is_eligible() && r.anchor > 0.)
                && ((search.roles
                    && crate::core::creative::roles::relation(&store.traces[a], &store.traces[b])
                        .is_some())
                    || narrative
                        .as_ref()
                        .and_then(|m| m.link(&store.traces[a], &store.traces[b]))
                        .is_some_and(|l| l.nominates())))
            .then_some(b)
        });
        let mut candidates: Vec<_> = dump
            .candidates
            .iter()
            .filter(|r| r.is_eligible() || bridge == Some(&r.trace_id))
            .take(512)
            .filter(|r| allowed(&r.trace_id))
            .take(if creative { 256 } else { 64 })
            .cloned()
            .collect();
        // A reviewed narrative partner can be beyond the workspace scan
        // window too. Exchange one slot without relaxing the source budget.
        if search.propagate {
            if let Some([a, b]) = &base.creative_pair {
                if bridge == Some(b)
                    && narrative
                        .as_ref()
                        .and_then(|m| m.link(&store.traces[a], &store.traces[b]))
                        .is_some_and(|l| l.nominates())
                    && candidates.iter().any(|r| r.trace_id == *a)
                    && !candidates.iter().any(|r| r.trace_id == *b)
                {
                    if let Some(row) = dump.candidates.iter().find(|r| r.trace_id == *b) {
                        if candidates.len() == 256 {
                            let slot = candidates.iter().rposition(|r| r.trace_id != *a).unwrap();
                            candidates.remove(slot);
                        }
                        candidates.push(row.clone());
                    }
                }
            }
        }
        let seeds = if expand {
            (limit / 4).clamp(6, 16)
        } else if creative {
            limit.clamp(2, 6)
        } else {
            2
        };
        let mut ids = if s.selection {
            frame.select(&candidates, store, seeds)
        } else {
            select_transfer(&candidates, store, seeds, false)
        };
        if ids.is_empty() {
            return None;
        }
        let mut activation = Default::default();
        if creative && s.reactivate {
            activate(store, &profile, &frame, &mut ids, &mut activation);
        }
        ids.retain(|id| allowed(id));
        if adaptive {
            if let Some(pair) = &base.creative_pair {
                if pair
                    .iter()
                    .all(|id| allowed(id) && candidates.iter().any(|r| r.trace_id == *id))
                {
                    ids.retain(|id| !pair.contains(id));
                    ids.splice(0..0, pair.iter().cloned());
                    ids.truncate(seeds);
                }
            }
        }
        let mut audit = CreativeAudit::default();
        if s.lexical {
            let cap = ids.len()
                + if expand {
                    limit / 4
                } else if creative {
                    4
                } else {
                    1
                };
            ids = adaptive::extend(store, query, cap, self.cut, &mut audit, ids, |cues| {
                candidates
                    .iter()
                    .filter_map(|r| {
                        let hit = topic_relevance(cues, &store.traces[&r.trace_id].core);
                        (hit > 0.).then(|| ScoredTrace {
                            score: r.score + hit,
                            ..r.clone()
                        })
                    })
                    .collect()
            });
        } else {
            audit.routes = ids
                .iter()
                .map(|id| CreativeRoute {
                    trace_id: id.clone(),
                    via: None,
                    reason: "direct",
                })
                .collect();
        }
        if s.associative {
            let mode = if !creative || !s.recursive {
                CreativeMode::Associative
            } else if s.propagation {
                CreativeMode::Propagation
            } else {
                CreativeMode::Recursive
            };
            associative::extend(
                store,
                &profile,
                self.cut,
                &mut ids,
                &mut audit,
                mode,
                expand,
                Some(&frame),
            );
        }
        // Filter indirect sources too. Never retain a link without its parent.
        let mut kept = BTreeSet::new();
        let mut distinct = BTreeSet::new();
        audit.routes.retain(|r| {
            allowed(&r.trace_id)
                && r.via.as_ref().map_or(true, |p| kept.contains(p))
                && (!adaptive
                    || distinct.insert(super::functional::key(&store.traces[&r.trace_id])))
                && kept.insert(r.trace_id.clone())
        });
        let build = |audit: CreativeAudit| {
            let items = audit
                .routes
                .iter()
                .map(|r| {
                    let t = &store.traces[&r.trace_id];
                    RecalledMemory {
                        trace_id: t.id.clone(),
                        narrative: t.gist.clone(),
                        fidelity: t.fidelity,
                        schema: t.schema.clone(),
                        channel: t.channel,
                        disclaimer: String::new(),
                        pulled_toward_core: false,
                        reconsolidated: false,
                    }
                })
                .collect();
            CreativePool::build(store, query, items, audit)
        };
        let pool = build(audit);
        let balanced = pool.render_balanced(
            DepthPolicy {
                reserve_depth: creative && s.reserve_depth,
                soft_inhibition: s.inhibition,
                mixed_gate: s.conditional,
                abstract_links: false,
            },
            budget,
            words,
        );
        let mut selected = CreativeAudit::default();
        let mut remaining = source_cap.saturating_sub(base.episodes.len()) + slots.len();
        let mut parents = BTreeSet::new();
        for index in balanced.selected {
            let r = &pool.audit().routes[index];
            if r.via.as_ref().is_some_and(|p| !parents.contains(p)) {
                continue;
            }
            if slots.contains(&r.trace_id)
                || !base.episodes.iter().any(|e| e.trace_id == r.trace_id)
            {
                if remaining == 0 {
                    continue;
                }
                remaining -= 1;
            }
            parents.insert(r.trace_id.clone());
            selected.routes.push(CreativeRoute {
                trace_id: r.trace_id.clone(),
                via: r.via.clone(),
                reason: r.reason,
            });
            if selected.routes.len() >= limit {
                break;
            }
        }
        if selected.routes.len() < 2 {
            return None;
        }
        let mut pool = FocusedPool::freeze(build(selected), store, &frame);
        if adaptive {
            if let Some([a, b]) = &base.creative_pair {
                if pool
                    .audit()
                    .routes
                    .iter()
                    .take(2)
                    .map(|r| &r.trace_id)
                    .eq([a, b])
                {
                    let history = &dump.associative_potential;
                    let relation = store
                        .creative
                        .search_options
                        .roles
                        .then(|| {
                            crate::core::creative::roles::relation(
                                &store.traces[a],
                                &store.traces[b],
                            )
                        })
                        .flatten();
                    if let Some(op) = relation {
                        pool.functional_pair = Some(format!(
                            "[1] observed process + [2] observed process. Could we {}?",
                            op.instruction()
                        ));
                    } else if let Some(link) = narrative
                        .as_ref()
                        .and_then(|m| m.link(&store.traces[a], &store.traces[b]))
                    {
                        pool.functional_pair = Some(link.prompt());
                    } else if let Some((x, y)) = history.get(a).zip(history.get(b)) {
                        if super::functional::complementary(x, y) {
                            let [a, b] = [x, y].map(|p| format!("‘{}’ with ‘{}’", p.cue, p.detail));
                            pool.functional_pair=Some(format!("[1] {a} + [2] {b}. These cues recur in prior observations. Could the effect in one note supply an input to the other?"));
                        }
                    }
                }
            }
        }
        let strategy = creative.then_some(CreativeStrategy {
            reactivate: s.reactivate,
            compete: s.compete,
            multilevel: s.multilevel,
        });
        // Grow complete notes, always measuring the serialized envelope.
        // On overflow refine once between the last two stages. No re-ranking
        // of the store, additional narration or reinjection of prior output.
        let mut cap = if expand { budget.min(1024) } else { budget };
        let mut previous = 0;
        let mut best = None;
        let mut refining = false;
        loop {
            let plan = self.project_creative(
                &pool,
                activation.clone(),
                CreativeRequest {
                    focus,
                    transform: CreativeTransform {
                        reconstruct: creative && s.reconstruct,
                        abstract_relations: creative && s.abstract_relations,
                        recombine: creative && s.recombine,
                    },
                    max_episodes: limit,
                    budget: cap,
                    select_intent: s.select_intent,
                },
                strategy,
                adaptive.then_some(query),
                &words,
            );
            if plan.delivered_ids.len() >= 2 {
                let workspace = CreativeWorkspace {
                    source_ids: plan.delivered_ids,
                    text: plan.output.context.text,
                    episode_words: o.episode_words,
                };
                if let Some(trial) = deliver(&base, &slots, workspace, o) {
                    best = Some((trial, plan.intent));
                } else if adaptive && !refining && cap > previous + 64 {
                    refining = true;
                    cap = (cap + previous) / 2;
                    continue;
                } else {
                    break;
                }
            }
            if cap == budget || refining || !plan.output.context.truncated {
                break;
            }
            previous = cap;
            cap = (2 * cap).min(budget);
        }
        let (delivered, intent) = best?;
        *context = delivered;
        intent
    }
}

// Protect leading anchors, explicit support and dependency records. At most
// the last third can be traded, one for one, for new, independently gated IDs.
fn exchangeable(base: &MemoryContext, dump: &super::RetrievalDump) -> Vec<String> {
    let n = base.episodes.len();
    let mut pinned = BTreeSet::new();
    pinned.extend(dump.analogy_source.iter().chain(&dump.analogy_boundary));
    pinned.extend(base.creative_pair.iter().flatten());
    if let Some(i) = &base.interpretation {
        pinned.insert(&i.trace_id);
        pinned.extend(&i.related_trace_id);
    }
    for a in &base.associations {
        pinned.extend([&a.a, &a.b]);
    }
    for s in &base.self_model {
        pinned.extend(&s.support_trace_ids);
    }
    for d in &base.dispositions {
        pinned.extend(&d.support_trace_ids);
    }
    base.episodes
        .iter()
        .rev()
        .take(n / 3)
        .filter(|e| {
            !pinned.contains(&e.trace_id)
                && !e.truncated
                && crate::recall::dependency::parse(&e.narrative).is_none()
        })
        .map(|e| e.trace_id.clone())
        .collect()
}

fn deliver(
    base: &MemoryContext,
    slots: &[String],
    workspace: CreativeWorkspace,
    o: &MemoryContextOptions,
) -> Option<MemoryContext> {
    let extra = workspace
        .source_ids
        .iter()
        .filter(|id| !base.episodes.iter().any(|e| e.trace_id == **id))
        .count();
    let need = (base.episodes.len() + extra).saturating_sub(o.max_episodes);
    let mut trial = base.clone();
    if need > 0 {
        let remove: Vec<_> = slots
            .iter()
            .filter(|id| !workspace.source_ids.contains(id))
            .take(need)
            .collect();
        if remove.len() != need {
            return None;
        }
        trial.episodes.retain(|e| !remove.contains(&&e.trace_id));
    }
    trial.creative_workspace = Some(workspace);
    let trial = trial.filtered(o);
    trial.creative_workspace.as_ref()?;
    Some(trial)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recall::memory_context::MemoryEpisode;
    #[test]
    fn only_exchange_unprotected_tail_after_a_complete_fit() {
        let o = MemoryContextOptions {
            max_episodes: 6,
            ..Default::default()
        };
        let base = MemoryContext {
            intent: Some(RecallIntent::Creative),
            episodes: (0..6)
                .map(|i| MemoryEpisode {
                    trace_id: i.to_string(),
                    narrative: format!("Orchard observation {i}"),
                    channel: crate::Channel::World,
                    attribution: Default::default(),
                    fidelity: 1.,
                    confidence: 1.,
                    affect: None,
                    scope_facets: Vec::new(),
                    truncated: false,
                    evidence: None,
                })
                .collect(),
            ..Default::default()
        }
        .filtered(&o);
        let dump = super::super::RetrievalDump {
            analogy_boundary: Some("5".into()),
            ..Default::default()
        };
        let slots = exchangeable(&base, &dump);
        assert_eq!(slots, ["4"]);
        let ws = |id: &str| CreativeWorkspace {
            source_ids: vec![id.into(), "7".into()],
            text: "Two notes".into(),
            episode_words: o.episode_words,
        };
        let projected = deliver(&base, &slots, ws("1"), &o).unwrap();
        assert_eq!(
            projected
                .episodes
                .iter()
                .map(|e| e.trace_id.as_str())
                .collect::<Vec<_>>(),
            ["0", "1", "2", "3", "5"]
        );
        assert!(deliver(&base, &slots, ws("4"), &o).is_none());
        assert!(deliver(&base, &slots, ws("8"), &o).is_none());
        assert!(deliver(
            &base,
            &slots,
            CreativeWorkspace {
                text: "long ".repeat(600),
                ..ws("1")
            },
            &o
        )
        .is_none());
        assert_eq!(base.episodes.len(), 6);
    }
    #[test]
    fn a_wide_readout_expands_and_backs_off_without_splitting_notes() {
        let mut book = SelectiveMemory::new(crate::EntityProfile::new("Studio"));
        book.profile.encode_threshold = 0.;
        let mut dump = super::super::RetrievalDump::default();
        for i in 0..16 {
            let id = book
                .live_log(&format!("copper lantern orchard orchard{i}"))
                .trace_id
                .unwrap();
            let t = book.store.traces.get_mut(&id).unwrap();
            t.channel = crate::Channel::Selfhood;
            t.core = format!("copper lantern orchard orchard{i} winter{i}");
            t.gist = format!("{} {}", t.core, format!("story{i} ").repeat(120));
            dump.candidates.push(ScoredTrace {
                trace_id: id,
                score: 1.,
                status: t.status,
                base_score: 1.,
                anchor: 1.,
            });
        }
        let mut project = |cap| {
            let mut context = MemoryContext {
                intent: Some(RecallIntent::Creative),
                ..Default::default()
            };
            let o = MemoryContextOptions {
                words: 16000,
                max_episodes: 64,
                token_budget: Some(cap),
                token_counter: words,
                ..Default::default()
            };
            book.automatic_recall(
                "Paint an orchard with a copper lantern",
                &[],
                &dump,
                &mut context,
                &o,
            );
            assert!(words(&context.to_json()) <= cap);
            context.creative_workspace.unwrap().source_ids
        };
        let narrow = project(1350);
        let wide = project(16000);
        assert!(narrow.len() >= 2 && wide.len() > narrow.len());
        assert!(wide.starts_with(&narrow));
    }
}
