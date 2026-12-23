use crate::core::model::{now_secs, MemoryTrace, Mood};
use crate::core::profile::EntityProfile;
use std::{cell::RefCell, collections::HashMap};

pub fn token_set(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            cur.extend(ch.to_lowercase());
        } else if !cur.is_empty() {
            if cur.chars().count() > 2 {
                out.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.chars().count() > 2 {
        out.push(cur);
    }
    out.sort();
    out.dedup();
    out
}

pub fn lexical_similarity(a: &str, b: &str) -> f32 {
    token_similarity(&token_set(a), &token_set(b))
}

pub(crate) fn token_similarity(sa: &[String], sb: &[String]) -> f32 {
    if sa.is_empty() || sb.is_empty() {
        return 0.0;
    }
    let inter = sa.iter().filter(|t| sb.binary_search(t).is_ok()).count();
    let union = sa.len() + sb.len() - inter;
    if union == 0 {
        0.0
    } else {
        inter as f32 / union as f32
    }
}

type NoveltyCache = HashMap<String, Vec<String>>;

thread_local! {
    static NOVELTY_CACHE: RefCell<Option<NoveltyCache>> = const { RefCell::new(None) };
}

/// Reuse exact lexical token sets during one replay. The scope owns its cache.
pub fn with_novelty_cache<R>(work: impl FnOnce() -> R) -> R {
    struct Restore(Option<NoveltyCache>);
    impl Drop for Restore {
        fn drop(&mut self) {
            NOVELTY_CACHE.with(|cache| cache.replace(self.0.take()));
        }
    }
    let _restore = Restore(NOVELTY_CACHE.with(|cache| cache.replace(Some(HashMap::new()))));
    work()
}

/// LoCoMo-style transport headers describe a source, not a new experience.
/// Keep the stored event intact; strip this wrapper only for comparison.
pub fn event_content(text: &str) -> &str {
    if text.starts_with("Conversation on ") {
        text.split_once(" said:")
            .map_or(text, |(_, body)| body.trim())
    } else {
        text
    }
}

pub fn novelty(text: &str, gists: &[String]) -> f32 {
    novelty_iter(text, gists.iter().map(String::as_str))
}

pub(crate) fn novelty_iter<'a>(text: &str, gists: impl IntoIterator<Item = &'a str>) -> f32 {
    let words = token_set(event_content(text));
    let nearest = NOVELTY_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        gists
            .into_iter()
            .map(|gist| {
                let content = event_content(gist);
                if let Some(cache) = cache.as_mut() {
                    if let Some(previous) = cache.get(content) {
                        return token_similarity(&words, previous);
                    }
                    let current = token_set(content);
                    let score = token_similarity(&words, &current);
                    if cache.len() >= 32_768 {
                        cache.clear();
                    }
                    cache.insert(content.to_owned(), current);
                    score
                } else {
                    token_similarity(&words, &token_set(content))
                }
            })
            .fold(0.0_f32, f32::max)
    });
    1.0 - nearest
}

#[cfg(test)]
mod novelty_tests {
    use super::*;

    #[test]
    fn scoped_cache_keeps_the_exact_lexical_result() {
        let gists: Vec<_> = [
            "Ordinary snippets share an apple.",
            "Conversation on Thursday, Vincent said: blue été golden",
            "A pale violet room.",
            "a",
            "",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let query = "Conversation on Monday, Theo said: blue, golden été";
        let expected = 1.0
            - gists
                .iter()
                .map(|gist| lexical_similarity(event_content(query), event_content(gist)))
                .fold(0.0_f32, f32::max);
        assert_eq!(novelty(query, &gists), expected);
        with_novelty_cache(|| {
            assert_eq!(novelty(query, &gists), expected);
            assert_eq!(novelty(query, &gists), expected);
        });
        NOVELTY_CACHE.with(|cache| assert!(cache.borrow().is_none()));
    }
}

pub fn encode_score(
    profile: &EntityProfile,
    arousal: f32,
    novelty_s: f32,
    self_relevance: f32,
    utility: f32,
    goal_align: f32,
    redundancy: f32,
) -> f32 {
    profile.w_arousal * arousal
        + profile.w_novelty * novelty_s
        + profile.w_self * self_relevance
        + profile.w_utility * utility
        + profile.w_goal * goal_align
        - profile.w_redundancy * redundancy
}

pub fn survival_days(trace: &MemoryTrace) -> f32 {
    (now_secs().saturating_sub(trace.created_at) as f32) / 86_400.0
}

pub fn since_use_days(trace: &MemoryTrace) -> f32 {
    let origin = trace.last_recalled_at.unwrap_or(trace.created_at);
    (now_secs().saturating_sub(origin) as f32) / 86_400.0
}

/// Erasure hazard falls as the hour survives. Day 0 is 1. A month is small. A year is almost none.
pub fn hazard_scale(trace: &MemoryTrace) -> f32 {
    1.0 / (1.0 + survival_days(trace) / 3.0)
}

/// Current behavior. Recent use weighs more. Years-old stays, but lightly.
pub fn behavior_weight(trace: &MemoryTrace) -> f32 {
    (1.0 / (1.0 + since_use_days(trace) / 21.0)).max(0.12)
}

pub fn access_value(trace: &MemoryTrace, profile: &EntityProfile) -> f32 {
    if trace.channel.verbatim() && trace.permanence >= 0.8 {
        return 1.0;
    }
    let idle = since_use_days(trace);
    let age_at_use = (survival_days(trace) - idle).max(0.0);
    // Integrate the declining hazard over the idle interval. A small ongoing
    // rate still lets unused survivors leave. Fidelity describes detail only.
    let exposure = 0.30 * idle + 0.70 * 3.0 * (idle / (3.0 + age_at_use)).ln_1p();
    let forget = 0.45 + 1.55 * (1.0 - trace.salience_at_encode.clamp(0.0, 1.0));
    let lam = profile.decay_lambda
        * forget
        * (1.0 - 0.7 * trace.arousal)
        * (1.0 - trace.permanence)
        * (1.0 - 0.85 * trace.anchor)
        * trace.stake_kind.survival();
    let decay = (-lam * exposure).exp();
    let rehearsal = 1.0 + profile.rehearsal_boost * (1.0 + trace.rehearsals as f32).ln();
    (decay * rehearsal).clamp(0.0, 1.0)
}

pub fn refresh_access(trace: &mut MemoryTrace, profile: &EntityProfile) -> f32 {
    trace.access = access_value(trace, profile);
    trace.access
}

pub fn affective_congruence(trace: &MemoryTrace, mood: &Mood) -> f32 {
    let v = 1.0 - (trace.valence - mood.valence).abs() / 2.0;
    let d = 1.0 - (trace.disgust - mood.disgust).abs();
    0.6 * v + 0.4 * d
}

pub fn recall_score_emb(
    trace: &MemoryTrace,
    query: &str,
    query_emb: Option<&[f32]>,
    mood: &Mood,
    profile: &EntityProfile,
) -> f32 {
    let access = access_value(trace, profile);
    let mut sim = lexical_similarity(query, &trace.gist);
    for cue in &trace.cues {
        sim = sim.max(lexical_similarity(query, cue));
    }
    if let Some(q) = query_emb {
        if !trace.embedding.is_empty() {
            sim = sim.max(crate::encode::embed::cosine(q, &trace.embedding));
        }
    }
    let cong = affective_congruence(trace, mood);
    (0.50 * sim + 0.25 * access + 0.25 * cong)
        * (0.6 + 0.4 * trace.self_relevance)
        * (0.85 + 0.15 * trace.permanence.clamp(0.0, 1.0))
        * behavior_weight(trace)
}
