//! Query preparation and readout construction.
use super::*;
impl SelectiveMemory {
    pub(super) fn open_mouth_inner(
        &mut self,
        user: &str,
        hold: bool,
        bias: RecallBias,
        marked: &[String],
        axioms_only: bool,
        intent: Option<RecallIntent>,
    ) -> MouthDraft {
        let query_scope = std::mem::take(&mut self.query_scope);
        let query_context = self.query_context.take();
        let query_self_cues = std::mem::take(&mut self.query_self_cues);
        let factual = intent == Some(RecallIntent::Factual);
        let evidence_only = intent.is_some_and(RecallIntent::evidence_only);
        let creative = intent.is_some_and(RecallIntent::creative);
        let facts_first = intent.is_some_and(RecallIntent::facts_first);
        let mut options = self.memory_context_options.clone();
        if facts_first {
            options.affect = false;
            options.associations = false;
        }
        if factual {
            options.separate_interpretation = false;
        } else if creative && options.format == crate::MemoryContextFormat::Structured {
            options.separate_interpretation = true;
        }
        let transfer_goal = query_scope
            .iter()
            .find(|f| f.dimension == "goal")
            .map(|f| f.value.as_str());
        let _clock = self.enter_clock();
        let transfer_evidence = (creative && options.episodes).then(|| {
            crate::core::self_model::transfer_evidence(
                &self.store,
                &self.profile,
                options.dispositions && self.cut.self_cues,
            )
        });
        let mixed_queries = if intent == Some(RecallIntent::FactualCreative) {
            crate::recall::intent::mixed_queries(user)
        } else {
            None
        };
        let practice = transfer_evidence
            .as_ref()
            .filter(|_| options.dispositions && self.cut.self_cues)
            .map(|evidence| {
                crate::core::self_model::practice::recall(
                    &self.store,
                    &self.profile,
                    mixed_queries.map_or(user, |(_, proposal)| proposal),
                    query_context.as_deref(),
                    &query_scope,
                    transfer_goal,
                    evidence,
                )
            });
        let delivery = RecallDelivery {
            intent,
            inline_interpretation: !options.separate_interpretation,
            transfer_goal,
            mixed_queries,
            observed_facets: &query_scope,
            transfer_evidence: transfer_evidence.as_ref(),
            practice: practice.as_ref(),
            creative_options: (intent == Some(RecallIntent::Creative)
                && options.format == crate::MemoryContextFormat::Structured
                && options.episodes
                && options.creative_pairs)
                .then_some(&options),
        };
        self.mouth_held = true;
        if hold {
            self.talk.hear(user, None);
        }
        let mut query = if hold {
            self.talk.recall_query(user)
        } else {
            user.to_string()
        };
        // Explicit context activates native top-down recall, not forced trace IDs.
        // self_cues lesion keeps the episodic store but withholds belief gists
        // from the retrieval query (pre-retrieval belief ablation).
        if query_self_cues && self.cut.self_cues && !evidence_only {
            for (t, _) in crate::core::self_model::scoped_beliefs(
                &self.store,
                user,
                query_context.as_deref(),
                &query_scope,
                Some(&self.profile),
            )
            .into_iter()
            .take(4)
            {
                query.push('\n');
                query.push_str(&t.gist);
            }
        }
        let write = if hold && !evidence_only {
            RecallWrite::Live
        } else {
            RecallWrite::ReadOnly
        };
        let previous_cap = self.profile.max_recall;
        if self.memory_context_options.format == crate::MemoryContextFormat::Structured
            && self.memory_context_options.max_episodes != 4
        {
            self.profile.max_recall = self.memory_context_options.max_episodes;
        }
        let (recalled, dump) = self.remember_inner(&query, write, bias, marked, delivery);
        self.profile.max_recall = previous_cap;
        // Structured delivery already enforces its episode and word budgets.
        // Do not discard selected evidence at the legacy two-scene boundary.
        let delivery_cap =
            if hold && self.memory_context_options.format == crate::MemoryContextFormat::Legacy {
                2
            } else {
                self.memory_context_options.max_episodes
            };
        let delivered_ids: Vec<String> = if axioms_only {
            Vec::new()
        } else {
            recalled
                .iter()
                .take(if hold { delivery_cap } else { usize::MAX })
                .map(|r| r.trace_id.clone())
                .collect()
        };
        let scoped_reading = if evidence_only {
            crate::recall::reading::ReadingProfile::default()
        } else {
            crate::recall::reading::ReadingProfile::for_query(
                &self.store,
                &self.mood,
                user,
                &dump.selected,
            )
        };
        let external_axiom_allowed = |a: &crate::core::model::IdentityAxiom| {
            let external = a
                .support_trace_ids
                .iter()
                .filter_map(|id| self.store.traces.get(id))
                .any(|t| t.attribution == crate::core::model::Attribution::External);
            !external || scoped_reading.axioms.contains(&a.statement)
        };
        // Isolated probes: retrieved scenes + living axioms.
        // Stance-without-scene lives in recall/stance.rs (ablation only).
        let (mut memories, axioms) = if hold {
            let memories: Vec<String> = recalled
                .into_iter()
                .take(delivery_cap)
                .map(|r| {
                    if evidence_only {
                        return r.narrative;
                    }
                    let core = self
                        .store
                        .traces
                        .get(&r.trace_id)
                        .map(|t| t.core.as_str())
                        .unwrap_or("");
                    pin_happened(&r.narrative, core)
                })
                .collect();
            let mut axioms = vec![format!("I am {}.", self.profile.name)];
            axioms.extend(
                self.who_am_i()
                    .into_iter()
                    .filter(|a| external_axiom_allowed(a))
                    .take(4)
                    .map(|a| a.statement.clone()),
            );
            (memories, axioms)
        } else {
            let lineage = crate::recall::retrieve::lineage_of(&self.store, marked);
            let lineage_schemas: Vec<String> = lineage
                .iter()
                .filter_map(|id| self.store.traces.get(id).and_then(|t| t.schema.clone()))
                .collect();
            let drop_ax = matches!(bias, RecallBias::DropLineage);
            let axioms: Vec<String> = self
                .who_am_i()
                .into_iter()
                .filter(|a| {
                    if !external_axiom_allowed(a) {
                        return false;
                    }
                    if drop_ax
                        && crate::recall::retrieve::axiom_supported_by_lineage(
                            &a.support_trace_ids,
                            a.schema.as_deref(),
                            &lineage,
                            &lineage_schemas,
                        )
                    {
                        return false;
                    }
                    // Only the strongest belief may color a probe that does not name the hour.
                    // Every other belief stays behind the probe's own tokens, or an unrelated stake colors the offer.
                    let strongest_belief = self
                        .who_am_i()
                        .into_iter()
                        .find(|a| a.layer == crate::core::model::AxiomLayer::Belief)
                        .map(|a| a.id.clone());
                    if a.layer == crate::core::model::AxiomLayer::Belief
                        && strongest_belief.as_deref() == Some(a.id.as_str())
                    {
                        return true;
                    }
                    let mut probe_cloud = std::collections::HashMap::new();
                    for token in crate::encode::scoring::token_set(user) {
                        probe_cloud.insert(token, 1.0);
                    }
                    crate::recall::retrieve::statement_anchored(&probe_cloud, &a.statement)
                })
                .map(|a| a.statement.clone())
                .collect();
            let memories: Vec<String> = if axioms_only {
                Vec::new()
            } else {
                recalled.into_iter().map(|r| r.narrative).collect()
            };
            (memories, axioms)
        };
        let mut axioms = axioms;
        if facts_first {
            axioms.retain(|line| line == &format!("I am {}.", self.profile.name));
        } else if options.format == crate::MemoryContextFormat::Legacy {
            for (t, evidence) in crate::core::self_model::scoped_beliefs(
                &self.store,
                user,
                query_context.as_deref(),
                &query_scope,
                Some(&self.profile),
            )
            .into_iter()
            .take(4)
            .rev()
            {
                axioms.insert(0,format!("Lived {} in {} (certainty {:.2}; foundations missing {}; counterexamples {}): {}",t.personal.role.token(),t.personal.context,evidence.certainty,evidence.foundations_missing,evidence.counterexamples,t.gist));
            }
        }
        for interpretation in scoped_reading
            .axioms
            .iter()
            .filter(|s| s.starts_with("Tentative observed interpretation;"))
        {
            if !axioms.contains(interpretation) {
                axioms.push(interpretation.clone());
            }
        }
        let mut memory_context =
            if options.format == crate::MemoryContextFormat::Structured || evidence_only {
                crate::MemoryContext::from_selected_for_query(
                    &self.store,
                    &delivered_ids,
                    &memories,
                    &axioms,
                    &self.mood,
                    &options,
                    self.clock.now(),
                    user,
                    delivery,
                    [
                        dump.analogy_source.as_deref(),
                        dump.analogy_boundary.as_deref(),
                    ],
                    dump.creative_pair.as_ref(),
                )
            } else {
                crate::MemoryContext {
                    intent,
                    ..Default::default()
                }
            };
        // The agent's direct identity is constitutive; no recall required.
        memory_context.agent_name = Some(self.profile.name.clone());
        if !facts_first {
            memory_context.attach_self_view_at(
                &self.store,
                user,
                query_context.as_deref(),
                &options,
                &query_scope,
                Some(&self.profile),
            );
        }
        if evidence_only && options.format == crate::MemoryContextFormat::Legacy {
            let context = memory_context.filtered(&options);
            memories = context
                .episodes
                .iter()
                .filter_map(|e| {
                    let evidence = e.evidence.as_ref()?;
                    Some(format!(
                        "{}\n[Source: {}; attribution: {}; kind: {}; use: {}]",
                        e.narrative,
                        evidence.source,
                        e.attribution.token(),
                        evidence.kind.token(),
                        evidence.use_label(),
                    ))
                })
                .collect();
            if creative {
                let remaining = options.words.saturating_sub(context.content_words);
                if let Some(i) = crate::recall::memory_context::select_interpretation(
                    &self.store,
                    context
                        .episodes
                        .iter()
                        .filter(|e| !e.truncated)
                        .map(|e| e.trace_id.as_str()),
                    user,
                    delivery,
                    remaining.min(60),
                ) {
                    axioms.insert(
                        0,
                        format!("Tentative transfer from {}: {}", i.sources(), i.statement),
                    );
                }
            }
        }
        if hold && asks_about_human_name(user) && self.memory_context_options.dispositions {
            if let Some(t) = self
                .store
                .traces
                .values()
                .filter(|t| {
                    t.schema.as_deref() == Some("interlocutor-name")
                        && t.attribution == crate::core::model::Attribution::External
                        && !t.suppressed
                        && t.status == crate::core::model::TraceStatus::Active
                        && t.access >= 0.15
                        && (!facts_first || crate::recall::intent::evidence(t).is_some())
                })
                .max_by(|a, b| {
                    a.created_at
                        .cmp(&b.created_at)
                        .then_with(|| a.id.cmp(&b.id))
                })
            {
                memory_context.dispositions.truncate(3);
                memory_context.contextual_statements.insert(
                    0,
                    crate::recall::memory_context::ContextStatement {
                        statement: format!(
                            "Fallible recollection of what the human told me: {}",
                            if facts_first {
                                crate::recall::intent::evidence(t).unwrap_or(&t.core)
                            } else {
                                &t.gist
                            }
                        ),
                        truncated: false,
                    },
                );
            }
        }
        if hold && asks_about_nights(user) && self.memory_context_options.dispositions {
            let count = self.remembered_nights();
            if count > 0 {
                memory_context.dispositions.truncate(3);
                memory_context.contextual_statements.insert(0,crate::recall::memory_context::ContextStatement {
                    statement: format!("I can currently recall at least {count} nights of sleep. This is not necessarily the total: earlier nights may have been forgotten."),
                    truncated: false,
                });
            }
        }
        let reading = if self.drop_stake || evidence_only {
            String::new()
        } else {
            scoped_reading.render()
        };
        let creative_intent = if !axioms_only && bias == RecallBias::Observed {
            let intent = self.automatic_recall(
                user,
                &query_scope,
                &dump.candidates,
                &mut memory_context,
                &options,
            );
            self.evict_cold_reads();
            intent
        } else {
            None
        };
        MouthDraft {
            creative_intent,
            user: user.to_string(),
            memories,
            axioms,
            mood: if options.affect {
                self.mood.clone()
            } else {
                Mood::default()
            },
            talk: if hold {
                self.talk.clone()
            } else {
                WorkingTalk::default()
            },
            hold,
            dump,
            memory_context,
            memory_context_options: options,
            reading,
            epoch: {
                self.mouth_epoch = self.mouth_epoch.saturating_add(1);
                self.mouth_epoch
            },
        }
    }
}
