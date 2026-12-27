use crate::core::creative::{eligible, explore, Source, MAX_TRIALS};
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
pub struct CreativePlan {
    pub output: FocusedContext,
    pub intent: Option<CreativeIntent>,
    pub pairs_examined: usize,
    pub links_delivered: usize,
}

impl SelectiveMemory {
    pub fn set_creative_dynamics(&mut self, policy: CreativeDynamics) -> Result<(), String> {
        if self.sleep_in_progress() {
            return Err("finish the current night before changing creative dynamics".into());
        }
        self.store.creative.policy = policy;
        Ok(())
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
                    self.store.creative.observe(mask);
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
        let pool = self.focused_creative_pool(query, request.max_episodes, request.focus);
        let budget = request.budget;
        let render = |cap| pool.render(request.transform, cap, &count);
        let mut plan = CreativePlan {
            output: render(budget),
            intent: None,
            pairs_examined: 0,
            links_delivered: 0,
        };
        if self.creative_dynamics() == CreativeDynamics::default()
            || plan.output.context.selected.len() < 2
        {
            return plan;
        }
        let _clock = self.enter_clock();
        // Reserve at most a quarter for up to three hypotheses and one intent.
        // On failure return the untouched full-budget control.
        let mut projected = render(budget - budget / 4);
        let prefix_bytes = projected.context.text.len();
        let routes = &pool.audit().routes;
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
        let (ranked, pairs) = explore(&self.store.creative, &sources, false, crate::now_secs());
        plan.pairs_examined = pairs;
        let mut used = std::collections::BTreeSet::new();
        for candidate in ranked {
            let op = candidate.hypothesis().operation;
            if used.contains(&op) {
                continue;
            }
            let mut text = format!("{}\n\n{}", projected.context.text, candidate.describe());
            let choose = request.select_intent && plan.intent.is_none();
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
            if choose {
                plan.intent = Some(candidate);
            }
            plan.links_delivered += 1;
            if plan.links_delivered == 3 {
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
        plan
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
        let key = crate::util::sha256::hex(
            format!("{}:{}{}", input.source.len(), input.source, id).as_bytes(),
        );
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
            self.store.creative.reward(intent, key, accepted);
        }
        Ok(d)
    }
}
