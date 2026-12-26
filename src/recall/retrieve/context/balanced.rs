//! Optional delivery policies on an already authorized creative pool.
//! No retrieval, archive access, learning or changes to trace visibility.
use super::{token_similarity, BTreeMap, BTreeSet, CreativeContext, CreativePolicy, CreativePool};

/// All switches off reproduces the enriched prefix. Abstraction only replaces
/// indirect stories. It is independent of the three experimental switches.
#[derive(Clone, Copy, Debug, Default)]
pub struct DepthPolicy {
    pub reserve_depth: bool,
    pub soft_inhibition: bool,
    pub mixed_gate: bool,
    pub abstract_links: bool,
}

/// Diagnostics for a selection, including those made by the original renderer.
#[derive(Debug, Default)]
pub struct CreativeDelivery {
    /// Standalone costs, excluding separators. The joined count remains authoritative.
    pub note_tokens: [usize; 4],
    pub missing_parents: usize,
    pub repeated_motifs: usize,
    pub motif_occurrences: usize,
    pub distinct_analogies: usize,
    pub delivered_hits: usize,
}

impl CreativePool {
    /// A weak lexical anchor needs a separate cue in the brief, corroborated
    /// by an eligible first-hop edge from that very anchor. Fanout is not evidence.
    pub fn gate_evidence(&self) -> &'static str {
        if self.hits >= self.query.len().clamp(1, 2) {
            return "lexical";
        }
        if self.hits == 0 {
            return "unanchored";
        }
        for (e, route) in self.episodes.iter().zip(&self.audit.routes) {
            let Some(p) = e.parent else { continue };
            let root = &self.episodes[p];
            if root.parent.is_some() || !root.terms.iter().any(|w| self.query.contains(w)) {
                continue;
            }
            let cue = |words: &[&str]| {
                words
                    .iter()
                    .any(|&w| self.query.contains(w) && !root.terms.iter().any(|t| t == w))
            };
            let reversal = matches!(
                route.reason,
                "affective_reversal" | "stake_reversal" | "affective_contrast"
            );
            if reversal
                && cue(&[
                    "emotion",
                    "emotional",
                    "feeling",
                    "mood",
                    "fear",
                    "hope",
                    "joy",
                    "anxiety",
                    "grief",
                    "anger",
                    "relief",
                    "sadness",
                ])
            {
                return "affective";
            }
            if (reversal || matches!(route.reason, "different_outcome" | "belief_counterexample"))
                && cue(&[
                    "different",
                    "contrast",
                    "opposite",
                    "reverse",
                    "reverses",
                    "reversal",
                    "contradiction",
                    "contradict",
                    "difference",
                    "reversible",
                ])
            {
                return "contrast";
            }
            if route.reason == "absence_pattern"
                && cue(&["absence", "absent", "missing", "empty", "disappear"])
            {
                return "absence";
            }
            if route.reason == "stake_and_loss"
                && cue(&["risk", "stakes", "cost", "loss", "sacrifice"])
            {
                return "stake";
            }
        }
        "unsupported"
    }

    fn motifs(&self, i: usize) -> impl Iterator<Item = &str> {
        self.episodes[i]
            .terms
            .iter()
            .filter(move |w| w.chars().count() >= 4 && !self.query.contains(*w))
            .map(String::as_str)
    }

    // Prior occurrences in the frozen ranking, never a veto. Charge exact
    // repetitions globally and near duplicates in a bounded local window.
    fn order(&self, policy: DepthPolicy) -> Vec<usize> {
        let n = self.episodes.len();
        let mut order: Vec<_> = (0..n).collect();
        if !policy.soft_inhibition {
            return order;
        }
        let mut seen = BTreeMap::<&str, usize>::new();
        let mut stories = BTreeMap::<&str, usize>::new();
        let mut scores = Vec::with_capacity(n);
        for (i, e) in self.episodes.iter().enumerate() {
            let mut pressure = 0;
            for term in self.motifs(i) {
                let prior = seen.entry(term).or_default();
                pressure = pressure.max(*prior);
                *prior += 1;
            }
            let abstracted = policy.abstract_links && e.parent.is_some();
            let text = if abstracted { &e.analogy } else { &e.plain };
            let repeats = stories.entry(text.as_str()).or_default();
            let similar = self.episodes[i.saturating_sub(32)..i]
                .iter()
                .any(|prev| token_similarity(&prev.terms, &e.terms) >= 0.72);
            let penalty = pressure.min(16) + 8 * (*repeats).min(4) + 4 * usize::from(similar);
            *repeats += 1;
            scores.push(i + penalty * (n / 32).max(1));
        }
        order.sort_by_key(|&i| (scores[i], i));
        order
    }

    // When parents are mandatory, give the ancestors of distant candidates
    // first use of their own depth's share. Otherwise a wide first wave can
    // exhaust its quota on leaves and strand the entire next wave.
    fn paths_first(&self) -> Vec<usize> {
        let mut order = Vec::with_capacity(self.episodes.len());
        let mut seen = vec![false; self.episodes.len()];
        for depth in (0..=3).rev() {
            for (i, e) in self.episodes.iter().enumerate() {
                if e.depth != depth || seen[i] {
                    continue;
                }
                let start = order.len();
                let mut next = Some(i);
                while let Some(j) = next {
                    if seen[j] {
                        break;
                    }
                    seen[j] = true;
                    order.push(j);
                    next = self.episodes[j].parent;
                }
                order[start..].reverse();
            }
        }
        order
    }

    /// Enriched whole notes. The tokenizer must be the same for every call.
    pub fn render_balanced(
        &self,
        policy: DepthPolicy,
        budget: usize,
        count: impl Fn(&str) -> usize,
    ) -> CreativeContext {
        let rich = CreativePolicy {
            enrich: true,
            abstract_links: policy.abstract_links,
            ..CreativePolicy::default()
        };
        if policy.mixed_gate && matches!(self.gate_evidence(), "unanchored" | "unsupported") {
            return CreativeContext {
                gated: true,
                query_terms: self.query.len(),
                matched_terms: self.hits,
                ..CreativeContext::default()
            };
        }
        if !policy.reserve_depth && !policy.soft_inhibition {
            return self.render(rich, budget, count);
        }
        let mut out = CreativeContext {
            query_terms: self.query.len(),
            matched_terms: self.hits,
            ..CreativeContext::default()
        };
        let order = self.order(policy);
        let paths = (policy.reserve_depth && !policy.soft_inhibition).then(|| self.paths_first());
        let mut kept = vec![false; order.len()];
        let mut parts = Vec::new();
        let sep = count("\n\n");
        let mut used = 0;
        let mut spent = [0; 4];
        let shares = [25, 30, 25, 20];
        // First pass reserves a share per depth. Only a direct episode can
        // open a block. Unspent capacity returns to the global ranking.
        for reserve in [true, false] {
            if reserve && !policy.reserve_depth {
                continue;
            }
            let ranking = if reserve {
                paths.as_ref().unwrap_or(&order)
            } else {
                &order
            };
            for &i in ranking {
                let e = &self.episodes[i];
                let d = e.depth;
                let quota = budget / 100 * shares[d] + (budget % 100) * shares[d] / 100;
                if kept[i] || (reserve && spent[d] >= quota) || (d > 0 && parts.is_empty()) {
                    continue;
                }
                let detached = e.parent.is_some_and(|p| !kept[p]);
                if detached && !policy.soft_inhibition {
                    continue;
                }
                let Some(note) = e.note(i, rich, detached) else {
                    continue;
                };
                let cost = count(&note).saturating_add(if parts.is_empty() { 0 } else { sep });
                if cost > budget - used || (reserve && cost > quota - spent[d]) {
                    continue;
                }
                used += cost;
                spent[d] += cost;
                kept[i] = true;
                out.selected.push(i);
                parts.push(note);
            }
        }
        while !parts.is_empty() {
            let text = parts.join("\n\n");
            let tokens = count(&text);
            if tokens <= budget {
                out.text = text;
                out.tokens = tokens;
                break;
            }
            parts.pop();
            out.selected.pop();
        }
        out.truncated = out.selected.len() < self.episodes.len();
        for &i in &out.selected {
            let e = &self.episodes[i];
            out.hops[e.depth] += 1;
            if policy.abstract_links && e.parent.is_some() {
                out.abstracted += 1;
            } else {
                out.narrative_tokens += count(&e.plain);
            }
        }
        out
    }

    /// Measure an enriched context produced by this same pool. Repetition
    /// counts excess occurrences of off-query core terms across selected traces.
    pub fn delivery(
        &self,
        ctx: &CreativeContext,
        count: impl Fn(&str) -> usize,
    ) -> CreativeDelivery {
        let mut stats = CreativeDelivery::default();
        let mut motifs = BTreeSet::new();
        let mut hits = BTreeSet::<&String>::new();
        let mut analogies = BTreeSet::new();
        let mut prior = BTreeSet::new();
        let selected: BTreeSet<_> = ctx.selected.iter().copied().collect();
        let policy = CreativePolicy {
            enrich: true,
            abstract_links: ctx.abstracted > 0,
            ..CreativePolicy::default()
        };
        for &i in &ctx.selected {
            let e = &self.episodes[i];
            let detached = e.parent.is_some_and(|p| !prior.contains(&p));
            if let Some(note) = e.note(i, policy, detached) {
                stats.note_tokens[e.depth] += count(&note);
            }
            if let Some(p) = e.parent {
                stats.missing_parents += usize::from(!selected.contains(&p));
                analogies.insert(e.analogy.as_str());
            } else {
                hits.extend(e.terms.iter().filter(|w| self.query.contains(*w)));
            }
            prior.insert(i);
            for w in self.motifs(i) {
                stats.motif_occurrences += 1;
                stats.repeated_motifs += usize::from(!motifs.insert(w));
            }
        }
        stats.distinct_analogies = analogies.len();
        stats.delivered_hits = hits.len();
        stats
    }
}

#[cfg(test)]
mod tests {
    use super::super::{token_set, CreativeAudit, Episode};
    use super::*;
    use crate::CreativeRoute;

    fn pool() -> CreativePool {
        let mut episodes: Vec<Episode> = Vec::new();
        let mut audit = CreativeAudit::default();
        for i in 0..15 {
            let parent = match i {
                0 => None,
                13 => Some(1),
                14 => Some(13),
                _ => Some(0),
            };
            let plain = match i {
                0 => "lantern".to_owned(),
                13 => "water".to_owned(),
                14 => "cloud".to_owned(),
                _ => format!("orchard tree{i}"),
            };
            episodes.push(Episode {
                parent,
                depth: parent.map_or(0, |p| episodes[p].depth + 1),
                terms: token_set(&plain),
                plain,
                detail: String::new(),
                analogy: "Analogy: turn".into(),
            });
            audit.routes.push(CreativeRoute {
                trace_id: i.to_string(),
                via: parent.map(|p| p.to_string()),
                reason: if i == 0 {
                    "direct"
                } else {
                    "affective_reversal"
                },
            });
        }
        CreativePool {
            episodes,
            audit,
            hits: 1,
            query: BTreeSet::from(["lantern".into(), "contrast".into()]),
        }
    }

    #[test]
    fn reservations_reach_beyond_the_prefix_and_return_unused_budget() {
        let mut p = pool();
        let policy = DepthPolicy {
            reserve_depth: true,
            ..DepthPolicy::default()
        };
        let old = p.render_balanced(DepthPolicy::default(), 240, str::len);
        assert_eq!(old.hops[2], 0);
        // Even a parent ranked last in a broad first wave should fit.
        p.episodes[13].parent = Some(12);
        p.audit.routes[13].via = Some("12".into());
        let ctx = p.render_balanced(policy, 240, str::len);
        assert_eq!(&ctx.hops[2..], &[1, 1]);
        assert_eq!(ctx.tokens, ctx.text.len());
        assert!(ctx.tokens <= 240);
        assert_eq!(p.delivery(&ctx, str::len).missing_parents, 0);
        p.episodes.truncate(13);
        p.audit.routes.truncate(13);
        let short = p.render_balanced(policy, 240, str::len);
        assert!(short.tokens > 180);
        assert!(p.render_balanced(policy, 0, str::len).text.is_empty());
    }

    #[test]
    fn rank_penalty_is_finite_and_never_prunes_a_branch() {
        let mut p = pool();
        p.episodes[13].parent = Some(12);
        p.audit.routes[13].via = Some("12".into());
        let policy = DepthPolicy {
            reserve_depth: true,
            soft_inhibition: true,
            ..DepthPolicy::default()
        };
        let order = p.order(policy);
        assert!(order.iter().position(|&i| i == 13) < order.iter().position(|&i| i == 12));
        let ctx = p.render_balanced(policy, 240, str::len);
        assert!(ctx.selected.contains(&13) && !ctx.selected.contains(&12));
        assert!(ctx.text.contains("[14 indirect]"));
        assert!(!ctx.text.contains("linked to 13]"));
        assert_eq!(p.delivery(&ctx, str::len).missing_parents, 1);
        assert_eq!(ctx.text, p.render_balanced(policy, 240, str::len).text);
        let all = p.render_balanced(policy, 4000, str::len);
        assert_eq!(all.selected.len(), p.episodes.len());
        let abstracted = p.render_balanced(
            DepthPolicy {
                abstract_links: true,
                ..policy
            },
            4000,
            str::len,
        );
        assert_eq!(abstracted.abstracted, 14);
        assert!(!abstracted.text.contains("orchard"));
        p.query.insert("orchard".into());
        assert_eq!(p.order(policy), (0..15).collect::<Vec<_>>());
    }

    #[test]
    fn one_hit_needs_a_distinct_cue_and_a_matching_first_hop() {
        let mut p = pool();
        let policy = DepthPolicy {
            mixed_gate: true,
            ..DepthPolicy::default()
        };
        assert_eq!(p.gate_evidence(), "contrast");
        assert!(!p.render_balanced(policy, 4000, str::len).gated);
        p.query.replace("fear".into());
        p.query.remove("contrast");
        assert_eq!(p.gate_evidence(), "affective");
        for r in &mut p.audit.routes[1..13] {
            r.reason = "stake_and_loss";
        }
        assert!(p.render_balanced(policy, 4000, str::len).gated);
        p.query.insert("risk".into());
        assert_eq!(p.gate_evidence(), "stake");
        p.episodes[0].terms = token_set("risk");
        assert_eq!(p.gate_evidence(), "unsupported");
        p.hits = 0;
        assert!(p.render_balanced(policy, 4000, str::len).gated);
        p.hits = 2;
        assert_eq!(p.gate_evidence(), "lexical");
    }

    #[test]
    fn recount_removes_whole_notes() {
        let p = pool();
        let policy = DepthPolicy {
            reserve_depth: true,
            soft_inhibition: true,
            ..DepthPolicy::default()
        };
        let ctx = p.render_balanced(policy, 240, |s| {
            s.len()
                + if s.len() > 2 && s.contains("\n\n") {
                    240
                } else {
                    0
                }
        });
        assert_eq!(ctx.selected, [0]);
        assert_eq!(ctx.text, "[1] lantern");
        assert_eq!(ctx.hops, [1, 0, 0, 0]);
    }
}
