//! Opt-in, read-only creative projection. A pool is private, ephemeral data.
//! Only the rendered text should go to a model. Routes are for local auditing.
use super::{adaptive, transfer_terms, CreativeAudit};
use crate::encode::scoring::{token_set, token_similarity};
use crate::{MemoryStore, MemoryTrace, RecalledMemory};
use std::collections::{BTreeMap, BTreeSet};

pub mod balanced;
pub mod focus;

/// All switches off gives the expanded narratives alone.
#[derive(Clone, Copy, Debug, Default)]
pub struct CreativePolicy {
    pub enrich: bool,
    pub conditional: bool,
    pub abstract_links: bool,
    pub inhibit: bool,
}

impl CreativePolicy {
    pub fn full() -> Self {
        Self {
            enrich: true,
            conditional: true,
            abstract_links: true,
            inhibit: true,
        }
    }
}

struct Episode {
    parent: Option<usize>,
    depth: usize,
    terms: Vec<String>,
    plain: String,
    detail: String,
    analogy: String,
}

pub struct CreativePool {
    audit: CreativeAudit,
    episodes: Vec<Episode>,
    query: BTreeSet<String>,
    hits: usize,
}

/// The indices in `selected` refer to the unmodified pool audit.
#[derive(Debug, Default)]
pub struct CreativeContext {
    pub text: String,
    pub tokens: usize,
    /// Sum of standalone narrative costs, excluding replaced analogies and additions.
    pub narrative_tokens: usize,
    pub selected: Vec<usize>,
    pub hops: [usize; 4],
    pub abstracted: usize,
    pub inhibited: usize,
    pub orphaned: usize,
    pub gated: bool,
    pub truncated: bool,
    pub query_terms: usize,
    pub matched_terms: usize,
}

fn relation(reason: &str) -> &'static str {
    match reason {
        "stake_and_loss" => "carry the same stake and cost into a different setting",
        "absence_pattern" => "let a repeated absence reveal the missing element",
        "stake_reversal" => "keep the stake fixed and reverse the emotional response",
        "affective_reversal" => "repeat the intensity while reversing the emotional tone",
        "belief_counterexample" => "put a conviction beside its counterexample",
        "identity_support" => "express one commitment through two different choices",
        "learned_pair" | "co_recall" => "juxtapose two experiences often recalled together",
        "different_outcome" => "repeat an action with a different outcome",
        "affective_contrast" => "contrast the emotional responses to a shared detail",
        "cross_schema" => "transfer a shared detail across domains",
        "shared_belief_or_trait" => "vary the situation while preserving the underlying trait",
        _ => "use a recurring detail to connect two situations",
    }
}

fn tone(t: &MemoryTrace) -> &'static str {
    if t.valence > 0.15 {
        "positive"
    } else if t.valence < -0.15 {
        "negative"
    } else {
        "neutral"
    }
}

fn shape(t: &MemoryTrace) -> String {
    let mut features = vec![format!("{} affect", tone(t))];
    if t.stake_kind.token() != "none" {
        features.push(format!(
            "{} at stake for {}",
            t.stake_kind.token(),
            t.bearer.token()
        ));
    }
    if t.loss_kind.token() != "none" {
        features.push(format!("risk of losing {}", t.loss_kind.token()));
    }
    if let Some(absence) = t.absence {
        features.push(format!("absence of {}", absence.token()));
    }
    features.join(", ")
}

// Only closed-vocabulary features cross this boundary. In particular no names,
// raw nouns, schema labels, free-text interpretations or transport headers.
fn abstraction(parent: &MemoryTrace, child: &MemoryTrace, reason: &str) -> String {
    let order = match child.created_at.cmp(&parent.created_at) {
        std::cmp::Ordering::Less => "earlier",
        std::cmp::Ordering::Equal => "contemporary",
        std::cmp::Ordering::Greater => "later",
    };
    let days = child.created_at.abs_diff(parent.created_at) / 86400;
    let timing = if days == 0 {
        order.to_owned()
    } else {
        format!("{order} by {days} days")
    };
    let effects = crate::core::self_model::observed_effect(parent)
        .zip(crate::core::self_model::observed_effect(child));
    let pattern = match effects {
        Some((a, b)) if a.action == b.action && a.outcome != b.outcome => {
            relation("different_outcome")
        }
        Some((a, b)) if a.action != b.action && a.outcome == b.outcome => {
            "change the action while preserving the outcome"
        }
        _ => relation(reason),
    };
    format!(
        "Analogy: {pattern}. Source: {}. Timing: {timing}. Counterpart: {}.",
        shape(parent),
        shape(child)
    )
}

fn detail(t: &MemoryTrace, m: &RecalledMemory) -> String {
    if t.channel.verbatim() {
        return String::new();
    }
    let mut parts = Vec::new();
    let core = t.core.trim();
    if m.fidelity >= 0.5 && !core.is_empty() && !m.narrative.contains(core) {
        parts.push(format!("Retained core: {core}"));
    }
    if let Some(effect) = crate::core::self_model::observed_effect(t) {
        parts.push(format!(
            "Observed action: {}. Recorded outcome: {}.",
            effect.action, effect.outcome
        ));
    }
    let reading = t.interpretation.statement.trim();
    if !reading.is_empty()
        && t.interpretation.confidence >= 0.5
        && !m.narrative.contains(reading)
        && reading != core
    {
        parts.push(format!("Tentative reading: {reading}"));
    }
    parts.push(format!(
        "Perspective: {}, {}. Confidence {:.2}, fidelity {:.2}.",
        t.attribution.token(),
        shape(t),
        t.confidence,
        m.fidelity
    ));
    parts.join("\n")
}

impl Episode {
    fn note(&self, i: usize, policy: CreativePolicy, detached: bool) -> Option<String> {
        let abstracted = policy.abstract_links && self.parent.is_some();
        let mut note = if abstracted {
            self.analogy.clone()
        } else {
            self.plain.clone()
        };
        if note.trim().is_empty() {
            return None;
        }
        if policy.enrich {
            if !abstracted && !self.detail.is_empty() {
                note.push('\n');
                note.push_str(&self.detail);
            }
            if let Some(p) = self.parent {
                if !abstracted {
                    note.push('\n');
                    note.push_str(&self.analogy);
                }
                note = if detached {
                    format!("[{} indirect] {note}", i + 1)
                } else {
                    format!("[{} linked to {}] {note}", i + 1, p + 1)
                };
            } else {
                note = format!("[{}] {note}", i + 1);
            }
        }
        Some(note)
    }
}

impl CreativePool {
    pub(crate) fn build(
        store: &MemoryStore,
        query: &str,
        items: Vec<RecalledMemory>,
        audit: CreativeAudit,
    ) -> Self {
        let query: BTreeSet<_> = token_set(&transfer_terms(query)).into_iter().collect();
        let mut matched = BTreeSet::new();
        let mut positions = BTreeMap::<String, usize>::new();
        let mut episodes: Vec<Episode> = Vec::new();
        assert_eq!(items.len(), audit.routes.len());
        for (i, (m, route)) in items.into_iter().zip(&audit.routes).enumerate() {
            assert_eq!(m.trace_id, route.trace_id);
            let t = &store.traces[&m.trace_id];
            let terms = adaptive::terms(t);
            let parent = route.via.as_ref().map(|id| positions[id]);
            let (depth, analogy) = if let Some(p) = parent {
                let source = &store.traces[&audit.routes[p].trace_id];
                (episodes[p].depth + 1, abstraction(source, t, route.reason))
            } else {
                matched.extend(terms.iter().filter(|w| query.contains(*w)).cloned());
                (0, String::new())
            };
            let detail = detail(t, &m);
            positions.insert(m.trace_id, i);
            episodes.push(Episode {
                parent,
                depth,
                terms,
                plain: m.narrative,
                detail,
                analogy,
            });
        }
        Self {
            audit,
            episodes,
            query,
            hits: matched.len(),
        }
    }

    pub fn audit(&self) -> &CreativeAudit {
        &self.audit
    }

    /// Whole-note prefix, parent before child. The caller provides a tokenizer
    /// for the final string, including separators. No padding or fallback.
    pub fn render(
        &self,
        policy: CreativePolicy,
        budget: usize,
        count: impl Fn(&str) -> usize,
    ) -> CreativeContext {
        self.render_with(policy, budget, count, |_, _| {})
    }

    fn render_with(
        &self,
        policy: CreativePolicy,
        budget: usize,
        count: impl Fn(&str) -> usize,
        mut augment: impl FnMut(usize, &mut String),
    ) -> CreativeContext {
        let mut out = CreativeContext {
            query_terms: self.query.len(),
            matched_terms: self.hits,
            ..CreativeContext::default()
        };
        // One accidental match in a long brief must not authorize a cascade.
        // Count distinct direct anchors only, never words from descendants.
        if policy.conditional && self.hits < self.query.len().clamp(1, 2) {
            out.gated = true;
            return out;
        }
        let mut kept = BTreeSet::new();
        let mut motifs = BTreeMap::<&str, usize>::new();
        let mut patterns = BTreeSet::new();
        let mut parts = Vec::new();
        let mut used = 0usize;
        let sep = count("\n\n");
        for (i, e) in self.episodes.iter().enumerate() {
            if e.parent.is_some_and(|p| !kept.contains(&p)) {
                out.orphaned += 1;
                continue;
            }
            let abstracted = policy.abstract_links && e.parent.is_some();
            if policy.inhibit {
                let repeated = e.terms.iter().any(|w| {
                    w.chars().count() >= 4
                        && !self.query.contains(w)
                        && motifs.get(w.as_str()).copied().unwrap_or(0) >= 3
                });
                let duplicate = out.selected.iter().any(|&j| {
                    let other = &self.episodes[j];
                    e.plain == other.plain || token_similarity(&e.terms, &other.terms) >= 0.72
                });
                if repeated || duplicate || (abstracted && !patterns.insert(e.analogy.as_str())) {
                    out.inhibited += 1;
                    continue;
                }
            }
            let Some(mut note) = e.note(i, policy, false) else {
                continue;
            };
            augment(i, &mut note);
            used = used.saturating_add(count(&note));
            if !parts.is_empty() {
                used = used.saturating_add(sep);
            }
            if used > budget {
                out.truncated = true;
                break;
            }
            for w in &e.terms {
                *motifs.entry(w.as_str()).or_default() += 1;
            }
            kept.insert(i);
            out.selected.push(i);
            parts.push(note);
        }
        while !parts.is_empty() {
            let text = parts.join("\n\n");
            let tokens = count(&text);
            if tokens <= budget {
                out.text = text;
                out.tokens = tokens;
                break;
            }
            out.truncated = true;
            parts.pop();
            out.selected.pop();
        }
        for &i in &out.selected {
            let e = &self.episodes[i];
            out.hops[e.depth] += 1;
            if !policy.abstract_links || e.parent.is_none() {
                out.narrative_tokens += count(&e.plain);
            }
        }
        if policy.abstract_links {
            out.abstracted = out.selected.len() - out.hops[0];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{Bearer, LossKind, StakeKind};
    use crate::{Channel, CreativeMode, EntityProfile, SelectiveMemory, TraceStatus};

    fn sample() -> CreativePool {
        let episodes = ["lantern", "orchard", "orchard", "winter"]
            .into_iter()
            .enumerate()
            .map(|(i, s)| Episode {
                parent: [None, Some(0), Some(0), Some(2)][i],
                depth: [0, 1, 1, 2][i],
                terms: token_set(s),
                plain: s.into(),
                detail: "Perspective: uncertain".into(),
                analogy: "Analogy: change the viewpoint".into(),
            })
            .collect();
        CreativePool {
            episodes,
            audit: CreativeAudit::default(),
            query: BTreeSet::from(["lantern".into(), "bridge".into()]),
            hits: 1,
        }
    }

    #[test]
    fn weak_anchor_abstains_only_when_requested() {
        let mut pool = sample();
        let full = CreativePolicy::full();
        let gated = pool.render(full, 64000, str::len);
        assert!(gated.gated && gated.text.is_empty() && gated.selected.is_empty());
        let plain = pool.render(CreativePolicy::default(), 64000, str::len);
        assert_eq!(plain.selected.len(), 4);
        pool.hits = 2;
        let result = pool.render(full, 64000, str::len);
        assert!(!result.gated);
        assert_eq!(result.selected, [0, 1]);
        assert_eq!(result.inhibited, 1);
        assert_eq!(result.orphaned, 1);
        assert_eq!(result.abstracted, 1);
        assert!(result.text.contains("Analogy:"));
        assert!(!result.text.contains("orchard"));
    }

    #[test]
    fn prefix_keeps_whole_notes_and_checks_the_final_join() {
        let pool = sample();
        let raw = CreativePolicy::default();
        assert!(pool.render(raw, 0, str::len).text.is_empty());
        let first = pool.render(raw, 7, str::len);
        assert_eq!(first.text, "lantern");
        assert!(first.truncated);
        let both = pool.render(raw, 16, str::len);
        assert_eq!(both.text, "lantern\n\norchard");
        assert_eq!(both.tokens, 16);
        let recounted = pool.render(raw, 16, |s| s.len() + usize::from(s.contains("n\n")));
        assert_eq!(recounted.text, "lantern");
        assert_eq!(recounted.hops, [1, 0, 0, 0]);
        assert_eq!(recounted.narrative_tokens, 7);
    }

    #[test]
    fn inhibition_counts_off_topic_motifs_but_exempts_query_words() {
        let mut pool = sample();
        for (i, e) in pool.episodes.iter_mut().enumerate() {
            e.parent = None;
            e.depth = 0;
            e.plain = format!("hospital detail{i}");
            e.terms = token_set(&e.plain);
        }
        let policy = CreativePolicy {
            inhibit: true,
            ..CreativePolicy::default()
        };
        assert_eq!(pool.render(policy, 4000, str::len).inhibited, 1);
        pool.query.insert("hospital".into());
        assert_eq!(pool.render(policy, 4000, str::len).inhibited, 0);
    }

    #[test]
    fn expanded_fanout_preserves_gates_and_legacy_behavior() {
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
        book.store.traces.get_mut(&ids[4]).unwrap().status = TraceStatus::Latent;
        assert!(book.suppress(&ids[5]));
        let mode = CreativeMode::Associative;
        let (legacy, _) = book.remember_creative_with("lantern", 10, mode);
        assert_eq!(legacy.len(), 3);
        let pool = book.creative_pool("lantern", 10, mode);
        assert_eq!(pool.audit().routes.len(), 4);
        let projected = pool.render(
            CreativePolicy {
                enrich: true,
                abstract_links: true,
                ..CreativePolicy::default()
            },
            64000,
            str::len,
        );
        assert_eq!(projected.hops, [1, 3, 0, 0]);
        assert!(projected.text.contains("promise"));
        assert!(projected.text.contains("Perspective:"));
        for word in ["orchard", "purple", "velvet", "marble", "forbidden"] {
            assert!(!projected.text.contains(word));
        }
        assert!(book
            .store
            .traces
            .values()
            .all(|t| t.last_recalled_at.is_none()));
        assert!(book.store.associations.pairs.is_empty());
        assert!(book
            .creative_pool("lantern", 0, mode)
            .audit()
            .routes
            .is_empty());
    }
}
