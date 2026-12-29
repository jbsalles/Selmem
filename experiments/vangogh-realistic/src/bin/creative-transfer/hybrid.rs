// Fixed local semantic baseline. English alphanumeric WordPiece, mean pooling,
// cosine and equal-weight reciprocal rank fusion. No query-specific vocabulary.
use super::*;
use std::collections::HashMap;
#[allow(dead_code)]
#[path = "../../bm25.rs"]
mod lexical;
const FILES: [(&str, &str); 2] = [
    (
        "vocab.txt",
        "1394523a67ddd404a825428018c0582a6998bcfa044ecbcbf1f4d71adb94c61c",
    ),
    (
        "model.safetensors",
        "f65d0f325faadc1e121c319e2faa41170d3fa07d8c89abd48ca5358d9a223de2",
    ),
];

pub fn fetch(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    for (name, sha) in FILES {
        let path = dir.join(name);
        if !path.exists() {
            let url=format!("https://huggingface.co/minishlab/potion-base-8M/resolve/bf8b056651a2c21b8d2565580b8569da283cab23/{name}");
            let output = std::process::Command::new("curl")
                .args([
                    "-q",
                    "-fsSL",
                    "--proto",
                    "=https",
                    "--max-time",
                    "300",
                    &url,
                ])
                .output()?;
            if !output.status.success() || hash(&output.stdout) != sha {
                return Err(format!("download failed or wrong digest for {url}").into());
            }
            fs::write(&path, output.stdout)?;
        }
        if hash(fs::read(&path)?) != sha {
            return Err(format!("invalid {}", path.display()).into());
        }
    }
    Ok(())
}
pub struct Vectors {
    vocab: HashMap<String, usize>,
    data: Vec<f32>,
}
impl Vectors {
    pub fn load(dir: &Path) -> Result<Self> {
        let vocab = fs::read(dir.join(FILES[0].0))?;
        let raw = fs::read(dir.join(FILES[1].0))?;
        if hash(&raw) != FILES[1].1 || hash(&vocab) != FILES[0].1 {
            return Err("embedding checksum mismatch".into());
        }
        // Pinned single F32 tensor with shape [29528,256].
        let offset = 8 + u64::from_le_bytes(raw[..8].try_into()?) as usize;
        let data = raw[offset..]
            .chunks_exact(4)
            .map(|p| f32::from_le_bytes(p.try_into().unwrap()))
            .collect();
        let vocab = std::str::from_utf8(&vocab)?
            .lines()
            .enumerate()
            .map(|(i, w)| (w.to_owned(), i))
            .collect();
        Ok(Self { vocab, data })
    }
    fn embed(&self, text: &str) -> [f32; 256] {
        let mut v = [0f32; 256];
        for word in text
            .to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
        {
            let mut start = 0;
            while start < word.len() {
                let Some((end, &id)) = (start + 1..=word.len()).rev().find_map(|end| {
                    let piece = &word[start..end];
                    let id = if start == 0 {
                        self.vocab.get(piece)
                    } else {
                        self.vocab.get(&format!("##{piece}"))
                    };
                    id.map(|i| (end, i))
                }) else {
                    break;
                };
                for (a, b) in v.iter_mut().zip(&self.data[id * 256..]) {
                    *a += b;
                }
                start = end;
            }
        }
        let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-10);
        v.map(|x| x / norm)
    }
    pub fn raw(&self, docs: &[String], query: &str, notes: [&str; 2]) -> [Value; 2] {
        let index = lexical::Bm25::new(docs.to_vec());
        let rank = index.ranked(query);
        let q = self.embed(query);
        let mut scores: Vec<_> = docs
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let cosine = self.embed(d).iter().zip(q).map(|(a, b)| a * b).sum::<f32>();
                (i, cosine)
            })
            .collect();
        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut fused = vec![0f64; docs.len()];
        for (r, (i, _)) in scores.iter().enumerate() {
            fused[*i] = 1. / (61 + r) as f64;
        }
        let positions: HashMap<_, _> = docs
            .iter()
            .enumerate()
            .map(|(i, s)| (s.as_str(), i))
            .collect();
        for (r, d) in rank.iter().enumerate() {
            fused[positions[d]] += 1. / (61 + r) as f64;
        }
        let mut order: Vec<_> = (0..docs.len()).collect();
        order.sort_by(|&a, &b| fused[b].total_cmp(&fused[a]));
        let pack = |items: Vec<&str>| {
            let mut selected = vec![];
            let mut used = 0;
            for d in items {
                let cost = tokens(d) + 2;
                if used + cost > BUDGET {
                    break;
                }
                used += cost;
                selected.push(d);
            }
            let text = selected.join("\n\n");
            json!({"text":text,"tokens":tokens(&text),"episodes":selected.len(),"slots":notes.map(|s|text.contains(s))})
        };
        [
            pack(rank),
            pack(order.iter().map(|&i| docs[i].as_str()).collect()),
        ]
    }
}
