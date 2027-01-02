use crate::core::creative::{eligible, explore_with, Search, Source, MAX_TRIALS};
use crate::{
    ActionChoice, ActionEffect, CreativeDynamics, CreativeFocus, CreativeIntent, CreativeOperation,
    CreativePreference, CreativeStats, CreativeTransform, EncodeDecision, EncodeInput,
    FocusedContext, SelectiveMemory,
};

#[derive(Clone, Copy, Debug)]
pub struct CreativeRequest {
    pub focus: CreativeFocus,
    pub transform: CreativeTransform,
    pub max_episodes: usize,
    pub budget: usize,
    /// When false the same ranked links are suggestions only.
    pub select_intent: bool,
}
impl Default for CreativeRequest {
    fn default() -> Self {
        Self {
            focus: CreativeFocus::default(),
            transform: CreativeTransform::default(),
            max_episodes: 512,
            budget: 16000,
            select_intent: false,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CreativeStrategy {
    pub reactivate: bool,
    pub compete: bool,
    pub multilevel: bool,
}
impl CreativeStrategy {
    pub fn all() -> Self {
        Self {
            reactivate: true,
            compete: true,
            multilevel: true,
        }
    }
}
#[derive(Default, Debug)]
pub struct IncubationReport {
    pub cycles: usize,
    pub examined: usize,
    pub added: usize,
    pub forgotten: usize,
    pub retained: usize,
}
pub struct CreativePlan {
    pub activation: crate::ActivationAudit,
    pub delivered_ids: Vec<String>,
    pub candidates: usize,
    pub incubated_candidates: usize,
    pub incubated_links: usize,
    pub output: FocusedContext,
    pub intent: Option<CreativeIntent>,
    pub pairs_examined: usize,
    pub links_delivered: usize,
    /// Opt-in, pre-render shortlist of (ordered sources, judgment multiplier).
    pub pair_alternatives: Vec<([String; 2], f32)>,
}

impl SelectiveMemory {
    /// Session-only opt-in for Adaptive Learned propagation. Compare distinct
    /// predicted outcomes using the downstream observations they support.
    pub fn set_functional_equivalence(&mut self, enabled: bool) -> Result<(), String> {
        if self.sleep_in_progress() || self.mouth_held {
            return Err("finish the current turn or night before changing search".into());
        }
        self.store.creative.search_options.equivalence = enabled;
        Ok(())
    }

    /// Session-only, off by default. During Adaptive creative recall, let a
    /// grounded observation activate distant partners via predicted outcomes.
    /// Requires expanded associative search and a predictive narrative mode.
    pub fn set_associative_propagation(&mut self, enabled: bool) -> Result<(), String> {
        if self.sleep_in_progress() || self.mouth_held {
            return Err("finish the current turn or night before changing search".into());
        }
        self.store.creative.search_options.propagate = enabled;
        Ok(())
    }

    /// Rebuild a read-only relation model from accessible episodes during creative recall.
    pub fn set_narrative_search(&mut self, mode: crate::NarrativeSearch) -> Result<(), String> {
        if self.sleep_in_progress() || self.mouth_held {
            return Err("finish the current turn or night before changing search".into());
        }
        self.store.creative.search_options.narrative = mode;
        Ok(())
    }

    /// Session-only Adaptive readout switches. Expansion adds candidates.
    /// Roles allow substitution from observed effects and common partners.
    /// Neither switch records outcomes or changes the sleep schedule.
    pub fn set_associative_search(&mut self, expand: bool, roles: bool) -> Result<(), String> {
        if self.sleep_in_progress() || self.mouth_held {
            return Err("finish the current turn or night before changing search".into());
        }
        self.store.creative.search_options = crate::core::creative::roles::SearchOptions {
            expand,
            roles,
            ..self.store.creative.search_options
        };
        Ok(())
    }

    /// Opt in to session-local pair learning. Turning this off clears the
    /// bindings. The original book and trial ledger remain unchanged.
    pub fn set_pair_judgment(&mut self, enabled: bool) -> Result<(), String> {
        if self.sleep_in_progress() || self.mouth_held {
            return Err("finish the current turn or night before changing pair judgment".into());
        }
        let p = &mut self.store.creative.pair_trials;
        if enabled {
            p.get_or_insert_with(Default::default);
        } else {
            *p = None;
        }
        Ok(())
    }

    /// Restore provenance in chronological order from a trusted host's
    /// executed-intent log. The host supplies IDs only, never the reward.
    /// The v3 book authenticates neither the log nor its source assignments.
    pub fn bind_pair_trial(
        &mut self,
        source: &str,
        observation: &str,
        ids: [String; 2],
    ) -> Result<(), String> {
        if self.sleep_in_progress() || self.mouth_held {
            return Err("finish the current turn or night before restoring provenance".into());
        }
        let key = trial_key(source, observation);
        let state = &mut self.store.creative;
        if ids[0] == ids[1] || !state.trials.contains_key(&key) {
            return Err("expected distinct sources and an admitted trial".into());
        }
        state
            .pair_trials
            .as_mut()
            .ok_or("pair judgment disabled")?
            .bind(key, ids)
    }

    pub fn memory_profile(&self) -> crate::MemoryProfile {
        self.store.creative.profile
    }
    pub fn memory_mechanisms(&self) -> crate::MemoryMechanisms {
        self.store.creative.switches
    }

    /// Changing profiles preserves experience, hypotheses and feedback.
    /// Experimental starts from the current switches.
    pub fn set_memory_profile(&mut self, profile: crate::MemoryProfile) -> Result<(), String> {
        self.configure_memory(profile, self.memory_mechanisms())
    }
    pub fn set_experimental_mechanisms(
        &mut self,
        settings: crate::MemoryMechanisms,
    ) -> Result<(), String> {
        self.configure_memory(crate::MemoryProfile::Experimental, settings)
    }
    fn configure_memory(
        &mut self,
        profile: crate::MemoryProfile,
        settings: crate::MemoryMechanisms,
    ) -> Result<(), String> {
        if self.sleep_in_progress() || self.mouth_held {
            return Err("finish the current turn or night before changing memory policy".into());
        }
        self.store.creative.configure(profile, settings);
        Ok(())
    }

    /// Explicit laboratory API. Preserve the manual projection and cycle schedule.
    pub fn set_creative_dynamics(&mut self, policy: CreativeDynamics) -> Result<(), String> {
        self.set_experimental_mechanisms(crate::MemoryMechanisms::manual(policy))
    }
    pub fn creative_dynamics(&self) -> CreativeDynamics {
        self.store.creative.policy
    }
    pub fn creative_stats(&self) -> CreativeStats {
        let state = &self.store.creative;
        CreativeStats {
            hypotheses: state.ideas.len(),
            trials: state.trials.len(),
            ..state.stats.clone()
        }
    }
    pub fn creative_preference(&self, op: CreativeOperation) -> CreativePreference {
        self.store.creative.preference(op)
    }

    /// One-time approximation for a pre-existing store. Count visible retained
    /// episodes, without reading archives or replaying past nights.
    pub fn seed_creative_expectations(&mut self) -> Result<u32, String> {
        if self.sleep_in_progress()
            || !self.creative_dynamics().subjective_surprise
            || self.store.creative.stats.observations != 0
        {
            return Err(
                "seeding requires an idle store with surprise enabled and empty expectations"
                    .into(),
            );
        }
        let _clock = self.enter_clock();
        let ids: Vec<_> = self.store.traces.keys().cloned().collect();
        for batch in ids.chunks(256) {
            for id in batch {
                let t = &self.store.traces[id];
                if eligible(&self.store, &self.profile, t) {
                    let mask = crate::recall::retrieve::context::focus::memory_mask(t);
                    self.store.creative.observe_episode(mask, t);
                }
            }
            self.evict_cold_reads();
        }
        Ok(self.store.creative.stats.observations)
    }

    /// Read-only. Only append links backed by two independently delivered notes.
    /// No choice is recorded by rendering, even if an intent fits the budget.
    pub fn plan_creative(
        &mut self,
        query: &str,
        request: CreativeRequest,
        count: impl Fn(&str) -> usize,
    ) -> CreativePlan {
        self.plan_creative_with(query, request, CreativeStrategy::default(), count)
    }

    /// Choose the readout independently from the persisted learning policy.
    pub fn plan_creative_with(
        &mut self,
        query: &str,
        request: CreativeRequest,
        strategy: CreativeStrategy,
        count: impl Fn(&str) -> usize,
    ) -> CreativePlan {
        let (pool, activation) = self.creative_pool_for(
            query,
            request.max_episodes,
            request.focus,
            strategy.reactivate,
        );
        self.project_creative(&pool, activation, request, Some(strategy), None, &count)
    }

    /// Matched readouts from the same frozen retrieval per activation policy.
    /// None selects the plain Creative Focus control, regardless of learning.
    pub fn plan_creative_series(
        &mut self,
        query: &str,
        request: CreativeRequest,
        variants: &[Option<CreativeStrategy>],
        count: impl Fn(&str) -> usize,
    ) -> Vec<CreativePlan> {
        let mut pools = [None, None];
        variants
            .iter()
            .map(|&variant| {
                let enabled = variant.is_some_and(|s| s.reactivate);
                let (pool, audit) = pools[usize::from(enabled)].get_or_insert_with(|| {
                    self.creative_pool_for(query, request.max_episodes, request.focus, enabled)
                });
                self.project_creative(pool, audit.clone(), request, variant, None, &count)
            })
            .collect()
    }

    pub(crate) fn project_creative(
        &mut self,
        pool: &crate::FocusedPool,
        activation: crate::ActivationAudit,
        request: CreativeRequest,
        variant: Option<CreativeStrategy>,
        explore_for: Option<&str>,
        count: &impl Fn(&str) -> usize,
    ) -> CreativePlan {
        let budget = request.budget;
        let render = |cap| pool.render(request.transform, cap, count);
        let routes = &pool.audit().routes;
        let finish = |mut p: CreativePlan| {
            p.delivered_ids = p
                .output
                .context
                .selected
                .iter()
                .map(|&i| routes[i].trace_id.clone())
                .collect();
            p.activation.delivered = p
                .activation
                .targets
                .iter()
                .filter(|id| p.delivered_ids.contains(id))
                .count();
            p
        };
        let mut plan = CreativePlan {
            activation,
            delivered_ids: Vec::new(),
            candidates: 0,
            incubated_candidates: 0,
            incubated_links: 0,
            output: render(budget),
            intent: None,
            pairs_examined: 0,
            links_delivered: 0,
            pair_alternatives: Vec::new(),
        };
        let Some(strategy) = variant else {
            return finish(plan);
        };
        if self.creative_dynamics() == CreativeDynamics::default()
            || plan.output.context.selected.len() < 2
        {
            return finish(plan);
        }
        let _clock = self.enter_clock();
        // Reserve at most a quarter for up to three hypotheses and one intent.
        // On failure return the untouched full-budget control.
        let mut projected = render(budget - budget / 4);
        let prefix_bytes = projected.context.text.len();
        let sources: Vec<_> = projected
            .context
            .selected
            .iter()
            .filter_map(|&i| {
                let (root, matched, relevance) = pool.creative_route(i);
                let t = self.store.traces.get(&routes[i].trace_id)?;
                let r = self.store.traces.get(&routes[root].trace_id)?;
                if !eligible(&self.store, &self.profile, t)
                    || !eligible(&self.store, &self.profile, r)
                {
                    return None;
                }
                Source::new(t, r, i + 1, matched, relevance)
            })
            .collect();
        let narrative = crate::core::creative::narrative::Model::build(&self.store, &self.profile);
        let (ranked, pairs) = explore_with(
            &self.store.creative,
            &sources,
            explore_for.map_or(Search::Wake(strategy), |q| Search::Adaptive(strategy, q)),
            crate::now_secs(),
            narrative.as_ref(),
            |candidates| {
                if request.select_intent && pool.functional_pair.is_none() {
                    if let Some(judge) =
                        crate::core::creative::pairs::Judge::new(&self.store, &self.profile)
                    {
                        judge.rerank(&self.store, candidates, &mut plan.pair_alternatives);
                    }
                }
            },
        );
        plan.pairs_examined = pairs;
        plan.candidates = ranked.len();
        plan.incubated_candidates = ranked.iter().filter(|p| p.from_rumination()).count();
        let mut used = std::collections::BTreeSet::new();
        for candidate in ranked {
            let op = candidate.hypothesis().operation;
            if used.contains(&op) {
                continue;
            }
            let mut text = format!("{}\n\n{}", projected.context.text, candidate.describe());
            // A functional pair already suggests a direction. Do not mark an
            // unrelated dynamic link as preferred or give it the feedback handle.
            let aligned =
                pool.functional_pair.is_none() || matches!(candidate.notes(), [1, 2] | [2, 1]);
            let choose = request.select_intent && plan.intent.is_none() && aligned;
            if choose {
                text.push_str("\nPreferred creative direction: try this link first. Discard it if it conflicts with the brief.");
            }
            let tokens = count(&text);
            if tokens > budget {
                continue;
            }
            projected.context.text = text;
            projected.context.tokens = tokens;
            used.insert(op);
            plan.incubated_links += usize::from(candidate.from_rumination());
            if choose {
                plan.intent = Some(candidate);
            }
            plan.links_delivered += 1;
            if plan.links_delivered + usize::from(pool.functional_pair.is_some()) == 3 {
                break;
            }
        }
        if plan.links_delivered > 0 {
            // Return unused space to recall. Check the original prefix as well
            // as the joined cost because host tokenizers need not be additive.
            let suffix = &projected.context.text[prefix_bytes..];
            let cap = budget.saturating_sub(count(suffix));
            if cap > budget - budget / 4 && projected.context.truncated {
                let mut larger = render(cap);
                if larger
                    .context
                    .selected
                    .starts_with(&projected.context.selected)
                {
                    larger.context.text.push_str(suffix);
                    larger.context.tokens = count(&larger.context.text);
                    if larger.context.tokens <= budget {
                        projected = larger;
                    }
                }
            }
            plan.output = projected;
        }
        self.evict_cold_reads();
        finish(plan)
    }

    /// The host attests that this particular operation was actually used.
    /// A generated proposal alone provides no reward.
    pub fn record_creative_result(
        &mut self,
        intent: &CreativeIntent,
        input: EncodeInput<'_>,
        context: &str,
        effect: ActionEffect,
        choice: ActionChoice,
        excerpt: &str,
    ) -> Result<EncodeDecision, String> {
        if self.sleep_in_progress() || !self.creative_dynamics().reinforcement {
            return Err(
                "creative feedback requires an idle memory and reinforcement enabled".into(),
            );
        }
        let _clock = self.enter_clock();
        let id = input.observation_id.ok_or("missing trial observation")?;
        let key = trial_key(input.source, id);
        let state = &self.store.creative;
        if state.trials.contains_key(&key) || state.trials.len() >= MAX_TRIALS {
            return Err("creative trial already credited or ledger full".into());
        }
        if !crate::core::creative::still_supported(&self.store, &self.profile, intent) {
            return Err("creative sources no longer support this operation".into());
        }
        drop(_clock);
        let accepted = choice.accepted;
        let d = self.record_action_result(input, context, effect, Some(choice), excerpt)?;
        if d.kept && d.kept_n == 1 {
            if let Some(index) = &mut self.store.creative.pair_trials {
                index.bind(key.clone(), intent.hypothesis().sources.clone())?;
            }
            self.store.creative.reward(intent, key, accepted);
        }
        Ok(d)
    }
}

impl SelectiveMemory {
    /// Upgrade an existing v1 book in one pass over retained traces. Does not
    /// alter its functional counts, trials, episodes, or simulated clock.
    pub fn seed_creative_levels(&mut self) -> Result<u32, String> {
        if self.sleep_in_progress() || !self.creative_dynamics().subjective_surprise {
            return Err("finish sleep and enable surprise before seeding".into());
        }
        if self.store.creative.levels.ready {
            return Ok(self.store.creative.levels.observations);
        }
        let _clock = self.enter_clock();
        self.store.creative.levels.init();
        let ids: Vec<_> = self.store.traces.keys().cloned().collect();
        for batch in ids.chunks(256) {
            for id in batch {
                let t = &self.store.traces[id];
                if eligible(&self.store, &self.profile, t) {
                    let mask = crate::recall::retrieve::context::focus::memory_mask(t);
                    self.store.creative.levels.observe(mask, t);
                }
            }
            self.evict_cold_reads();
        }
        Ok(self.store.creative.levels.observations)
    }

    /// Independent incubation. Only the private hypothesis cache and cycle
    /// counter may change. The caller chooses when to checkpoint.
    pub fn incubate_creative(&mut self, cycles: usize) -> Result<IncubationReport, String> {
        if self.sleep_in_progress() || !self.creative_dynamics().autonomous_rumination {
            return Err("incubation requires an idle memory and rumination enabled".into());
        }
        let _clock = self.enter_clock();
        let mut ids: Vec<_> = self.store.traces.keys().cloned().collect();
        // Spread consecutive observations across the windows reproducibly.
        ids.sort_by_cached_key(|id| (crate::util::sha256::hex(id.as_bytes()), id.clone()));
        let mut report = IncubationReport::default();
        for _ in 0..cycles {
            crate::dream::creative::cycle(
                &mut self.store,
                &self.profile,
                &ids,
                crate::now_secs(),
                &mut report,
            );
            self.evict_cold_reads();
        }
        report.retained = self.store.creative.ideas.len();
        Ok(report)
    }
}

fn trial_key(source: &str, id: &str) -> String {
    crate::util::sha256::hex(format!("{}:{}{}", source.len(), source, id).as_bytes())
}
