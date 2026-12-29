//! Rebuild personal associations from retained observations. The query selects
//! columns of the co-occurrence table and never contributes an observation.
use super::{functional, EntityProfile, MemoryStore, RecallDelivery, ScoredTrace};
use crate::core::creative::eligible;
use crate::core::self_model::facets_conflict;
use crate::encode::scoring::{access_value, token_set};
use crate::MemoryTrace;
use std::collections::{BTreeMap, BTreeSet};

/// Read-only explanation of a creative transfer score. No archive references
/// are dereferenced and no inferred links enter the learned graph.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AssociativePotential {
    pub cue: String,
    pub detail: String,
    pub observations: usize,
    pub selectivity: f32,
    pub reinterpretation: f32,
    pub co_recall: f32,
    pub feedback: f32,
    pub strength: f32,
}

pub(super) type History = BTreeMap<String, AssociativePotential>;

#[derive(Default)]
struct Counts {
    total: usize,
    frequency: BTreeMap<String, usize>,
    joint: BTreeMap<String, BTreeMap<String, usize>>,
}

fn terms(text: &str) -> Vec<String> {
    token_set(text)
        .into_iter()
        .filter(|w| w.len() <= 48 && w.chars().any(char::is_alphabetic))
        .take(64)
        .collect()
}

impl Counts {
    fn observe(&mut self, words: &BTreeSet<String>, topics: &BTreeSet<String>) {
        self.total += 1;
        for w in words {
            *self.frequency.entry(w.clone()).or_default() += 1;
        }
        for cue in words.intersection(topics) {
            let counts = self.joint.entry(cue.clone()).or_default();
            for w in words.difference(topics) {
                *counts.entry(w.clone()).or_default() += 1;
            }
        }
    }

    // Leave the candidate's observation out. Compare the chance of encountering
    // a cue with this detail against the background rate in this same book.
    fn estimate(&self, cue: &str, detail: &str, own: bool) -> (f32, usize) {
        let n = self
            .joint
            .get(cue)
            .and_then(|m| m.get(detail))
            .copied()
            .unwrap_or(0);
        let held = usize::from(own);
        if n <= held || self.total <= held {
            return (0., 0);
        }
        let others = (n - held) as f32;
        // The candidate always contains the detail. A revised cue may be
        // absent from its observation, so only subtract an actual co-occurrence.
        let support = self.frequency[detail].saturating_sub(1) as f32;
        let contexts = (self.frequency[cue] - held) as f32;
        if self.total < 2 || support == 0. {
            return (0., 0);
        }
        let prior = contexts / (self.total - 1) as f32;
        let selective = ((others - prior * support) / (support + 2.)).max(0.);
        // A fixed phrase has no reach beyond itself. Require the cue to
        // connect to other episodes where this detail was absent, too.
        let reach = 1. - others / contexts;
        (selective * reach.sqrt(), n - held)
    }

    fn potential(
        &self,
        t: &MemoryTrace,
        words: &[String],
        own: &BTreeSet<String>,
    ) -> AssociativePotential {
        let mut p = AssociativePotential::default();
        for cue in words.iter().filter(|s| self.joint.contains_key(*s)) {
            for detail in words {
                let (score, n) = self.estimate(cue, detail, true);
                if score > p.selectivity
                    || (score == p.selectivity && score > 0. && detail.len() > p.detail.len())
                {
                    p.cue = cue.clone();
                    p.detail = detail.clone();
                    p.observations = n;
                    p.selectivity = score;
                }
            }
        }
        // A revised reading can suggest a different cue only if other
        // observations actually connect it to a detail of this source.
        if let Some(reading) = t.revised_interpretation() {
            for cue in terms(&reading.statement) {
                if !self.joint.contains_key(&cue) || words.contains(&cue) {
                    continue;
                }
                for detail in words {
                    let (score, n) = self.estimate(&cue, detail, own.contains(&cue));
                    let gain = score * reading.confidence.clamp(0., 1.);
                    if gain > p.reinterpretation {
                        p.reinterpretation = gain;
                        if gain > p.selectivity {
                            p.cue = cue.clone();
                            p.detail = detail.clone();
                            p.observations = n;
                        }
                    }
                }
            }
        }
        p
    }
}

fn independent(a: &MemoryTrace, b: &MemoryTrace) -> bool {
    a.id != b.id
        && (a.observation_id.is_none() || a.observation_id != b.observation_id)
        && (a.archive_id.is_none() || a.archive_id != b.archive_id)
        && !facets_conflict(&a.personal.scope_facets, &b.personal.scope_facets)
}

pub(super) fn apply(
    ranked: &mut [ScoredTrace],
    store: &MemoryStore,
    profile: &EntityProfile,
    query: &str,
    delivery: RecallDelivery<'_>,
) -> History {
    let topics: BTreeSet<_> = terms(&super::transfer_terms(query))
        .into_iter()
        .take(32)
        .collect();
    let mut population = BTreeMap::new();
    let mut documents = BTreeMap::<&str, BTreeSet<String>>::new();
    let mut candidates = BTreeMap::new();
    for row in ranked.iter() {
        let t = &store.traces[&row.trace_id];
        if !eligible(store, profile, t)
            || facets_conflict(&t.personal.scope_facets, delivery.observed_facets)
            || t.personal.evidence != crate::SelfEvidence::Observation
            || functional::key(t).is_empty()
        {
            continue;
        }
        let terms = terms(functional::key(t));
        let id = t.id.as_str();
        let obs = t
            .observation_id
            .as_deref()
            .or(t.archive_id.as_deref())
            .unwrap_or(id);
        documents
            .entry(obs)
            .or_default()
            .extend(terms.iter().cloned());
        population.insert(id, t);
        if row.score > 0. && row.anchor > 0. && delivery.transfer_fit(t, query) == 0. {
            candidates.insert(id, (terms, obs));
        }
    }
    let mut counts = Counts::default();
    for words in documents.values() {
        counts.observe(words, &topics);
    }
    let mut history = History::new();
    for (id, (words, obs)) in candidates {
        history.insert(
            id.to_owned(),
            counts.potential(population[id], &words, &documents[obs]),
        );
    }
    // A surviving, decayed edge is evidence of prior joint use. An imagined
    // pair without a recorded trial earns no credit, even after many nights.
    let valid = |a: &str, b: &str| {
        population
            .get(a)
            .zip(population.get(b))
            .is_some_and(|(x, y)| independent(x, y))
    };
    if store.associations.reconstruct {
        let now = crate::now_secs();
        for ((a, b), edge) in &store.associations.pairs {
            if !valid(a, b) {
                continue;
            }
            for id in [a, b] {
                if let Some(p) = history.get_mut(id) {
                    p.co_recall = p.co_recall.max(edge.weight_at(now).clamp(0., 1.));
                }
            }
        }
    }
    let mut trials = BTreeMap::<&str, (f32, f32)>::new();
    for h in store.creative.ideas.values() {
        if h.applications == 0 || !valid(&h.sources[0], &h.sources[1]) {
            continue;
        }
        for id in &h.sources {
            let (wins, total) = trials.entry(id).or_default();
            *wins += h.successes as f32;
            *total += h.applications as f32;
        }
    }
    for row in ranked {
        let Some(p) = history.get_mut(&row.trace_id) else {
            continue;
        };
        if let Some(&(wins, total)) = trials.get(row.trace_id.as_str()) {
            p.feedback = ((2. * wins - total) / (total + 2.)).clamp(-1., 1.);
        }
        let association = p.selectivity.max(p.reinterpretation);
        let positive = 1. - (1. - association) * (1. - p.co_recall);
        p.strength = (positive + p.feedback * (if p.feedback > 0. { 1. - positive } else { 1. }))
            .clamp(0., 1.);
        if p.strength > 0. {
            let access = access_value(&store.traces[&row.trace_id], profile);
            // Interpolate between ordinary access and its square root. Preserve
            // the minimum access gate, the topic anchor and the final cutoff.
            row.score *= 1. + p.strength * (access.sqrt().recip() - 1. + 0.24);
        }
    }
    history
}

#[cfg(test)]
mod tests {
    use crate::{
        CreativeHypothesis, CreativeOperation, EncodeInput, EntityProfile, SelectiveMemory,
    };

    #[test]
    fn only_observed_outcomes_of_live_pairs_can_change_feedback() {
        let mut profile = EntityProfile::new("Studio");
        profile.encode_threshold = 0.;
        let mut m = SelectiveMemory::new(profile).detach_clock();
        let mut add = |id: &str, text: &str| {
            let mut input = EncodeInput::observed(text, id);
            input.source = "studio";
            m.live_with_observed_excerpt(input, text)
                .unwrap()
                .trace_id
                .unwrap()
        };
        let a = add("a", "A wooden puppet crossed the stage.");
        let b = add("b", "Blue ribbons floated in the breeze.");
        let mut h = CreativeHypothesis {
            sources: [a.clone(), b.clone()],
            operation: CreativeOperation::Analogy,
            facets: [0, 1],
            surprise_bits: 1.,
            coherence: 1.,
            resonance: 1.,
            potential: 1.,
            created_at: 0,
            born_cycle: 1,
            applications: 0,
            successes: 0,
        };
        let read = |m: &mut SelectiveMemory, h: &CreativeHypothesis| {
            m.store.creative.ideas.insert(h.key(), h.clone());
            let d = m.open_mouth_readonly("Design a wooden puppet for a stage performance.");
            let feedback = d.dump.associative_potential[&a].feedback;
            m.cancel_mouth(&d);
            feedback
        };
        assert_eq!(read(&mut m, &h), 0.);
        h.applications = 1;
        assert!(read(&mut m, &h) < 0.);
        h.successes = 1;
        assert!(read(&mut m, &h) > 0.);
        assert!(m.suppress(&b));
        assert_eq!(read(&mut m, &h), 0.);
    }
}
