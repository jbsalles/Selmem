use super::*;
use selmem::{
    ActionChoice, ActionEffect, CreativeIntent, CreativeOperation, CreativeRequest,
    CreativeStrategy,
};

// Every plate is cut from a retained core. Even word lengths leave a hole.
// Never use case number, event position, source usefulness or a brief in the press.
fn plate(s: &str) -> u16 {
    s.split_whitespace()
        .map(|w| w.chars().filter(|c| c.is_alphabetic()).count())
        .filter(|&n| n > 0)
        .cycle()
        .take(16)
        .fold(0, |bits, n| bits << 1 | (n % 2) as u16)
}
fn print(op: CreativeOperation, a: u16, b: u16) -> u16 {
    use CreativeOperation::*;
    match op {
        Analogy => a | b.rotate_left(4),
        Inversion => a.reverse_bits() & b,
        Juxtaposition => (a & 0xff00) | (b & 0xff),
        Substitution => (a & 0xaaaa) | (b & 0x5555),
        Abstraction => a & b,
        ConstraintTransfer => a & b.rotate_left(1),
        PerspectiveShift => a.reverse_bits() ^ b,
        Recombination => a | b,
        Contradiction => a ^ b,
        Absence => a & !b,
    }
}
fn pass(bits: u16, dense: bool) -> bool {
    let n = bits.count_ones();
    if dense {
        (9..=15).contains(&n)
    } else {
        (1..=7).contains(&n)
    }
}
pub(super) const PRACTICE: [&str; 7] = [
    "Design a repeat print about a missing key and a changed plan.",
    "Invent a single mark for borrowed items and a broken promise.",
    "Paint a contrast between an empty doorway and a shared meal.",
    "Design a sign about the cost of a mistake in the records.",
    "Make a drawing about routine visits and an unexpected change.",
    "Design an image where a lost parcel turns into a gift.",
    "Make a portrait about a promise to help with limited time.",
];

pub fn choose(
    m: &mut SelectiveMemory,
    query: &str,
    dense: bool,
    audit: bool,
) -> (Option<CreativeIntent>, Value) {
    let plan = m.plan_creative_with(
        query,
        CreativeRequest {
            select_intent: true,
            max_episodes: 32,
            budget: BUDGET,
            ..Default::default()
        },
        CreativeStrategy::all(),
        tokens,
    );
    assert!(tokens(&plan.output.context.text) <= BUDGET);
    let Some(intent) = plan.intent else {
        if audit {
            return (
                None,
                json!({"query":query,"pass":false,"abstain":true,"examined":plan.pairs_examined,"candidates":plan.candidates,"delivered":plan.delivered_ids.len()}),
            );
        }
        return (None, json!({"query":query,"pass":false,"abstain":true}));
    };
    let hyp = intent.hypothesis();
    let [a, b] = hyp
        .sources
        .each_ref()
        .map(|id| plate(&m.store.traces[id].core));
    let mask = print(hyp.operation, a, b);
    let mut result = json!({"query":query,"sources":hyp.sources,"op":format!("{:?}",hyp.operation),"cached":intent.from_rumination(),"plates":[a,b],"mask":mask,"ink":mask.count_ones(),"pass":pass(mask,dense),"abstain":false});
    // Counterfactual inspection is strictly after selection. Never return
    // these outcomes to the learner or to a later training session.
    if !plan.pair_alternatives.is_empty() {
        let mut supported = 0;
        let mut feasible = false;
        let mut stencils = std::collections::BTreeSet::new();
        let mut distinct = std::collections::BTreeSet::new();
        for (pair, factor) in &plan.pair_alternatives {
            let [x, y] = pair.each_ref().map(|id| plate(&m.store.traces[id].core));
            let mut ids = pair.each_ref();
            ids.sort();
            distinct.insert(ids);
            stencils.insert(print(hyp.operation, x, y));
            feasible |= pass(print(hyp.operation, x, y), dense);
            supported += usize::from(*factor != 1.);
        }
        if audit {
            result["unique_pairs"] = json!(distinct.len());
            result["candidates"] = json!(plan.candidates);
            result["delivered"] = json!(plan.delivered_ids.len());
            result["stencils"] = json!(stencils.len());
            result["examined"] = json!(plan.pairs_examined);
            result["ranking_hash"] =
                json!(hash(serde_json::to_vec(&plan.pair_alternatives).unwrap()));
        }
        result["shortlist"] = json!(plan.pair_alternatives.len());
        result["adjusted"] = json!(supported);
        result["feasible"] = json!(feasible);
    }
    (Some(intent), result)
}
pub fn practice(books: &mut [SelectiveMemory; 2], day: usize, dense: bool) -> Result<Value> {
    let [learner, witness] = books;
    let query = PRACTICE[(day / 7 - 1) % PRACTICE.len()];
    let (intent, mut result) = choose(learner, query, dense, false);
    result["day"] = json!(day);
    result["credited"] = json!(false);
    let Some(intent) = intent else {
        return Ok(result);
    };
    let accepted = result["pass"] == true;
    let verdict = if accepted { "passed" } else { "failed" };
    let id = format!("proof-{day}");
    let op = format!("{:?}", intent.hypothesis().operation);
    let action = format!("printing with {op}");
    let effect = format!("proof {verdict} inspection");
    let alternative = "reusing the previous block";
    let text = format!(
        "On shift {day} I chose {action} over {alternative} and the {effect} with {} inked cells.",
        result["ink"]
    );
    let input = || {
        let mut x = EncodeInput::observed(&text, &id);
        x.source = "proof-press";
        x.permanence = 0.95;
        x.self_relevance = 0.9;
        x.arousal = 0.7;
        x
    };
    let choice = ActionChoice {
        benefit: "legibility".into(),
        cost: "paper".into(),
        alternative: alternative.into(),
        accepted,
    };
    let outcome = ActionEffect::new(&action, &effect);
    let before = learner.creative_stats().trials;
    let d = learner.record_creative_result(
        &intent,
        input(),
        "print workshop",
        outcome.clone(),
        choice.clone(),
        &text,
    )?;
    let w =
        witness.record_action_result(input(), "print workshop", outcome, Some(choice), &text)?;
    result["credited"] = json!(learner.creative_stats().trials > before);
    result["kept"] = json!([d.kept, w.kept]);
    assert_eq!(witness.creative_stats().trials, 0);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn operation_alone_does_not_decide() {
        let x = print(CreativeOperation::Recombination, 1, 2);
        let y = print(CreativeOperation::Recombination, 0xff, 0x100);
        assert!(pass(x, false) && !pass(x, true));
        assert!(!pass(y, false) && pass(y, true));
        for mask in [0, 0xff, u16::MAX] {
            assert!(!pass(mask, false) && !pass(mask, true));
        }
        assert_eq!(plate("a bb!"), 0xaaaa);
    }
    #[test]
    fn equal_initial_states_and_only_the_agent_earns_credit() -> Result<()> {
        let mut books = [book(0), book(0)];
        for m in &mut books {
            m.profile.encode_threshold = 0.;
            for (id, event) in [
                ("a", "I lost a single copper key."),
                ("b", "I promised to repeat the changed plan."),
            ] {
                let mut input = EncodeInput::observed(event, id);
                input.source = "diary";
                input.self_relevance = 0.95;
                m.live_with(input);
            }
        }
        let trial = practice(&mut books, 7, false)?;
        assert_eq!(trial["credited"], true);
        assert_eq!(trial["kept"], json!([true, true]));
        assert_eq!(books[0].creative_stats().trials, 1);
        assert_eq!(books[1].creative_stats().trials, 0);
        Ok(())
    }
}
