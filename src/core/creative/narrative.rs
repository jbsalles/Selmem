//! Read-only estimates over retained observations. Sentence order suggests a
//! possible relation. Neither a conjunction nor a repeated pair proves cause.
use super::{eligible, search::same, MemoryProfile};
use crate::encode::scoring::{event_content, token_set, token_similarity};
use crate::recall::intent::evidence;
use crate::{Channel, ContextFacet, EntityProfile, MemoryStore, MemoryTrace, SelfEvidence};
use std::collections::{BTreeMap, BTreeSet};
mod equivalence;

/// Optional Adaptive mode. Syntax and Rotated are experimental controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NarrativeSearch {
    #[default]
    Off,
    Syntax,
    Learned,
    SharedOnly,
    Rotated,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Form {
    Sequence,
    Contrast,
    Dependency,
}

struct Frame {
    form: Form,
    input: Vec<String>,
    result: Vec<String>,
    words: Vec<String>,
}
fn terms(text: &str) -> Vec<String> {
    token_set(text)
        .into_iter()
        .filter(|w| {
            w.len() >= 4
                && w.len() <= 40
                && w.chars().all(char::is_alphabetic)
                && !matches!(
                    w.as_str(),
                    "that"
                        | "they"
                        | "this"
                        | "with"
                        | "from"
                        | "there"
                        | "what"
                        | "were"
                        | "have"
                        | "been"
                        | "into"
                        | "their"
                        | "then"
                        | "when"
                        | "after"
                        | "before"
                        | "while"
                        | "which"
                        | "where"
                        | "because"
                        | "would"
                        | "could"
                        | "about"
                        | "some"
                        | "very"
                        | "just"
                        | "only"
                        | "other"
                )
        })
        .take(8)
        .collect()
}
fn parse(text: &str) -> Option<Frame> {
    let line = event_content(text)
        .split(['.', '!', '?', '\n'])
        .next()?
        .trim();
    if line.len() > 640 {
        return None;
    }
    let line = line
        .split_once(": ")
        .map_or(line, |(_, body)| body)
        .to_lowercase();
    // Skip common negations and modal markers. Do not
    // use a negative observation as a positive demonstration of a transition.
    if line.contains("n't")
        || line.split(|c: char| !c.is_alphabetic()).any(|w| {
            matches!(
                w,
                "no" | "not"
                    | "never"
                    | "neither"
                    | "without"
                    | "cannot"
                    | "might"
                    | "could"
                    | "would"
                    | "should"
                    | "if"
            )
        })
    {
        return None;
    }
    use Form::*;
    let (a, b, form) = if let Some(clause) = ["when ", "after ", "because "]
        .into_iter()
        .find_map(|s| line.strip_prefix(s))
    {
        let (a, b) = clause.split_once(',')?;
        (a, b, Dependency)
    } else {
        // Syntactic markers only. No material, mechanism or task vocabulary.
        [
            (" because ", Dependency, true),
            (" after ", Dependency, true),
            (" when ", Dependency, true),
            (" until ", Sequence, false),
            (" before ", Sequence, false),
            (" while ", Sequence, false),
            (" so ", Dependency, false),
            (" but ", Contrast, false),
            (" then ", Sequence, false),
            (" and ", Sequence, false),
            (" that ", Sequence, false),
            (" which ", Sequence, false),
        ]
        .into_iter()
        .find_map(|(mark, kind, reverse)| {
            let (a, b) = line.split_once(mark)?;
            Some(if reverse { (b, a, kind) } else { (a, b, kind) })
        })?
    };
    let input = terms(a);
    let result = terms(b);
    if input.len() < 2 || result.len() < 2 || token_similarity(&input, &result) >= 0.5 {
        return None;
    }
    let mut words = input.clone();
    words.extend(result.iter().cloned());
    words.sort();
    words.dedup();
    Some(Frame {
        form,
        input,
        result,
        words,
    })
}

#[derive(Default)]
struct Counts<'a> {
    total: usize,
    inputs: BTreeMap<&'a str, usize>,
    results: BTreeMap<&'a str, usize>,
    joint: BTreeMap<&'a str, BTreeMap<&'a str, usize>>,
    contexts: BTreeMap<(&'a str, &'a str), BTreeSet<&'a [String]>>,
}
impl<'a> Counts<'a> {
    fn observe(&mut self, left: &'a Frame, right: &'a Frame) {
        self.total += 1;
        for y in &right.result {
            *self.results.entry(y).or_default() += 1;
        }
        for x in &left.input {
            *self.inputs.entry(x).or_default() += 1;
            let row = self.joint.entry(x).or_default();
            for y in &right.result {
                *row.entry(y).or_default() += 1;
                self.contexts.entry((x, y)).or_default().insert(&left.input);
            }
        }
    }

    // Remove this input's training row, including its rotated tail in the
    // negative control. A single observed event cannot validate itself.
    fn estimate(&self, frame: &Frame, held: &Frame) -> (f32, BTreeMap<String, f32>) {
        let mut strength = 0f32;
        let mut predictions = BTreeMap::new();
        if self.total < 3 {
            return (strength, predictions);
        }
        for x in &frame.input {
            let nx = self.inputs[x.as_str()] - 1;
            if nx == 0 {
                continue;
            }
            for (&y, &count) in &self.joint[x.as_str()] {
                let excluded = usize::from(held.result.iter().any(|w| w == y));
                let joint = count - excluded;
                if joint == 0 || x == y {
                    continue;
                }
                let ny = self.results[y] - excluded;
                let prior = ny as f32 / (self.total - 1) as f32;
                let lift = (joint as f32 - prior * nx as f32) / (nx as f32 + 2.);
                if lift <= 0. {
                    continue;
                }
                // Discount ubiquitous continuations. An invariant tail
                // supplies no generalization across different inputs.
                if frame.result.iter().any(|s| s == y) {
                    strength = strength.max(lift * (1. - prior));
                } else if joint >= 2
                    && lift > 0.15
                    && prior < 0.5
                    && self.contexts[&(x.as_str(), y)].len() >= 2
                {
                    // Several input words can predict the same outcome. Count
                    // the strongest route once, even in a verbose observation.
                    let edge = predictions.entry(y.to_owned()).or_insert(0f32);
                    *edge = edge.max(lift * (1. - prior));
                }
            }
        }
        (strength, predictions)
    }
}

struct Entry {
    group: usize,
    frame: Frame,
    strength: f32,
    predictions: BTreeMap<String, f32>,
}
const MAX_FANOUT: usize = 64;
type OutcomeIndex = BTreeMap<String, Vec<(String, f32)>>;

#[derive(Default)]
pub(crate) struct Model {
    entries: BTreeMap<String, Entry>,
    // Per-context reverse edges, built only for the propagation readout.
    outcomes: BTreeMap<usize, OutcomeIndex>,
    indirect: equivalence::Edges,
    shared_only: bool,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Link {
    pub weight: f32,
    pub shared: bool,
    equivalent: bool,
}
impl Link {
    pub fn nominates(self) -> bool {
        self.shared || self.equivalent
    }
    pub fn prompt(self) -> String {
        let question = if self.equivalent {
            "Could different outcomes play the same role here, given what followed them elsewhere?"
        } else if self.shared {
            "Could the two processes lead to a similar result in this setting?"
        } else {
            "Compare what preceded and followed each change. Could one process supply a condition for the other?"
        };
        format!("[1] possible transition + [2] possible transition. {question}")
    }
}
impl Model {
    pub fn build(store: &MemoryStore, p: &EntityProfile) -> Option<Self> {
        let mode = store.creative.search_options.narrative;
        if mode == NarrativeSearch::Off || store.creative.profile != MemoryProfile::Adaptive {
            return None;
        }
        let mut traces: Vec<_> = store
            .traces
            .values()
            .filter(|t| {
                t.channel == Channel::Selfhood
                    && t.personal.evidence == SelfEvidence::Observation
                    && t.personal.action_effect.is_none()
                    && eligible(store, p, t)
                    && evidence(t).is_some()
            })
            .collect();
        if traces.len() > 2048 {
            traces.select_nth_unstable_by(2048, |a, b| {
                b.created_at
                    .cmp(&a.created_at)
                    .then_with(|| a.id.cmp(&b.id))
            });
            traces.truncate(2048);
        }
        traces.sort_unstable_by_key(|t| (std::cmp::Reverse(t.created_at), &t.id));
        let mut groups = BTreeMap::<(&str, &[ContextFacet]), Vec<(&str, Frame)>>::new();
        let mut seen = BTreeSet::new();
        let mut archives = BTreeSet::new();
        for t in traces {
            let Some(frame) = evidence(t).and_then(parse) else {
                continue;
            };
            let id = t.observation_id.as_deref().unwrap_or(&t.id);
            if seen.contains(id) || t.archive_id.as_ref().is_some_and(|a| archives.contains(a)) {
                continue;
            }
            seen.insert(id);
            if let Some(a) = &t.archive_id {
                archives.insert(a);
            }
            groups
                .entry((&t.personal.context, &t.personal.scope_facets))
                .or_default()
                .push((&t.id, frame));
        }
        let mut model = Self {
            shared_only: mode == NarrativeSearch::SharedOnly,
            ..Default::default()
        };
        for (group, rows) in groups.into_values().enumerate() {
            let n = rows.len();
            let shift = if mode == NarrativeSearch::Rotated {
                1
            } else {
                0
            };
            let mut stats = Counts::default();
            for (i, (_, frame)) in rows.iter().enumerate() {
                stats.observe(frame, &rows[(i + shift) % n].1);
            }
            let estimates: Vec<_> = rows
                .iter()
                .enumerate()
                .map(|(i, (_, frame))| {
                    if mode == NarrativeSearch::Syntax {
                        (0.5, BTreeMap::new())
                    } else {
                        stats.estimate(frame, &rows[(i + shift) % n].1)
                    }
                })
                .collect();
            for ((id, frame), (strength, predictions)) in rows.into_iter().zip(estimates) {
                let search = &store.creative.search_options;
                if search.expand && search.propagate {
                    for (word, weight) in &predictions {
                        if frame.words.contains(word) {
                            continue;
                        }
                        let postings = model
                            .outcomes
                            .entry(group)
                            .or_default()
                            .entry(word.clone())
                            .or_default();
                        // Keep one overflow sentinel. Never take an arbitrary
                        // subset of a ubiquitous outcome based on trace order.
                        if postings.len() <= MAX_FANOUT {
                            postings.push((id.to_owned(), *weight));
                        }
                    }
                }
                model.entries.insert(
                    id.to_owned(),
                    Entry {
                        group,
                        frame,
                        strength,
                        predictions,
                    },
                );
            }
        }
        let search = &store.creative.search_options;
        if search.equivalence
            && search.expand
            && search.propagate
            && mode == NarrativeSearch::Learned
        {
            model.indirect = equivalence::infer(&model);
        }
        Some(model)
    }
    pub fn predicts(&self, t: &MemoryTrace) -> bool {
        self.entries
            .get(&t.id)
            .is_some_and(|e| !e.predictions.is_empty())
    }
    /// One outward wave: seed -> absent outcome -> other observations.
    /// Never feed the newly reached observations back into the wave.
    pub fn spread(&self, seed: &MemoryTrace) -> BTreeMap<&str, f32> {
        let mut reached = BTreeMap::new();
        let Some(entry) = self.entries.get(&seed.id) else {
            return reached;
        };
        let Some(index) = self.outcomes.get(&entry.group) else {
            return reached;
        };
        for (word, incoming) in &entry.predictions {
            if entry.frame.words.contains(word) {
                continue;
            }
            let Some(edges) = index.get(word) else {
                continue;
            };
            if !(2..=MAX_FANOUT).contains(&edges.len()) {
                continue;
            }
            let signal = incoming / ((edges.len() - 1) as f32).sqrt();
            for (id, outgoing) in edges {
                if id != &seed.id {
                    let activation = reached.entry(id.as_str()).or_insert(0f32);
                    *activation = activation.max(signal * outgoing);
                }
            }
        }
        if let Some(paths) = self.indirect.get(&seed.id) {
            for (id, signal) in paths {
                let activation = reached.entry(id.as_str()).or_insert(0f32);
                *activation = activation.max(*signal);
            }
        }
        reached
    }
    pub fn link(&self, a: &MemoryTrace, b: &MemoryTrace) -> Option<Link> {
        if same(a, b)
            || a.personal.context != b.personal.context
            || a.personal.scope_facets != b.personal.scope_facets
        {
            return None;
        }
        let x = self.entries.get(&a.id)?;
        let y = self.entries.get(&b.id)?;
        if token_similarity(&x.frame.words, &y.frame.words) >= 0.25 {
            return None;
        }
        // An inferred common continuation must lie outside BOTH descriptions.
        let shared = x.predictions.keys().any(|word| {
            y.predictions.contains_key(word)
                && !x.frame.words.contains(word)
                && !y.frame.words.contains(word)
                && token_similarity(&x.frame.input, &y.frame.input) == 0.
        });
        if shared {
            return Some(Link {
                weight: 1.,
                shared: true,
                equivalent: false,
            });
        }
        if self
            .indirect
            .get(&a.id)
            .is_some_and(|edges| edges.contains_key(&b.id))
        {
            return Some(Link {
                weight: 0.75,
                shared: false,
                equivalent: true,
            });
        }
        if self.shared_only || x.frame.form != y.frame.form || x.strength <= 0. || y.strength <= 0.
        {
            return None;
        }
        Some(Link {
            weight: (x.strength * y.strength).sqrt(),
            shared: false,
            equivalent: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EncodeInput, SelectiveMemory};

    #[test]
    fn clause_order_is_not_word_overlap() {
        let a = parse("When sunlight reached the lens, colored bands appeared.").unwrap();
        let b = parse("Colored bands appeared when sunlight reached the lens.").unwrap();
        let c = parse("Sunlight reached the lens when colored bands appeared.").unwrap();
        assert_eq!(a.input, b.input);
        assert_eq!(a.result, b.result);
        assert_eq!(a.result, c.input);
        assert_eq!(a.words, c.words);
        assert!(parse("When sunlight reached the lens, colored bands never appeared.").is_none());
        assert!(parse("Colored bands appeared. The lens moved and particles shifted.").is_none());
    }
    fn studio() -> SelectiveMemory {
        let mut p = EntityProfile::new("Studio");
        p.encode_threshold = 0.;
        let mut m = SelectiveMemory::new(p).detach_clock();
        m.clock.origin_real = 4_000_000_000;
        m
    }
    fn add(m: &mut SelectiveMemory, text: &str) -> String {
        let mut input = EncodeInput::observed(text, text);
        input.source = "diary";
        input.self_relevance = 0.95;
        input.permanence = 0.95;
        m.live_with(input).trace_id.unwrap()
    }
    #[test]
    fn a_single_pair_cannot_validate_itself() {
        let mut m = studio();
        let a = add(&mut m, "When shutters turned, white spots danced.");
        let b = add(&mut m, "When cables vibrated, metal bells rang.");
        add(&mut m, "When columns shifted, ceiling tiles cracked.");
        let evaluate = |m: &SelectiveMemory| {
            Model::build(&m.store, &m.profile)
                .and_then(|model| model.link(&m.store.traces[&a], &m.store.traces[&b]))
        };
        assert!(evaluate(&m).is_none());
        m.set_narrative_search(NarrativeSearch::Syntax).unwrap();
        assert!(evaluate(&m).is_some());
        m.set_narrative_search(NarrativeSearch::Learned).unwrap();
        assert!(evaluate(&m).is_none());
    }
    #[test]
    fn distinct_outcomes_need_two_independent_downstream_matches() {
        let mut m = studio();
        let a = add(&mut m, "When curtains moved, colored shadows danced.");
        let b = add(&mut m, "When cymbals turned, pigeons scattered.");
        for note in [
            "When curtains parted, lanterns flashed.",
            "When curtains swayed, lanterns flashed.",
            "When cymbals sounded, fabric tightened.",
            "When cymbals rang, fabric tightened.",
            "The wind changed and leaves rustled.",
            "The conductor paused and players rested.",
            "The ice melted and rivers flooded.",
            "When lanterns flashed indoors, windows opened.",
            "When fabric tightened outside, windows opened.",
            "When fabric tightened elsewhere, windows opened.",
            "When lanterns flashed nearby, radios crackled.",
        ] {
            add(&mut m, note);
        }
        let connected = |m: &SelectiveMemory| {
            let model = Model::build(&m.store, &m.profile).unwrap();
            let left = &m.store.traces[&a];
            let right = &m.store.traces[&b];
            let indirect = model.link(left, right).is_some_and(|l| l.equivalent);
            assert_eq!(indirect, model.spread(left).contains_key(b.as_str()));
            assert_eq!(indirect, model.spread(right).contains_key(a.as_str()));
            indirect
        };
        m.set_associative_search(true, true).unwrap();
        m.set_narrative_search(NarrativeSearch::Learned).unwrap();
        m.set_associative_propagation(true).unwrap();
        m.set_functional_equivalence(true).unwrap();
        assert!(!connected(&m));
        let support = add(&mut m, "When fabric tightened downtown, radios crackled.");
        assert!(connected(&m));
        m.set_functional_equivalence(false).unwrap();
        assert!(!connected(&m));
        m.set_functional_equivalence(true).unwrap();
        m.set_narrative_search(NarrativeSearch::SharedOnly).unwrap();
        assert!(!connected(&m));
        m.set_narrative_search(NarrativeSearch::Learned).unwrap();
        m.set_associative_propagation(false).unwrap();
        assert!(!connected(&m));
        m.set_associative_propagation(true).unwrap();
        assert!(connected(&m));
        assert!(m.suppress(&support));
        assert!(!connected(&m));
    }

    #[test]
    fn spread_requires_an_independent_path_and_skips_hubs() {
        let mut m = studio();
        let a = add(&mut m, "When silk curtains opened, white spots danced.");
        let b = add(&mut m, "When copper cymbals resonated, birds scattered.");
        for text in [
            "The wind changed and leaves rustled.",
            "The clouds thickened and streets darkened.",
            "The conductor paused and players rested.",
            "The train stopped and passengers departed.",
            "The handle broke and water spilled.",
            "The ice melted and rivers flooded.",
            "When curtains parted, lanterns flashed brightly.",
            "When curtains swayed, mirrors flashed briefly.",
            "When cymbals clashed, lights flashed outside.",
        ] {
            add(&mut m, text);
        }
        m.set_associative_search(true, true).unwrap();
        m.set_narrative_search(NarrativeSearch::Learned).unwrap();
        m.set_associative_propagation(true).unwrap();
        let model = |m: &SelectiveMemory| Model::build(&m.store, &m.profile).unwrap();
        assert!(!model(&m)
            .spread(&m.store.traces[&a])
            .contains_key(b.as_str()));
        let support = add(&mut m, "When cymbals rang, screens flashed again.");
        let mut graph = model(&m);
        let reached = graph.spread(&m.store.traces[&a]);
        assert!(reached[b.as_str()] > 0.);
        assert!(!reached.contains_key(a.as_str()));
        let group = graph.entries[&a].group;
        graph
            .outcomes
            .get_mut(&group)
            .unwrap()
            .get_mut("flashed")
            .unwrap()
            .resize(MAX_FANOUT + 1, (String::new(), 1.));
        assert!(graph.spread(&m.store.traces[&a]).is_empty());
        assert!(m.suppress(&support));
        assert!(!model(&m)
            .spread(&m.store.traces[&a])
            .contains_key(b.as_str()));
    }

    #[test]
    fn history_supplies_a_shared_continuation_absent_from_both_sources() {
        let mut m = studio();
        let a = add(&mut m, "When shutters opened, white spots danced.");
        let b = add(&mut m, "The copper bells resonated and birds scattered.");
        let score = |m: &SelectiveMemory| {
            let model = Model::build(&m.store, &m.profile).unwrap();
            let x = &model.entries[&a].frame;
            let y = &model.entries[&b].frame;
            assert_eq!(token_similarity(&x.words, &y.words), 0.);
            model
                .link(&m.store.traces[&a], &m.store.traces[&b])
                .is_some_and(|r| r.shared)
        };
        m.set_narrative_search(NarrativeSearch::Learned).unwrap();
        for s in [
            "The sails turned and ropes snapped.",
            "The clouds thickened and streets darkened.",
            "The conductor paused and players rested.",
            "The train stopped and passengers departed.",
            "The handle broke and water spilled.",
            "The ice melted and rivers flooded.",
        ] {
            add(&mut m, s);
        }
        assert!(!score(&m));
        add(&mut m, "When shutters moved, visitors looked around.");
        add(&mut m, "When shutters closed, visitors turned back.");
        add(&mut m, "When bells sounded, visitors paused briefly.");
        assert!(!score(&m));
        let support = add(&mut m, "When bells chimed, visitors gathered outside.");
        assert!(score(&m));
        m.set_narrative_search(NarrativeSearch::Syntax).unwrap();
        assert!(!score(&m));
        m.set_narrative_search(NarrativeSearch::Learned).unwrap();
        assert!(m.suppress(&support));
        assert!(!score(&m));
        m.set_memory_profile(MemoryProfile::Minimal).unwrap();
        assert!(Model::build(&m.store, &m.profile).is_none());
    }
}
