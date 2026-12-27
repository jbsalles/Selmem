//! Shared snapshot, packing and raw-corpus checks for offline Lifetime readers.
use super::{bm25::Bm25, CoreBPE, PathBuf, Result};
use selmem::{EntityProfile, SelectiveMemory};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};
pub(super) fn read(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub(super) fn save(path: &Path, data: &Value) -> Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(data)?)?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub(super) fn sha(path: &Path) -> Result<String> {
    let mut f = File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let n = f.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

pub(super) fn check_closed(path: &Path) -> Result<()> {
    for suffix in ["-wal", "-journal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        if PathBuf::from(name).try_exists()? {
            return Err(
                "SQLite sidecar found. Close the writer and supply a clean snapshot.".into(),
            );
        }
    }
    Ok(())
}

// The source is never passed to SQLite. The parent of scratch is a fresh,
// private output directory. Never follow or overwrite an existing destination.
pub(super) fn snapshot(source: &Path, scratch: &Path, expected: &str) -> Result<()> {
    check_closed(source)?;
    let mut target = File::options().write(true).create_new(true).open(scratch)?;
    std::io::copy(&mut File::open(source)?, &mut target)?;
    target.sync_all()?;
    check_closed(source)?;
    if sha(scratch)? != expected || sha(source)? != expected {
        return Err("snapshot changed during copy".into());
    }
    Ok(())
}

pub(super) fn open(path: &Path, summary: &Value) -> Result<SelectiveMemory> {
    let book = SelectiveMemory::open_paged(path, EntityProfile::new("lifetime-v1"))?;
    if book.sleep_in_progress()
        || book.clock.jump != 903 * 86400
        || book.clock.now() != 4_102_444_800 + book.clock.jump
        || summary["stored_traces"] != book.store.traces.len()
        || summary["archives"] != book.store.archives.len()
        || summary["axioms"] != book.store.axioms.len()
    {
        return Err("snapshot does not match the final Lifetime state".into());
    }
    Ok(book)
}

// Match the Lifetime packer, including independent ordinal token costs
// and a final exact check of the joined block.
pub(super) fn pack(bpe: &CoreBPE, texts: &[&str], cap: usize) -> (String, usize, Vec<usize>) {
    let mut indices = Vec::new();
    let sep = bpe.encode_ordinary("\n\n").len();
    let mut used = 0;
    for (i, text) in texts.iter().enumerate() {
        if text.trim().is_empty() {
            continue;
        }
        let cost = bpe.encode_ordinary(text).len() + if indices.is_empty() { 0 } else { sep };
        if used + cost <= cap {
            indices.push(i);
            used += cost;
        }
    }
    loop {
        let text = indices
            .iter()
            .map(|&i| texts[i])
            .collect::<Vec<_>>()
            .join("\n\n");
        let n = bpe.encode_ordinary(&text).len();
        if n <= cap {
            return (text, n, indices);
        }
        indices.pop();
    }
}

#[derive(Deserialize)]
struct Event {
    sender: String,
    recipient: String,
    text: String,
}

pub(crate) fn document(line: &str) -> Result<String> {
    let e: Event = serde_json::from_str(line)?;
    let sender = e.sender.trim();
    let recipient = e.recipient.trim();
    Ok(format!(
        "{} to {}: {}",
        if sender.is_empty() {
            "[unknown sender]"
        } else {
            sender
        },
        if recipient.is_empty() {
            "[unknown recipient]"
        } else {
            recipient
        },
        e.text
    ))
}

pub(crate) fn raw_index(replay: &Path, summary: &Value) -> Result<(Bm25, String)> {
    let path = replay.join("../corpus/stream-mixed.jsonl");
    let stream = fs::read_to_string(path)?;
    let hash = format!("{:x}", Sha256::digest(stream.as_bytes()));
    let identity = read(&replay.join("identity.json"))?;
    if identity["stream_sha256"] != hash || identity["events"] != summary["events"] {
        return Err("BM25 stream does not match the Lifetime replay".into());
    }
    let docs = stream.lines().map(document).collect::<Result<Vec<_>>>()?;
    if summary["events"] != docs.len() {
        return Err("incomplete stream".into());
    }
    Ok((Bm25::new(docs), hash))
}
