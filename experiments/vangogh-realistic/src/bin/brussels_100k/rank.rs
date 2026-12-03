use crate::{corpus::Document, count, hash, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tiktoken_rs::CoreBPE;

fn terms(text: &str) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        *counts.entry(word.to_lowercase()).or_default() += 1;
    }
    counts
}

#[derive(Serialize, Deserialize)]
pub struct Vectors {
    pub model: String,
    pub vectors: BTreeMap<String, Vec<f32>>,
}

impl Vectors {
    pub fn get(&self, text: &str) -> Result<&[f32]> {
        let key = hash(text.as_bytes());
        let v = self
            .vectors
            .get(&key)
            .ok_or_else(|| format!("missing embedding {key}"))?;
        if v.is_empty() || v.iter().any(|x| !x.is_finite()) || v.iter().all(|x| *x == 0.) {
            return Err(format!("invalid embedding {key}").into());
        }
        Ok(v)
    }
}

pub struct Ranker<'a> {
    docs: &'a [Document],
    lengths: Vec<usize>,
    postings: BTreeMap<String, Vec<(usize, usize)>>,
    average: f64,
    norm: Vec<f64>,
}

impl<'a> Ranker<'a> {
    pub fn new(docs: &'a [Document]) -> Self {
        let mut postings: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        let lengths: Vec<_> = docs
            .iter()
            .enumerate()
            .map(|(i, doc)| {
                let words = terms(&doc.text);
                let n = words.values().sum::<usize>();
                for (word, count) in words {
                    postings.entry(word).or_default().push((i, count));
                }
                n
            })
            .collect();
        let average = (lengths.iter().sum::<usize>() as f64 / docs.len().max(1) as f64).max(1.);
        let mut norm = vec![0.; docs.len()];
        for items in postings.values() {
            let weight = idf(docs.len(), items.len());
            for &(i, tf) in items {
                norm[i] += (weight * (1. + (tf as f64).ln())).powi(2);
            }
        }
        Self {
            docs,
            lengths,
            postings,
            average,
            norm,
        }
    }

    pub fn rank(&self, queries: &[String], embeddings: Option<&Vectors>) -> Result<Vec<usize>> {
        let n = self.docs.len();
        let mut fusion = vec![0.; n];
        let doc_vectors = embeddings
            .map(|cache| {
                self.docs
                    .iter()
                    .map(|doc| cache.get(&doc.text))
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?;
        for query in queries {
            let mut bm25 = vec![0.; n];
            let mut cosine = vec![0.; n];
            for word in terms(query).keys() {
                let Some(items) = self.postings.get(word) else {
                    continue;
                };
                let weight = idf(n, items.len());
                for &(i, frequency) in items {
                    let tf = frequency as f64;
                    let normal = 1.2 * (0.25 + 0.75 * self.lengths[i] as f64 / self.average);
                    bm25[i] += weight * tf * 2.2 / (tf + normal);
                    cosine[i] += weight.powi(2) * (1. + tf.ln()) / self.norm[i].sqrt();
                }
            }
            rrf(&mut fusion, &bm25);
            if let (Some(cache), Some(vectors)) = (embeddings, doc_vectors.as_ref()) {
                let query = cache.get(query)?;
                if vectors.iter().any(|doc| doc.len() != query.len()) {
                    return Err("embedding dimensions differ within the cache".into());
                }
                cosine = vectors
                    .iter()
                    .map(|doc| f64::from(selmem::encode::embed::cosine(doc, query)).max(0.))
                    .collect();
            }
            rrf(&mut fusion, &cosine);
        }

        // Neighbouring entries from a relevant source can complete a chain of evidence.
        let mut parents: BTreeMap<&str, f64> = BTreeMap::new();
        for (entry, score) in self.docs.iter().zip(&fusion) {
            for source in &entry.sources {
                let parent = parents.entry(source).or_default();
                *parent = (*parent).max(*score);
            }
        }
        for (entry, score) in self.docs.iter().zip(&mut fusion) {
            let support = entry
                .sources
                .iter()
                .map(|s| parents[s.as_str()])
                .fold(0., f64::max);
            *score += 0.30 * support;
        }
        Ok(sorted(&fusion))
    }
}

fn idf(n: usize, df: usize) -> f64 {
    (1. + (n as f64 - df as f64 + 0.5) / (df as f64 + 0.5)).ln()
}

fn sorted(scores: &[f64]) -> Vec<usize> {
    let mut ranks: Vec<_> = (0..scores.len()).collect();
    ranks.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]).then(a.cmp(&b)));
    ranks
}

fn rrf(fusion: &mut [f64], scores: &[f64]) {
    for (rank, index) in sorted(scores)
        .into_iter()
        .take_while(|&i| scores[i] > 0.)
        .enumerate()
    {
        fusion[index] += 1. / (61 + rank) as f64;
    }
}

pub fn exact_prefix(bpe: &CoreBPE, text: &str, budget: usize) -> Result<String> {
    let tokens = bpe.encode_ordinary(text);
    if tokens.len() < budget {
        return Err(format!(
            "only {} tokens available for a {budget}-token context",
            tokens.len()
        )
        .into());
    }
    let nearby = budget.saturating_sub(4)..=(budget + 4).min(tokens.len());
    for pivot in std::iter::once(budget).chain(nearby) {
        if let Ok(text) = bpe.decode(tokens[..pivot].to_vec()) {
            let length = count(bpe, &text);
            if length == budget {
                return Ok(text);
            }
            if length + 1 == budget {
                let text = text + "\n";
                if count(bpe, &text) == budget {
                    return Ok(text);
                }
            }
        }
    }
    Err("can't fit an exact UTF-8 token prefix at the memory budget".into())
}

pub fn pack(
    bpe: &CoreBPE,
    docs: &[Document],
    rank: &[usize],
    budget: usize,
    exclude: Option<&str>,
) -> Result<String> {
    let mut picked = Vec::new();
    let mut size = 0;
    let chronological = |picked: &mut Vec<(&Document, String)>| {
        picked.sort_by(|(a, _), (b, _)| a.sources.cmp(&b.sources).then(a.id.cmp(&b.id)));
        picked
            .iter()
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    for &i in rank {
        let doc = &docs[i];
        if exclude.is_some_and(|id| doc.sources.contains(id)) {
            continue;
        }
        let text = doc.tagged();
        size += count(bpe, &text) + 1;
        picked.push((doc, text));
        if size >= budget {
            let joined = chronological(&mut picked);
            size = count(bpe, &joined);
            if size >= budget {
                return exact_prefix(bpe, &joined, budget);
            }
        }
    }
    exact_prefix(bpe, &chronological(&mut picked), budget)
}

pub fn context_letters(context: &str) -> BTreeSet<String> {
    context
        .split("\n\n")
        .filter_map(|row| row.strip_prefix('[')?.split_once("] "))
        .filter(|(_, text)| !text.trim().is_empty())
        .flat_map(|(ids, _)| ids.split(", ").map(str::to_owned))
        .collect()
}

pub fn summary(bpe: &CoreBPE, raw: &[Document], budget: usize) -> Result<String> {
    let mut letters: BTreeMap<&str, String> = BTreeMap::new();
    for doc in raw {
        let id = doc.sources.first().ok_or("raw entry has no source")?;
        let entry = letters.entry(id).or_default();
        if !entry.is_empty() {
            entry.push(' ');
        }
        entry.push_str(&doc.text);
    }
    let annotated: Vec<_> = letters
        .into_iter()
        .map(|(id, text)| (id, bpe.encode_ordinary(&text)))
        .collect();
    let build = |quota: usize, extend_last: bool| -> Result<String> {
        let n = annotated.len();
        let digest: Vec<_> = annotated
            .iter()
            .enumerate()
            .map(|(i, (id, tokens))| {
                let bound = if extend_last && i + 1 == n {
                    tokens.len()
                } else {
                    quota.min(tokens.len())
                };
                let text = (0..=bound)
                    .rev()
                    .find_map(|i| bpe.decode(tokens[..i].to_vec()).ok())
                    .ok_or("no valid extract")?;
                Ok(format!("[{id}] {text}"))
            })
            .collect::<Result<_>>()?;
        Ok(digest.join("\n\n"))
    };
    let max = annotated
        .iter()
        .map(|(_, tokens)| tokens.len())
        .max()
        .ok_or("empty history")?;
    let mut lo = 0;
    let mut hi = max;
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if count(bpe, &build(mid, false)?) <= budget {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    // Spend the residual in the last letter, after sharing the base quota across all letters.
    exact_prefix(bpe, &build(lo, true)?, budget)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_context_fills_budget_after_filtering_lineage() {
        let bpe = tiktoken_rs::cl100k_base().unwrap();
        let removed = "let830";
        let docs: Vec<_> = (1..=120)
            .map(|i| {
                let id = format!("let{i:03}");
                let mut sources = BTreeSet::from([id.clone()]);
                if i % 2 == 0 {
                    sources.insert(removed.into());
                }
                Document {
                    id,
                    sources,
                    text: "A short extract with accents on the word été.".into(),
                }
            })
            .collect();
        let ranked: Vec<_> = (0..docs.len()).rev().collect();
        let packed = pack(&bpe, &docs, &ranked, 500, Some(removed)).unwrap();
        assert_eq!(count(&bpe, &packed), 500);
        let sources = context_letters(&packed);
        assert!(sources.contains("let119"));
        assert!(!sources.contains(removed));
        assert!(!sources.contains("let120"));
    }
}
