//! The private host can record observed experience and supply known context.
use super::*;
use crate::core::self_model::validate_context_facets;
use crate::engine::MouthDraft;
use crate::util::json::{num, obj, parse, text, Json};
use crate::{ActionChoice, ActionEffect, ActionLearning, ContextFacet, RecallIntent};

fn bounded<'a>(value: &'a Json, field: &str, bytes: usize) -> Result<&'a str, String> {
    let s = value.get(field)?.string()?.trim();
    if s.is_empty() || s.len() > bytes || s.chars().any(char::is_control) {
        return Err(format!("invalid {field}"));
    }
    Ok(s)
}

fn facets(value: &Json) -> Result<Vec<ContextFacet>, String> {
    let Ok(value) = value.get("facets") else {
        return Ok(Vec::new());
    };
    let facets = value
        .object()?
        .iter()
        .map(|(key, value)| Ok(ContextFacet::new(key.as_str(), value.string()?)))
        .collect::<Result<Vec<_>, String>>()?;
    validate_context_facets(&facets)?;
    Ok(facets)
}

pub(super) fn open_mouth(
    mem: &mut SelectiveMemory,
    path: &str,
    body: &str,
    visitor: bool,
) -> Result<MouthDraft, HttpResponse> {
    let user = mouth_user(path, body)?;
    if visitor {
        return Ok(mem.open_mouth(&user));
    }
    let parse_request = || {
        let value = parse(body)?;
        let intent = match value.get("intent").map(Json::string) {
            Err(_) => RecallIntent::from_query(&user),
            Ok(Ok("decision")) => RecallIntent::Decision,
            Ok(Ok("factual")) => RecallIntent::Factual,
            Ok(Ok("creative")) => RecallIntent::Creative,
            Ok(Ok("factual_creative")) => RecallIntent::FactualCreative,
            _ => return Err("invalid recall intent".into()),
        };
        let context = value
            .get("context")
            .ok()
            .map(|_| bounded(&value, "context", 128))
            .transpose()?
            .map(str::to_owned);
        let facets = facets(&value)?;
        if context.is_none() && !facets.is_empty() {
            return Err("context is required with recall facets".into());
        }
        Ok((intent, context, facets))
    };
    let (intent, context, facets) = parse_request().map_err(|error: String| err(400, &error))?;
    match context {
        Some(context) => mem
            .open_mouth_in_context_with_intent(&user, &context, &facets, intent)
            .map_err(|e| err(400, &e)),
        None => Ok(mem.open_mouth_with_intent(&user, intent)),
    }
}

struct Experience<'a> {
    source: &'a str,
    observation_id: &'a str,
    context: &'a str,
    event: &'a str,
    excerpt: &'a str,
    facets: Vec<ContextFacet>,
    effect: Option<ActionEffect>,
    learning: ActionLearning,
}

impl<'a> Experience<'a> {
    fn parse(value: &'a Json) -> Result<Self, String> {
        let event = value.get("event")?.string()?.trim();
        let excerpt = value
            .get("excerpt")
            .ok()
            .map(Json::string)
            .transpose()?
            .unwrap_or(event);
        let source = bounded(value, "source", 128)?;
        if matches!(
            source,
            "interaction" | "talk" | "self-consolidation" | "sleep"
        ) {
            return Err("use a source that identifies the observation host".into());
        }
        let effect = value
            .get("action_effect")
            .ok()
            .map(|effect| {
                Ok::<_, String>(ActionEffect::new(
                    bounded(effect, "action", 160)?,
                    bounded(effect, "outcome", 160)?,
                ))
            })
            .transpose()?;
        let learning = match value.get("choice") {
            Ok(choice) if effect.is_some() => {
                let accepted = match choice.get("accepted")? {
                    Json::Bool(v) => *v,
                    _ => return Err("choice.accepted must be a boolean".into()),
                };
                ActionLearning::Choice(ActionChoice {
                    benefit: bounded(choice, "benefit", 64)?.to_ascii_lowercase(),
                    cost: bounded(choice, "cost", 64)?.to_ascii_lowercase(),
                    alternative: bounded(choice, "alternative", 160)?.into(),
                    accepted,
                })
            }
            Ok(_) => return Err("a trade-off requires an observed action and outcome".into()),
            Err(_) => ActionLearning::None,
        };
        Ok(Self {
            source,
            observation_id: bounded(value, "observation_id", 128)?,
            context: bounded(value, "context", 128)?,
            event,
            excerpt,
            facets: facets(value)?,
            effect,
            learning,
        })
    }
}

pub(super) fn record(mem: &mut SelectiveMemory, body: &str) -> HttpResponse {
    let input = match parse(body) {
        Ok(value) => value,
        Err(e) => return err(400, &e),
    };
    let experience = match Experience::parse(&input) {
        Ok(experience) => experience,
        Err(e) => return err(400, &e),
    };
    let Experience {
        source,
        observation_id,
        context,
        event,
        excerpt,
        facets,
        effect,
        learning,
    } = experience;
    let Some(retained_excerpt) = crate::encode::observation_excerpt(event, excerpt) else {
        return err(
            400,
            "use an exact passage of complete sentences within 48 words and 280 characters",
        );
    };
    let mut input = EncodeInput::observed(event, observation_id);
    input.source = source;
    input.schema = Some(context.into());
    input.personal.context = context.into();
    input.personal.scope_facets = facets;
    input.personal.action_effect = effect.clone();
    input.personal.action_learning = learning.clone();
    if let Err(e) = input.personal.validate() {
        return err(400, &e);
    }
    if let Some(trace) = mem
        .store
        .traces
        .values()
        .find(|t| t.source == source && t.observation_id.as_deref() == Some(observation_id))
    {
        // Compare the retained claim and annotations. The archive is audit-only.
        if !trace.has_observed_excerpt()
            || trace.reality.claim != retained_excerpt
            || trace.personal.context != context
            || trace.personal.scope_facets != input.personal.scope_facets
            || trace.personal.action_effect != effect
            || trace.personal.action_learning != learning
        {
            return err(
                409,
                "observation identity already bound to another retained observation",
            );
        }
        if let Err(e) = mem.save() {
            return err(500, &format!("memory persistence failed: {e}"));
        }
        return ok(obj([
            ("kept", Json::Bool(true)),
            ("replayed", Json::Bool(true)),
            ("trace_id", text(&trace.id)),
        ])
        .encode());
    }
    let result = match (effect, learning) {
        (Some(effect), ActionLearning::Choice(choice)) => {
            mem.record_action_result(input, context, effect, Some(choice), excerpt)
        }
        (Some(effect), _) => mem.record_action_result(input, context, effect, None, excerpt),
        (None, _) => mem.live_with_observed_excerpt(input, excerpt),
    };
    let result = match result {
        Ok(result) => result,
        Err(e) => return err(400, &e),
    };
    if let Err(e) = mem.save() {
        return err(500, &format!("memory persistence failed: {e}"));
    }
    ok(obj([
        ("kept", Json::Bool(result.kept)),
        ("replayed", Json::Bool(false)),
        ("score", num(result.score)),
        ("reason", text(result.reason)),
        ("trace_id", result.trace_id.map_or(Json::Null, text)),
    ])
    .encode())
}
