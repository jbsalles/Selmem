# Brussels at 100,000 memory tokens

This pilot asks Grok to revise Van Gogh's Brussels installation after two
hypothetical withdrawals. Each scenario requires four works. The actor has to
use the correspondence for historical state, frames and rail width. The score
records evidence available, claims correctly understood and the plan that
applied them.

## Prepared data

The replay takes the English letter bodies in edition order through the letter
of 22 December 1889, let830. It processes 831 letters with 1,104,757 source
tokens as measured by the importer, 5,013 events, 4,925 admissions and 105
simulated nights. The final readout includes 17,963 readable surviving traces.

Ranked retrieval combines BM25 and TF-IDF cosine over four common queries, using
reciprocal rank fusion. Same-letter and adjacent-entry reranking gives weight to
a fact whose subject is named by a neighboring entry. Ranked contexts put the
strongest records nearest the brief. The chronological control allocates
roughly equal per-letter prefix quotas. The cl100k reference token counts apply
to the memory block alone. The rubric, system instruction and optional review
text are supplied in addition.

| Arm | Reference memory tokens | Facts in store | Facts in context |
|---|---:|---:|---:|
| SelMem calendar | 100,000 | 5/7 | 5/7 |
| SelMem source passages | 100,000 | 7/7 | 7/7 |
| RAG | 99,987 | 7/7 | 7/7 |
| Chronological extract | 100,000 | 7/7 | 3/7 |

The two SelMem arms use the same trajectory. The extended arm adds to the
calendar view bounded excerpts for receipts and scoped rules. These excerpts
come from admitted source events, with a maximum of 64 words and 512 characters
per slot. Extracting from the event preserves rules across split admission.
Replay reads living traces without opening the sealed archive. The RAG arm
ranks raw event text from the same history.

The seven audited claims are the Wheatfield receipt, its mounting state, its
scheduled dispatch, the Sunflowers frame, other frames, rail width and the
Bedroom's artistic aim. The pilot separates receipt, mounting and dispatch
into distinct response fields. The actor must supply a contiguous quote and
letter ID when it claims an answer. Unknown can be reported with a null citation.

The primary metric is grounded plans on the first pass. An exhaustive search
over eligible works gives the maximum retained count under the layout
constraints. The score also checks required source citations and the framing
rules. Optional review gives the same memory, the previous reply and checks
visible from the brief and citations. The four briefs share one history.
The coverage table describes the regenerated inputs.

## Recorded first pass

`vangogh-brussels-100k-003` recorded 16 first-pass Grok 4.3 replies,
four per arm. Each reply was scored on seven facts and the proposed layout.

| Arm | Correct fact values | Values grounded by the original scorer | Valid layouts |
|---|---:|---:|---:|
| SelMem calendar | 20/28 | 5/28 | 0/4 |
| SelMem source passages | 23/28 | 20/28 | 0/4 |
| Raw RAG | 23/28 | 13/28 | 0/4 |
| Chronological extract | 21/28 | 0/28 | 0/4 |

Preserving source passages raised factual coverage from five of seven to all
seven in the SelMem context. The source passage and RAG arms tied on correct
fact values and differed on correctly attributed quotes. No arm completed the
layout under the specified constraints.

The original `scores.json` export has SHA-256
`23289280eebe887978e6f56d552744d8e512aea311cdbd1bd475d4a4fff8e4e3`.
The [shipment transition pilot](BRUSSELS-100K-V3.md) then isolates the dated
state change with a common layout solver.

## Run the frozen pilot

From the SelMem checkout, extract the archive to target and run the launcher.
Required tools are Git, stable Rust 1.89 or newer, SQLite development libraries,
GNU sha256sum and curl. Export GROK_API_KEY or XAI_API_KEY before launching.

    mkdir -p target
    tar -xzf "$HOME/Downloads/vangogh-brussels-100k-003.tar.gz" -C target
    bash target/vangogh-brussels-100k-003/run.sh

The patch was checked against ca6435a. The run makes up to 16 HTTP attempts by
default. Each attempt counts towards the cumulative cap regardless of outcome.
If an attempt fails, re-run with a higher cap to continue. After a successful
first pass, use the same launcher with arguments 32 1 to request one review per
job. The first-pass scores remain available separately. The actor is configured
for grok-4.3 with reasoning set to none.

The directory holds the frozen plan, preflight report and replay readout.
Results go in scores.json, blind.json, attempts.json and raw/attempt-*.json.

## Rebuild from source

    cargo build --release --locked --manifest-path experiments/vangogh-realistic/Cargo.toml --bin brussels-100k-v2
    mkdir -p target/brussels-v2
    bin=experiments/vangogh-realistic/target/release/brussels-100k-v2
    source_dir=experiments/vangogh-realistic/source/vangogh/tei/2025-03-12/letters
    "$bin" export-letters "$source_dir" target/brussels-v2/letters.json
    "$bin" replay target/brussels-v2/letters.json target/brussels-v2/readout.json
    "$bin" prepare target/brussels-v2/letters.json target/brussels-v2/readout.json target/brussels-v2/rebuilt

Source edition HuygensING/vangogh at commit
ab158199731faf965b4312ff98815f687b8a6811. Edited by Leo Jansen, Hans Luijten and
Nienke Bakker for the Van Gogh Museum and the Huygens Institute. The English
edition text in the prepared artifact is licensed CC BY-NC-SA 4.0.
[Source edition](https://github.com/HuygensING/vangogh/tree/ab158199731faf965b4312ff98815f687b8a6811/tei/2025-03-12/letters)
