//! Exact lexical novelty with reused token sets for large replays.
use super::scoring::{event_content, token_set};
use std::collections::HashMap;

#[derive(Default)]
pub struct ReplaySimilarity {
    words: HashMap<String, u32>,
    traces: HashMap<String, Vec<u32>>,
}

impl ReplaySimilarity {
    fn terms(&mut self, text: &str) -> Vec<u32> {
        let mut terms: Vec<_> = token_set(text)
            .into_iter()
            .map(|term| {
                let next = self.words.len() as u32;
                *self.words.entry(term).or_insert(next)
            })
            .collect();
        terms.sort_unstable();
        terms
    }

    pub(crate) fn novelty(&mut self, text: &str, gists: &[String]) -> f32 {
        if self.words.len() > 262_144 || self.traces.len() > 32_768 {
            self.words.clear();
            self.traces.clear();
        }
        let query = self.terms(event_content(text));
        let mut nearest = 0.0_f32;
        for gist in gists {
            let body = event_content(gist);
            if !self.traces.contains_key(body) {
                let words = self.terms(body);
                self.traces.insert(body.into(), words);
            }
            let terms = &self.traces[body];
            let shorter = query.len().min(terms.len());
            let longer = query.len().max(terms.len());
            if shorter == 0 || shorter as f32 / longer as f32 <= nearest {
                continue;
            }
            let (small, big) = if query.len() < terms.len() {
                (&query, terms)
            } else {
                (terms, &query)
            };
            let overlap = small
                .iter()
                .filter(|w| big.binary_search(w).is_ok())
                .count();
            let union = query.len() + terms.len() - overlap;
            nearest = nearest.max(overlap as f32 / union as f32);
            if nearest == 1.0 {
                break;
            }
        }
        1.0 - nearest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::scoring::novelty;

    #[test]
    fn lexical_cache_matches_the_reference_across_changes_to_the_store() {
        let texts = [
            "Café de nuit, red and green reflections.",
            "The grove reflected a red sunset in water.",
            "Conversation on Saturday, Marie said: Café de nuit, red and green reflections.",
            "I am.",
        ];
        let mut cache = ReplaySimilarity::default();
        for start in 0..texts.len() {
            for length in 0..=texts.len() - start {
                let gists: Vec<_> = texts[start..start + length]
                    .iter()
                    .map(|s| s.to_string())
                    .collect();
                for text in texts {
                    assert_eq!(cache.novelty(text, &gists), novelty(text, &gists));
                }
            }
        }
    }
}
