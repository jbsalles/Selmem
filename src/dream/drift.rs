use crate::core::model::{now_secs, DriftEvent, DriftKind, MemoryTrace};
use crate::core::profile::EntityProfile;

pub fn apply_reconsolidation(
    trace: &mut MemoryTrace,
    narrative: &str,
    profile: &EntityProfile,
    mood_valence: f32,
) {
    if trace.channel.verbatim() {
        return;
    }
    let resist = 1.0 - 0.75 * trace.anchor;
    let eta = profile.reconsolidation_eta * (0.5 + 0.5 * trace.arousal) * resist;
    let before_fidelity = trace.fidelity;
    if !narrative.is_empty() && narrative != trace.gist && eta >= 0.15 {
        // Spoken recall may wander. The book only moves if the sentence
        // still talks about this hour. Core is never written here.
        if crate::encode::accept_core(narrative, &trace.core).is_some()
            || crate::encode::accept_core(narrative, &trace.gist).is_some()
        {
            let blended = blend_text(&trace.gist, narrative, eta);
            if blended != trace.gist {
                trace.gist = blended;
                let loss = profile.fidelity_loss_on_recall * resist;
                trace.fidelity -= loss.min((trace.fidelity - 0.15).max(0.0));
            }
        }
    }
    let before_v = trace.valence;
    let before_disgust = trace.disgust;
    let pull = eta * 0.32 * resist * (mood_valence - trace.valence);
    trace.valence = (trace.valence + pull).clamp(-1.0, 1.0);
    if mood_valence < -0.25 && trace.valence < 0.0 {
        trace.disgust = (trace.disgust + eta * 0.08 * resist).min(profile.disgust_cap);
    }
    let fidelity_delta = trace.fidelity - before_fidelity;
    if fidelity_delta != 0.0 || (trace.valence - before_v).abs() >= 0.06 {
        trace.drifts.push(DriftEvent {
            kind: DriftKind::Reinterpret,
            at: now_secs(),
            note: format!("sense shifted ({before_v:.2} → {:.2})", trace.valence),
            fidelity_delta,
            valence_delta: trace.valence - before_v,
            disgust_delta: trace.disgust - before_disgust,
        });
    }
    trace.clamp();
}

/// Stabilité S en jours. Plus S est grand, plus le détail tient.
pub fn stability_days(trace: &MemoryTrace, profile: &EntityProfile) -> f32 {
    let base = 1.0 / profile.decay_lambda.max(0.02);
    let hold = 0.28 + 0.72 * trace.salience_at_encode.clamp(0.0, 1.0);
    base * hold
        * (1.0 + 0.8 * trace.arousal)
        * (1.0 + 2.2 * trace.permanence)
        * (1.0 + 5.0 * trace.anchor)
        * (1.0 + profile.detail_rehearsal_gain * (1.0 + trace.rehearsals as f32).ln())
}

/// Retention du détail (Ebbinghaus) : exp(-t / S).
/// La charge sémantique (`core`) n'entre pas dans cette courbe.
pub fn detail_retention(trace: &MemoryTrace, profile: &EntityProfile, now: u64) -> f32 {
    let t_days = (now.saturating_sub(trace.created_at) as f32) / 86_400.0;
    let s = stability_days(trace, profile).max(0.2);
    (-t_days / s).exp().clamp(0.0, 1.0)
}

/// Fait tomber le détail du gist vers le core. Ne touche pas valence/schema/core.
pub fn weather(
    trace: &mut MemoryTrace,
    profile: &EntityProfile,
    hold_gist: bool,
) -> Option<DriftEvent> {
    if trace.channel.verbatim() {
        return None;
    }
    let r = detail_retention(trace, profile, now_secs());
    let floor = 0.15 + 0.85 * trace.anchor * 0.5;
    let target = (0.18 + 0.82 * r).max(floor);
    if target >= trace.fidelity - 0.008 {
        return None;
    }
    let old_f = trace.fidelity;
    trace.fidelity = target;
    // Charged Selfhood keeps its gist unless Internal×conflict lifted the hold.
    if !trace.core.is_empty() && !hold_gist {
        trace.gist = fade_gist(&trace.gist, &trace.core, trace.fidelity);
    }
    let event = DriftEvent {
        kind: DriftKind::Weather,
        at: now_secs(),
        note: format!("ebbinghaus r={r:.2}"),
        fidelity_delta: trace.fidelity - old_f,
        valence_delta: 0.0,
        disgust_delta: 0.0,
    };
    trace.drifts.push(event.clone());
    trace.clamp();
    Some(event)
}

fn fade_gist(gist: &str, core: &str, fid: f32) -> String {
    if fid >= 0.62 {
        return gist.to_string();
    }
    if fid >= 0.38 {
        let first = gist
            .split([',', '—', '/'])
            .next()
            .unwrap_or(gist)
            .trim()
            .trim_end_matches('.');
        // A comma may occur inside the subject, before the action. Only keep
        // the fragment when it preserves the entire core, including negation.
        if first.chars().count() >= 8 && crate::encode::accept_core(core, first).is_some() {
            format!("{first}.")
        } else {
            core.to_string()
        }
    } else {
        core.to_string()
    }
}

/// Profile-directed retelling of the *stored* gist. Not a wrapper.
/// Tender (embellish > disgust): gild, keep presence.
/// Austere (disgust > embellish): harden, name the failure.
pub fn retell(gist: &str, profile: &EntityProfile, valence: f32, disgust: f32) -> String {
    let v = &profile.voice;
    if v.is_empty() {
        return gist.to_string();
    }
    if !v.marker.is_empty() && gist.contains(&v.marker) {
        return gist.to_string();
    }
    let mut s = gist.trim().trim_end_matches('.').to_string();
    for (from, to) in &v.replacements {
        if !from.is_empty() {
            s = s.replace(from, to);
        }
    }
    let tail = if valence >= 0.1 && disgust < 0.25 {
        v.suffix_warm.as_str()
    } else {
        v.suffix_cold.as_str()
    };
    if !tail.is_empty() {
        s.push_str(". ");
        s.push_str(tail.trim_start_matches(". "));
    }
    if !s.ends_with('.') {
        s.push('.');
    }
    clip(&s, 240)
}

pub fn sculpt(
    trace: &mut MemoryTrace,
    profile: &EntityProfile,
    allow_retell: bool,
) -> Option<DriftEvent> {
    if trace.channel.verbatim() {
        return None;
    }
    let resist = 1.0 - 0.7 * trace.anchor;
    let told = retell(&trace.gist, profile, trace.valence, trace.disgust);
    let text_changed = told != trace.gist && allow_retell;
    let before_fidelity = trace.fidelity;
    if text_changed {
        trace.gist = told;
        trace.fidelity -= (0.03 * resist).min((trace.fidelity - 0.15).max(0.0));
    }
    let fidelity_delta = trace.fidelity - before_fidelity;

    if trace.disgust >= 0.35 || trace.valence <= -0.45 {
        let delta = profile.disgust_gain * (0.5 + 0.5 * trace.arousal) * resist;
        if delta < 0.004 {
            if text_changed {
                return text_drift(trace, fidelity_delta);
            }
            return None;
        }
        let old = trace.disgust;
        trace.disgust = (trace.disgust + delta).min(profile.disgust_cap);
        trace.valence = (trace.valence - 0.35 * delta).max(-1.0);
        let event = DriftEvent {
            kind: DriftKind::AmplifyDisgust,
            at: now_secs(),
            note: "withdrawal amplified".into(),
            fidelity_delta,
            valence_delta: -0.35 * delta,
            disgust_delta: trace.disgust - old,
        };
        trace.drifts.push(event.clone());
        trace.clamp();
        return Some(event);
    }

    if trace.valence >= 0.25 && trace.disgust < 0.25 {
        let gain = profile.embellish_gain * (0.4 + 0.6 * trace.self_relevance) * resist;
        if gain < 0.004 {
            if text_changed {
                return text_drift(trace, fidelity_delta);
            }
            return None;
        }
        trace.valence = (trace.valence + gain).min(1.0);
        let event = DriftEvent {
            kind: DriftKind::Embellish,
            at: now_secs(),
            note: "embellissement identitaire".into(),
            fidelity_delta,
            valence_delta: gain,
            disgust_delta: 0.0,
        };
        trace.drifts.push(event.clone());
        trace.recompute_confidence();
        trace.clamp();
        return Some(event);
    }

    if text_changed {
        return text_drift(trace, fidelity_delta);
    }
    None
}

fn text_drift(trace: &mut MemoryTrace, fidelity_delta: f32) -> Option<DriftEvent> {
    let event = DriftEvent {
        kind: DriftKind::Rewrite,
        at: now_secs(),
        note: "retell".into(),
        fidelity_delta,
        valence_delta: 0.0,
        disgust_delta: 0.0,
    };
    trace.drifts.push(event.clone());
    trace.recompute_confidence();
    trace.clamp();
    Some(event)
}

fn blend_text(old: &str, new: &str, eta: f32) -> String {
    let eta = eta.clamp(0.0, 1.0);
    if eta < 0.12 {
        return old.to_string();
    }
    if eta > 0.82 {
        return clip(new, 220);
    }
    let old_bits = split_bits(old);
    let new_bits = split_bits(new);
    if old_bits.is_empty() {
        return clip(new, 220);
    }
    if new_bits.is_empty() {
        return old.to_string();
    }
    let keep_old = ((1.0 - eta) * old_bits.len() as f32).round() as usize;
    let take_new = (eta * new_bits.len() as f32).round().max(1.0) as usize;
    let mut out = Vec::new();
    out.extend(old_bits.into_iter().take(keep_old.max(1)));
    for s in new_bits.into_iter().take(take_new) {
        if !out.iter().any(|o| o == &s) {
            out.push(s);
        }
    }
    clip(&out.join(". "), 220)
}

fn split_bits(s: &str) -> Vec<String> {
    s.split(|c| c == '.' || c == '—' || c == ';' || c == '/')
        .map(|p| p.trim().trim_end_matches('.').to_string())
        .filter(|p| p.chars().count() >= 4)
        .collect()
}

fn clip(s: &str, n: usize) -> String {
    let t = s.trim();
    if t.chars().count() <= n {
        t.to_string()
    } else {
        t.chars().take(n).collect()
    }
}
