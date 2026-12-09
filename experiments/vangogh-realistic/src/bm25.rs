use std::collections::{BTreeMap, BTreeSet};
use tiktoken_rs::CoreBPE;

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
}

pub struct Bm25 {
    documents: Vec<String>,
    lengths: Vec<usize>,
    postings: BTreeMap<String, Vec<(usize, usize)>>,
    average_length: f64,
}

impl Bm25 {
    pub fn new(documents: Vec<String>) -> Self {
        let mut postings = BTreeMap::<String, Vec<(usize, usize)>>::new();
        let mut lengths = Vec::new();
        for (i, text) in documents.iter().enumerate() {
            let mut counts = BTreeMap::new();
            for term in words(text) {
                *counts.entry(term).or_insert(0usize) += 1;
            }
            lengths.push(counts.values().sum());
            for (term, frequency) in counts {
                postings.entry(term).or_default().push((i, frequency));
            }
        }
        let average_length = lengths.iter().sum::<usize>() as f64 / documents.len().max(1) as f64;
        Self {
            documents,
            lengths,
            postings,
            average_length: average_length.max(1.),
        }
    }

    pub fn ranked(&self, query: &str) -> Vec<&str> {
        let mut scores = vec![0.; self.documents.len()];
        for term in words(query).collect::<BTreeSet<_>>() {
            if let Some(postings) = self.postings.get(&term) {
                let df = postings.len() as f64;
                let idf = (1. + (scores.len() as f64 - df + 0.5) / (df + 0.5)).ln();
                for &(i, frequency) in postings {
                    let tf = frequency as f64;
                    let norm = 1.2 * (0.25 + 0.75 * self.lengths[i] as f64 / self.average_length);
                    scores[i] += idf * tf * 2.2 / (tf + norm);
                }
            }
        }
        let mut indices: Vec<_> = (0..scores.len()).filter(|&i| scores[i] > 0.).collect();
        indices.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]).then(a.cmp(&b)));
        indices
            .into_iter()
            .map(|i| self.documents[i].as_str())
            .collect()
    }
}

pub fn pack<'a>(bpe: &CoreBPE, items: impl IntoIterator<Item = &'a str>, budget: usize) -> String {
    let mut context = String::new();
    for item in items {
        let candidate = if context.is_empty() {
            item.to_string()
        } else {
            format!("{context}\n\n{item}")
        };
        if bpe.encode_ordinary(&candidate).len() <= budget {
            context = candidate;
        }
    }
    context
}
