//! Reconstruct, ground, and write back one recall transaction.
use super::*;
use crate::recall::RecallIntent;

#[derive(Clone, Copy, Default)]
pub(crate) struct RecallDelivery<'a> {
    pub intent: Option<RecallIntent>,
    pub inline_interpretation: bool,
    pub transfer_goal: Option<&'a str>,
    pub mixed_queries: Option<(&'a str, &'a str)>,
    pub observed_facets: &'a [crate::ContextFacet],
    pub transfer_evidence:
        Option<&'a std::collections::BTreeMap<String, crate::core::self_model::TransferEvidence>>,
    pub practice: Option<&'a crate::core::self_model::practice::PracticeRecall>,
    pub creative_options: Option<&'a crate::MemoryContextOptions>,
}

impl<'a> RecallDelivery<'a> {
    pub fn boundary(self, id: &str) -> Option<&'a str> {
        self.practice?.boundaries.get(id).map(String::as_str)
    }

    pub fn transfer_fit(self, trace: &crate::MemoryTrace, query: &str) -> f32 {
        if self.boundary(&trace.id).is_some() {
            1.0
        } else {
            let fit = crate::recall::intent::effect_fit(trace, query, self.transfer_goal);
            if self
                .practice
                .is_some_and(|p| p.functional_matches.contains(&trace.id))
            {
                fit.max(0.75)
            } else {
                fit
            }
        }
    }

    pub fn transfer_weight(self, id: &str) -> f32 {
        let evidence = self
            .transfer_evidence
            .and_then(|e| e.get(id))
            .map_or(1.0, |e| e.weight());
        if self.practice.is_some_and(|p| p.preferences.contains(id)) {
            evidence * 1.15
        } else {
            evidence
        }
    }
}

pub fn recall_with(
    store: &mut MemoryStore,
    profile: &EntityProfile,
    narrator: &dyn Narrator,
    embedder: &dyn Embedder,
    query: &str,
    mood: &Mood,
    cut: OrganCut,
    write: RecallWrite,
    bias: RecallBias,
    marked: &[String],
    scorer: &dyn crate::recall::PropositionScorer,
) -> RecallOutcome {
    recall_with_delivery(
        store,
        profile,
        narrator,
        embedder,
        query,
        mood,
        cut,
        write,
        bias,
        marked,
        scorer,
        RecallDelivery {
            inline_interpretation: true,
            ..RecallDelivery::default()
        },
    )
}

pub(crate) fn recall_with_delivery(
    store: &mut MemoryStore,
    profile: &EntityProfile,
    narrator: &dyn Narrator,
    embedder: &dyn Embedder,
    query: &str,
    mood: &Mood,
    cut: OrganCut,
    write: RecallWrite,
    bias: RecallBias,
    marked: &[String],
    scorer: &dyn crate::recall::PropositionScorer,
    delivery: RecallDelivery<'_>,
) -> RecallOutcome {
    recall_impl(
        store, profile, narrator, embedder, query, mood, cut, write, bias, marked, scorer,
        delivery, None,
    )
}

pub(crate) fn recall_impl(
    store: &mut MemoryStore,
    profile: &EntityProfile,
    narrator: &dyn Narrator,
    embedder: &dyn Embedder,
    query: &str,
    mood: &Mood,
    cut: OrganCut,
    write: RecallWrite,
    bias: RecallBias,
    marked: &[String],
    scorer: &dyn crate::recall::PropositionScorer,
    delivery: RecallDelivery<'_>,
    adaptive: Option<(
        &mut CreativeAudit,
        CreativeMode,
        bool,
        Option<&context::focus::Frame>,
    )>,
) -> RecallOutcome {
    let evidence_only = delivery.intent.is_some_and(RecallIntent::evidence_only);
    let bias = if delivery.intent == Some(RecallIntent::Creative) {
        RecallBias::Transfer
    } else {
        bias
    };
    let live = write == RecallWrite::Live;
    let (main_query, proposal_query) = delivery.mixed_queries.unwrap_or((query, query));
    let functional = cut.reconstruct && super::functional::enabled(store, delivery);
    let mut ranked = rank_candidates(
        store, profile, embedder, main_query, mood, cut, bias, delivery,
    );
    let associative_potential = if functional {
        let history = super::potential::apply(&mut ranked, store, profile, main_query, delivery);
        super::ranking::sort(store, &mut ranked);
        history
    } else {
        Default::default()
    };
    let mut chosen_ids = if let Some((audit, mode, expanded, frame)) = adaptive {
        debug_assert_eq!(write, RecallWrite::ReadOnly);
        debug_assert_eq!(bias, RecallBias::Transfer);
        let cap = profile.max_recall;
        let recursive = matches!(mode, CreativeMode::Recursive | CreativeMode::Propagation);
        let mut ids = if mode == CreativeMode::Associative || recursive {
            audit.direct = RecallPass::from_ranked(&ranked);
            let mut direct = match frame {
                Some(f) if f.policy.selection => f.select(&ranked, store, cap),
                _ => select_transfer(&ranked, store, cap, false),
            };
            if let Some(f) = frame {
                if let Some(report) = &f.activation {
                    crate::core::creative::activate(
                        store,
                        profile,
                        f,
                        &mut direct,
                        &mut report.borrow_mut(),
                    );
                }
            }
            audit.routes.extend(direct.iter().map(|id| CreativeRoute {
                trace_id: id.clone(),
                via: None,
                reason: "direct",
            }));
            direct
        } else {
            super::adaptive::select(store, &ranked, main_query, cap, cut, audit, |cue| {
                rank_candidates(store, profile, embedder, cue, mood, cut, bias, delivery)
            })
        };
        if mode != CreativeMode::Lexical {
            super::associative::extend(store, profile, cut, &mut ids, audit, mode, expanded, frame);
        }
        ids
    } else {
        // Bias only already eligible sources before the first creative selection.
        // Preserve the original audit, effect witnesses and their boundaries.
        let mut original_scores = Vec::new();
        let settings = store.creative.switches;
        if settings.selection
            && cut.reconstruct
            && delivery.creative_options.is_some_and(|o| {
                o.usage == crate::MemoryUse::Experience
                    && o.affect
                    && o.dispositions
                    && o.associations
            })
        {
            let frame = context::focus::Frame::new(
                main_query,
                crate::CreativeFocus {
                    selection: true,
                    identity: settings.identity,
                    ..Default::default()
                },
                cut.self_cues,
            );
            for (i, row) in ranked
                .iter_mut()
                .enumerate()
                .filter(|(_, r)| r.is_eligible())
                .take(256)
            {
                let t = &store.traces[&row.trace_id];
                if crate::core::creative::eligible(store, profile, t)
                    && delivery.transfer_fit(t, main_query) == 0.
                    && !crate::core::self_model::facets_conflict(
                        &t.personal.scope_facets,
                        delivery.observed_facets,
                    )
                    && (!settings.conditional || frame.task_anchor(store, t))
                {
                    original_scores.push((i, row.score));
                    row.score *= frame.focus_score(store, t);
                }
            }
        }
        let unique =
            functional.then(|| super::functional::unique(&ranked, store, main_query, delivery));
        let chosen = choose_trace_ids(
            unique.as_deref().unwrap_or(&ranked),
            store,
            profile,
            main_query,
            bias,
            marked,
            delivery.transfer_evidence.is_some(),
        );
        for (i, score) in original_scores {
            ranked[i].score = score;
        }
        chosen
    };
    let mut analogy_source = None;
    let mut analogy_boundary = None;
    let mut contrast = None;
    if delivery.intent == Some(RecallIntent::Creative) && profile.max_recall >= 2 {
        if let Some((index, boundary)) = chosen_ids.iter().enumerate().find_map(|(i, id)| {
            let boundary = delivery.boundary(id)?;
            (i + 1 < profile.max_recall).then_some((i, boundary))
        }) {
            let index = chosen_ids[..index]
                .iter()
                .filter(|id| id.as_str() != boundary)
                .count();
            chosen_ids.retain(|id| id != boundary);
            chosen_ids.insert(index + 1, boundary.into());
            chosen_ids.truncate(profile.max_recall);
            contrast = Some(boundary);
        }
    }
    if delivery.intent == Some(RecallIntent::FactualCreative)
        && chosen_ids.len() < profile.max_recall
    {
        let analogies = rank_candidates(
            store,
            profile,
            embedder,
            proposal_query,
            mood,
            cut,
            RecallBias::Transfer,
            delivery,
        );
        let transfer = select_transfer(
            &analogies,
            store,
            profile.max_recall,
            delivery.transfer_evidence.is_some(),
        );
        if let Some(id) = transfer.into_iter().find(|id| {
            !chosen_ids.contains(id)
                && delivery.transfer_fit(&store.traces[id], proposal_query) > 0.0
        }) {
            let boundary = delivery.boundary(&id).filter(|boundary| {
                chosen_ids.len() + 1 < profile.max_recall
                    && !chosen_ids.iter().any(|id| id == boundary)
            });
            let analogue = |candidate: &ScoredTrace| {
                candidate.trace_id == id || boundary == Some(candidate.trace_id.as_str())
            };
            ranked.retain(|candidate| !analogue(candidate));
            ranked.extend(analogies.into_iter().filter(analogue));
            analogy_source = Some(id.clone());
            analogy_boundary = boundary.map(str::to_owned);
            chosen_ids.push(id);
            chosen_ids.extend(analogy_boundary.iter().cloned());
        }
    }
    let creative_pair = delivery.creative_options.and_then(|options| {
        let preferred = if functional {
            super::functional::propose(
                &ranked,
                &associative_potential,
                store,
                profile,
                main_query,
                delivery,
                &mut chosen_ids,
            )
        } else {
            None
        };
        let protected = chosen_ids
            .iter()
            .rposition(|id| {
                contrast == Some(id.as_str())
                    || delivery.transfer_fit(&store.traces[id], main_query) > 0.0
            })
            .map_or(0, |i| i + 1);
        super::selection::select_creative_pair(
            store,
            profile,
            main_query,
            narrator,
            &ranked,
            &mut chosen_ids,
            protected,
            options,
            preferred.as_deref(),
            functional.then_some(delivery.observed_facets),
        )
    });

    // Freeze all cue content and weights before the first trace can write back.
    let before: Vec<_> = chosen_ids
        .iter()
        .map(|id| store.traces[id].clone())
        .collect();
    let now = now_secs();
    let mut cues = std::collections::BTreeMap::new();
    if !evidence_only
        && store.associations.reconstruct
        && cut.reconstruct
        && narrator.supports_associations()
    {
        for target in &before {
            if target.attribution == crate::core::model::Attribution::External
                || target.channel.verbatim()
                || target.core.is_empty()
            {
                continue;
            }
            let mut selected: Vec<_> = before
                .iter()
                .filter(|other| {
                    other.id != target.id
                        && !other.suppressed
                        && other.status != TraceStatus::Latent
                        && other.observation_id.as_deref().unwrap_or(&other.id)
                            != target.observation_id.as_deref().unwrap_or(&target.id)
                })
                .filter_map(|other| {
                    let weight = store.associations.weight(&target.id, &other.id, now);
                    if weight < 0.05 {
                        return None;
                    }
                    Some(AssociativeCue {
                        trace_id: other.id.clone(),
                        gist: other.gist.clone(),
                        attribution: other.attribution,
                        weight,
                    })
                })
                .collect();
            selected.sort_by(|a, b| {
                b.weight
                    .total_cmp(&a.weight)
                    .then(a.trace_id.cmp(&b.trace_id))
            });
            selected.truncate(2);
            cues.insert(target.id.clone(), selected);
        }
    }
    let failures_before = narrator.failure_log().failures;
    let mut associations_used = Vec::new();
    let mut recalled = Vec::new();
    let mut pulled_n = 0u32;
    let mut recon_n = 0u32;
    for trace_id in &chosen_ids {
        let (channel, gist, schema) = {
            let trace = store.traces.get(trace_id).unwrap();
            (trace.channel, trace.gist.clone(), trace.schema.clone())
        };

        let associates = cues.get(trace_id).map(Vec::as_slice).unwrap_or(&[]);
        let mut association_accepted = false;
        let (narrative, disclaimer, fidelity, pulled, reconsolidated) = if evidence_only {
            let trace = &store.traces[trace_id];
            let Some(evidence) = crate::recall::intent::evidence(trace) else {
                continue;
            };
            (
                evidence.to_owned(),
                "retained evidence".into(),
                trace.fidelity,
                false,
                false,
            )
        } else if channel.verbatim() {
            (
                gist,
                "verbatim record, not distorted".to_string(),
                store.traces[trace_id].fidelity,
                false,
                false,
            )
        } else {
            speak_self(
                store,
                profile,
                narrator,
                query,
                mood,
                cut,
                write,
                trace_id,
                scorer,
                associates,
                &mut association_accepted,
            )
        };

        if live && association_accepted && !pulled {
            let original = before.iter().find(|t| t.id == *trace_id).unwrap();
            if original.gist != narrative {
                if let Some(trace) = store.traces.get_mut(trace_id) {
                    trace.record_operation(crate::core::model::MemoryOperation {
                        kind: "associative-reconstruction".into(),
                        at: now,
                        source_trace_ids: associates.iter().map(|c| c.trace_id.clone()).collect(),
                        source_axiom_ids: Vec::new(),
                        source_center: None,
                        before: original.gist.clone(),
                        after: narrative.clone(),
                        confidence: original.confidence,
                        origin: crate::core::model::EvidenceOrigin::Reconstruction,
                    });
                }
            }
        }
        if !associates.is_empty() {
            associations_used.push(AssociationUse {
                target: trace_id.clone(),
                cues: associates.to_vec(),
                accepted: association_accepted,
            });
        }
        if live && delivery.intent.is_none() {
            if let Some(trace) = store.traces.get_mut(trace_id) {
                trace.last_recalled_at = Some(now_secs());
                refresh_access(trace, profile);
            }
        }
        if pulled {
            pulled_n += 1;
        }
        if reconsolidated {
            recon_n += 1;
        }
        recalled.push(RecalledMemory {
            trace_id: trace_id.clone(),
            narrative,
            fidelity,
            schema,
            channel,
            disclaimer,
            pulled_toward_core: pulled,
            reconsolidated,
        });
    }
    let associations_reinforced = if live
        && !evidence_only
        && cut.reconstruct
        && matches!(bias, RecallBias::Observed | RecallBias::Transfer)
        && narrator.failure_log().failures == failures_before
    {
        let active: Vec<_> = before
            .iter()
            .filter_map(|trace| {
                if trace.suppressed
                    || trace.status == TraceStatus::Latent
                    || trace.channel.verbatim()
                {
                    return None;
                }
                let recalled = recalled.iter().find(|r| r.trace_id == trace.id)?;
                if recalled.pulled_toward_core || recalled.narrative.trim().is_empty() {
                    return None;
                }
                let judgment = crate::recall::judge::judge_against_core(
                    &recalled.narrative,
                    &trace.core,
                    scorer,
                );
                // An unchanged gist also counts as an observed activation, without
                // interpreting an unknown proposition as corroborated evidence.
                if recalled.narrative != trace.gist
                    && (judgment.kind.is_miss()
                        || judgment.kind == crate::recall::judge::DetachKind::Unjudged)
                {
                    return None;
                }
                let relevance = topic_relevance(query, &trace.core);
                if relevance <= 0.0 {
                    return None;
                }
                let activation = relevance.clamp(0.0, 1.0)
                    * crate::encode::scoring::access_value(trace, profile).clamp(0.0, 1.0);
                Some((
                    trace.id.clone(),
                    trace
                        .observation_id
                        .clone()
                        .unwrap_or_else(|| trace.id.clone()),
                    activation,
                ))
            })
            .collect();
        store.associations.reinforce(&active, now)
    } else {
        Vec::new()
    };
    // Attach provenance-derived counts only after reconstruction/grounding and
    // co-recall learning. They never enter gist write-back or the frozen core.
    for memory in &mut recalled {
        if evidence_only {
            continue;
        }
        if let Some(trace) = store.traces.get_mut(&memory.trace_id) {
            if write == RecallWrite::Live
                && before
                    .iter()
                    .any(|old| old.id == trace.id && old.gist != trace.gist)
            {
                trace.embedding = embedder.embed(&trace.gist);
            }
            // Subjective revision is available to the policy, never written into factual gist.
            if delivery.inline_interpretation {
                if let Some(interpretation) = trace.revised_interpretation() {
                    if delivery.intent.is_none()
                        || topic_relevance(query, &interpretation.statement) > 0.0
                    {
                        memory
                            .narrative
                            .push_str("\n[Tentative interpretation; not an observed fact] ");
                        memory.narrative.push_str(&interpretation.statement);
                    }
                }
            }
        }
        if let Some(metadata) = store.observation_evidence.render(store, &memory.trace_id) {
            memory.narrative.push_str("\n");
            memory.narrative.push_str(&metadata);
            if cut.support_signal {
                let w = store
                    .observation_evidence
                    .support_weight(store, &memory.trace_id);
                if w > 0.0 {
                    memory.narrative.push_str(&format!(
                        "\nSupport strength (reconstructive signal only, not additional episodes): {:.2}",
                        w
                    ));
                }
            }
        }
        // Optional schema cue is independent of observation support.
        // Does not alter selection; only colors the narrative for the mouth.
        if cut.schema_prototype {
            if let Some(trace) = store.traces.get(&memory.trace_id) {
                if trace.attribution == crate::core::model::Attribution::Internal {
                    if let Some(schema) = &trace.schema {
                        if let Some(center) = store.visible_center(schema) {
                            let proto = center.core.chars().take(120).collect::<String>();
                            if !proto.is_empty() {
                                memory.narrative.push_str(&format!(
                                    "\nSchema prototype (context only): {proto}"
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    RecallOutcome {
        memories: recalled,
        dump: RetrievalDump {
            associative_potential,
            associations_used,
            associations_reinforced,
            candidates: ranked,
            selected: chosen_ids,
            analogy_source,
            analogy_boundary,
            creative_pair,
            pulled: pulled_n,
            reconsolidated: recon_n,
            scorer: scorer.name().to_string(),
        },
    }
}
