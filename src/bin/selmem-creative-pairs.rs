//! Matched pilot of creative recall with a single changed source episode.
use selmem::net::httpx::{extract_json_string, json_esc, post_json};
use selmem::{EncodeInput, EntityProfile, MemoryContextOptions, RecallIntent, SelectiveMemory};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const MODEL: &str = "grok-4.3";
const ENDPOINT: &str = "https://api.x.ai/v1/chat/completions";
const WORD_BUDGET: usize = 96;
const REMOTE: [&str; 2] = [
    "At a coat check I matched a torn ticket to its mate by fitting the two irregular paper edges back together.",
    "During a tool sort I matched each loose ring to its peg by tapping both pieces and listening for equal pitches.",
];
const QUARTZ: &str = "In a quiet attic above town, I noticed quartz crystals at dawn on a linen tray by an old brass telescope.";
const BACKGROUND: [&str; 6] = [
    "I wiped flour off a bread board and moved it above the cold ovens to dry.",
    "I found one glove inside a jacket that had been hanging beside the stairs since spring.",
    "I watered the rosemary in the courtyard just before an unexpected squall bent the stems.",
    "I counted the screws in a tin and put the five rusty ones into a separate envelope.",
    "I lent a spare scarf to a neighbor while we waited beside the closed swimming pool.",
    "I read a weather bulletin in the morning and folded it into the pocket of my raincoat.",
];

struct Brief {
    request: &'static str,
    primary: &'static str,
    topical: &'static str,
}

const BRIEFS: [Brief; 3] = [
    Brief {
        request: "Design a gallery visit that makes visitors look at a print twice and notice a different detail each time. Use paper and existing furniture.",
        primary: "Before lunch I watched gallery visitors glance at a print and walk away while the smaller detail they missed stayed visible nearby.",
        topical: "In the gallery visitors followed a clockwise route around the prints and only stopped at the labels closest to the doorway.",
    },
    Brief {
        request: "Design a system for a shared kiln room so members can collect their own fired pieces quickly from a crowded shelf. Use ordinary studio materials.",
        primary: "I saw members in the kiln room search a crowded shelf for their fired pieces after the names on their clay tags faded.",
        topical: "In the kiln room members kept a paper list of names on the shelf so later visitors could check the collection.",
    },
    Brief {
        request: "Design a way for passengers to find the correct platform queue at a ferry terminal during a detour. The plan must work without phones.",
        primary: "During a ferry terminal detour I watched passengers join the wrong platform queue because the temporary lane began beside the usual entrance.",
        topical: "At the ferry terminal passengers waited under a large sign, and the staff redirected each group after the loading crew arrived.",
    },
];

const INSTRUCTION: &str = "Propose one feasible, original design for the request. Explore how the two recorded observations might inform the same action. Use their concrete details if they improve the design. Explain the action, the mechanism that makes it work, and which details shaped it. Treat the application as a new proposal. Keep the answer within 140 words.";

fn record(book: &mut SelectiveMemory, id: &str, text: &str, salience: f32) -> Result<()> {
    let mut input = EncodeInput::observed(text, id);
    input.source = "field-notebook";
    input.self_relevance = salience;
    input.permanence = 0.9;
    let decision = book.live_with_observed_excerpt(input, text)?;
    if decision.kept_n != 1 {
        return Err(format!("expected one attested episode for {id}").into());
    }
    Ok(())
}

fn replay(brief: &Brief, remote: &str) -> Result<SelectiveMemory> {
    let mut profile = EntityProfile::new("Ada");
    profile.encode_threshold = 0.0;
    let mut book = SelectiveMemory::new(profile).detach_clock();
    record(&mut book, "primary", brief.primary, 0.75)?;
    record(&mut book, "topical", brief.topical, 0.25)?;
    for (index, note) in BACKGROUND.iter().enumerate() {
        record(&mut book, &format!("background-{index}"), note, 0.15)?;
    }
    record(&mut book, "remote", remote, 0.95)?;
    record(&mut book, "quartz", QUARTZ, 0.95)?;
    book.sleep();
    Ok(book)
}

fn recall(book: &mut SelectiveMemory, brief: &Brief, paired: bool) -> Result<[String; 2]> {
    book.set_memory_context_options(MemoryContextOptions {
        words: WORD_BUDGET,
        max_episodes: 2,
        creative_pairs: paired,
        ..MemoryContextOptions::default()
    })?;
    let draft = book.open_mouth_readonly(brief.request);
    let context = draft.memory_reply().filtered_context();
    book.cancel_mouth(&draft);
    if context.intent != Some(RecallIntent::Creative)
        || context.content_words > WORD_BUDGET
        || context.episodes.len() != 2
        || context
            .episodes
            .iter()
            .any(|e| e.truncated || e.evidence.is_none())
    {
        return Err("expected two complete sourced episodes within the budget".into());
    }
    let episodes = &context.episodes;
    let expected_pair =
        paired.then(|| [episodes[0].trace_id.clone(), episodes[1].trace_id.clone()]);
    if context.creative_pair != expected_pair {
        return Err("delivered pair differed from the selected episodes".into());
    }
    Ok([episodes[0].narrative.clone(), episodes[1].narrative.clone()])
}

struct Job {
    id: String,
    day: usize,
    brief: usize,
    arm: &'static str,
    evidence: [String; 2],
}

fn plan() -> Result<Vec<Job>> {
    if REMOTE
        .iter()
        .any(|text| text.split_whitespace().count() != QUARTZ.split_whitespace().count())
    {
        return Err("the shared distractor must match the swapped episode length".into());
    }
    let mut jobs = Vec::new();
    for (case, brief) in BRIEFS.iter().enumerate() {
        let mut a = replay(brief, REMOTE[0])?;
        let mut b = replay(brief, REMOTE[1])?;
        for (elapsed, day) in [(30.0, 30), (60.0, 90)] {
            for book in [&mut a, &mut b] {
                book.advance_hours(24.0 * elapsed);
                book.sleep();
            }
            let a_pair = recall(&mut a, brief, true)?;
            let b_pair = recall(&mut b, brief, true)?;
            let relevance = recall(&mut a, brief, false)?;
            let arms = [
                ("pair_a", a_pair),
                ("pair_b", b_pair),
                ("relevance", relevance),
            ];
            for ((arm, actual), expected) in arms.iter().zip([REMOTE[0], REMOTE[1], brief.topical])
            {
                if actual[0] != brief.primary || actual[1] != expected {
                    return Err(
                        format!("case {} day {day} {arm} received {:?}", case + 1, actual).into(),
                    );
                }
                if actual[1].split_whitespace().count() != REMOTE[0].split_whitespace().count() {
                    return Err(format!(
                        "case {} day {day} {arm} has an unmatched word count",
                        case + 1
                    )
                    .into());
                }
            }
            // Rotate the order of the three conditions across briefs and ages.
            let offset = (case + usize::from(day == 90)) % arms.len();
            for (arm, evidence) in arms.iter().cycle().skip(offset).take(arms.len()) {
                jobs.push(Job {
                    id: format!("C{:02}", jobs.len() + 1),
                    day,
                    brief: case,
                    arm,
                    evidence: evidence.clone(),
                });
            }
        }
    }
    Ok(jobs)
}

fn request(job: &Job) -> String {
    let [first, second] = &job.evidence;
    let human = format!(
        "{}\n\nObservation 1\n{first}\n\nObservation 2\n{second}",
        BRIEFS[job.brief].request
    );
    format!(
        "{{\"model\":\"{MODEL}\",\"messages\":[{{\"role\":\"system\",\"content\":\"{}\"}},{{\"role\":\"user\",\"content\":\"{}\"}}],\"reasoning_effort\":\"none\",\"max_tokens\":480,\"temperature\":0.4}}\n",
        json_esc(INSTRUCTION), json_esc(&human),
    )
}

fn write_frozen(path: &Path, contents: &str) -> Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temporary, contents)?;
    let install = fs::hard_link(&temporary, path);
    fs::remove_file(&temporary)?;
    match install {
        Ok(()) => Ok(()),
        Err(e)
            if e.kind() == ErrorKind::AlreadyExists && fs::read(path)? == contents.as_bytes() =>
        {
            Ok(())
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            Err(format!("frozen file changed: {}", path.display()).into())
        }
        Err(e) => Err(e.into()),
    }
}

fn export(out: &Path, jobs: &[Job]) -> Result<()> {
    let requests = out.join("requests");
    fs::create_dir_all(&requests)?;
    let mut design = String::from("id\tbrief\tday\tcondition\tmemory_words\n");
    for job in jobs {
        let words: usize = job
            .evidence
            .iter()
            .map(|e| e.split_whitespace().count())
            .sum();
        design.push_str(&format!(
            "{}\t{}\t{}\t{}\t{words}\n",
            job.id,
            job.brief + 1,
            job.day,
            job.arm
        ));
        write_frozen(&requests.join(format!("{}.json", job.id)), &request(job))?;
    }
    write_frozen(&out.join("design.tsv"), &design)
}

fn actor(out: &Path, jobs: &[Job], ceiling: usize) -> Result<()> {
    let key = std::env::var("GROK_API_KEY")
        .map_err(|_| "GROK_API_KEY is required for the actor phase")?;
    if key.trim().is_empty() {
        return Err("GROK_API_KEY is empty".into());
    }
    let replies = out.join("replies");
    let proposals = out.join("blind-proposals");
    let invalid = out.join("invalid-proposals");
    fs::create_dir_all(&replies)?;
    fs::create_dir_all(&proposals)?;
    let mut invalid_count = 0;
    let mut calls = 0;
    for job in jobs {
        let reply = replies.join(format!("{}.json", job.id));
        let raw = match fs::read_to_string(&reply) {
            Ok(raw) => raw,
            Err(error) if error.kind() == ErrorKind::NotFound && calls < ceiling => {
                calls += 1;
                eprintln!(
                    "Grok request {} ({calls}/{ceiling} this invocation)",
                    job.id
                );
                let raw = post_json(ENDPOINT, Some(key.trim()), &request(job))?;
                write_frozen(&reply, &raw)?;
                raw
            }
            Err(error) if error.kind() == ErrorKind::NotFound => break,
            Err(error) => return Err(error.into()),
        };
        let text = match proposal(&raw) {
            Ok(text) => text,
            Err(error) => {
                fs::create_dir_all(&invalid)?;
                write_frozen(
                    &invalid.join(format!("{}.txt", job.id)),
                    &format!("{error}\n"),
                )?;
                invalid_count += 1;
                continue;
            }
        };
        let blind = format!("{}\n\n{}\n\n{}\n", job.id, BRIEFS[job.brief].request, text,);
        write_frozen(&proposals.join(format!("{}.txt", job.id)), &blind)?;
    }
    let delivered = jobs
        .iter()
        .filter(|job| proposals.join(format!("{}.txt", job.id)).is_file())
        .count();
    println!(
        "Grok proposals {delivered}/{} ({invalid_count} invalid); {calls} HTTP calls in this invocation.",
        jobs.len()
    );
    Ok(())
}

fn proposal(raw: &str) -> Result<String> {
    if extract_json_string(raw, "finish_reason").as_deref() == Some("length") {
        return Err("truncated Grok proposal".into());
    }
    extract_json_string(raw, "content")
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| "Grok reply has no proposal".into())
}

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: selmem-creative-pairs --out DIR [--actor --max-http-calls N]";
    if args.next().as_deref() != Some("--out") {
        return Err(usage.into());
    }
    let out = PathBuf::from(args.next().ok_or(usage)?);
    let ceiling = match args.next().as_deref() {
        None => None,
        Some("--actor") if args.next().as_deref() == Some("--max-http-calls") => {
            Some(args.next().ok_or(usage)?.parse::<usize>()?)
        }
        _ => return Err(usage.into()),
    };
    if args.next().is_some() {
        return Err(usage.into());
    }
    let jobs = plan()?;
    export(&out, &jobs)?;
    println!(
        "Verified {} matched recall trials at days 30 and 90. Prepared {} actor requests.",
        jobs.len() / 3,
        jobs.len()
    );
    if let Some(ceiling) = ceiling {
        actor(&out, &jobs, ceiling)?;
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[test]
fn the_frozen_design_changes_only_the_second_observation() {
    assert_eq!(plan().unwrap().len(), BRIEFS.len() * 2 * 3);
}
