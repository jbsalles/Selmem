//! Ephemeral creative retrieval. A query may change the order of eligible
//! episodes and suggest a reading, never the source trace or its eligibility.
use super::{adaptive, token_set, CreativeAudit, CreativeContext, CreativePolicy, CreativePool};
use crate::core::self_model::observed_effect;
use crate::recall::retrieve::{select_transfer, ScoredTrace};
use crate::{AxiomLayer, MemoryStore, MemoryTrace};
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default)]
pub struct CreativeFocus {
    pub selection: bool,
    pub propagation: bool,
    pub identity: bool,
    pub divergence: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CreativeTransform {
    pub reconstruct: bool,
    pub abstract_relations: bool,
    pub recombine: bool,
}

// Fixed, inspectable functional cues. Neither prompt IDs nor answer examples
// enter this table. One source can expose several different affordances.
pub(crate) const CHANGE: u16 = 1;
pub(crate) const LIMIT: u16 = 2;
pub(crate) const EXCHANGE: u16 = 4;
pub(crate) const ABSENCE: u16 = 8;
pub(crate) const EVIDENCE: u16 = 16;
pub(crate) const RHYTHM: u16 = 32;
pub(crate) const DUTY: u16 = 64;
pub(crate) const FEELING: u16 = 128;
pub(crate) const FORM: u16 = 256;

fn facets(words: &[String]) -> u16 {
    words.iter().fold(0, |mask, word| {
        mask | match word.as_str() {
            "change" | "changed" | "changes" | "changing" | "contrast" | "instead" | "opposite"
            | "different" | "difference" | "reverse" | "reverses" | "reversible" | "return"
            | "turns" | "becomes" | "reset" | "changement" | "retour" => CHANGE,
            "lack" | "cost" | "pay" | "poor" | "money" | "risk" | "limit" | "limited"
            | "scarce" | "enough" | "shortage" | "only" | "constraint" | "single" | "manque"
            | "coût" => LIMIT,
            "share" | "sharing" | "give" | "gave" | "receive" | "send" | "sent" | "lend"
            | "help" | "exchange" | "together" | "negotiation" | "offer" | "borrowed"
            | "donner" | "partage" | "échange" => EXCHANGE,
            "miss" | "missed" | "missing" | "lost" | "lose" | "absence" | "absent" | "empty"
            | "alone" | "vanish" | "disappear" | "unfulfilled" | "vide" | "perte" => ABSENCE,
            "proof" | "test" | "evidence" | "observation" | "observed" | "inference" | "cause"
            | "reason" | "doubt" | "mistake" | "notice" | "check" | "clues" | "discover"
            | "misunderstanding" | "contradiction" | "result" | "disagree" | "provisional"
            | "indicator" | "records" | "preuve" | "indice" => EVIDENCE,
            "again" | "rhythm" | "repeat" | "repeated" | "repetition" | "variation" | "pace"
            | "routine" | "echo" | "interval" | "rythme" | "répétition" => RHYTHM,
            "promise" | "promised" | "duty" | "owe" | "must" | "faithful" | "obligation"
            | "trust" | "responsibility" | "promesse" | "devoir" => DUTY,
            "mood" | "fear" | "love" | "grief" | "feeling" | "emotion" | "hope" | "joy"
            | "surprise" | "comic" | "sad" | "tension" | "joie" | "peur" => FEELING,
            "image" | "light" | "shadow" | "paint" | "painting" | "colour" | "color" | "lines"
            | "shape" | "portrait" | "mark" | "marks" | "drawing" | "visible" | "sign"
            | "visual" | "lumière" | "couleur" | "forme" => FORM,
            _ => 0,
        }
    })
}

pub(crate) fn operation(bit: u16) -> &'static str {
    match bit {
        CHANGE => "reverse a relationship while keeping one detail fixed",
        LIMIT => "turn a scarce resource into a rule for choosing",
        EXCHANGE => "swap the giver and receiver of a gesture",
        ABSENCE => "let a missing element leave a visible consequence",
        EVIDENCE => "use a small clue to challenge the first explanation",
        RHYTHM => "vary one beat of a repeated action",
        DUTY => "let a commitment constrain the next choice",
        FEELING => "give the same gesture an opposite emotional value",
        FORM => "carry the same relation into a different material",
        _ => "change the point of view",
    }
}

fn first(mask: u16) -> u16 {
    mask & mask.wrapping_neg()
}

#[derive(Clone, Copy, Default)]
struct Signal {
    mask: u16,
    relevance: f32,
    identity: f32,
    support: f32,
    lens: Option<(&'static str, &'static str, &'static str)>,
    tone: i8,
    intensity: f32,
}

pub(crate) struct Frame {
    pub(crate) activation: Option<RefCell<crate::ActivationAudit>>,
    pub(crate) policy: CreativeFocus,
    task: u16,
    terms: BTreeSet<String>,
    cache: RefCell<BTreeMap<String, Signal>>,
    // At most one scan per query. Store only typed attributes, never statements.
    backing: OnceCell<BTreeMap<String, (f32, &'static str, &'static str, &'static str)>>,
}

fn usable(store: &MemoryStore, t: &MemoryTrace) -> bool {
    (!t.channel.verbatim()
        || crate::core::creative::conversational(t, store.creative.switches.conversation))
        && !t.suppressed
        && !t.personal.retired
        && t.status != crate::TraceStatus::Latent
        && store.normative.get(&t.id).is_none()
}

pub(crate) fn memory_mask(t: &MemoryTrace) -> u16 {
    attributes(t, &adaptive::terms(t)).0
}

fn attributes(t: &MemoryTrace, words: &[String]) -> (u16, f32) {
    let mut mask = facets(words);
    mask |= match t.stake_kind.token() {
        "limit" => LIMIT,
        "absence" | "presence" => ABSENCE,
        "promise" | "rule" => DUTY,
        "decision" => EVIDENCE,
        "mood" => FEELING,
        _ => 0,
    };
    if t.absence.is_some() {
        mask |= ABSENCE;
    }
    if t.loss_kind.token() != "none" {
        mask |= LIMIT;
    }
    if observed_effect(t).is_some() {
        mask |= EVIDENCE;
    }
    let intensity = (t.valence.abs() * t.arousal).clamp(0.0, 1.0);
    if intensity >= 0.25 {
        mask |= FEELING;
    }
    (mask, intensity)
}

impl Frame {
    pub(crate) fn new(query: &str, mut policy: CreativeFocus, self_cues: bool) -> Self {
        policy.identity &= self_cues;
        let words = token_set(query);
        // Generic instruction words can describe a constraint in memory,
        // but cannot establish a functional match in every brief.
        let cues: Vec<_> = words
            .into_iter()
            .filter(|w| !matches!(w.as_str(), "only" | "must" | "give"))
            .collect();
        Self {
            policy,
            task: facets(&cues),
            activation: None,
            terms: token_set(&super::transfer_terms(query))
                .into_iter()
                .collect(),
            cache: RefCell::default(),
            backing: OnceCell::new(),
        }
    }

    pub(crate) fn task_anchor(&self, store: &MemoryStore, t: &MemoryTrace) -> bool {
        self.signal(store, t).mask & self.task != 0
    }
    fn signal(&self, store: &MemoryStore, t: &MemoryTrace) -> Signal {
        if !usable(store, t) {
            return Signal::default();
        }
        if let Some(s) = self.cache.borrow().get(&t.id) {
            return *s;
        }
        let words = adaptive::terms(t);
        let (mask, intensity) = attributes(t, &words);
        let coverage =
            (self.task & mask).count_ones() as f32 / self.task.count_ones().max(1) as f32;
        let hits = words
            .iter()
            .filter(|w| self.terms.contains(*w))
            .count()
            .min(3);
        let mut support = 0.0_f32;
        let mut lens = None;
        let mut identity = 0.0;
        if self.policy.identity {
            let backing = self.backing.get_or_init(|| {
                let mut by_trace = BTreeMap::new();
                for a in store.living_axioms() {
                    let layer = match a.layer {
                        AxiomLayer::Motif => continue,
                        AxiomLayer::Belief => "belief",
                        AxiomLayer::Trait => "trait",
                    };
                    for id in &a.support_trace_ids {
                        by_trace.entry(id.clone()).or_insert((
                            a.strength.clamp(0.0, 1.0),
                            layer,
                            a.stake_kind.token(),
                            a.loss_kind.token(),
                        ));
                    }
                }
                by_trace
            });
            if let Some(&(strength, layer, stake, loss)) = backing.get(&t.id) {
                support = strength;
                lens = Some((layer, stake, loss));
            }
            identity = 0.45 * support
                + 0.35 * t.self_relevance.clamp(0.0, 1.0)
                + 0.20 * t.self_congruence.clamp(0.0, 1.0);
        }
        let s = Signal {
            mask,
            support,
            lens,
            identity,
            intensity,
            tone: if t.valence > 0.15 {
                1
            } else if t.valence < -0.15 {
                -1
            } else {
                0
            },
            relevance: 0.65 * coverage + 0.25 * hits as f32 / 3.0 + 0.10 * intensity * coverage,
        };
        self.cache.borrow_mut().insert(t.id.clone(), s);
        s
    }

    pub(crate) fn focus_score(&self, store: &MemoryStore, t: &MemoryTrace) -> f32 {
        let s = self.signal(store, t);
        1.0 + 0.90 * s.relevance + 0.45 * s.identity
    }

    pub(crate) fn select(
        &self,
        ranked: &[ScoredTrace],
        store: &MemoryStore,
        cap: usize,
    ) -> Vec<String> {
        // Copy eligible scores only. The original ranks remain the audit record.
        let biased: Vec<_> = ranked
            .iter()
            .filter(|r| r.is_eligible())
            .cloned()
            .map(|mut r| {
                let t = &store.traces[&r.trace_id];
                if usable(store, t) {
                    r.score *= self.focus_score(store, t);
                }
                r
            })
            .collect();
        let mut ids = select_transfer(&biased, store, cap, false);
        // Even a very wide readout should change which seeds can branch.
        // Keep the first four, all new lexical evidence and opposing tones.
        // Drop at most one fifth, only if the task has a grounded match.
        if ids.len() >= 5
            && ids
                .iter()
                .any(|id| self.signal(store, &store.traces[id]).mask & self.task != 0)
        {
            let anchor = self.signal(store, &store.traces[&ids[0]]);
            let mut covered = BTreeSet::new();
            let mut weak = Vec::new();
            for (i, id) in ids.iter().enumerate() {
                let t = &store.traces[id];
                if !usable(store, t) {
                    continue;
                }
                let s = self.signal(store, t);
                let before = covered.len();
                covered.extend(
                    adaptive::terms(t)
                        .into_iter()
                        .filter(|w| self.terms.contains(w)),
                );
                if i >= 4
                    && before == covered.len()
                    && s.mask & self.task == 0
                    && s.support == 0.0
                    && s.tone * anchor.tone >= 0
                {
                    weak.push(id.clone());
                }
            }
            let omit: BTreeSet<_> = weak.into_iter().rev().take(ids.len() / 5).collect();
            ids.retain(|id| !omit.contains(id));
        }
        if self.policy.divergence && ids.len() >= 5 {
            let anchor = self.signal(store, &store.traces[&ids[0]]);
            for slot in (4..ids.len()).step_by(5) {
                let end = (slot + 12).min(ids.len());
                if let Some(offset) = ids[slot..end].iter().position(|id| {
                    let t = &store.traces[id];
                    usable(store, t) && self.signal(store, t).tone * anchor.tone < 0
                }) {
                    ids[slot..=slot + offset].rotate_right(1);
                }
            }
        }
        ids
    }

    pub(crate) fn link_gain(
        &self,
        store: &MemoryStore,
        seed: &MemoryTrace,
        t: &MemoryTrace,
        reason: &str,
    ) -> f32 {
        let a = self.signal(store, seed);
        let b = self.signal(store, t);
        let transition = match reason {
            "absence_pattern" => ABSENCE,
            "belief_counterexample" => EVIDENCE | CHANGE,
            "stake_reversal" | "affective_reversal" => CHANGE | FEELING,
            "stake_and_loss" => LIMIT | DUTY,
            "learned_pair" => RHYTHM,
            _ => 0,
        };
        let affinity = if self.task & transition != 0 {
            0.35
        } else {
            0.0
        };
        let complement = if self.task & b.mask & !a.mask != 0 {
            0.20
        } else {
            0.0
        };
        1.0 + 0.90 * b.relevance
            + affinity
            + complement
            + 0.45 * b.identity
            + if self.task & FEELING != 0 {
                0.15 * b.intensity
            } else {
                0.0
            }
    }
}
// Relational transfer depends on the actual pair.
// Closed-vocabulary hypotheses are never persisted or presented as observations.
fn transfer(
    parent: &MemoryTrace,
    child: &MemoryTrace,
    a: Signal,
    b: Signal,
) -> Option<&'static str> {
    if let Some((x, y)) = observed_effect(parent).zip(observed_effect(child)) {
        if x.action == y.action && x.outcome != y.outcome {
            return Some("repeat the action under a changed condition and reverse the outcome");
        }
        if x.action != y.action && x.outcome == y.outcome {
            return Some("replace the action while preserving the outcome");
        }
    }
    if parent.absence.is_some() != child.absence.is_some() {
        return Some("show the same role once through presence and once through absence");
    }
    if parent.loss_kind == child.loss_kind
        && parent.loss_kind.token() != "none"
        && parent.stake_kind != child.stake_kind
    {
        return Some("hold the cost constant and change what is worth risking it for");
    }
    if parent.stake_kind == child.stake_kind
        && parent.stake_kind.token() != "none"
        && parent.loss_kind != child.loss_kind
    {
        return Some("keep the stake fixed and change the price of protecting it");
    }
    if a.tone * b.tone < 0 {
        return Some("give two observers opposing reactions to one unchanged event");
    }
    if (a.mask & b.mask) != 0 && (a.mask ^ b.mask) != 0 {
        return Some("keep the common constraint and vary just one response to it");
    }
    None
}

struct Lens {
    signal: Signal,
    root: usize,
    observation: String,
    pattern: Option<&'static str>,
    usable: bool,
}

pub struct FocusedPool {
    pub(crate) functional_pair: Option<[String; 2]>,
    pool: CreativePool,
    lenses: Vec<Lens>,
    task: u16,
}

pub struct FocusedContext {
    pub context: CreativeContext,
    pub readings: usize,
    pub abstractions: usize,
    pub combinations: usize,
    pub supported: usize,
    pub identity_cues: usize,
    pub counterpoints: usize,
    pub matched_facets: u32,
    pub requested_facets: u32,
    pub direct_hits: usize,
}

#[derive(Default)]
struct Added {
    reading: bool,
    abstraction: bool,
    combination: bool,
    identity: bool,
}

impl FocusedPool {
    pub(crate) fn freeze(pool: CreativePool, store: &MemoryStore, f: &Frame) -> Self {
        let routes = &pool.audit.routes;
        let mut lenses: Vec<Lens> = Vec::with_capacity(routes.len());
        for (i, route) in routes.iter().enumerate() {
            let t = &store.traces[&route.trace_id];
            let usable = usable(store, t);
            let signal = if usable {
                f.signal(store, t)
            } else {
                Signal::default()
            };
            let parent = pool.episodes[i].parent;
            let pattern = parent
                .filter(|&p| usable && lenses[p].usable)
                .and_then(|p| {
                    transfer(
                        &store.traces[&routes[p].trace_id],
                        t,
                        lenses[p].signal,
                        signal,
                    )
                });
            lenses.push(Lens {
                signal,
                usable,
                pattern,
                root: parent.map_or(i, |p| lenses[p].root),
                observation: t.observation_id.as_deref().unwrap_or(&t.id).to_owned(),
            });
        }
        Self {
            pool,
            lenses,
            task: f.task,
            functional_pair: None,
        }
    }

    pub(crate) fn creative_route(&self, i: usize) -> (usize, u16, f32) {
        let lens = &self.lenses[i];
        (
            lens.root,
            lens.signal.mask & self.task,
            lens.signal.relevance,
        )
    }

    pub fn audit(&self) -> &CreativeAudit {
        self.pool.audit()
    }

    pub fn render(
        &self,
        policy: CreativeTransform,
        budget: usize,
        count: impl Fn(&str) -> usize,
    ) -> FocusedContext {
        let mut flags: Vec<Added> = (0..self.lenses.len()).map(|_| Added::default()).collect();
        let mut used = BTreeSet::<usize>::new();
        let mut pairs = BTreeSet::new();
        let mut patterns = BTreeSet::new();
        let mut views = BTreeMap::<u16, usize>::new();
        let mut identity_notes = 0;
        let mut prior = Vec::<usize>::new();
        let rich = CreativePolicy {
            enrich: true,
            ..CreativePolicy::default()
        };
        let context = self.pool.render_with(rich, budget, count, |i, note| {
            let lens = &self.lenses[i];
            if !lens.usable { return; }
            let s = lens.signal;
            let matched = s.mask & self.task;
            if i == 1 && prior.first() == Some(&0) && policy.recombine && policy.abstract_relations {
                if let Some([a,b]) = &self.functional_pair {
                    note.push_str(&format!("\nImagined link (not evidence): [1] {a} + [2] {b}. These cues recur in prior observations. Could the effect in one note supply an input to the other? Check both against the brief."));
                    flags[i].combination = true;
                    used.extend([0,1]);
                }
            }
            if policy.reconstruct && matched != 0 {
                let bit = first(matched);
                let occurrences = views.entry(bit).or_default();
                if *occurrences < 2 {
                    let emphasis = match s.tone {
                        -1 => "a cost or tension",
                        1 => "a possibility worth preserving",
                        _ => "a change of perspective",
                    };
                    note.push_str(&format!("\nPossible reading for this task ({emphasis}): {}.", operation(bit)));
                    flags[i].reading = true;
                    *occurrences += 1;
                }
            }
            if policy.reconstruct && s.support > 0.0 && identity_notes < 4 {
                if let Some((layer, stake, loss)) = s.lens {
                    note.push_str(&format!("\nPersonal hypothesis: would the {layer} supported here still guide this choice?"));
                    if stake != "none" { note.push_str(&format!(" Stake: {stake}.")); }
                    if loss != "none" { note.push_str(&format!(" Risk: {loss}.")); }
                    identity_notes += 1;
                    flags[i].identity = true;
                }
            }
            if policy.abstract_relations {
                if let (Some(p), Some(pattern)) = (self.pool.episodes[i].parent, lens.pattern) {
                    if patterns.insert(pattern) {
                        note.push_str(&format!("\nTransfer hypothesis from [{}] and [{}]: {pattern}.", p+1, i+1));
                        flags[i].abstraction = true;
                    }
                }
            }
            if policy.recombine && pairs.len() < 6 && matched != 0 && !used.contains(&i) {
                // Both sources must already fit in this parent-first prefix.
                // Distinct observations from independent roots contribute distinct operations.
                let partner = prior.iter().copied().filter(|j| !used.contains(j)).filter_map(|j| {
                    let other = &self.lenses[j];
                    if lens.root == other.root || lens.observation == other.observation
                        || self.lenses[lens.root].observation == self.lenses[other.root].observation {
                        return None;
                    }
                    let right = first(matched);
                    let left = first(other.signal.mask & !s.mask);
                    if left == 0 || pairs.contains(&(left, right)) { return None; }
                    let contrast = other.signal.tone * s.tone < 0;
                    let affinity = other.signal.mask & self.task != 0;
                    Some(((contrast, affinity, std::cmp::Reverse(j)), (j, left, right)))
                }).max_by_key(|x| x.0);
                if let Some((_, (j, left, right))) = partner {
                    note.push_str(&format!(
                        "\nImagined combination for this task: {} as in [{}], then use that change to {} as in [{}].",
                        operation(left), j+1, operation(right), i+1
                    ));
                    pairs.insert((left, right));
                    used.insert(j);
                    used.insert(i);
                    flags[i].combination = true;
                }
            }
            prior.push(i);
        });
        let mut result = FocusedContext {
            context,
            readings: 0,
            abstractions: 0,
            combinations: 0,
            supported: 0,
            identity_cues: 0,
            counterpoints: 0,
            matched_facets: 0,
            requested_facets: self.task.count_ones(),
            direct_hits: 0,
        };
        let mut facets_seen = 0;
        let mut direct = BTreeSet::new();
        for &i in &result.context.selected {
            let f = &flags[i];
            let lens = &self.lenses[i];
            let e = &self.pool.episodes[i];
            result.readings += usize::from(f.reading);
            result.abstractions += usize::from(f.abstraction);
            result.combinations += usize::from(f.combination);
            result.identity_cues += usize::from(f.identity);
            result.supported += usize::from(lens.signal.support > 0.0);
            facets_seen |= lens.signal.mask & self.task;
            if let Some(p) = e.parent {
                if lens.signal.tone * self.lenses[p].signal.tone < 0
                    || self.pool.audit.routes[i].reason == "belief_counterexample"
                {
                    result.counterpoints += 1;
                }
            } else {
                for w in &e.terms {
                    if self.pool.query.contains(w) {
                        direct.insert(w.as_str());
                    }
                }
            }
        }
        result.direct_hits = direct.len();
        result.matched_facets = facets_seen.count_ones();
        result
    }
}
#[cfg(test)]
mod tests {
    use super::super::Episode;
    use super::*;
    use crate::core::model::{Bearer, LossKind, StakeKind};
    use crate::{
        Channel, CreativeMode, CreativeRoute, EntityProfile, SelectiveMemory, TraceStatus,
    };

    fn sample() -> (SelectiveMemory, Vec<String>) {
        let mut book = SelectiveMemory::new(EntityProfile::new("context"));
        let mut ids = Vec::new();
        for line in [
            "copper lantern",
            "orchard winter",
            "purple ferry",
            "velvet mountain",
            "marble ocean",
            "forbidden garden",
        ] {
            let id = book.live_log(line).trace_id.unwrap();
            let t = book.store.traces.get_mut(&id).unwrap();
            t.channel = Channel::Selfhood;
            t.stake_kind = StakeKind::Promise;
            t.bearer = Bearer::Other;
            t.loss_kind = LossKind::Time;
            t.permanence = 1.0;
            ids.push(id);
        }
        (book, ids)
    }

    fn full() -> CreativeTransform {
        CreativeTransform {
            reconstruct: true,
            abstract_relations: true,
            recombine: true,
        }
    }

    #[test]
    fn task_changes_selection_before_the_cap_without_crossing_the_gate() {
        let (mut book, ids) = sample();
        for (i, id) in ids.iter().enumerate() {
            let t = book.store.traces.get_mut(id).unwrap();
            t.stake_kind = if i == 0 {
                StakeKind::Promise
            } else {
                StakeKind::Limit
            };
            t.loss_kind = LossKind::None;
            t.absence = None;
            t.self_relevance = 1.0;
        }
        let store = &book.store;
        let mut ranked: Vec<_> = ids
            .iter()
            .map(|id| ScoredTrace {
                trace_id: id.clone(),
                score: 0.6,
                status: store.traces[id].status,
                base_score: 0.6,
                anchor: 1.0,
            })
            .collect();
        let rank = CreativeFocus {
            selection: true,
            propagation: true,
            ..Default::default()
        };
        let duty = Frame::new("promise", rank, true);
        let limit = Frame::new("scarce", rank, true);
        assert_eq!(duty.select(&ranked, store, 1), vec![ids[0].clone()]);
        assert_eq!(limit.select(&ranked[..2], store, 1), vec![ids[1].clone()]);
        let a = &store.traces[&ids[0]];
        let b = &store.traces[&ids[1]];
        assert!(limit.link_gain(store, a, b, "direct") > duty.link_gain(store, a, b, "direct"));
        let identity = CreativeFocus {
            identity: true,
            ..rank
        };
        assert_eq!(
            Frame::new("", identity, false).signal(store, a).identity,
            0.0
        );
        assert!(Frame::new("", identity, true).signal(store, a).identity > 0.0);
        ranked[0].score = 0.079;
        ranked[1].status = TraceStatus::Latent;
        assert!(duty.select(&ranked[..2], store, 2).is_empty());
    }

    #[test]
    fn identity_uses_live_support_and_abstraction_needs_a_relation() {
        let (mut book, ids) = sample();
        let key = "focus-test".to_string();
        book.store.axioms.insert(
            key.clone(),
            crate::IdentityAxiom {
                id: key.clone(),
                statement: "private statement".into(),
                support_trace_ids: vec![ids[0].clone()],
                valence: 0.1,
                strength: 0.5,
                created_at: 1,
                superseded_by: None,
                schema: None,
                layer: AxiomLayer::Belief,
                stake_kind: StakeKind::Promise,
                bearer: Bearer::Other,
                loss_kind: LossKind::Time,
                stake_mark: String::new(),
            },
        );
        let policy = CreativeFocus {
            identity: true,
            ..Default::default()
        };
        let signal = |store: &MemoryStore| {
            Frame::new("", policy, true).signal(store, &store.traces[&ids[0]])
        };
        assert_eq!(signal(&book.store).support, 0.5);
        assert_eq!(
            signal(&book.store).lens,
            Some(("belief", "promise", "time"))
        );
        book.store.axioms.get_mut(&key).unwrap().superseded_by = Some("other".into());
        assert_eq!(signal(&book.store).support, 0.0);
        let a = &book.store.traces[&ids[0]];
        let mut b = a.clone();
        assert!(transfer(a, &b, Signal::default(), Signal::default()).is_none());
        b.loss_kind = LossKind::Access;
        assert!(transfer(a, &b, Signal::default(), Signal::default()).is_some());
        b.channel = Channel::Log;
        assert_eq!(
            Frame::new("promise", policy, true)
                .signal(&book.store, &b)
                .mask,
            0
        );
    }

    #[test]
    fn off_matches_recursive_rich_and_on_is_read_only() {
        let (mut book, ids) = sample();
        book.store.traces.get_mut(&ids[4]).unwrap().status = TraceStatus::Latent;
        assert!(book.suppress(&ids[5]));
        let base = book.creative_pool("lantern", 10, CreativeMode::Recursive);
        let rich = CreativePolicy {
            enrich: true,
            ..Default::default()
        };
        let expected = base.render(rich, 16000, str::len);
        let off = book.focused_creative_pool("lantern", 10, CreativeFocus::default());
        let actual = off.render(CreativeTransform::default(), 16000, str::len);
        assert!(!expected.text.is_empty());
        assert_eq!(actual.context.text, expected.text);
        let on = book.focused_creative_pool(
            "lantern promise",
            10,
            CreativeFocus {
                selection: true,
                propagation: true,
                identity: true,
                divergence: true,
            },
        );
        assert!(on
            .audit()
            .routes
            .iter()
            .all(|r| !ids[4..].contains(&r.trace_id)));
        assert!(on.render(full(), 0, str::len).context.text.is_empty());
        let result = on.render(full(), 16000, str::len);
        assert_eq!(
            result.context.text,
            on.render(full(), 16000, str::len).context.text
        );
        assert!(book.store.traces[&ids[0]].last_recalled_at.is_none());
    }

    #[test]
    fn combinations_need_independent_sources_and_survive_only_inside_budget() {
        let mut pool = CreativePool {
            episodes: Vec::new(),
            audit: CreativeAudit::default(),
            query: BTreeSet::new(),
            hits: 0,
        };
        let mut lenses = Vec::new();
        for (i, mask) in [LIMIT, CHANGE, CHANGE].into_iter().enumerate() {
            let linked = i == 2;
            pool.audit.routes.push(CreativeRoute {
                trace_id: i.to_string(),
                via: linked.then(|| "1".to_owned()),
                reason: if linked { "stake_reversal" } else { "direct" },
            });
            pool.episodes.push(Episode {
                parent: linked.then_some(1),
                depth: usize::from(linked),
                terms: vec![],
                plain: format!("episode {i}"),
                detail: String::new(),
                analogy: String::new(),
            });
            lenses.push(Lens {
                root: i.min(1),
                signal: Signal {
                    mask,
                    ..Default::default()
                },
                observation: i.to_string(),
                usable: true,
                pattern: linked.then_some("test the change"),
            });
        }
        let mut p = FocusedPool {
            functional_pair: None,
            pool,
            lenses,
            task: CHANGE,
        };
        let result = p.render(full(), 16000, str::len);
        assert_eq!(
            (result.combinations, result.abstractions, result.readings),
            (1, 1, 2)
        );
        assert!(result
            .context
            .text
            .contains("Transfer hypothesis from [2] and [3]"));
        let first = p.render(full(), "[1] episode 0".len(), str::len);
        assert_eq!(first.context.text, "[1] episode 0");
        assert_eq!(
            (first.combinations, first.abstractions, first.readings),
            (0, 0, 0)
        );
        p.lenses[1].observation = "0".into();
        assert_eq!(p.render(full(), 16000, str::len).combinations, 0);
        p.lenses[1].observation = "1".into();
        p.lenses[1].root = 0;
        p.lenses[2].root = 0;
        assert_eq!(p.render(full(), 16000, str::len).combinations, 0);
    }
}
