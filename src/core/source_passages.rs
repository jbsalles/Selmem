//! Bounded wording retained with an admitted observation.
use crate::util::json::{parse, text, Json};

const MAX_WORDS: usize = 64;
const MAX_CHARS: usize = 512;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourcePassages {
    pub calendar: String,
    pub receipt: String,
    pub scoped_rule: String,
}

impl SourcePassages {
    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        [&self.calendar, &self.receipt, &self.scoped_rule]
            .into_iter()
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    }

    pub(crate) fn pack(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        Json::Array(vec![
            text(&self.calendar),
            text(&self.receipt),
            text(&self.scoped_rule),
        ])
        .encode()
    }

    pub(crate) fn unpack(serialized: &str) -> Result<Self, String> {
        if serialized.is_empty() {
            return Ok(Self::default());
        }
        let value = parse(serialized)?;
        let [calendar, receipt, rule] = value.array()? else {
            return Err("invalid source passages".into());
        };
        let checked = |part: &Json| -> Result<String, String> {
            match part {
                Json::String(s) if fits(s) => Ok(s.clone()),
                _ => Err("invalid source passage".into()),
            }
        };
        Ok(Self {
            calendar: checked(calendar)?,
            receipt: checked(receipt)?,
            scoped_rule: checked(rule)?,
        })
    }

    pub(crate) fn from_event(event: &str) -> Self {
        let spans = sentences(event);
        let mut result = Self::default();
        let mut strongest_date = 0;
        for (i, &(start, end)) in spans.iter().enumerate() {
            let sentence = event[start..end].trim();
            if !fits(sentence) {
                continue;
            }
            let date = explicit_date(sentence);
            if date > strongest_date {
                result.calendar = sentence.into();
                strongest_date = date;
            }
            if result.receipt.is_empty() && receipt(sentence) {
                result.receipt = sentence.into();
            }
            if result.scoped_rule.is_empty() {
                if let Some(&(previous, previous_end)) = i.checked_sub(1).map(|p| &spans[p]) {
                    if default_rule(sentence) && starts_scope(event[previous..previous_end].trim())
                    {
                        let excerpt = event[previous..end].trim();
                        if fits(excerpt) {
                            result.scoped_rule = excerpt.into();
                        }
                    }
                }
                if result.scoped_rule.is_empty() && explicit_condition(sentence) {
                    result.scoped_rule = sentence.into();
                }
            }
        }
        result
    }
}

fn fits(s: &str) -> bool {
    s.chars().count() <= MAX_CHARS && s.split_whitespace().count() <= MAX_WORDS
}

fn receipt(s: &str) -> bool {
    let lower = s.to_lowercase().replace('’', "'");
    [
        "i've received ",
        "i've safely received ",
        "i have received ",
        "i have safely received ",
        "i received ",
        "we've received ",
        "we have received ",
        "we received ",
        "i have not received ",
        "we have not received ",
        "j'ai bien reçu ",
        "j'ai reçu ",
        "nous avons reçu ",
    ]
    .iter()
    .any(|begin| {
        lower.starts_with(begin)
            || lower.contains(&format!(", {begin}"))
            || lower.contains(&format!(": {begin}"))
    })
}

fn starts_scope(s: &str) -> bool {
    let lower = s.to_lowercase();
    (lower.starts_with("for ") || lower.starts_with("pour "))
        && !default_rule(&lower)
        && lower.split_whitespace().count() >= 5
}

fn default_rule(s: &str) -> bool {
    let lower = s.to_lowercase();
    [
        "for the others,",
        "for the others ",
        "for all others,",
        "for all other ",
        "pour les autres,",
        "pour les autres ",
    ]
    .iter()
    .any(|begin| lower.starts_with(begin))
}

fn explicit_condition(s: &str) -> bool {
    let lower = format!(" {} ", s.to_lowercase());
    [
        " unless ",
        " except ",
        " only if ",
        " provided that ",
        " sauf ",
        " à condition que ",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

fn explicit_date(s: &str) -> usize {
    fn is_day(word: &str) -> bool {
        let day = word.trim_end_matches(|c: char| c.is_alphabetic());
        !day.is_empty() && day.parse::<u8>().is_ok_and(|n| (1..=31).contains(&n))
    }
    const MONTHS: &[&str] = &[
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
        "jan",
        "feb",
        "apr",
        "jun",
        "jul",
        "aug",
        "sep",
        "oct",
        "nov",
        "dec",
    ];
    let lower = s.to_lowercase();
    let words: Vec<_> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let score = |i: usize| {
        if i > 0
            && matches!(
                words[i - 1],
                "on" | "by" | "until" | "before" | "after" | "le" | "du" | "au"
            )
        {
            2
        } else {
            1
        }
    };
    let named = words
        .windows(2)
        .enumerate()
        .filter(|(_, w)| {
            (is_day(w[0]) && MONTHS.contains(&w[1])) || (MONTHS.contains(&w[0]) && is_day(w[1]))
        })
        .map(|(i, _)| score(i))
        .max()
        .unwrap_or(0);
    let iso = s.as_bytes().windows(10).any(|w| {
        w.iter().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    });
    named.max(usize::from(iso))
}

fn sentences(s: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0;
    for (i, c) in s.char_indices() {
        if !matches!(c, '.' | '?' | '!') {
            continue;
        }
        let end = i + c.len_utf8();
        if s[end..].chars().next().is_some_and(|c| !c.is_whitespace()) {
            continue;
        }
        if c == '.' {
            let last = s[start..i].split_whitespace().last().unwrap_or_default();
            if last.chars().count() == 1
                || matches!(
                    last.to_ascii_lowercase().as_str(),
                    "mr" | "mrs" | "dr" | "st" | "prof" | "mme" | "etc" | "dec"
                )
            {
                continue;
            }
        }
        spans.push((start, end));
        start = end;
    }
    if start < s.len() {
        spans.push((start, s.len()));
    }
    spans
}
