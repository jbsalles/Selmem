//! Context-local comparison of outcomes by their observed successors.
//! No thesaurus, labelled pairs, transitive closure or synthetic evidence.
use super::{BTreeMap, BTreeSet, Form, Frame, Model, OutcomeIndex, MAX_FANOUT};

pub(super) type Edges = BTreeMap<String, BTreeMap<String, f32>>;
type Terms<'a> = &'a [String];
type Signature<'a> = BTreeMap<Terms<'a>, Terms<'a>>;
type Support<'a> = BTreeMap<&'a str, BTreeSet<Terms<'a>>>;

fn disjoint(a: Terms<'_>, b: Terms<'_>) -> bool {
    a.iter().all(|w| b.binary_search(w).is_err())
}

// Require two different contexts on EACH side and two disjoint successor
// descriptions. Multiple words from the same observation count only once.
fn agreement(a: &Signature<'_>, b: &Signature<'_>) -> Option<f32> {
    let common: Vec<_> = a.keys().filter(|w| b.contains_key(*w)).copied().collect();
    let union = a.len() + b.len() - common.len();
    if common.len() < 2 || common.len() * 3 < union * 2 {
        return None;
    }
    for (i, x) in common.iter().enumerate() {
        for y in &common[..i] {
            if a[x] != a[y] && b[x] != b[y] && disjoint(x, y) {
                return Some(common.len() as f32 / union as f32);
            }
        }
    }
    None
}

// Require every retained term of the outcome, absent from the source,
// to be predicted by that source. A single shared noun cannot qualify.
fn predictors<'a>(
    model: &'a Model,
    index: &'a OutcomeIndex,
    effect: Terms<'_>,
    support: &Support<'_>,
) -> Vec<(&'a str, f32)> {
    let Some(rows) = effect
        .iter()
        .filter_map(|word| index.get(word))
        .min_by_key(|r| r.len())
    else {
        return vec![];
    };
    if rows.len() > MAX_FANOUT {
        return vec![];
    }
    rows.iter()
        .filter_map(|(id, _)| {
            let e = &model.entries[id];
            // Require one cue with two distinct observations of the whole
            // bundle. Independent predictions of unrelated words must not
            // manufacture a result that this cue has never produced.
            if !disjoint(&e.frame.words, effect)
                || !e
                    .frame
                    .input
                    .iter()
                    .any(|w| support.get(w.as_str()).is_some_and(|s| s.len() >= 2))
            {
                return None;
            }
            let weight = effect
                .iter()
                .try_fold(1f32, |v, w| Some(v.min(*e.predictions.get(w)?)))?;
            Some((id.as_str(), weight))
        })
        .collect()
}

pub(super) fn infer(model: &Model) -> Edges {
    let mut groups = BTreeMap::<usize, Vec<&Frame>>::new();
    for e in model.entries.values() {
        if e.frame.form == Form::Dependency && model.outcomes.contains_key(&e.group) {
            groups.entry(e.group).or_default().push(&e.frame);
        }
    }
    let mut edges = Edges::new();
    for (group, frames) in groups {
        let index = &model.outcomes[&group];
        // Join observations in the direction input -> effect -> successor.
        // Match a complete observed effect in a new input, within this scope.
        let mut effects = BTreeMap::<&str, BTreeSet<Terms<'_>>>::new();
        let mut support = BTreeMap::<Terms<'_>, Support<'_>>::new();
        for f in &frames {
            if f.result.iter().all(|w| index.contains_key(w)) {
                effects.entry(&f.result[0]).or_default().insert(&f.result);
                let cues = support.entry(&f.result).or_default();
                for w in &f.input {
                    cues.entry(w).or_default().insert(&f.input);
                }
            }
        }
        let mut signatures = BTreeMap::<Terms<'_>, Signature<'_>>::new();
        for row in frames {
            let mut matching = row
                .input
                .iter()
                .filter_map(|w| effects.get(w.as_str()))
                .filter(|bucket| bucket.len() <= MAX_FANOUT)
                .flatten()
                .copied()
                .filter(|e| e.iter().all(|w| row.input.binary_search(w).is_ok()));
            let Some(effect) = matching.next() else {
                continue;
            };
            if matching.next().is_some() || !disjoint(effect, &row.result) {
                continue;
            }
            // One representative per downstream event type, independent of
            // trace IDs, repetition count and insertion order.
            let input = signatures
                .entry(effect)
                .or_default()
                .entry(&row.result)
                .or_insert(&row.input);
            *input = (*input).min(&row.input);
        }
        signatures.retain(|_, s| (2..=MAX_FANOUT).contains(&s.len()));
        // Invert the second step as well. A common generic successor cannot
        // force an all-pairs scan across unrelated observations.
        let mut by_result = BTreeMap::<Terms<'_>, Vec<Terms<'_>>>::new();
        for (&effect, sig) in &signatures {
            for &tail in sig.keys() {
                by_result.entry(tail).or_default().push(effect);
            }
        }
        let mut pairs = BTreeSet::new();
        for bucket in by_result.values().filter(|b| b.len() <= MAX_FANOUT) {
            for (i, &left) in bucket.iter().enumerate() {
                for &right in &bucket[..i] {
                    pairs.insert((left, right));
                }
            }
        }
        for (x, y) in pairs {
            if !disjoint(x, y) {
                continue;
            }
            let Some(similarity) = agreement(&signatures[x], &signatures[y]) else {
                continue;
            };
            let left = predictors(model, index, x, &support[x]);
            let right = predictors(model, index, y, &support[y]);
            let degree = left.len() + right.len();
            if left.is_empty() || right.is_empty() || degree > MAX_FANOUT {
                continue;
            }
            let gain = 0.75 * similarity / ((degree - 1) as f32).sqrt();
            for &(a, u) in &left {
                let p = &model.entries[a];
                if !disjoint(&p.frame.words, y) {
                    continue;
                }
                for &(b, v) in &right {
                    let q = &model.entries[b];
                    // Neither endpoint may be one of the demonstrations.
                    if a == b
                        || !disjoint(&q.frame.words, x)
                        || !disjoint(&p.frame.input, &q.frame.input)
                    {
                        continue;
                    }
                    for (from, to) in [(a, b), (b, a)] {
                        let map = edges.entry(from.into()).or_default();
                        if map.len() <= MAX_FANOUT {
                            let score = map.entry(to.into()).or_default();
                            *score = score.max(gain * u * v);
                        }
                    }
                }
            }
        }
    }
    // Drop both directions for overflow nodes, independent of insertion order.
    let hubs: BTreeSet<_> = edges
        .iter()
        .filter(|(_, paths)| paths.len() > MAX_FANOUT)
        .map(|(id, _)| id.clone())
        .collect();
    edges.retain(|id, targets| {
        targets.retain(|other, _| !hubs.contains(other));
        !hubs.contains(id) && !targets.is_empty()
    });
    edges
}
