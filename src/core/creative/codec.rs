//! Versioned scalar block, independent hypothesis and trial records.
use super::*;
use crate::dream::incremental::{decode_list, encode_list};
use std::io;

fn bad() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid creative dynamics record",
    )
}
struct Fields<'a>(std::str::SplitWhitespace<'a>);
impl Fields<'_> {
    fn next<T: std::str::FromStr>(&mut self) -> io::Result<T> {
        self.0.next().ok_or_else(bad)?.parse().map_err(|_| bad())
    }
    fn score(&mut self, lo: f32, hi: f32) -> io::Result<f32> {
        let v = self.next()?;
        if (lo..=hi).contains(&v) {
            Ok(v)
        } else {
            Err(bad())
        }
    }
    fn finish(mut self) -> io::Result<()> {
        if self.0.next().is_some() {
            Err(bad())
        } else {
            Ok(())
        }
    }
}
impl State {
    pub(crate) fn header(&self) -> String {
        let p = self.policy;
        let mut out = format!(
            "v3 {} {} {} {} {} {} {} {} {} {} {}",
            p.curiosity,
            p.subjective_surprise,
            p.reinforcement,
            p.autonomous_rumination,
            self.stats.observations,
            self.stats.nights,
            self.stats.last_pairs,
            self.stats.last_added,
            self.stats.fatigue,
            self.ideas.len(),
            self.trials.len()
        );
        use std::fmt::Write;
        for n in self.counts.iter().flatten() {
            write!(out, " {n}").unwrap();
        }
        for p in &self.preferences {
            write!(out, " {} {} {}", p.attempts, p.successes, p.expected_reward).unwrap();
        }
        write!(out, " {}", self.stats.cycles).unwrap();
        self.levels.append(&mut out);
        write!(out, " {} ", self.profile.name()).unwrap();
        for (_, on) in self.switches.entries() {
            out.push(if on { '1' } else { '0' });
        }
        out
    }
    pub(crate) fn restore(&mut self, header: &str) -> io::Result<()> {
        if header.is_empty() && self.trials.is_empty() && self.ideas.is_empty() {
            return Ok(());
        }
        let mut f = Fields(header.split_whitespace());
        let version = f.0.next();
        let upgraded = match version {
            Some("v1") => false,
            Some("v2" | "v3") => true,
            _ => return Err(bad()),
        };
        self.policy = CreativeDynamics {
            curiosity: f.next()?,
            subjective_surprise: f.next()?,
            reinforcement: f.next()?,
            autonomous_rumination: f.next()?,
        };
        self.stats = CreativeStats {
            observations: f.next()?,
            nights: f.next()?,
            cycles: 0,
            last_pairs: f.next()?,
            last_added: f.next()?,
            fatigue: f.score(0., 1.)?,
            hypotheses: f.next()?,
            trials: f.next()?,
        };
        if self.stats.last_pairs > 512
            || self.stats.last_added > 8
            || self.stats.hypotheses != self.ideas.len()
            || self.stats.trials != self.trials.len()
            || self.ideas.len() > MAX_IDEAS
            || self.trials.len() > MAX_TRIALS
        {
            return Err(bad());
        }
        for v in self.counts.iter_mut().flatten() {
            *v = f.next()?;
        }
        for (i, row) in self.counts.iter().enumerate() {
            if row[i] > self.stats.observations
                || row
                    .iter()
                    .enumerate()
                    .any(|(j, &n)| n != self.counts[j][i] || n > row[i])
            {
                return Err(bad());
            }
        }
        let mut ledger = [(0u32, 0u32); OPS];
        for (key, value) in &self.trials {
            let (op, accepted) = value.split_once(':').ok_or_else(bad)?;
            let index: usize = op.parse().map_err(|_| bad())?;
            if index >= OPS
                || !matches!(accepted, "0" | "1")
                || key.len() != 64
                || !key.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(bad());
            }
            ledger[index].0 += 1;
            ledger[index].1 += u32::from(accepted == "1");
        }
        for (p, expected) in self.preferences.iter_mut().zip(ledger) {
            *p = CreativePreference {
                attempts: f.next()?,
                successes: f.next()?,
                expected_reward: f.score(-1., 1.)?,
            };
            if (p.attempts, p.successes) != expected {
                return Err(bad());
            }
        }
        if upgraded {
            self.stats.cycles = f.next()?;
            if f.next::<bool>()? {
                self.levels.read(|| f.next())?;
            } else if f.next::<u32>()? != 0 {
                return Err(bad());
            }
        }
        if version == Some("v3") {
            let profile = MemoryProfile::parse(f.0.next().ok_or_else(bad)?).ok_or_else(bad)?;
            let mut bits = f.0.next().ok_or_else(bad)?.chars();
            let mut settings = MemoryMechanisms::default();
            for (name, _) in settings.entries() {
                let on = match bits.next() {
                    Some('1') => true,
                    Some('0') => false,
                    _ => return Err(bad()),
                };
                settings.set(name, on).map_err(|_| bad())?;
            }
            if bits.next().is_some() || settings.dynamics() != self.policy {
                return Err(bad());
            }
            self.configure(profile, settings);
            if self.switches != settings {
                return Err(bad());
            }
        } else {
            self.configure(
                MemoryProfile::Experimental,
                MemoryMechanisms::manual(self.policy),
            );
        }
        if self
            .ideas
            .values()
            .any(|h| h.born_cycle > self.stats.cycles)
        {
            return Err(bad());
        }
        f.finish()
    }
}
impl CreativeHypothesis {
    pub(crate) fn encode(&self) -> String {
        format!(
            "{} {} {} {} {} {} {} {} {} {} {} {}",
            encode_list(&self.sources),
            self.operation as u8,
            self.facets[0],
            self.facets[1],
            self.surprise_bits,
            self.coherence,
            self.resonance,
            self.potential,
            self.created_at,
            self.applications,
            self.successes,
            self.born_cycle
        )
    }
    pub(crate) fn decode(raw: &str) -> io::Result<Self> {
        let mut f = Fields(raw.split_whitespace());
        let sources = decode_list(f.0.next().ok_or_else(bad)?)?
            .try_into()
            .map_err(|_| bad())?;
        let x = Self {
            sources,
            operation: *CreativeOperation::ALL
                .get(f.next::<usize>()?)
                .ok_or_else(bad)?,
            facets: [f.next()?, f.next()?],
            surprise_bits: f.score(0., 8.)?,
            coherence: f.score(0., 1.)?,
            resonance: f.score(0., 1.)?,
            potential: f.score(0., 1.)?,
            created_at: f.next()?,
            applications: f.next()?,
            successes: f.next()?,
            born_cycle: match f.0.next() {
                None => 0,
                Some(n) => n.parse().map_err(|_| bad())?,
            },
        };
        f.finish()?;
        if x.sources[0] == x.sources[1]
            || x.sources.iter().any(String::is_empty)
            || x.facets[0] == x.facets[1]
            || x.facets.iter().any(|&v| v as usize >= N)
            || x.successes > x.applications
        {
            return Err(bad());
        }
        Ok(x)
    }
}
