//! Conditional features of lived observations. No text or trace identifiers
//! in the tables. Stable buckets trade occasional collisions for bounded state.
use super::{MemoryTrace, N};
use crate::core::self_model::observed_effect;
use std::io;

// Level 0 is the existing functional model. Additional levels use row 0
// for exposure, column 0 for the marginal, then one column per source cue.
const WIDTHS: [usize; 4] = [18, 128, 24, 128];
type Row = [u32; N + 1];

#[derive(Default)]
pub(crate) struct Levels {
    pub ready: bool,
    pub observations: u32,
    tables: [Vec<Row>; 4],
}
fn bucket(key: &str, n: usize) -> usize {
    let v = key
        .bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    v as usize % n
}

#[derive(Default)]
pub(super) struct Features([[usize; 3]; 4]);
impl Features {
    pub(super) fn of(t: &MemoryTrace) -> Self {
        let mut f = Self::default();
        if t.valence.abs() > 0.05 || t.arousal > 0.35 || t.disgust > 0.15 {
            let tone = if t.valence < -0.15 {
                0
            } else if t.valence > 0.15 {
                2
            } else {
                1
            };
            let energy = usize::from(t.arousal >= 0.35) + usize::from(t.arousal >= 0.7);
            f.0[0][0] = 1 + tone + 3 * energy + 9 * usize::from(t.disgust > 0.15);
        }
        let p = &t.personal;
        if let Some(schema) = t.schema.as_deref().filter(|s| !s.trim().is_empty()) {
            f.0[1][0] = 1 + bucket(schema, 96);
        }
        if !p.context.is_empty() {
            f.0[1][1] = 97 + bucket(&p.context, 32);
        }
        if t.stake_kind.token() != "none" {
            f.0[2][0] = t.stake_kind as usize;
        }
        if t.loss_kind.token() != "none" {
            f.0[2][1] = 8 + t.loss_kind as usize;
        }
        f.0[2][2] = if !p.appraisal.contradicts.is_empty() {
            13
        } else if !p.appraisal.supports.is_empty() {
            14
        } else if p.appraisal.revision > 0.5 {
            15
        } else if t.self_relevance > 0.65 {
            16 + usize::from(t.self_congruence > 0.5)
        } else {
            0
        };
        if let Some(e) = observed_effect(t) {
            f.0[3] = [
                1 + bucket(&e.action, 48),
                49 + bucket(&e.outcome, 48),
                97 + bucket(&format!("{}:{}{}", e.action.len(), e.action, e.outcome), 32),
            ];
        }
        f
    }
}
impl Levels {
    pub fn init(&mut self) {
        self.tables = WIDTHS.map(|n| vec![[0; N + 1]; n + 1]);
        self.ready = true;
        self.observations = 0;
    }
    pub fn observe(&mut self, mask: u16, t: &MemoryTrace) {
        if mask == 0 || !self.ready {
            return;
        }
        self.observations = self.observations.saturating_add(1);
        for (table, features) in self.tables.iter_mut().zip(Features::of(t).0) {
            if features == [0; 3] {
                continue;
            }
            for row in std::iter::once(0).chain(features.into_iter().filter(|&v| v != 0)) {
                for (i, c) in table[row].iter_mut().enumerate() {
                    if i == 0 || mask & (1 << (i - 1)) != 0 {
                        *c = c.saturating_add(1);
                    }
                }
            }
        }
    }
    pub(super) fn score(&self, x: usize, b: &Features, base: f32) -> [Option<f32>; 5] {
        let mut result = [None; 5];
        result[0] = Some(base);
        if !self.ready {
            return result;
        }
        for (i, (table, features)) in self.tables.iter().zip(b.0).enumerate() {
            let n = table[0][x + 1] as f32;
            if n == 0. {
                continue;
            }
            let mut sum = 0.;
            let mut k = 0;
            for key in features.into_iter().filter(|&v| v != 0) {
                let row = table[key];
                let prior = (1. + row[0] as f32) / (table[0][0] as f32 + 2.);
                let p = (row[x + 1] as f32 + 4. * prior) / (n + 4.);
                sum += (-p.log2()).clamp(0., 8.) * n / (n + 4.);
                k += 1;
            }
            if k > 0 {
                result[i + 1] = Some(sum / k as f32);
            }
        }
        result
    }
    pub(super) fn append(&self, s: &mut String) {
        use std::fmt::Write;
        write!(s, " {} {}", self.ready, self.observations).unwrap();
        for v in self.tables.iter().flatten().flatten() {
            write!(s, " {v}").unwrap();
        }
    }
    pub(super) fn read(&mut self, mut next: impl FnMut() -> io::Result<u32>) -> io::Result<()> {
        self.init();
        self.observations = next()?;
        for t in &mut self.tables {
            for i in 0..t.len() {
                for j in 0..=N {
                    let v = next()?;
                    if v > self.observations || (i > 0 && v > t[0][j]) || (j > 0 && v > t[i][0]) {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "invalid creative counts",
                        ));
                    }
                    t[i][j] = v;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ActionEffect, EncodeInput, EntityProfile, SelectiveMemory};

    #[test]
    fn feature_history_changes_surprise_and_requires_attested_outcomes() {
        let mut m = SelectiveMemory::new(EntityProfile::new("Studio"));
        m.profile.encode_threshold = 0.;
        let text = "I chose an outline and observed clear contours.";
        let mut i = EncodeInput::observed(text, "trial");
        i.source = "workshop";
        let d = m
            .record_action_result(
                i,
                "studio",
                ActionEffect::new("outline", "clear contours"),
                None,
                text,
            )
            .unwrap();
        let mut a = m.store.traces[&d.trace_id.unwrap()].clone();
        a.valence = 0.9;
        a.arousal = 0.8;
        a.schema = Some("studio".into());
        a.self_relevance = 0.95;
        let mut b = a.clone();
        b.valence = -0.9;
        b.schema = Some("harbour".into());
        b.personal.appraisal.contradicts.push("prior".into());
        b.personal.action_effect = None;
        let mut levels = Levels::default();
        levels.init();
        for _ in 0..32 {
            levels.observe(1, &a);
            levels.observe(2, &b);
        }
        let common = levels.score(0, &Features::of(&a), 2.);
        let rare = levels.score(0, &Features::of(&b), 2.);
        assert_eq!(common[0], rare[0]);
        for i in 1..=3 {
            assert!(common[i].unwrap() < rare[i].unwrap());
        }
        assert!(common[4].is_some() && rare[4].is_none());
    }
}
