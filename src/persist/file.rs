use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::Path;

use crate::core::model::{
    Attribution, AxiomLayer, Channel, DriftEvent, DriftKind, EvidenceOrigin, IdentityAxiom,
    MemoryOperation, MemoryTrace, Mood, SchemaCenter, TraceStatus,
};
use crate::core::profile::EntityProfile;
use crate::core::store::MemoryStore;
use crate::persist::snapshot::{
    assemble_archive, assemble_axiom, assemble_drift, assemble_mood, assemble_trace, channel_token,
    drift_token, layer_token, parse_layer_token, profile_from_params, profile_params_line,
    status_token, Snapshot,
};

const MAGIC: &str = "SELMEM1";

pub fn save(
    path: &Path,
    profile: &EntityProfile,
    mood: &Mood,
    store: &MemoryStore,
    clock_jump: u64,
    clock_scale: u32,
    clock_detached: bool,
    clock_origin: u64,
    cut: &crate::core::model::OrganCut,
) -> io::Result<()> {
    if store.sleep_progress.as_ref().is_some_and(|p| p.scheduled) {
        return Err(io::Error::other(
            "complete scheduled SQLite sleep before exporting a file snapshot",
        ));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let tmp = std::path::PathBuf::from(name);
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let mut w = File::options().write(true).create_new(true).open(&tmp)?;
    let _cleanup = Cleanup(tmp.clone());
    {
        writeln!(w, "{MAGIC}")?;
        write_profile(&mut w, profile)?;
        writeln!(w, "profile-name")?;
        write_blob(&mut w, &profile.name)?;
        writeln!(w, "mood {} {} {}", mood.valence, mood.arousal, mood.disgust)?;

        writeln!(w, "archives {}", store.archives.len())?;
        for a in store.archives.values() {
            match (a.released_from.as_deref(), a.released_at) {
                (Some(from), Some(at)) => writeln!(
                    w,
                    "archive {} {} released {} {}",
                    a.id, a.created_at, at, from
                )?,
                _ => writeln!(w, "archive {} {}", a.id, a.created_at)?,
            }
            write_blob(&mut w, &a.source)?;
            write_blob(&mut w, &a.verbatim)?;
            writeln!(w, "archive-core")?;
            write_blob(&mut w, &a.core)?;
        }

        writeln!(w, "traces {}", store.traces.len())?;
        for t in store.traces.values() {
            write_trace(&mut w, t)?;
        }

        writeln!(w, "axioms {}", store.axioms.len())?;
        for a in store.axioms.values() {
            write_axiom(&mut w, a)?;
        }

        writeln!(w, "centers {}", store.centers.len())?;
        let mut centers: Vec<_> = store.centers.values().collect();
        centers.sort_by(|a, b| a.schema.cmp(&b.schema));
        for c in centers {
            write_center(&mut w, c)?;
        }

        let mut pairs = Vec::new();
        for (src, dsts) in &store.edges {
            for dst in dsts {
                if src < dst {
                    pairs.push((src.clone(), dst.clone()));
                }
            }
        }
        writeln!(w, "edges {}", pairs.len())?;
        for (src, dst) in pairs {
            writeln!(w, "edge {src} {dst}")?;
        }
        match store.last_deep_at {
            Some(ts) => writeln!(w, "deep {ts}")?,
            None => writeln!(w, "deep -")?,
        }
        writeln!(w, "refused {}", store.merges_refused)?;
        writeln!(w, "pending {}", store.pending_night.len())?;
        for id in &store.pending_night {
            writeln!(w, "pend {id}")?;
        }
        if let Some(progress) = &store.sleep_progress {
            writeln!(w, "sleep-progress {}", progress.encode())?;
        }
        if let Some(cursor) = &store.rewrite_cursor {
            writeln!(w, "rewrite-cursor {cursor}")?;
        }
        writeln!(
            w,
            "clock {clock_jump} {clock_scale} {} {clock_origin}",
            if clock_detached { 1 } else { 0 }
        )?;
        writeln!(
            w,
            "cut {} {} {} {} {} {} {} {} {}",
            flag(cut.reconsolidate),
            flag(cut.ground),
            flag(cut.ladder),
            flag(cut.reconstruct),
            flag(cut.util_to_strength),
            flag(cut.merge_support_veto),
            flag(cut.support_signal),
            flag(cut.schema_prototype),
            flag(cut.self_cues),
        )?;
        writeln!(w, "embedding-space")?;
        write_blob(&mut w, store.embedding_space.as_deref().unwrap_or(""))?;
        writeln!(w, "normative {}", store.normative.pack())?;
        let creative = store.creative.header();
        if !creative.is_empty() {
            writeln!(w, "creative-dynamics {creative}")?;
            let mut rows: Vec<_> = store.creative.ideas.iter().collect();
            rows.sort_by_key(|(id, _)| *id);
            for (_, h) in rows {
                writeln!(w, "creative-hypothesis {}", h.encode())?;
            }
            let mut trials: Vec<_> = store.creative.trials.iter().collect();
            trials.sort_by_key(|(id, _)| *id);
            for (id, v) in trials {
                writeln!(w, "creative-trial {id} {v}")?;
            }
            writeln!(w, "creative-end")?;
        }
        writeln!(w, "associations {}", store.associations.encode())?;
        writeln!(
            w,
            "observation-evidence {}",
            store.observation_evidence.encode()
        )?;
        writeln!(w, "measures {}", store.measures.len())?;
        for (id, label) in &store.measures {
            writeln!(w, "measure {id} {label}")?;
        }
        w.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    #[cfg(unix)]
    File::open(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?
    .sync_all()?;
    Ok(())
}

pub fn load(path: &Path) -> io::Result<Snapshot> {
    let mut r = BufReader::new(File::open(path)?);
    let magic = read_line(&mut r)?;
    if magic != MAGIC {
        return fail(format!("fichier inconnu: {magic}"));
    }
    let mut profile = read_profile(&mut r)?;
    if next_line_starts_with(&mut r, "profile-name")? {
        read_line(&mut r)?;
        profile.name = read_blob(&mut r)?;
    }
    let mood = parse_mood(&read_line(&mut r)?)?;

    let mut store = MemoryStore::new();
    // An unmarked legacy book retains its original behavior.
    store
        .creative
        .configure(crate::MemoryProfile::Minimal, Default::default());
    store.embedding_space = None;
    let n_arch = parse_count(&read_line(&mut r)?, "archives")?;
    for _ in 0..n_arch {
        let header = read_line(&mut r)?;
        let p: Vec<&str> = header.split_whitespace().collect();
        if p.len() < 3 || p[0] != "archive" {
            return fail("malformed archive");
        }
        let source = read_blob(&mut r)?;
        let verbatim = read_blob(&mut r)?;
        let id = p[1].to_string();
        let mut rec = assemble_archive(id.clone(), parse_u64(p[2])?, source, verbatim);
        if p.len() >= 6 && p[3] == "released" {
            rec.released_at = parse_u64(p[4]).ok();
            rec.released_from = Some(p[5].to_string());
        }
        if next_line_starts_with(&mut r, "archive-core")? {
            read_line(&mut r)?;
            rec.core = read_blob(&mut r)?;
        }
        store.archives.insert(id, rec);
    }

    let n_tr = parse_count(&read_line(&mut r)?, "traces")?;
    for _ in 0..n_tr {
        let t = read_trace(&mut r)?;
        store.traces.insert(t.id.clone(), t);
    }

    let n_ax = parse_count(&read_line(&mut r)?, "axioms")?;
    for _ in 0..n_ax {
        let (mut a, legacy) = read_axiom(&mut r)?;
        if legacy {
            crate::persist::snapshot::recover_legacy_axiom_context(&mut a, &store.traces);
        }
        store.axioms.insert(a.id.clone(), a);
    }

    let after_ax = read_line(&mut r)?;
    let edges_header = if let Some(rest) = after_ax.strip_prefix("centers ") {
        let n_c: usize = rest.parse().map_err(invalid)?;
        for _ in 0..n_c {
            let c = read_center(&mut r)?;
            store.centers.insert(c.schema.clone(), c);
        }
        read_line(&mut r)?
    } else {
        after_ax
    };
    let n_ed = parse_count(&edges_header, "edges")?;
    for _ in 0..n_ed {
        let line = read_line(&mut r)?;
        let p: Vec<&str> = line.split_whitespace().collect();
        if p.len() != 3 || p[0] != "edge" {
            return fail("malformed edge");
        }
        store.link(p[1], p[2]);
    }

    match read_line(&mut r) {
        Ok(line) => {
            if let Some(rest) = line.strip_prefix("deep ") {
                if rest != "-" {
                    store.last_deep_at = rest.parse().ok();
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {}
        Err(e) => return Err(e),
    }
    match read_line(&mut r) {
        Ok(line) => {
            if let Some(rest) = line.strip_prefix("refused ") {
                store.merges_refused = rest.trim().parse().unwrap_or(0);
            }
        }
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {}
        Err(e) => return Err(e),
    }
    match read_line(&mut r) {
        Ok(line) => {
            if let Some(rest) = line.strip_prefix("pending ") {
                let n: usize = rest.trim().parse().unwrap_or(0);
                for _ in 0..n {
                    let pend = read_line(&mut r)?;
                    if let Some(id) = pend.strip_prefix("pend ") {
                        store.pending_night.push(id.to_string());
                    }
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {}
        Err(e) => return Err(e),
    }
    let mut clock_jump = 0u64;
    let mut clock_scale = 24u32;
    let mut clock_detached = false;
    let mut clock_origin = 0u64;
    let mut cut = crate::core::model::OrganCut::full();
    loop {
        match read_line(&mut r) {
            Ok(line) => {
                if let Some(rest) = line.strip_prefix("sleep-progress ") {
                    store.sleep_progress = crate::dream::incremental::SleepProgress::decode(rest)?;
                } else if let Some(rest) = line.strip_prefix("rewrite-cursor ") {
                    store.rewrite_cursor = Some(rest.to_string());
                } else if let Some(rest) = line.strip_prefix("clock ") {
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    if p.len() >= 3 {
                        clock_jump = p[0].parse().unwrap_or(0);
                        clock_scale = p[1].parse().unwrap_or(24);
                        clock_detached = p[2] == "1";
                        if p.len() >= 4 {
                            clock_origin = p[3].parse().unwrap_or(0);
                        }
                    }
                } else if line == "embedding-space" {
                    store.embedding_space = empty_none(read_blob(&mut r)?);
                } else if let Some(rest) = line.strip_prefix("normative ") {
                    store.normative =
                        crate::normative::NormativeMemory::unpack(rest).map_err(invalid)?;
                } else if let Some(header) = line.strip_prefix("creative-dynamics ") {
                    loop {
                        let item = read_line(&mut r)?;
                        if item == "creative-end" {
                            break;
                        }
                        if let Some(raw) = item.strip_prefix("creative-hypothesis ") {
                            let h = crate::CreativeHypothesis::decode(raw)?;
                            if store.creative.ideas.len() >= crate::core::creative::MAX_IDEAS
                                || store.creative.ideas.insert(h.key(), h).is_some()
                            {
                                return Err(invalid("invalid creative hypothesis"));
                            }
                        } else if let Some(raw) = item.strip_prefix("creative-trial ") {
                            let (id, v) = raw
                                .split_once(' ')
                                .ok_or_else(|| invalid("invalid trial"))?;
                            if store.creative.trials.len() >= crate::core::creative::MAX_TRIALS
                                || store.creative.trials.insert(id.into(), v.into()).is_some()
                            {
                                return Err(invalid("invalid creative trial"));
                            }
                        } else {
                            return Err(invalid("invalid creative state"));
                        }
                    }
                    store.creative.restore(header)?;
                } else if let Some(rest) = line.strip_prefix("associations ") {
                    store.associations =
                        crate::core::association::AssociationGraph::decode(rest)
                            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                } else if let Some(rest) = line.strip_prefix("observation-evidence ") {
                    store.observation_evidence =
                        crate::core::evidence::ObservationEvidence::decode(rest)
                            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                } else if let Some(rest) = line.strip_prefix("measures ") {
                    let n: usize = rest.trim().parse().unwrap_or(0);
                    for _ in 0..n {
                        let row = read_line(&mut r)?;
                        let mut p = row.split_whitespace();
                        if p.next() == Some("measure") {
                            if let (Some(id), Some(label)) = (p.next(), p.next()) {
                                store.measures.push((id.to_string(), label.to_string()));
                            }
                        }
                    }
                } else if let Some(rest) = line.strip_prefix("cut ") {
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    if p.len() >= 6 {
                        cut.reconsolidate = p[0] == "1";
                        cut.ground = p[1] == "1";
                        cut.ladder = p[2] == "1";
                        cut.reconstruct = p[3] == "1";
                        cut.util_to_strength = p[4] == "1";
                        cut.merge_support_veto = p[5] == "1";
                        if let Some(v) = p.get(6) {
                            cut.support_signal = *v == "1";
                        }
                        if let Some(v) = p.get(7) {
                            cut.schema_prototype = *v == "1";
                        }
                        if let Some(v) = p.get(8) {
                            cut.self_cues = *v == "1";
                        }
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e),
        }
    }

    crate::persist::bump_id_counter(&store);
    Ok(Snapshot {
        profile,
        mood,
        store,
        clock_jump,
        clock_scale,
        clock_detached,
        clock_origin,
        cut,
    })
}

fn flag(on: bool) -> u8 {
    if on {
        1
    } else {
        0
    }
}

fn write_profile(w: &mut impl Write, p: &EntityProfile) -> io::Result<()> {
    writeln!(w, "profile {}", p.name.replace(' ', "_"))?;
    writeln!(w, "params {}", profile_params_line(p))
}

fn read_profile(r: &mut impl BufRead) -> io::Result<EntityProfile> {
    let name_line = read_line(r)?;
    let name = name_line
        .strip_prefix("profile ")
        .ok_or_else(|| invalid("profile manquant"))?
        .to_string();
    let raw = read_line(r)?;
    let rest = raw
        .strip_prefix("params ")
        .ok_or_else(|| invalid("params manquants"))?;
    let n: Vec<f32> = rest
        .split_whitespace()
        .map(|s| s.parse::<f32>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(invalid)?;
    if n.len() < 18 {
        return fail("params incomplets");
    }
    profile_from_params(name, &n).ok_or_else(|| invalid("params incomplets"))
}

fn write_trace(w: &mut impl Write, t: &MemoryTrace) -> io::Result<()> {
    writeln!(
        w,
        "trace {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
        t.id,
        channel_token(t.channel),
        status_token(t.status),
        t.valence.clamp(-1.0, 1.0),
        t.arousal.clamp(0.0, 1.0),
        t.disgust.clamp(0.0, 1.0),
        t.self_relevance.clamp(0.0, 1.0),
        t.fidelity.clamp(0.0, 1.0),
        t.permanence.clamp(0.0, 1.0),
        t.rehearsals,
        t.access.clamp(0.0, 1.0),
        t.salience_at_encode,
        t.created_at,
        t.cues.len(),
        t.self_congruence.clamp(0.0, 1.0),
        t.confidence.clamp(0.0, 1.0),
        if t.suppressed { 1 } else { 0 }
    )?;
    writeln!(
        w,
        "meta {} {} {}",
        opt(t.last_recalled_at),
        opt(t.last_consolidated_at),
        t.drifts.len()
    )?;
    write_blob(w, t.schema.as_deref().unwrap_or(""))?;
    write_blob(w, t.archive_id.as_deref().unwrap_or(""))?;
    write_blob(w, &t.gist)?;
    for c in &t.cues {
        write_blob(w, c)?;
    }
    for d in &t.drifts {
        writeln!(
            w,
            "drift {} {} {} {} {}",
            drift_token(d.kind),
            d.at,
            d.fidelity_delta,
            d.valence_delta,
            d.disgust_delta
        )?;
        write_blob(w, &d.note)?;
    }
    write!(w, "embed {}", t.embedding.len())?;
    for x in &t.embedding {
        write!(w, " {x}")?;
    }
    writeln!(w)?;
    write_blob(w, &t.core)?;
    writeln!(w, "anchor {}", t.anchor.clamp(0.0, 1.0))?;
    writeln!(w, "detach {}", t.detach_strikes)?;
    writeln!(w, "attr {}", t.attribution.token())?;
    writeln!(
        w,
        "stake {} {} {} {} {}",
        t.stake_kind.token(),
        t.bearer.token(),
        t.loss_kind.token(),
        "-",
        t.absence.map(|a| a.token()).unwrap_or("-")
    )?;
    writeln!(w, "stake-mark")?;
    write_blob(w, &t.stake_mark)?;
    writeln!(w, "ops {}", t.operations.len())?;
    for op in &t.operations {
        writeln!(
            w,
            "op {} {} {} {} {}",
            op.kind.replace(' ', "_"),
            op.at,
            op.confidence,
            op.origin.token(),
            "-"
        )?;
        writeln!(w, "op-center")?;
        write_blob(w, op.source_center.as_deref().unwrap_or(""))?;
        write_blob(w, &op.before)?;
        write_blob(w, &op.after)?;
        write_blob(w, &op.source_trace_ids.join("\t"))?;
        write_blob(w, &op.source_axiom_ids.join("\t"))?;
    }
    writeln!(
        w,
        "interpretation {} {}",
        t.interpretation.valence, t.interpretation.confidence
    )?;
    write_blob(w, &t.interpretation.statement)?;
    writeln!(w, "sem {} {}", t.semantic.polarity, t.semantic.confidence)?;
    write_blob(w, &t.semantic.claim)?;
    write_blob(w, &t.semantic.entities.join("\t"))?;
    write_blob(w, &t.semantic.actions.join("\t"))?;
    writeln!(w, "real {}", if t.reality.verifiable { 1 } else { 0 })?;
    write_blob(w, &t.reality.claim)?;
    writeln!(w, "observation")?;
    write_blob(w, t.observation_id.as_deref().unwrap_or(""))?;
    if !t.reality.passages.is_empty() {
        writeln!(w, "source-passages")?;
        write_blob(w, &t.reality.passages.pack())?;
    }
    writeln!(w, "source")?;
    write_blob(w, &t.source)?;
    writeln!(w, "personal-v3")?;
    write_blob(w, &t.personal.pack())?;
    Ok(())
}

fn read_trace(r: &mut (impl BufRead + Seek)) -> io::Result<MemoryTrace> {
    let header = read_line(r)?;
    let p: Vec<&str> = header.split_whitespace().collect();
    if p.len() < 15 || p[0] != "trace" {
        return fail(format!("malformed trace: {header}"));
    }
    let cue_n: usize = p[14].parse().map_err(invalid)?;
    let meta = read_line(r)?;
    let m: Vec<&str> = meta.split_whitespace().collect();
    if m.len() < 4 || m[0] != "meta" {
        return fail("missing trace meta");
    }
    let schema = empty_none(read_blob(r)?);
    let archive_id = empty_none(read_blob(r)?);
    let gist = read_blob(r)?;
    let mut cues = Vec::with_capacity(cue_n);
    for _ in 0..cue_n {
        cues.push(read_blob(r)?);
    }
    let drift_n: usize = m[3].parse().map_err(invalid)?;
    let mut drifts = Vec::with_capacity(drift_n);
    for _ in 0..drift_n {
        drifts.push(read_drift(r)?);
    }
    let embedding = {
        let line = read_line(r).unwrap_or_default();
        if let Some(rest) = line.strip_prefix("embed ") {
            rest.split_whitespace()
                .skip(1)
                .filter_map(|s| s.parse().ok())
                .collect()
        } else {
            Vec::new()
        }
    };
    let core = read_blob(r)?;
    let anchor = {
        let line = read_line(r).unwrap_or_default();
        line.strip_prefix("anchor ")
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0.0)
    };
    let detach_strikes = {
        let line = read_line(r).unwrap_or_default();
        line.strip_prefix("detach ")
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    };
    let attribution = if next_line_starts_with(r, "attr ")? {
        let line = read_line(r).unwrap_or_default();
        let token = line.strip_prefix("attr ").unwrap_or("").trim();
        match token {
            "none" | "external" | "internal" => Attribution::parse(token),
            _ => return fail(format!("attr inconnu: {token}")),
        }
    } else if p.len() >= 17
        || next_line_starts_with(r, "ops ")?
        || next_line_starts_with(r, "sem ")?
        || next_line_starts_with(r, "real ")?
    {
        // Post-P1 file that omitted the line. None is a written legacy value, not a default.
        return fail("attr manquant");
    } else {
        Attribution::None
    };
    let stake_line = if next_line_starts_with(r, "stake ")? {
        Some(read_line(r)?)
    } else {
        None
    };
    let self_congruence = if p.len() >= 16 {
        p[15].parse().unwrap_or(0.5)
    } else {
        0.5
    };
    let mut trace = assemble_trace(
        p[1].to_string(),
        gist,
        core,
        parse_f(p[4])?,
        parse_f(p[5])?,
        parse_f(p[6])?,
        parse_f(p[7])?,
        self_congruence,
        schema,
        parse_ch(p[2])?,
        archive_id,
        parse_u64(p[13])?,
        parse_opt(m[1])?,
        parse_opt(m[2])?,
        parse_f(p[8])?,
        parse_f(p[9])?,
        p[10].parse().map_err(invalid)?,
        parse_f(p[11])?,
        parse_st(p[3])?,
        parse_f(p[12])?,
        embedding,
        anchor,
        detach_strikes,
        cues,
        drifts,
        attribution,
        if p.len() >= 17 {
            p[16].parse().unwrap_or(1.0)
        } else {
            1.0
        },
        p.get(17).map(|s| *s == "1").unwrap_or(false),
    );
    if let Some(line) = stake_line {
        let bits: Vec<&str> = line.split_whitespace().collect();
        if bits.len() >= 5 {
            trace.stake_kind = crate::core::model::StakeKind::parse(bits[1]);
            trace.bearer = crate::core::model::Bearer::parse(bits[2]);
            trace.loss_kind = crate::core::model::LossKind::parse(bits[3]);
            if bits[4] != "-" {
                trace.stake_mark = bits[4].to_string();
            }
            trace.absence =
                crate::core::model::AbsenceKind::parse(bits.get(5).copied().unwrap_or("-"));
        }
    } else {
        let (k, b, l, m, a) = crate::core::model::derive_stake(&trace.gist);
        trace.stake_kind = k;
        trace.bearer = b;
        trace.loss_kind = l;
        trace.stake_mark = m;
        trace.absence = a;
    }
    if next_line_starts_with(r, "stake-mark")? {
        read_line(r)?;
        trace.stake_mark = read_blob(r)?;
    }
    if next_line_starts_with(r, "ops ")? {
        let line = read_line(r).unwrap_or_default();
        let n: usize = line
            .strip_prefix("ops ")
            .unwrap_or("0")
            .trim()
            .parse()
            .unwrap_or(0);
        for _ in 0..n {
            let head = read_line(r)?;
            let hp: Vec<&str> = head.split_whitespace().collect();
            if hp.len() < 6 || hp[0] != "op" {
                return fail(format!("malformed op: {head}"));
            }
            let center = if next_line_starts_with(r, "op-center")? {
                read_line(r)?;
                empty_none(read_blob(r)?)
            } else {
                if hp[5] == "-" {
                    None
                } else {
                    Some(hp[5].to_string())
                }
            };
            let before = read_blob(r)?;
            let after = read_blob(r)?;
            let traces = read_blob(r)?;
            let axioms = read_blob(r)?;
            trace.operations.push(MemoryOperation {
                kind: hp[1].replace('_', " "),
                at: hp[2].parse().unwrap_or(0),
                source_trace_ids: if traces.is_empty() {
                    Vec::new()
                } else {
                    traces.split('\t').map(|s| s.to_string()).collect()
                },
                source_axiom_ids: if axioms.is_empty() {
                    Vec::new()
                } else {
                    axioms.split('\t').map(|s| s.to_string()).collect()
                },
                source_center: center,
                before,
                after,
                confidence: hp[3].parse().unwrap_or(1.0),
                origin: EvidenceOrigin::parse(hp[4]),
            });
        }
    }
    if let Some(op) = trace
        .operations
        .iter()
        .rev()
        .find(|o| o.kind == "encode" || o.kind == "reinterpret")
    {
        trace.interpretation.statement = op.after.clone();
        trace.interpretation.confidence = op.confidence;
    }
    if next_line_starts_with(r, "interpretation ")? {
        let line = read_line(r)?;
        let p: Vec<_> = line.split_whitespace().collect();
        if p.len() != 3 {
            return fail("malformed interpretation");
        }
        trace.interpretation.valence = p[1].parse().map_err(invalid)?;
        trace.interpretation.confidence = p[2].parse().map_err(invalid)?;
        trace.interpretation.statement = read_blob(r)?;
    }
    if next_line_starts_with(r, "sem ")? {
        let line = read_line(r).unwrap_or_default();
        let hp: Vec<&str> = line.split_whitespace().collect();
        let claim = read_blob(r)?;
        let entities = read_blob(r)?;
        let actions = read_blob(r)?;
        trace.semantic.polarity = hp
            .get(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(trace.valence);
        trace.semantic.confidence = hp.get(2).and_then(|s| s.parse().ok()).unwrap_or(0.55);
        trace.semantic.claim = claim;
        trace.semantic.entities = if entities.is_empty() {
            Vec::new()
        } else {
            entities.split('\t').map(|s| s.to_string()).collect()
        };
        trace.semantic.actions = if actions.is_empty() {
            Vec::new()
        } else {
            actions.split('\t').map(|s| s.to_string()).collect()
        };
    }
    if next_line_starts_with(r, "real ")? {
        let line = read_line(r).unwrap_or_default();
        let verifiable = line
            .split_whitespace()
            .nth(1)
            .map(|s| s == "1")
            .unwrap_or(false);
        let claim = read_blob(r)?;
        trace.reality.verifiable = verifiable;
        trace.reality.claim = claim;
        trace.reality.observation_id = trace.observation_id.clone();
    }
    if next_line_starts_with(r, "observation")? {
        read_line(r)?;
        trace.observation_id = empty_none(read_blob(r)?);
        trace.reality.observation_id = trace.observation_id.clone();
    }
    if next_line_starts_with(r, "source-passages")? {
        read_line(r)?;
        trace.reality.passages =
            crate::core::source_passages::SourcePassages::unpack(&read_blob(r)?)
                .map_err(invalid)?;
    }
    if next_line_starts_with(r, "source")? {
        read_line(r)?;
        trace.source = read_blob(r)?;
    }
    if next_line_starts_with(r, "personal-v3")?
        || next_line_starts_with(r, "personal-v2")?
        || next_line_starts_with(r, "personal-v1")?
    {
        read_line(r)?;
        trace.personal = crate::SelfMemory::unpack(&read_blob(r)?).map_err(invalid)?;
    }
    if p.get(3) == Some(&"sealed") {
        trace.drifts.push(assemble_drift(
            crate::core::model::DriftKind::Fade,
            trace.created_at,
            "sealed token loaded as active".into(),
            0.0,
            0.0,
            0.0,
        ));
    }
    trace.clamp();
    Ok(trace)
}

fn read_drift(r: &mut impl BufRead) -> io::Result<DriftEvent> {
    let line = read_line(r)?;
    let p: Vec<&str> = line.split_whitespace().collect();
    if p.len() < 6 || p[0] != "drift" {
        return fail("malformed drift");
    }
    Ok(assemble_drift(
        parse_dk(p[1])?,
        parse_u64(p[2])?,
        read_blob(r)?,
        parse_f(p[3])?,
        parse_f(p[4])?,
        parse_f(p[5])?,
    ))
}

fn write_center(w: &mut impl Write, c: &SchemaCenter) -> io::Result<()> {
    writeln!(
        w,
        "center {} {} {} {} {}",
        c.schema.replace(' ', "_"),
        c.weight,
        c.valence,
        c.hub_id.as_deref().unwrap_or("-"),
        c.axiom_id.as_deref().unwrap_or("-")
    )?;
    write_blob(w, &c.core)?;
    Ok(())
}

fn read_center(r: &mut impl BufRead) -> io::Result<SchemaCenter> {
    let header = read_line(r)?;
    let p: Vec<&str> = header.split_whitespace().collect();
    if p.len() < 5 || p[0] != "center" {
        return fail("malformed center");
    }
    let core = read_blob(r)?;
    Ok(SchemaCenter {
        schema: p[1].replace('_', " "),
        weight: parse_f(p[2])?,
        valence: parse_f(p[3])?,
        hub_id: if p[4] == "-" {
            None
        } else {
            Some(p[4].to_string())
        },
        axiom_id: match p.get(5) {
            Some(&"-") | None => None,
            Some(s) => Some((*s).to_string()),
        },
        core,
    })
}

fn write_axiom(w: &mut impl Write, a: &IdentityAxiom) -> io::Result<()> {
    writeln!(
        w,
        "axiom {} {} {} {} {} {} {}",
        a.id,
        a.created_at,
        a.valence,
        a.strength,
        a.support_trace_ids.len(),
        a.superseded_by.as_deref().unwrap_or("-"),
        layer_token(a.layer)
    )?;
    writeln!(
        w,
        "axiom_context {} {} {}",
        a.stake_kind.token(),
        a.bearer.token(),
        a.loss_kind.token()
    )?;
    write_blob(w, &a.stake_mark)?;
    write_blob(w, &a.statement)?;
    write_blob(w, a.schema.as_deref().unwrap_or(""))?;
    for id in &a.support_trace_ids {
        writeln!(w, "support {id}")?;
    }
    Ok(())
}

fn read_axiom(r: &mut (impl BufRead + Seek)) -> io::Result<(IdentityAxiom, bool)> {
    let header = read_line(r)?;
    let p: Vec<&str> = header.split_whitespace().collect();
    if p.len() < 7 || p[0] != "axiom" {
        return fail("malformed axiom");
    }
    let layer = if p.len() >= 8 {
        parse_layer_token(p[7])
    } else {
        AxiomLayer::Belief
    };
    let n_sup: usize = p[5].parse().map_err(invalid)?;
    let context = if next_line_starts_with(r, "axiom_context ")? {
        let line = read_line(r)?;
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.len() != 4 {
            return fail("malformed axiom context");
        }
        let kind = crate::core::model::StakeKind::parse(fields[1]);
        let bearer = crate::core::model::Bearer::parse(fields[2]);
        let loss = crate::core::model::LossKind::parse(fields[3]);
        if kind.token() != fields[1] || bearer.token() != fields[2] || loss.token() != fields[3] {
            return fail("invalid axiom context token");
        }
        Some((kind, bearer, loss, read_blob(r)?))
    } else {
        None
    };
    let statement = read_blob(r)?;
    let schema = empty_none(read_blob(r)?);
    let mut support = Vec::with_capacity(n_sup);
    for _ in 0..n_sup {
        let line = read_line(r)?;
        support.push(
            line.strip_prefix("support ")
                .ok_or_else(|| invalid("support manquant"))?
                .to_string(),
        );
    }
    let mut axiom = assemble_axiom(
        p[1].to_string(),
        statement,
        parse_f(p[3])?,
        parse_f(p[4])?,
        parse_u64(p[2])?,
        if p[6] == "-" {
            None
        } else {
            Some(p[6].to_string())
        },
        schema,
        layer,
        support,
    );
    let legacy = context.is_none();
    if let Some((kind, bearer, loss, mark)) = context {
        axiom.stake_kind = kind;
        axiom.bearer = bearer;
        axiom.loss_kind = loss;
        axiom.stake_mark = mark;
    }
    Ok((axiom, legacy))
}

fn write_blob(w: &mut impl Write, s: &str) -> io::Result<()> {
    let bytes = s.as_bytes();
    writeln!(w, "{}", bytes.len())?;
    w.write_all(bytes)?;
    w.write_all(b"\n")?;
    Ok(())
}

fn read_blob(r: &mut impl BufRead) -> io::Result<String> {
    let len: usize = read_line(r)?.parse().map_err(invalid)?;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    let mut nl = [0u8; 1];
    r.read_exact(&mut nl)?;
    if nl[0] != b'\n' {
        return fail("blob not terminated by newline");
    }
    String::from_utf8(buf).map_err(invalid)
}

fn read_line(r: &mut impl BufRead) -> io::Result<String> {
    let mut s = String::new();
    let n = r.read_line(&mut s)?;
    if n == 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "fin de fichier",
        ));
    }
    if s.ends_with('\n') {
        s.pop();
        if s.ends_with('\r') {
            s.pop();
        }
    }
    Ok(s)
}

fn parse_count(line: &str, key: &str) -> io::Result<usize> {
    let prefix = format!("{key} ");
    line.strip_prefix(&prefix)
        .ok_or_else(|| invalid(format!("{key} manquant")))?
        .parse()
        .map_err(invalid)
}

fn parse_mood(line: &str) -> io::Result<Mood> {
    let rest = line
        .strip_prefix("mood ")
        .ok_or_else(|| invalid("mood manquant"))?;
    let p: Vec<&str> = rest.split_whitespace().collect();
    if p.len() < 3 {
        return fail("mood incomplet");
    }
    Ok(assemble_mood(
        parse_f(p[0])?,
        parse_f(p[1])?,
        parse_f(p[2])?,
    ))
}

fn opt(v: Option<u64>) -> String {
    v.map(|n| n.to_string()).unwrap_or_else(|| "-".into())
}

fn parse_opt(s: &str) -> io::Result<Option<u64>> {
    if s == "-" {
        Ok(None)
    } else {
        Ok(Some(parse_u64(s)?))
    }
}

// A format marker may straddle the reader's internal buffer boundary.
fn next_line_starts_with(r: &mut (impl BufRead + Seek), prefix: &str) -> io::Result<bool> {
    let position = r.stream_position()?;
    let mut line = String::new();
    let result = r.read_line(&mut line);
    r.seek(SeekFrom::Start(position))?;
    result?;
    Ok(line.starts_with(prefix))
}

fn empty_none(s: String) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn parse_ch(s: &str) -> io::Result<Channel> {
    match s {
        "self" => Ok(Channel::Selfhood),
        "world" => Ok(Channel::World),
        "log" => Ok(Channel::Log),
        _ => fail("channel inconnu"),
    }
}
fn parse_st(s: &str) -> io::Result<TraceStatus> {
    match s {
        "active" => Ok(TraceStatus::Active),
        "cold" => Ok(TraceStatus::Cold),
        "myth" => Ok(TraceStatus::Myth),
        // old vaults: Sealed was never produced; treat as living.
        "sealed" => Ok(TraceStatus::Active),
        "latent" => Ok(TraceStatus::Latent),
        _ => fail("status inconnu"),
    }
}
fn parse_dk(s: &str) -> io::Result<DriftKind> {
    match s {
        "embellish" => Ok(DriftKind::Embellish),
        "disgust" => Ok(DriftKind::AmplifyDisgust),
        "fade" => Ok(DriftKind::Fade),
        "merge" => Ok(DriftKind::Merge),
        "weather" => Ok(DriftKind::Weather),
        "rewrite" => Ok(DriftKind::Rewrite),
        "reinterpret" => Ok(DriftKind::Reinterpret),
        "ground" => Ok(DriftKind::Ground),
        "color" => Ok(DriftKind::Color),
        "confab" => Ok(DriftKind::Confabulate),
        "suppress" => Ok(DriftKind::Suppress),
        _ => fail("drift inconnue"),
    }
}
fn parse_f(s: &str) -> io::Result<f32> {
    s.parse().map_err(invalid)
}
fn parse_u64(s: &str) -> io::Result<u64> {
    s.parse().map_err(invalid)
}
fn fail<T>(msg: impl Into<String>) -> io::Result<T> {
    Err(io::Error::new(io::ErrorKind::InvalidData, msg.into()))
}
fn invalid<E: std::fmt::Display>(e: E) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn optional_markers_cross_buffer_boundaries_without_consuming_input() {
        for capacity in 1..=8 {
            let mut reader =
                BufReader::with_capacity(capacity, Cursor::new(b"attr internal\nstake none\n"));
            assert!(next_line_starts_with(&mut reader, "attr ").unwrap());
            assert!(!next_line_starts_with(&mut reader, "ops ").unwrap());
            assert_eq!(read_line(&mut reader).unwrap(), "attr internal");
            assert!(next_line_starts_with(&mut reader, "stake ").unwrap());
            assert_eq!(read_line(&mut reader).unwrap(), "stake none");
            assert!(!next_line_starts_with(&mut reader, "real ").unwrap());
        }
    }
}
