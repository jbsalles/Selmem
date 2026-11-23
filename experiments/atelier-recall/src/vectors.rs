use crate::{fixtures::Episode, recall::Passage, save, Result};
use selmem::{encode::embed::cosine, util::sha256::hex};
use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Deserialize)]
pub struct Index {
    model: String,
    vectors: BTreeMap<String, Vec<f32>>,
    #[serde(skip)]
    fingerprint: String,
}

pub fn key(text: &str) -> String {
    hex(text.as_bytes())
}

impl Index {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = fs::read(path)?;
        let mut index: Self = serde_json::from_slice(&raw)?;
        index.fingerprint = hex(&raw);
        let dimension = index.vectors.values().next().map_or(0, Vec::len);
        if index.model.trim().is_empty() || dimension == 0 {
            return Err("the embedding cache needs a model and nonempty vectors".into());
        }
        for (id, vector) in &index.vectors {
            let norm: f32 = vector.iter().map(|value| value * value).sum();
            if vector.len() != dimension || !norm.is_finite() || norm <= 1e-8 {
                return Err(format!("invalid embedding for {id}").into());
            }
        }
        Ok(index)
    }

    pub fn save_provenance(&self, out: &Path) -> Result<()> {
        save(
            &out.join("embeddings-provenance.json"),
            &serde_json::json!({
                "model": self.model,
                "cache_sha256": self.fingerprint,
                "vectors": self.vectors.len(),
            }),
        )
    }

    fn vector(&self, text: &str) -> Result<&[f32]> {
        let key = key(text);
        self.vectors
            .get(&key)
            .map(Vec::as_slice)
            .ok_or_else(|| format!("no cached embedding for {key}").into())
    }

    pub fn ranked(&self, episodes: &[Episode], query: &str) -> Result<Vec<Passage>> {
        let query = self.vector(query)?;
        let mut scored = Vec::with_capacity(episodes.len());
        for episode in episodes {
            scored.push((cosine(query, self.vector(&episode.report)?), episode));
        }
        scored.sort_by(|(left, first), (right, second)| {
            right.total_cmp(left).then(first.id.cmp(&second.id))
        });
        Ok(scored
            .into_iter()
            .map(|(_, episode)| Passage {
                source: episode.id.clone(),
                text: episode.report.clone(),
            })
            .collect())
    }
}
