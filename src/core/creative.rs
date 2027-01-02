//! Private associative imagination. Only real intake changes expectations.
//! An imagined link is never inserted into the episode or co-recall graphs.
mod activation;
mod codec;
mod levels;
pub(crate) mod narrative;
pub use narrative::NarrativeSearch;
pub(crate) mod pairs;
mod profile;
pub(crate) mod roles;
pub(crate) use activation::activate;
pub use activation::ActivationAudit;
pub use profile::{MemoryMechanisms, MemoryProfile};
mod search;
pub(crate) use search::{eligible, explore, explore_with, still_supported, Search, Source};

use crate::{MemoryTrace, TrackedMap};

pub(crate) const MAX_IDEAS: usize = 8192;
pub(crate) const MAX_TRIALS: usize = 16384;
const N: usize = 9; // shared Creative Focus facets
const OPS: usize = 10;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct CreativeDynamics {
    pub curiosity: bool,
    pub subjective_surprise: bool,
    pub reinforcement: bool,
    pub autonomous_rumination: bool,
}
impl CreativeDynamics {
    pub fn all() -> Self {
        Self {
            curiosity: true,
            subjective_surprise: true,
            reinforcement: true,
            autonomous_rumination: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum CreativeOperation {
    Analogy,
    Inversion,
    Juxtaposition,
    Substitution,
    Abstraction,
    ConstraintTransfer,
    PerspectiveShift,
    Recombination,
    Contradiction,
    Absence,
}
impl CreativeOperation {
    pub const ALL: [Self; OPS] = [
        Self::Analogy,
        Self::Inversion,
        Self::Juxtaposition,
        Self::Substitution,
        Self::Abstraction,
        Self::ConstraintTransfer,
        Self::PerspectiveShift,
        Self::Recombination,
        Self::Contradiction,
        Self::Absence,
    ];
    pub fn instruction(self) -> &'static str {
        match self {
            Self::Analogy => "carry the shared relationship into another setting",
            Self::Inversion => "reverse the direction of a change and preserve its constraint",
            Self::Juxtaposition => "make two responses to the same pressure visible side by side",
            Self::Substitution => "replace the action but preserve its observed effect",
            Self::Abstraction => "derive one rule that accounts for both observations",
            Self::ConstraintTransfer => "apply the limit in one situation to the other",
            Self::PerspectiveShift => "show one event through opposite emotional responses",
            Self::Recombination => "use the result of one gesture as the input to the other",
            Self::Contradiction => {
                "test the same action under the condition that changed its outcome"
            }
            Self::Absence => "let a missing element change the way a remaining detail is read",
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct CreativePreference {
    pub attempts: u32,
    pub successes: u32,
    pub expected_reward: f32,
}
impl CreativePreference {
    pub fn confidence(self) -> f32 {
        self.attempts as f32 / (self.attempts as f32 + 4.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CreativeHypothesis {
    pub sources: [String; 2],
    pub operation: CreativeOperation,
    /// Two distinct functional cues, in source order.
    pub facets: [u8; 2],
    pub surprise_bits: f32,
    pub coherence: f32,
    pub resonance: f32,
    pub potential: f32,
    pub created_at: u64,
    pub born_cycle: u64,
    pub applications: u32,
    pub successes: u32,
}

impl CreativeHypothesis {
    pub(crate) fn key(&self) -> String {
        let [a, b] = &self.sources;
        format!("{}:{a}{b}", a.len())
    }
}

/// Audit handle. Only a delivered plan can supply one to the feedback API.
#[derive(Clone, Debug)]
pub struct CreativeIntent {
    pub(crate) idea: CreativeHypothesis,
    pub(crate) notes: [usize; 2],
    pub(crate) incubated: bool,
    pub(crate) incubated_pair: bool,
    pub(crate) score: f32,
    pub(crate) components: [Option<f32>; 5],
}
impl CreativeIntent {
    pub fn hypothesis(&self) -> &CreativeHypothesis {
        &self.idea
    }
    pub fn notes(&self) -> [usize; 2] {
        self.notes
    }
    /// True even if another supported operation won for the same incubated pair.
    pub fn from_incubated_pair(&self) -> bool {
        self.incubated_pair
    }
    /// Both the stored pair and its original operation survived selection.
    pub fn from_rumination(&self) -> bool {
        self.incubated
    }
    pub fn surprise_components(&self) -> [Option<f32>; 5] {
        self.components
    }
    pub fn score(&self) -> f32 {
        self.score
    }
    pub(crate) fn describe(&self) -> String {
        use crate::recall::retrieve::context::focus::operation;
        let [a, b] = self.notes;
        let [x, y] = self.idea.facets;
        format!("Imagined link (not evidence): [{a}] {} + [{b}] {}. Try to {} only if compatible with the brief.",
            operation(1 << x), operation(1 << y), self.idea.operation.instruction())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CreativeStats {
    pub observations: u32,
    pub nights: u64,
    pub cycles: u64,
    pub last_pairs: usize,
    pub last_added: usize,
    pub hypotheses: usize,
    pub trials: usize,
    pub fatigue: f32,
}

pub(crate) struct State {
    pub policy: CreativeDynamics,
    pub profile: MemoryProfile,
    pub switches: MemoryMechanisms,
    pub levels: levels::Levels,
    // Diagonal = number of episodes exposing that cue. Off-diagonal =
    // episodes that also expose the target. Cues can coexist.
    counts: [[u32; N]; N],
    preferences: [CreativePreference; OPS],
    pub stats: CreativeStats,
    pub ideas: TrackedMap<CreativeHypothesis>,
    // Only digests of stable source/observation pairs, never excerpts.
    pub trials: TrackedMap<String>,
    pub pair_trials: Option<pairs::Bindings>,
    pub search_options: roles::SearchOptions,
}

impl Default for State {
    fn default() -> Self {
        Self {
            profile: MemoryProfile::Adaptive,
            policy: CreativeDynamics::all(),
            switches: MemoryMechanisms::all(),
            levels: Default::default(),
            counts: [[0; N]; N],
            preferences: Default::default(),
            stats: Default::default(),
            ideas: Default::default(),
            trials: Default::default(),
            pair_trials: None,
            search_options: Default::default(),
        }
    }
}

impl State {
    pub fn observe_episode(&mut self, mask: u16, t: &MemoryTrace) {
        if self.stats.observations == 0 && !self.levels.ready {
            self.levels.init();
        }
        self.levels.observe(mask, t);
        self.observe(mask);
    }
    pub fn observe(&mut self, mask: u16) {
        if mask == 0 {
            return;
        }
        self.stats.observations = self.stats.observations.saturating_add(1);
        for (i, row) in self.counts.iter_mut().enumerate() {
            if mask & (1 << i) == 0 {
                continue;
            }
            for (j, n) in row.iter_mut().enumerate() {
                if mask & (1 << j) != 0 {
                    *n = n.saturating_add(1);
                }
            }
        }
    }

    pub fn surprise(&self, x: usize, y: usize) -> f32 {
        let n = self.counts[x][x] as f32;
        // A sparse personal history backs off to a smoothed marginal.
        let prior = (1.0 + self.counts[y][y] as f32) / (self.stats.observations as f32 + 2.0);
        let p = (self.counts[x][y] as f32 + 4.0 * prior) / (n + 4.0);
        // Confidence discount prevents a new cue being a novelty jackpot.
        (-p.log2()).clamp(0.0, 8.0) * (n / (n + 4.0))
    }

    pub fn preference(&self, op: CreativeOperation) -> CreativePreference {
        self.preferences[op as usize]
    }
    pub fn reward(&mut self, intent: &CreativeIntent, trial: String, accepted: bool) {
        let op = intent.idea.operation;
        let p = &mut self.preferences[op as usize];
        p.attempts += 1;
        p.successes += u32::from(accepted);
        let reward = if accepted { 1.0 } else { -1.0 };
        p.expected_reward += 0.2 * (reward - p.expected_reward);
        self.stats.fatigue = 0.8 * self.stats.fatigue + if accepted { 0.0 } else { 0.2 };
        self.trials
            .insert(trial, format!("{}:{}", op as u8, u8::from(accepted)));
        if let Some(h) = self.ideas.get_mut(&intent.idea.key()) {
            if h.operation == op {
                h.applications += 1;
                h.successes += u32::from(accepted);
            }
        }
    }

    pub fn forget(&mut self, id: &str) {
        if let Some(index) = &mut self.pair_trials {
            index.forget(id);
        }
        let dropped: Vec<_> = self
            .ideas
            .iter()
            .filter(|(_, h)| h.sources.iter().any(|s| s == id))
            .map(|(k, _)| k.clone())
            .collect();
        for k in dropped {
            self.ideas.remove(&k);
        }
    }
}

// Claire keeps a human statement as a fixed World record. Its cues may
// inspire a suggestion without changing its channel, wording or attribution.
pub(crate) fn conversational(t: &MemoryTrace, enabled: bool) -> bool {
    enabled && t.source == "talk" && t.channel == crate::Channel::World
}
pub(crate) fn lived(t: &MemoryTrace, conversation: bool) -> bool {
    (!t.channel.verbatim() || conversational(t, conversation))
        && t.status == crate::TraceStatus::Active
        && !t.personal.retired
        && !t.suppressed
        && t.personal.role == crate::SelfRole::Episode
        && t.personal.evidence != crate::SelfEvidence::Interpretation
        && !matches!(t.source.as_str(), "sleep" | "self-consolidation")
        && (t.source != "talk"
            || (conversation && t.schema.as_deref() != Some("interlocutor-name")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_manual_policies_are_preserved_and_invalid_presets_fail() {
        let header = State::default().header();
        let body = header
            .strip_prefix("v3 ")
            .unwrap()
            .split_once(" adaptive ")
            .unwrap()
            .0;
        let mut old = State::default();
        old.restore(&format!("v2 {body}")).unwrap();
        assert_eq!(old.profile, MemoryProfile::Experimental);
        assert_eq!(
            old.switches,
            MemoryMechanisms::manual(CreativeDynamics::all())
        );
        let v1 = body.strip_suffix(" 0 false 0").unwrap();
        old.restore(&format!("v1 {v1}")).unwrap();
        assert_eq!(old.profile, MemoryProfile::Experimental);
        assert!(old
            .restore(&header.replace(" adaptive ", " minimal "))
            .is_err());
        assert!(old.restore(&format!("{header}0")).is_err());
    }
    #[test]
    fn surprise_depends_on_this_memory_and_discounts_sparse_history() {
        let mut a = State::default();
        let mut b = State::default();
        assert_eq!(a.surprise(0, 1), 0.);
        for _ in 0..32 {
            a.observe(0b011);
            a.observe(0b100);
            b.observe(0b101);
            b.observe(0b010);
        }
        // Identical marginal frequencies, different personal associations.
        assert!(a.surprise(0, 1) < 0.1);
        let expected = 18.0_f32.log2() * (32.0 / 36.0);
        assert!((b.surprise(0, 1) - expected).abs() < 1e-5);
        assert_eq!(a.surprise(0, 2), b.surprise(0, 1));
        assert_eq!(a.surprise(3, 1), 0.);
        let mut restored = State::default();
        restored.restore(&a.header()).unwrap();
        assert_eq!(a.surprise(0, 1), restored.surprise(0, 1));
        assert!(restored.restore(&a.header().replace("v3 ", "v4 ")).is_err());
    }
    #[test]
    fn hypothesis_codec_checks_every_operation_and_rejects_bad_scores() {
        for operation in CreativeOperation::ALL {
            let mut idea = CreativeHypothesis {
                sources: ["first".into(), "second".into()],
                operation,
                facets: [0, 1],
                surprise_bits: 1.5,
                coherence: 0.6,
                resonance: 0.8,
                potential: 0.7,
                created_at: 23,
                born_cycle: 0,
                applications: 3,
                successes: 1,
            };
            assert_eq!(CreativeHypothesis::decode(&idea.encode()).unwrap(), idea);
            idea.coherence = f32::NAN;
            assert!(CreativeHypothesis::decode(&idea.encode()).is_err());
        }
    }
}
