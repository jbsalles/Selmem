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
        ranked: &[ScoredTrace],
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
        let budget =
            o.words
                .saturating_sub(base.content_words)
                .min(if creative { 3200 } else { 160 });
        if budget < 32 {
            return None;
        }
        let store = &self.store;
        let mut profile = self.profile.clone();
        let source_cap = if o.max_episodes == 4 {
            o.max_episodes.min(profile.max_recall)
        } else {
            o.max_episodes
        };
        let limit = source_cap.min(if creative { 24 } else { 2 });
        if limit < 2 {
            return None;
        }
        profile.max_recall = if creative { 24 } else { 8 };
        let focus = CreativeFocus {
            selection: s.selection,
            propagation: s.propagation,
            identity: s.identity,
            divergence: creative && s.divergence,
        };
        let frame = Frame::new(query, focus, self.cut.self_cues);
        let allowed = |id: &str| {
            store.traces.get(id).is_some_and(|t| {
                eligible(store, &profile, t)
                    && !crate::core::self_model::facets_conflict(&t.personal.scope_facets, scope)
                    && !t.core.trim().is_empty()
                    && words(&t.gist) <= o.episode_words
            })
        };
        let candidates: Vec<_> = ranked
            .iter()
            .filter(|r| r.is_eligible())
            .take(512)
            .filter(|r| allowed(&r.trace_id))
            .take(if creative { 256 } else { 64 })
            .cloned()
            .collect();
        let seeds = if creative { limit.clamp(2, 6) } else { 2 };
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
        let mut audit = CreativeAudit::default();
        if s.lexical {
            let cap = ids.len() + if creative { 4 } else { 1 };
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
                false,
                Some(&frame),
            );
        }
        // Filter indirect sources too. Never retain a link without its parent.
        let mut kept = BTreeSet::new();
        audit.routes.retain(|r| {
            allowed(&r.trace_id)
                && r.via.as_ref().map_or(true, |p| kept.contains(p))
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
        let mut remaining = source_cap.saturating_sub(base.episodes.len());
        let mut parents = BTreeSet::new();
        for index in balanced.selected {
            let r = &pool.audit().routes[index];
            if r.via.as_ref().is_some_and(|p| !parents.contains(p)) {
                continue;
            }
            if !base.episodes.iter().any(|e| e.trace_id == r.trace_id) {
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
        let pool = FocusedPool::freeze(build(selected), store, &frame);
        let plan = self.project_creative(
            &pool,
            activation,
            CreativeRequest {
                focus,
                transform: CreativeTransform {
                    reconstruct: creative && s.reconstruct,
                    abstract_relations: creative && s.abstract_relations,
                    recombine: creative && s.recombine,
                },
                max_episodes: limit,
                budget,
                select_intent: s.select_intent,
            },
            creative.then_some(CreativeStrategy {
                reactivate: s.reactivate,
                compete: s.compete,
                multilevel: s.multilevel,
            }),
            &words,
        );
        if plan.delivered_ids.len() < 2 {
            return None;
        }
        context.creative_workspace = Some(CreativeWorkspace {
            source_ids: plan.delivered_ids,
            text: plan.output.context.text,
            episode_words: o.episode_words,
        });
        *context = context.filtered(o);
        context.creative_workspace.as_ref()?;
        plan.intent
    }
}
