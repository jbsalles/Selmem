use crate::{corpus::Document, Result};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use tiktoken_rs::CoreBPE;

fn terms(text: &str) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        *out.entry(word.to_lowercase()).or_default() += 1;
    }
    out
}

fn ranked(scores: &[f64]) -> Vec<usize> {
    let mut ids: Vec<_> = (0..scores.len()).collect();
    ids.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]).then(a.cmp(&b)));
    ids
}

fn weight(n: usize, df: usize) -> f64 {
    (1.0 + (n as f64 - df as f64 + 0.5) / (df as f64 + 0.5)).ln()
}

pub fn order(documents: &[Document], queries: &[&str]) -> Vec<usize> {
    let n = documents.len();
    let mut index: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
    let lengths: Vec<usize> = documents
        .iter()
        .enumerate()
        .map(|(i, doc)| {
            let term_counts = terms(&doc.text);
            let len = term_counts.values().sum();
            for (term, tf) in term_counts {
                index.entry(term).or_default().push((i, tf));
            }
            len
        })
        .collect();
    let average = (lengths.iter().sum::<usize>() as f64 / n.max(1) as f64).max(1.0);
    let mut norm = vec![0.0; n];
    for postings in index.values() {
        let idf = weight(n, postings.len());
        for &(i, tf) in postings {
            norm[i] += (idf * (1.0 + (tf as f64).ln())).powi(2);
        }
    }
    let mut fused = vec![0.0_f64; n];
    for query in queries {
        let mut bm25 = vec![0.0; n];
        let mut cosine = vec![0.0; n];
        for token in terms(query).keys() {
            if let Some(postings) = index.get(token) {
                let idf = weight(n, postings.len());
                for &(i, tf) in postings {
                    let tf = tf as f64;
                    let normal = 1.2 * (0.25 + 0.75 * lengths[i] as f64 / average);
                    bm25[i] += idf * tf * 2.2 / (tf + normal);
                    cosine[i] += idf * idf * (1.0 + tf.ln()) / norm[i].sqrt();
                }
            }
        }
        for scores in [bm25, cosine] {
            for (position, i) in ranked(&scores)
                .into_iter()
                .take_while(|&i| scores[i] > 0.0)
                .enumerate()
            {
                fused[i] += 1.0 / (61 + position) as f64;
            }
        }
    }
    let mut by_letter = BTreeMap::new();
    for (doc, &score) in documents.iter().zip(&fused) {
        let peak = by_letter.entry(doc.source.as_str()).or_insert(0.0_f64);
        *peak = (*peak).max(score);
    }
    // A neighbor may name the subject of an otherwise ambiguous fragment.
    let mut neighbors = vec![0.0_f64; n];
    for (i, pair) in documents.windows(2).enumerate() {
        if pair[0].source == pair[1].source {
            neighbors[i] = neighbors[i].max(fused[i + 1]);
            neighbors[i + 1] = neighbors[i + 1].max(fused[i]);
        }
    }
    for (i, (doc, score)) in documents.iter().zip(&mut fused).enumerate() {
        *score += 0.30 * by_letter[doc.source.as_str()] + 0.60 * neighbors[i];
    }
    ranked(&fused)
}

pub fn count(bpe: &CoreBPE, text: &str) -> usize {
    bpe.encode_ordinary(text).len()
}

pub fn pack_ranked(
    bpe: &CoreBPE,
    docs: &[Document],
    budget: usize,
    queries: &[&str],
) -> Result<String> {
    let mut rows = Vec::new();
    let mut leftover = Vec::new();
    let mut assigned = 0;
    let mut exact_seen = BTreeSet::new();
    for i in order(docs, queries) {
        let text = docs[i].tagged();
        if !exact_seen.insert(text.clone()) {
            continue;
        }
        let tokens = count(bpe, &format!("{text}\n\n"));
        if assigned + tokens <= budget {
            assigned += tokens;
            rows.push(text);
        } else {
            leftover.push((tokens, text));
        }
    }
    let join = |r: &[String]| {
        r.iter()
            .rev()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    let mut memory = join(&rows);
    while count(bpe, &memory) > budget {
        let row = rows.pop().ok_or("no complete record fits the budget")?;
        leftover.push((count(bpe, &format!("{row}\n\n")), row));
        memory = join(&rows);
    }
    let mut remaining = budget.saturating_sub(count(bpe, &memory));
    leftover.sort_by_key(|row| Reverse(row.0));
    // Keep the strongest selected entries closest to the question.
    for (estimate, row) in leftover {
        if estimate > remaining + 3 || remaining == 0 {
            continue;
        }
        let candidate = format!("{row}\n\n{memory}");
        let used = count(bpe, &candidate);
        if used <= budget {
            memory = candidate;
            remaining = budget - used;
        }
    }
    Ok(memory)
}

fn decode_prefix(bpe: &CoreBPE, tokens: &[u32], length: usize) -> String {
    (0..=length.min(tokens.len()))
        .rev()
        .find_map(|end| bpe.decode(tokens[..end].to_vec()).ok())
        .unwrap_or_default()
}

pub fn chronological_extract(bpe: &CoreBPE, docs: &[Document], budget: usize) -> Result<String> {
    let mut letters: BTreeMap<&str, String> = BTreeMap::new();
    for doc in docs {
        let body = letters.entry(&doc.source).or_default();
        if !body.is_empty() {
            body.push(' ');
        }
        body.push_str(&doc.text);
    }
    let tokens: Vec<_> = letters
        .into_iter()
        .map(|(id, body)| (id, bpe.encode_ordinary(&body)))
        .collect();
    let render = |quota| {
        tokens
            .iter()
            .map(|(id, body)| format!("[{id}] {}", decode_prefix(bpe, body, quota)))
            .collect::<Vec<_>>()
    };
    let mut lo = 1;
    let mut hi = tokens
        .iter()
        .map(|(_, body)| body.len())
        .max()
        .ok_or("empty correspondence")?;
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if count(bpe, &render(mid).join("\n\n")) <= budget {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut rows = render(lo);
    let mut used = count(bpe, &rows.join("\n\n"));
    if used > budget {
        return Err("budget too small for the chronological letter tags".into());
    }
    for (i, (id, body)) in tokens.iter().enumerate().rev() {
        if used == budget {
            break;
        }
        let previous = rows[i].clone();
        for n in (lo + 1..=(lo + budget - used + 3).min(body.len())).rev() {
            rows[i] = format!("[{id}] {}", decode_prefix(bpe, body, n));
            let exact = count(bpe, &rows.join("\n\n"));
            if exact <= budget {
                used = exact;
                break;
            }
            rows[i] = previous.clone();
        }
    }
    Ok(rows.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adjacent_entries_in_one_letter_share_relevance() {
        let docs = [
            ("let101", "See the attached dimensions."),
            ("let102", "The walnut cupboard arrived."),
            ("let102", "Its total height is two metres."),
        ]
        .map(|(source, text)| Document {
            source: source.into(),
            text: text.into(),
        });
        assert_eq!(order(&docs, &["walnut cupboard"]), vec![1, 2, 0]);
    }
}
