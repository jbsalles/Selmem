use crate::core::model::{MemoryTrace, TraceStatus};
use crate::{SelfEvidence, SelfRole};

/// How this request may use memory. Callers can override the ordinary query heuristic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecallIntent {
    #[default]
    Decision,
    Factual,
    Creative,
    FactualCreative,
}

impl RecallIntent {
    pub fn from_query(query: &str) -> Self {
        let query = query.trim().to_lowercase().replace('’', "'");
        if [
            "should we ",
            "should i ",
            "dois-je ",
            "devrions-nous ",
            "where should ",
            "where could ",
            "when should ",
            "who should ",
            "où devrais-je ",
            "où devrions-nous ",
            "quand devrais-je ",
            "qui devrait ",
        ]
        .iter()
        .any(|prefix| query.starts_with(prefix))
        {
            return Self::Decision;
        }
        let fact = [
            "when ",
            "where ",
            "who ",
            "what happened",
            "what did ",
            "what date ",
            "which date ",
            "how many ",
            "did ",
            "was ",
            "were ",
            "according to ",
            "quand ",
            "où ",
            "qui ",
            "combien ",
            "à quelle date ",
            "que s'est-il passé",
            "quel jour ",
            "d'après ",
            "qu'est-ce qui s'est passé",
        ]
        .iter()
        .any(|prefix| query.starts_with(prefix));
        if !fact
            && [
                "which would you pick",
                "which would you choose",
                "which option would you",
                "choose between",
                "pick one of",
                "choisis entre",
                "laquelle choisirais-tu",
            ]
            .iter()
            .any(|phrase| query.contains(phrase))
        {
            return Self::Decision;
        }
        let creative = starts_creative(&query) || mixed_queries(&query).is_some();
        match (fact, creative) {
            (true, true) => Self::FactualCreative,
            (true, false) => Self::Factual,
            (false, true) => Self::Creative,
            (false, false) => Self::Decision,
        }
    }

    pub(crate) fn creative(self) -> bool {
        matches!(self, Self::Creative | Self::FactualCreative)
    }

    pub(crate) fn facts_first(self) -> bool {
        matches!(self, Self::Factual | Self::FactualCreative)
    }

    pub(crate) fn evidence_only(self) -> bool {
        self != Self::Decision
    }
}

fn starts_creative(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    let mut text = lower.strip_prefix("please ").unwrap_or(&lower).trim_start();
    for prefix in [
        "can you ",
        "could you ",
        "peux-tu ",
        "pourrais-tu ",
        "pouvez-vous ",
    ] {
        text = text.strip_prefix(prefix).unwrap_or(text).trim_start();
    }
    let text = text.strip_prefix("please ").unwrap_or(text).trim_start();
    if [
        "write down ",
        "write exactly ",
        "écris exactement ",
        "écris mot pour mot ",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
    {
        return false;
    }
    let first = text
        .split(|c: char| !c.is_alphabetic())
        .find(|word| !word.is_empty());
    functional_brief(text)
        || first.is_some_and(|word| {
            matches!(
                word.to_lowercase().as_str(),
                "imagine"
                    | "invent"
                    | "brainstorm"
                    | "design"
                    | "transpose"
                    | "propose"
                    | "create"
                    | "imaginez"
                    | "invente"
                    | "conçois"
                    | "crée"
                    | "réinvente"
                    | "écris"
                    | "écrire"
                    | "inventer"
                    | "imaginer"
                    | "créer"
                    | "dessine"
                    | "dessiner"
                    | "compose"
                    | "peins"
                    | "paint"
                    | "sketch"
                    | "draw"
                    | "write"
            )
        })
}

/// Interpret an imperative in terms of its product or a constrained learning
/// goal. A medium, a restriction or a generic construction verb alone is weak.
fn functional_brief(text: &str) -> bool {
    let mut terms = text
        .split(|c: char| !c.is_alphabetic())
        .filter(|t| !t.is_empty());
    let Some(verb) = terms.next() else {
        return false;
    };
    match verb {
        "choreograph" | "chorégraphie" | "devise" | "improvise" | "composez" => true,
        "teach" | "apprends" | "enseigne" | "montre" => {
            let goal = terms.take(12).any(|w| {
                matches!(
                    w,
                    "recognize"
                        | "recognise"
                        | "express"
                        | "distinguish"
                        | "communicate"
                        | "convey"
                        | "explore"
                        | "reconnaître"
                        | "distinguer"
                        | "exprimer"
                        | "communiquer"
                        | "explorer"
                )
            });
            goal && [
                "using only ",
                "without ",
                "avec seulement ",
                "sans ",
                "uniquement ",
            ]
            .iter()
            .any(|constraint| text.contains(constraint))
        }
        "make" | "build" | "stage" | "craft" | "arrange" | "construct" | "shape" | "fais"
        | "fabrique" | "construis" | "monte" | "réalise" | "mets" => terms.take(8).any(|w| {
            matches!(
                w,
                "portrait"
                    | "performance"
                    | "scene"
                    | "tableau"
                    | "installation"
                    | "story"
                    | "ritual"
                    | "sculpture"
                    | "mural"
                    | "illusion"
                    | "poem"
                    | "collage"
                    | "melody"
                    | "dance"
                    | "play"
                    | "scène"
                    | "spectacle"
                    | "récit"
                    | "rituel"
                    | "fresque"
                    | "poème"
                    | "danse"
                    | "mélodie"
            )
        }),
        _ => false,
    }
}

/// Keep words from the proposal out of the retrieval query for its facts.
pub(crate) fn mixed_queries(query: &str) -> Option<(&str, &str)> {
    // The separators are ASCII, so offsets apply to the original UTF-8 too.
    let lower = query.to_ascii_lowercase();
    [" then ", " and ", " puis ", " et ", "?", ";", "\n", "."]
        .iter()
        .copied()
        .flat_map(|separator| lower.match_indices(separator))
        .filter_map(|(start, separator)| {
            let before = query[..start].trim();
            let after = query[start + separator.len()..].trim();
            let connective = ["then ", "puis "].iter().find(|word| {
                after
                    .get(..word.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(word))
            });
            let after = connective.map_or(after, |word| after[word.len()..].trim());
            (!before.is_empty() && starts_creative(after)).then_some((start, before, after))
        })
        .min_by_key(|(start, _, _)| *start)
        .map(|(_, facts, proposal)| (facts, proposal))
}

pub(crate) fn evidence(trace: &MemoryTrace) -> Option<&str> {
    if trace.suppressed
        || trace.status == TraceStatus::Latent
        || trace.personal.role != SelfRole::Episode
        || trace.personal.evidence == SelfEvidence::Interpretation
    {
        return None;
    }
    if trace.channel.verbatim() {
        return (!trace.gist.is_empty()).then_some(trace.gist.as_str());
    }
    (trace.reality.verifiable && !trace.reality.claim.is_empty())
        .then_some(trace.reality.claim.as_str())
}

/// Match the desired effect against a witnessed action relation. The source
/// setting and objects can differ completely from the target setting.
pub(crate) fn effect_fit(trace: &MemoryTrace, query: &str, goal: Option<&str>) -> f32 {
    let Some(effect) = crate::core::self_model::observed_effect(trace) else {
        return 0.0;
    };
    if let Some(goal) = goal {
        let words = |c: char| c.is_whitespace() || c == '_' || c == '-';
        return if goal
            .split(words)
            .map(str::to_ascii_lowercase)
            .eq(effect.outcome.split(words).map(str::to_ascii_lowercase))
        {
            1.0
        } else {
            0.0
        };
    }
    let (hits, total) = super::retrieve::topic_overlap(query, &effect.outcome);
    if hits < 2 {
        0.0
    } else {
        hits as f32 / total as f32
    }
}
