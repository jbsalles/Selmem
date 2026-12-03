//! Extract a bounded source passage around explicit calendar dates.

use crate::core::model::{MemoryTrace, TraceStatus};
use std::ops::Range;

const MAX_WORDS: usize = 64;
const MAX_CHARS: usize = 512;

fn word(raw: &str) -> &str {
    raw.trim_matches(|c: char| !c.is_alphanumeric())
}

fn month(token: &str) -> Option<u8> {
    Some(match token.to_lowercase().as_str() {
        "january" | "jan" | "janvier" | "janv" => 1,
        "february" | "feb" | "février" | "févr" => 2,
        "march" | "mar" | "mars" => 3,
        "april" | "apr" | "avril" | "avr" => 4,
        "may" | "mai" => 5,
        "june" | "jun" | "juin" => 6,
        "july" | "jul" | "juillet" | "juil" => 7,
        "august" | "aug" | "août" => 8,
        "september" | "septembre" | "sep" | "sept" => 9,
        "october" | "octobre" | "oct" => 10,
        "november" | "novembre" | "nov" => 11,
        "december" | "décembre" | "dec" | "déc" => 12,
        _ => return None,
    })
}

fn day(token: &str) -> Option<u8> {
    let digits = token.trim_end_matches(char::is_alphabetic);
    match &token[digits.len()..] {
        "" | "st" | "nd" | "rd" | "th" | "er" => digits.parse().ok(),
        _ => None,
    }
}

fn valid_day(month: u8, day: u8, leap: bool) -> bool {
    let max = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 28 + u8::from(leap),
        _ => return false,
    };
    (1..=max).contains(&day)
}

fn iso_date(token: &str) -> Option<()> {
    let (year, tail) = token.split_once('-')?;
    let (month, day) = tail.split_once('-')?;
    if (year.len(), month.len(), day.len()) != (4, 2, 2) {
        return None;
    }
    let year: u16 = year.parse().ok()?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    valid_day(month.parse().ok()?, day.parse().ok()?, leap).then_some(())
}

pub(crate) fn has_dated_claim(text: &str) -> bool {
    if !text.bytes().any(|b| b.is_ascii_digit()) {
        return false;
    }
    let mut previous = "";
    let mut dated = false;
    let mut has_context = false;
    for current in text.split_whitespace().map(word) {
        let current_month = month(current);
        has_context |= current_month.is_none() && current.starts_with(char::is_lowercase);
        if !dated {
            let date = month(previous)
                .zip(day(current))
                .or_else(|| current_month.zip(day(previous)));
            dated = iso_date(current).is_some() || date.is_some_and(|(m, d)| valid_day(m, d, true));
        }
        previous = current;
    }
    dated && has_context
}

fn sentence_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for (position, mark) in text.char_indices() {
        let end = position + mark.len_utf8();
        if mark == '.' {
            let before = text[..position]
                .split_whitespace()
                .next_back()
                .unwrap_or("");
            let after = text[end..].trim_start();
            let title = matches!(
                word(before).to_ascii_lowercase().as_str(),
                "mr" | "mrs" | "ms" | "dr" | "st" | "mme" | "mlle" | "prof"
            );
            if (title && !after.is_empty())
                || text[end..].starts_with(|c: char| !c.is_whitespace())
                || (month(word(before)).is_some()
                    && after.starts_with(|c: char| c.is_ascii_digit()))
            {
                continue;
            }
        } else if !matches!(mark, '?' | '!' | '\n') {
            continue;
        }
        ranges.push(start..end);
        start = end;
    }
    if start < text.len() {
        ranges.push(start..text.len());
    }
    ranges
}

fn fits(text: &str) -> bool {
    text.chars().count() <= MAX_CHARS && text.split_whitespace().count() <= MAX_WORDS
}

pub(crate) fn extract(event: &str) -> Option<String> {
    let (frame, body) = match super::core::reported_speech(event) {
        Some((speaker, body)) => (format!("{speaker} said: "), body),
        None => (String::new(), event.trim()),
    };
    if !has_dated_claim(body) {
        return None;
    }
    let ranges = sentence_ranges(body);
    let dated: Vec<usize> = ranges
        .iter()
        .enumerate()
        .filter(|(_, range)| has_dated_claim(&body[(*range).clone()]))
        .map(|(i, _)| i)
        .collect();
    let first = *dated.first()?;
    let last = *dated.last()?;

    // The preceding sentence often supplies a pronoun's referent. Prefer
    // contiguous source wording so revisions and negations stay together.
    for start in [first.saturating_sub(1), first] {
        let excerpt = body[ranges[start].start..ranges[last].end].trim();
        let passage = format!("{frame}{excerpt}");
        if fits(&passage) {
            return Some(passage);
        }
    }
    // Distant claims can still fit as complete sentences, in source order.
    let mut passage = frame.clone();
    for i in dated {
        let sentence = body[ranges[i].clone()].trim();
        let sep = if passage.len() == frame.len() {
            ""
        } else {
            "\n"
        };
        let candidate = format!("{passage}{sep}{sentence}");
        if fits(&candidate) {
            passage = candidate;
        }
    }
    (passage.len() > frame.len()).then_some(passage)
}

pub(crate) fn reconstruction(trace: &MemoryTrace) -> Option<&str> {
    (!trace.channel.verbatim()
        && trace.personal.role == crate::SelfRole::Episode
        && !trace.suppressed
        && trace.status != TraceStatus::Latent
        && trace.has_dated_core()
        && !trace.core.is_empty())
    .then_some(trace.core.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_calendar_wording_and_validates_dates() {
        for source in [
            "The crates leave on January 3rd.",
            "They plan to leave on Jan. 3.",
            "Le convoi devait partir le 1er août.",
            "Le convoi part le 3 févr.",
            "The renewed booking starts on 2028-02-29.",
        ] {
            assert_eq!(extract(source).as_deref(), Some(source));
        }
        for source in [
            "Paris 22 Dec. 1889",
            "The form has 20 rows and will be mailed tomorrow.",
            "The crates leave on 31 April.",
            "The booking date was written as 2027-02-29.",
        ] {
            assert_eq!(extract(source), None);
        }
    }

    #[test]
    fn an_extractive_candidate_cannot_attach_another_events_date() {
        let source =
            "The orchard shipment leaves on 3 January. The wheatfield leaves on 8 January.";
        assert!(super::super::core::accept_core(
            "The orchard shipment leaves on 8 January.",
            source
        )
        .is_none());
    }
}
