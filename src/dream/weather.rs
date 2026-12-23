//! Age detail, affect and accessibility on their respective schedules.

use crate::core::model::{now_secs, DriftEvent, TraceStatus};
use crate::core::profile::EntityProfile;
use crate::core::store::MemoryStore;
use crate::dream::drift::{sculpt, weather};
use crate::encode::scoring::refresh_access;

pub struct WeatherReport {
    pub faded: u32,
    pub cold: u32,
    pub myth: u32,
    pub extinguished: u32,
    pub weathered: u32,
    pub sculpted: Vec<DriftEvent>,
}

pub fn run(store: &mut MemoryStore, profile: &EntityProfile) -> WeatherReport {
    let ids = store.weather_ids(now_secs());
    run_selected(store, profile, &ids)
}

pub(crate) fn run_selected(
    store: &mut MemoryStore,
    profile: &EntityProfile,
    ids: &[String],
) -> WeatherReport {
    let mut faded = 0;
    let mut cold = 0;
    let mut myth = 0;
    let mut sculpted = Vec::new();
    let mut extinguished = 0;
    let mut weathered = 0;
    let now = now_secs();

    for id in ids {
        {
            let normative = store.normative.get(id).is_some();
            let trace = store.traces.get_mut(id).unwrap();
            if trace.personal.protected_until > now || normative {
                stamp_day(trace, now);
                continue;
            }
            if trace.personal.role != crate::SelfRole::Episode {
                refresh_access(trace, profile);
                if trace.access < profile.cold_access {
                    trace.status = TraceStatus::Cold;
                }
                trace.confidence = trace.personal.certainty;
                stamp_day(trace, now);
                continue;
            }
            if trace.channel.verbatim() {
                refresh_access(trace, profile);
                cool(trace, profile, &mut cold, &mut myth);
                stamp_day(trace, now);
                continue;
            }
        }
        let (hold_gist, retell) = {
            let t = store.traces.get(id).unwrap();
            let conflict = crate::dream::rewrite::is_conflict(store, t);
            (
                crate::dream::rewrite::hold_gist_text(t, conflict),
                crate::dream::rewrite::allow_retell(t, conflict),
            )
        };
        let event = {
            let trace = store.traces.get_mut(id).unwrap();
            if weather(trace, profile, hold_gist).is_some() {
                weathered += 1;
            }
            let elapsed_days = trace
                .last_consolidated_at
                .map_or(1.0, |last| now.saturating_sub(last) as f32 / 86_400.0);
            if elapsed_days < 1.0 || trace.status == TraceStatus::Latent {
                refresh_access(trace, profile);
                cool(trace, profile, &mut cold, &mut myth);
                stamp_day(trace, now);
                continue;
            }
            let unused = match (trace.last_recalled_at, trace.last_consolidated_at) {
                (None, _) => true,
                (Some(r), Some(c)) => r <= c,
                (Some(_), None) => false,
            };
            let mut slow = profile.clone();
            let exposure = elapsed_days.min(7.0) * crate::encode::scoring::hazard_scale(trace);
            slow.extinction_rate *= exposure;
            slow.disgust_gain *= exposure;
            slow.embellish_gain *= exposure;
            let ev = if unused && extinguish(trace, &slow) {
                extinguished += 1;
                None
            } else {
                sculpt(trace, &slow, retell)
            };
            trace.last_consolidated_at = Some(now);
            ev
        };
        if let Some(ev) = event {
            sculpted.push(ev);
        }
        let trace = store.traces.get_mut(id).unwrap();
        refresh_access(trace, profile);
        cool(trace, profile, &mut cold, &mut myth);
        if trace.status == TraceStatus::Latent {
            faded += 1;
        }
    }

    WeatherReport {
        faded,
        cold,
        myth,
        extinguished,
        weathered,
        sculpted,
    }
}

fn stamp_day(trace: &mut crate::core::model::MemoryTrace, now: u64) {
    if trace
        .last_consolidated_at
        .map_or(true, |last| now.saturating_sub(last) >= 86_400)
    {
        trace.last_consolidated_at = Some(now);
    }
}

fn cool(
    trace: &mut crate::core::model::MemoryTrace,
    profile: &EntityProfile,
    cold: &mut u32,
    myth: &mut u32,
) {
    if trace.permanence >= 0.8 || trace.status == TraceStatus::Latent {
        return;
    }
    if trace.access < (profile.myth_access / 2.0).min(0.10) {
        trace.status = TraceStatus::Latent;
    } else if trace.access < profile.myth_access && trace.status != TraceStatus::Myth {
        trace.status = TraceStatus::Myth;
        *myth += 1;
    } else if trace.access < profile.cold_access && trace.status == TraceStatus::Active {
        trace.status = TraceStatus::Cold;
        *cold += 1;
    }
}

fn extinguish(trace: &mut crate::core::model::MemoryTrace, profile: &EntityProfile) -> bool {
    if trace.channel.verbatim() || trace.disgust < 0.08 {
        return false;
    }
    let unused = match (trace.last_recalled_at, trace.last_consolidated_at) {
        (None, _) => true,
        (Some(r), Some(c)) => r <= c,
        (Some(_), None) => false,
    };
    if !unused {
        return false;
    }
    let before = trace.disgust;
    trace.disgust = (trace.disgust * (1.0 - profile.extinction_rate)).max(0.0);
    if (before - trace.disgust).abs() > 0.001 {
        trace.drifts.push(DriftEvent {
            kind: crate::core::model::DriftKind::Fade,
            at: now_secs(),
            note: "slow extinction of disgust".into(),
            fidelity_delta: 0.0,
            valence_delta: 0.0,
            disgust_delta: trace.disgust - before,
        });
        true
    } else {
        false
    }
}
