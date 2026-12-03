use crate::{count, hash, read, save, Result, CUTOFF, EDITION_SHA};
use selmem::{
    Attribution, EncodeInput, EntityProfile, Narrator, RuleNarrator, SelectiveMemory, TraceStatus,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
use tiktoken_rs::CoreBPE;

#[derive(Deserialize)]
pub struct Event {
    pub sender: String,
    pub recipient: String,
    pub text: String,
}

#[derive(Deserialize)]
pub struct Letter {
    pub id: String,
    pub tokens: usize,
    pub events: Vec<Event>,
}

#[derive(Deserialize)]
pub struct Edition {
    pub edition_sha256: String,
    pub letters: Vec<Letter>,
}

impl Edition {
    pub fn open(path: &Path) -> Result<(Self, String)> {
        let raw = fs::read(path)?;
        let edition: Self = serde_json::from_slice(&raw)?;
        if edition.edition_sha256 != EDITION_SHA
            || edition.letters.len() != 903
            || !edition.letters.windows(2).all(|p| p[0].id < p[1].id)
            || !edition.letters.iter().any(|l| l.id == CUTOFF)
            || edition.letters.iter().any(|l| l.events.is_empty())
        {
            return Err("expected the pinned 903-letter export in edition order".into());
        }
        Ok((edition, hash(&raw)))
    }

    pub fn history(&self) -> impl Iterator<Item = &Letter> {
        self.letters.iter().take_while(|l| l.id.as_str() <= CUTOFF)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Document {
    pub id: String,
    pub sources: BTreeSet<String>,
    pub text: String,
}

impl Document {
    pub fn tagged(&self) -> String {
        let ids = self.sources.iter().cloned().collect::<Vec<_>>().join(", ");
        format!("[{ids}] {}", self.text)
    }
}

#[derive(Serialize, Deserialize)]
pub struct Readout {
    pub corpus_sha256: String,
    pub cutoff: String,
    pub letter_count: usize,
    pub source_tokens: usize,
    pub events: usize,
    pub admitted: usize,
    pub nights: usize,
    pub surviving_body_tokens: usize,
    pub documents: Vec<Document>,
}

#[derive(Default)]
struct Origin {
    letter: String,
    inputs: BTreeSet<String>,
}

fn record_lineage(memory: &SelectiveMemory, known: &mut BTreeMap<String, Origin>) {
    for trace in memory.store.traces.values() {
        if trace.channel.verbatim() {
            continue;
        }
        let origin = known.entry(trace.id.clone()).or_default();
        if trace.source.starts_with("let") {
            origin.letter.clone_from(&trace.source);
        }
        origin.inputs.extend(
            trace
                .operations
                .iter()
                .flat_map(|op| op.source_trace_ids.iter().cloned()),
        );
    }
}

fn sources(id: &str, lineage: &BTreeMap<String, Origin>) -> BTreeSet<String> {
    let mut result = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut stack = vec![id];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        if let Some(origin) = lineage.get(id) {
            if !origin.letter.is_empty() {
                result.insert(origin.letter.clone());
            }
            stack.extend(origin.inputs.iter().map(String::as_str));
        }
    }
    result
}

pub fn replay(path: &Path, out: &Path, bpe: &CoreBPE) -> Result<()> {
    if out.exists() {
        return Err("replay requires a fresh output file".into());
    }
    let (edition, corpus_sha256) = Edition::open(path)?;
    let mut memory =
        SelectiveMemory::new(EntityProfile::new("brussels-correspondence")).detach_clock();
    // The shared ranker retrieves by text and lineage, independent of dense cue links.
    memory.store.skip_cue_links = true;
    let mut lineage = BTreeMap::new();
    let (mut events, mut admitted, mut nights) = (0, 0, 0);
    for letter in edition.history() {
        for event in &letter.events {
            let text = format!("{} to {}: {}", event.sender, event.recipient, event.text);
            let mut input = EncodeInput::new(&text);
            input.source = &letter.id;
            input.attribution = Attribution::External;
            admitted += usize::from(memory.live_with(input).kept);
            events += 1;
            if events % 48 == 0 {
                record_lineage(&memory, &mut lineage);
                memory.advance_hours(24.);
                memory.sleep();
                record_lineage(&memory, &mut lineage);
                nights += 1;
            }
            if events % 480 == 0 {
                eprintln!(
                    "Replayed {events} events; {admitted} admitted; {} traces",
                    memory.store.traces.len()
                );
            }
        }
    }
    if events % 48 != 0 {
        record_lineage(&memory, &mut lineage);
        memory.advance_hours(24.);
        memory.sleep();
        nights += 1;
    }
    record_lineage(&memory, &mut lineage);

    let mut documents = Vec::new();
    for trace in memory.store.traces.values().filter(|trace| {
        !trace.suppressed && !trace.channel.verbatim() && trace.status != TraceStatus::Latent
    }) {
        let origin = sources(&trace.id, &lineage);
        let text = RuleNarrator.reconstruct(trace, &Default::default(), "");
        if !origin.is_empty() && !text.trim().is_empty() {
            documents.push(Document {
                id: trace.id.clone(),
                sources: origin,
                text,
            });
        }
    }
    documents.sort_by(|a, b| a.sources.cmp(&b.sources).then(a.id.cmp(&b.id)));
    let surviving_body_tokens = documents.iter().map(|d| count(bpe, &d.text)).sum();
    let readout = Readout {
        corpus_sha256,
        cutoff: CUTOFF.into(),
        letter_count: edition.history().count(),
        source_tokens: edition.history().map(|l| l.tokens).sum(),
        events,
        admitted,
        nights,
        surviving_body_tokens,
        documents,
    };
    save(out, &readout)?;
    println!(
        "{} letters, {events} events, {admitted} admissions, {nights} nights, {surviving_body_tokens} surviving body tokens",
        readout.letter_count
    );
    Ok(())
}

pub fn frozen_readout(path: &Path, corpus_sha256: &str) -> Result<Readout> {
    let memory: Readout = read(path)?;
    if memory.corpus_sha256 != corpus_sha256 || memory.cutoff != CUTOFF {
        return Err("readout does not match the corpus and cutoff".into());
    }
    Ok(memory)
}

pub fn raw(edition: &Edition) -> Vec<Document> {
    edition
        .history()
        .flat_map(|letter| {
            letter.events.iter().enumerate().map(|(i, event)| Document {
                id: format!("{}-{i:03}", letter.id),
                sources: BTreeSet::from([letter.id.clone()]),
                text: format!("{} to {}: {}", event.sender, event.recipient, event.text),
            })
        })
        .collect()
}
