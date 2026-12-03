use crate::{hash, Result};
use roxmltree::{Document, Node};
use selmem::{
    encode::embed::{cosine, Embedder, HashEmbedder},
    EncodeInput, EntityProfile, Narrator, RuleNarrator, SelectiveMemory, TraceStatus,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::Path,
};
use tiktoken_rs::CoreBPE;

const ANCHORS: [(&str, &str); 2] = [
    (
        "let260",
        "The figures were done with a few vigorous strokes with a firm brush — in one go.",
    ),
    (
        "let827",
        "I slashed this green tone all over the sky, and there you are, from a distance it softens the tones by breaking them up.",
    ),
];
const NEUTRAL: &str = "The package was delivered at noon. A receipt was sent by post. The envelope was opened in the morning.";

#[derive(Clone, Deserialize, Serialize)]
pub struct Entry {
    id: String,
    text: String,
}

#[derive(Deserialize, Serialize)]
pub struct History {
    pub edition_files: usize,
    pub source_sha256: String,
    pub passages: Vec<Entry>,
    pub admitted: usize,
    pub nights: usize,
    pub reserved: [Entry; 2],
    pub retained: Vec<Entry>,
    pub omitted_anchor_derivatives: usize,
}

fn text_node(node: Node<'_, '_>, out: &mut String) {
    if node.is_text() {
        out.push_str(node.text().unwrap_or(""));
        return;
    }
    match node.tag_name().name() {
        "note" | "figure" | "figDesc" | "ptr" | "del" | "fw" => return,
        "lb" | "pb" | "space" => out.push(' '),
        "choice" => {
            if let Some(child) = node
                .children()
                .find(|n| n.has_tag_name("corr") || n.has_tag_name("reg"))
                .or_else(|| node.children().find(Node::is_element))
            {
                text_node(child, out);
            }
            return;
        }
        _ => {}
    }
    for child in node.children() {
        text_node(child, out);
    }
}

fn corpus(dir: &Path) -> Result<(usize, String, Vec<Entry>)> {
    let mut paths = fs::read_dir(dir)?
        .map(|p| p.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    paths.retain(|p| {
        p.extension().is_some_and(|ext| ext == "xml")
            && p.file_stem()
                .is_some_and(|name| name.to_string_lossy().starts_with("let"))
    });
    paths.sort();
    let mut passages = Vec::new();
    let mut identities = String::new();
    for path in &paths {
        let letter = path.file_stem().unwrap().to_string_lossy();
        let xml = fs::read_to_string(path)?;
        identities.push_str(&format!("{letter}:{}\n", hash(xml.as_bytes())));
        let doc = Document::parse(&xml)?;
        let authored = doc.descendants().any(|n| {
            n.has_tag_name("correspAction")
                && n.attribute("type") == Some("sent")
                && n.children()
                    .any(|s| s.has_tag_name("rs") && s.text() == Some("Vincent van Gogh"))
        });
        if !authored {
            continue;
        }
        let english_body = |kind| {
            doc.descendants().find(|n| {
                n.has_tag_name("div")
                    && n.attribute("type") == Some(kind)
                    && n.attribute(("http://www.w3.org/XML/1998/namespace", "lang")) == Some("en")
            })
        };
        let body = english_body("translation")
            .or_else(|| english_body("original"))
            .ok_or_else(|| format!("{letter}: expected an English body"))?;
        let paragraphs: Vec<_> = body
            .descendants()
            .filter(|n| {
                n.has_tag_name("p")
                    && !n
                        .ancestors()
                        .skip(1)
                        .any(|a| matches!(a.tag_name().name(), "p" | "note" | "figure"))
            })
            .enumerate()
            .map(|(i, p)| {
                let mut text = String::new();
                text_node(p, &mut text);
                Entry {
                    id: format!("{letter}-p{i:03}"),
                    text: text.split_whitespace().collect::<Vec<_>>().join(" "),
                }
            })
            .collect();
        if let Some((id, excerpt)) = ANCHORS.iter().find(|(id, _)| *id == letter) {
            let p = paragraphs
                .iter()
                .find(|p| p.text.contains(excerpt))
                .ok_or_else(|| {
                    format!("{letter}: missing exact observation in the pinned edition")
                })?;
            passages.push(Entry {
                id: format!("{id}/{}", p.id),
                text: (*excerpt).into(),
            });
            continue;
        }
        let eligible: Vec<_> = paragraphs
            .into_iter()
            .filter(|p| (12..=85).contains(&p.text.split_whitespace().count()))
            .collect();
        // At most two whole paragraphs spanning each letter, selected before
        // access to any commission. Source IDs remain outside actor prompts.
        let n = eligible.len();
        for (i, mut p) in eligible.into_iter().enumerate() {
            if i == n / 4 || i == n * 3 / 4 {
                p.text = p
                    .text
                    .replace("Vincent van Gogh", "the painter")
                    .replace("Van Gogh", "the painter");
                passages.push(p);
            }
        }
    }
    Ok((paths.len(), hash(identities.as_bytes()), passages))
}

fn record_derivatives(memory: &SelectiveMemory, related: &mut BTreeSet<String>) {
    loop {
        let n = related.len();
        let grown: Vec<_> = memory
            .store
            .traces
            .values()
            .filter(|t| {
                t.operations
                    .iter()
                    .flat_map(|op| &op.source_trace_ids)
                    .any(|id| related.contains(id))
            })
            .map(|t| t.id.clone())
            .collect();
        related.extend(grown);
        if related.len() == n {
            break;
        }
    }
}

pub fn prepare(dir: &Path) -> Result<History> {
    let (edition_files, source_sha256, passages) = corpus(dir)?;
    for (letter, _) in ANCHORS {
        if !passages
            .iter()
            .any(|p| p.id.starts_with(&format!("{letter}/")))
        {
            return Err(format!("expected source letter {letter}").into());
        }
    }
    eprintln!(
        "Loaded {} preselected passages from {edition_files} edition files",
        passages.len()
    );
    let mut mem = SelectiveMemory::new(EntityProfile::new("artist")).detach_clock();
    let mut pinned = Vec::new();
    let mut related = BTreeSet::new();
    let mut admitted = 0;
    let mut nights = 0;
    for (i, p) in passages.iter().enumerate() {
        let decision = if p.id.contains('/') {
            let mut input = EncodeInput::observed(&p.text, &p.id);
            input.source = &p.id;
            input.utility = 1.;
            input.self_relevance = 1.;
            input.arousal = 0.8;
            let d = mem.live_with_observed_excerpt(input, &p.text)?;
            let id = d
                .trace_id
                .clone()
                .ok_or_else(|| format!("observation {} rejected", p.id))?;
            if !mem.pin(&id) {
                return Err(format!("cannot reserve observation {}", p.id).into());
            }
            related.insert(id.clone());
            pinned.push((id, p));
            d
        } else {
            let mut input = EncodeInput::new(&p.text);
            input.source = &p.id;
            mem.live_with(input)
        };
        admitted += usize::from(decision.kept);
        if (i + 1) % 48 == 0 || i + 1 == passages.len() {
            record_derivatives(&mem, &mut related);
            mem.advance_hours(24.);
            nights += 1;
            if nights % 4 == 0 {
                mem.sleep_deep();
            } else {
                mem.sleep();
            }
            record_derivatives(&mem, &mut related);
        }
        if (i + 1) % 240 == 0 {
            eprintln!("Replayed {}/{} passages", i + 1, passages.len());
        }
    }
    let narrator = RuleNarrator;
    let render = |t| narrator.reconstruct(t, &Default::default(), "");
    let mut reserved = Vec::new();
    for (id, p) in &pinned {
        let t = mem
            .store
            .traces
            .get(id)
            .ok_or("reserved trace did not survive")?;
        let text = render(t);
        if t.suppressed || text != p.text {
            return Err(format!("reserved observation {} is no longer intact", p.id).into());
        }
        reserved.push(Entry {
            id: p.id.clone(),
            text,
        });
    }
    let mut retained = Vec::new();
    let mut omitted_anchor_derivatives = 0;
    for t in mem
        .store
        .traces
        .values()
        .filter(|t| !t.suppressed && !t.channel.verbatim() && t.status != TraceStatus::Latent)
    {
        let text = render(t);
        if related.contains(&t.id) || ANCHORS.iter().any(|(_, s)| text.contains(s)) {
            omitted_anchor_derivatives += usize::from(!pinned.iter().any(|(id, _)| *id == t.id));
            continue;
        }
        if !text.trim().is_empty() {
            retained.push(Entry {
                id: t.source.clone(),
                text,
            });
        }
    }
    retained.sort_by(|a, b| (&a.id, &a.text).cmp(&(&b.id, &b.text)));
    Ok(History {
        edition_files,
        source_sha256,
        passages,
        admitted,
        nights,
        reserved: reserved
            .try_into()
            .map_err(|_| "expected two reserved traces")?,
        retained,
        omitted_anchor_derivatives,
    })
}

pub fn tokens(bpe: &CoreBPE, text: &str) -> usize {
    bpe.encode_ordinary(text).len()
}

pub fn across_history(entries: &[Entry]) -> Vec<&Entry> {
    let mut order = Vec::with_capacity(entries.len());
    let mut ranges = VecDeque::new();
    ranges.push_back(0..entries.len());
    while let Some(range) = ranges.pop_front() {
        if range.is_empty() {
            continue;
        }
        let middle = range.start + range.len() / 2;
        order.push(&entries[middle]);
        ranges.extend([range.start..middle, middle + 1..range.end]);
    }
    order
}

fn join(entries: &[&str]) -> String {
    entries.join("\n\n")
}

pub fn packet<'a>(
    bpe: &CoreBPE,
    anchors: &'a [Entry; 2],
    pool: impl IntoIterator<Item = &'a Entry>,
    budget: usize,
) -> Vec<&'a str> {
    let mut entries: Vec<_> = anchors.iter().map(|a| a.text.as_str()).collect();
    let mut seen: BTreeSet<_> = entries.iter().copied().collect();
    for e in pool {
        if seen.insert(e.text.as_str()) {
            entries.push(e.text.as_str());
            let length = tokens(bpe, &join(&entries));
            if length > budget {
                entries.pop();
            } else if budget - length <= 8 {
                break;
            }
        }
    }
    entries
}

pub fn intact_and_ablated(bpe: &CoreBPE, entries: &[&str]) -> Result<[String; 2]> {
    let intact = join(entries);
    let wanted = tokens(bpe, &intact);
    for ending in [
        "The parcel arrived.",
        "The next parcel arrived.",
        "The next parcel arrived today.",
        "The next parcel arrived later that day.",
    ] {
        let neutral = format!("{NEUTRAL} {ending}");
        let mut modified = entries.to_vec();
        modified[1] = &neutral;
        let candidate = join(&modified);
        if tokens(bpe, &candidate) == wanted {
            return Ok([intact, candidate]);
        }
    }
    Err("could not replace the second source with an equal-token neutral entry".into())
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.len() > 2)
        .map(str::to_lowercase)
        .collect()
}

fn ranks(scores: &[f32]) -> Vec<usize> {
    let mut indices: Vec<_> = (0..scores.len()).collect();
    indices.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]).then(a.cmp(&b)));
    indices
}

#[derive(Deserialize)]
pub struct Embeddings {
    pub model: String,
    vectors: BTreeMap<String, Vec<f32>>,
}

impl Embeddings {
    fn vector(&self, text: &str) -> Result<&[f32]> {
        let id = hash(text.as_bytes());
        self.vectors
            .get(&id)
            .filter(|v| {
                !v.is_empty() && v.iter().all(|n| n.is_finite()) && v.iter().any(|n| *n != 0.)
            })
            .map(Vec::as_slice)
            .ok_or_else(|| format!("missing or invalid embedding for {id}").into())
    }
}

pub fn rag<'a>(
    passages: &'a [Entry],
    query: &str,
    embeddings: Option<&Embeddings>,
) -> Result<Vec<&'a Entry>> {
    let docs: Vec<_> = passages.iter().map(|p| words(&p.text)).collect();
    let n = docs.len() as f32;
    let mean = docs.iter().map(Vec::len).sum::<usize>() as f32 / n;
    let mut lexical = vec![0.; docs.len()];
    for term in words(query).into_iter().collect::<BTreeSet<_>>() {
        let df = docs.iter().filter(|d| d.contains(&term)).count() as f32;
        let idf = (1. + (n - df + 0.5) / (df + 0.5)).ln();
        for (score, doc) in lexical.iter_mut().zip(&docs) {
            let tf = doc.iter().filter(|s| **s == term).count() as f32;
            *score += idf * tf * 2.2 / (tf + 1.2 * (0.25 + 0.75 * doc.len() as f32 / mean));
        }
    }
    let dense = if let Some(e) = embeddings {
        let q = e.vector(query)?;
        passages
            .iter()
            .map(|p| {
                let v = e.vector(&p.text)?;
                if v.len() != q.len() {
                    return Err("embedding dimensions differ".into());
                }
                Ok(cosine(v, q))
            })
            .collect::<Result<Vec<_>>>()?
    } else {
        let q = HashEmbedder.embed(query);
        passages
            .iter()
            .map(|p| cosine(&HashEmbedder.embed(&p.text), &q))
            .collect()
    };
    let mut fused = vec![0.; docs.len()];
    for scores in [&lexical, &dense] {
        for (i, index) in ranks(scores).into_iter().enumerate() {
            fused[index] += 1. / (61. + i as f32);
        }
    }
    Ok(ranks(&fused).into_iter().map(|i| &passages[i]).collect())
}

pub fn embedding_texts(
    history: &History,
    briefs: impl IntoIterator<Item = String>,
) -> BTreeMap<String, String> {
    history
        .passages
        .iter()
        .map(|p| p.text.clone())
        .chain(briefs)
        .map(|text| (hash(text.as_bytes()), text))
        .collect()
}
