use selmem::{
    Attribution, EncodeInput, EntityProfile, Narrator, RuleNarrator, SelectiveMemory, TraceStatus,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::{file_hash, read, write_new, Result};

pub const CUTOFF: &str = "let830";
pub const EDITION: &str = "54e5513c2e6540946d7bc5a8739d9517b2de987941843204d2ab6ec3ec9a2167";

#[derive(Serialize, Deserialize)]
pub struct Event {
    sender: String,
    recipient: String,
    text: String,
}

impl Event {
    fn tagged_body(&self) -> String {
        format!("{} to {}: {}", self.sender, self.recipient, self.text)
    }
}

#[derive(Serialize, Deserialize)]
pub struct Letter {
    id: String,
    tokens: usize,
    events: Vec<Event>,
}

#[derive(Serialize, Deserialize)]
pub struct Corpus {
    edition_sha256: String,
    letters: Vec<Letter>,
}

impl Corpus {
    pub fn load(path: &Path) -> Result<Self> {
        let corpus: Self = read(path)?;
        if corpus.edition_sha256 != EDITION
            || corpus.letters.len() != 903
            || !corpus.letters.windows(2).all(|p| p[0].id < p[1].id)
            || corpus.letters.iter().any(|letter| letter.events.is_empty())
            || !corpus.letters.iter().any(|letter| letter.id == CUTOFF)
        {
            return Err("expected the pinned 903-letter Van Gogh export in edition order".into());
        }
        Ok(corpus)
    }

    pub fn history(&self) -> impl Iterator<Item = &Letter> {
        self.letters
            .iter()
            .take_while(|letter| letter.id.as_str() <= CUTOFF)
    }

    pub fn raw(&self) -> Vec<Document> {
        self.history()
            .flat_map(|letter| {
                letter.events.iter().map(|event| Document {
                    source: letter.id.clone(),
                    text: event.tagged_body(),
                })
            })
            .collect()
    }
}

// Keep the existing TEI normalization and event boundaries.
#[allow(dead_code)]
mod tei {
    pub(super) fn export(dir: &Path) -> Result<super::Corpus> {
        let (letters, edition_sha256) = letters(dir, &cl100k_base()?)?;
        Ok(super::Corpus {
            edition_sha256,
            letters: letters
                .into_iter()
                .map(|letter| super::Letter {
                    id: letter.id,
                    tokens: letter.tokens,
                    events: letter
                        .events
                        .into_iter()
                        .map(|event| super::Event {
                            sender: event.sender,
                            recipient: event.recipient,
                            text: event.text,
                        })
                        .collect(),
                })
                .collect(),
        })
    }

    include!("../../main.rs");
}

pub fn export(dir: &Path, out: &Path) -> Result<()> {
    write_new(out, &tei::export(dir)?)
}

#[derive(Clone, Debug)]
pub struct Document {
    pub source: String,
    pub text: String,
}

impl Document {
    pub fn tagged(&self) -> String {
        format!("[{}] {}", self.source, self.text.replace('\n', " "))
    }
}

#[derive(Serialize, Deserialize)]
pub struct Trace {
    id: String,
    pub source: String,
    lived: String,
    calendar: String,
    receipt: String,
    scope: String,
}

impl Trace {
    pub fn document(&self, extended: bool) -> Document {
        let mut text = self.lived.clone();
        let passages = [&self.calendar, &self.receipt, &self.scope];
        let count = if extended { passages.len() } else { 1 };
        for passage in &passages[..count] {
            if !passage.is_empty() && !text.contains(passage.as_str()) {
                text.push(' ');
                text.push_str(passage);
            }
        }
        Document {
            source: self.source.clone(),
            text,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Readout {
    pub source_sha256: String,
    pub cutoff: String,
    pub letters: usize,
    pub source_tokens: usize,
    pub events: usize,
    pub admitted: usize,
    pub nights: usize,
    pub traces: Vec<Trace>,
}

pub fn replay(path: &Path, out: &Path) -> Result<()> {
    if out.exists() {
        return Err("replay requires a fresh output file".into());
    }
    let corpus = Corpus::load(path)?;
    let mut memory = SelectiveMemory::new(EntityProfile::new("brussels-correspondence"))
        .detach_clock()
        .use_external_retrieval();
    memory.clock.origin_real = 4_102_444_800;
    memory.clock.scale = 1;
    memory.set_source_passage_retention(true);

    let (mut events, mut admitted, mut nights) = (0, 0, 0);
    for letter in corpus.history() {
        for event in &letter.events {
            let text = event.tagged_body();
            let mut input = EncodeInput::new(&text);
            input.source = &letter.id;
            input.attribution = Attribution::External;
            admitted += usize::from(memory.live_with(input).kept);
            events += 1;
            if events % 48 == 0 {
                memory.advance_hours(24.0);
                memory.sleep();
                nights += 1;
            }
            if events % 480 == 0 {
                eprintln!(
                    "Replayed {events} events, {admitted} admitted, {} traces",
                    memory.store.traces.len()
                );
            }
        }
    }
    if events % 48 != 0 {
        memory.advance_hours(24.0);
        memory.sleep();
        nights += 1;
    }
    let mut traces = Vec::new();
    for trace in memory.store.traces.values().filter(|t| {
        !t.suppressed
            && !t.channel.verbatim()
            && t.status != TraceStatus::Latent
            && t.source.starts_with("let")
    }) {
        let passages = &trace.reality.passages;
        traces.push(Trace {
            id: trace.id.clone(),
            source: trace.source.clone(),
            lived: RuleNarrator.reconstruct(trace, &Default::default(), ""),
            calendar: passages.calendar.clone(),
            receipt: passages.receipt.clone(),
            scope: passages.scoped_rule.clone(),
        });
    }
    traces.sort_by(|a, b| a.source.cmp(&b.source).then(a.id.cmp(&b.id)));
    let out_data = Readout {
        source_sha256: file_hash(path)?,
        cutoff: CUTOFF.into(),
        letters: corpus.history().count(),
        source_tokens: corpus.history().map(|l| l.tokens).sum(),
        events,
        admitted,
        nights,
        traces,
    };
    println!(
        "{} letters, {events} events, {admitted} admissions, {nights} nights, {} surviving traces",
        out_data.letters,
        out_data.traces.len()
    );
    write_new(out, &out_data)
}
