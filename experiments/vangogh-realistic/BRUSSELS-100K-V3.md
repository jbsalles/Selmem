# Brussels shipment transition at 4k and 100k

The [preceding layout pilot](BRUSSELS-100K-V2.md#recorded-first-pass) obtained
zero valid layouts in each arm. The source passage and raw RAG arms both
reached 23 correct fact values out of 28.

This pilot asks Grok to identify what changed when the Wheatfield reached Theo.
The two histories end at letters 829 and 830. Vincent first reports that he
sent the work. Theo then confirms receipt, reports that Tanguy is mounting it
and gives the planned Brussels departure. The task requires a quoted historical
state and an operational recommendation. Hypothetical withdrawals are applied
after the reply by a common Rust layout solver. Two of its three fixtures change
their optimal inventory across the handoff. The third removes the Wheatfield at
both cutoffs as a control.

## Arms and measurement

| Arm | Data before the common ranker |
|---|---|
| SelMem passages | Surviving reconstructed traces and admitted short transfer, calendar and scoped-rule excerpts |
| SelMem linked | Same trajectory, with bounded continuous windows replacing short excerpts when they share an event |
| Raw RAG | Unmodified source chunks with letter attribution |
| RAG plus linked windows | Same raw chunks and windows extracted with the same organ rule |

The organ captures an excerpt only on an admitted trace. When admission splits
an observation, the first admitted fragment carries the source window derived
from the whole event. The window preserves transfer and calendar statements
when they occur within one bounded contiguous span. The main capture limits
are 64 words and 512 characters per short excerpt and 110 words and 800
characters per linked span. This uses lexical patterns and requires no
generated summaries or reads from the sealed archive. The option persists
the stored wording in text and SQLite snapshots. The experimental replay
uses an exact lexical novelty cache and a separate retrieval view.

Both budgets are maximum cl100k reference tokens of memory. All arms use
BM25 and TF-IDF cosine reciprocal-rank fusion, same-letter neighbors, and a
recency prior for the shipment query. The arm is blind to the actor. The
brief, declared cutoff, model settings and output allowance are matched.
No evidence rows after the declared cutoff are supplied. The paired cuts
share an admission trajectory and differ by six events.

The original emitted answer, verified quote binding and normalized measurements
are scored separately. A citation is repaired only when its contiguous quote
occurs under exactly one letter ID in the actor's own context. A quoted rail
measurement can be converted deterministically to centimetres. A geometry
result requires a bound custody claim and a rail measurement extracted from
the bound quote. The solver enforces distinct IDs, withdrawals, pair
adjacency and width, then maximizes retention of Vincent's submitted works.
Reserve works and dimensions are fixtures. The historical action score
requires the proposed action and the correctly grounded custody, mounting
and departure rows. The primary paired outcome requires both cutoffs to
succeed at the same budget and arm. Reports are kept per round.

## Offline iterations

The first packing trial at 12,000 tokens put four of five reported facts in
every early context and six of seven in every late context. That trial also
assembled short excerpts into a single row. The next iteration keeps each
short excerpt as a separate row to prevent quotes crossing artificial
boundaries. It sets the lower budget to 4,000. It then applies the same
recency prior to all four arms for a stronger raw RAG baseline.

| Arm | 4k before | 4k after | 100k before | 100k after |
|---|---:|---:|---:|---:|
| SelMem passages | 4/5 | 4/7 | 5/5 | 7/7 |
| SelMem linked | 4/5 | 4/7 | 5/5 | 7/7 |
| Raw RAG | 2/5 | 1/7 | 5/5 | 7/7 |
| RAG plus linked windows | 2/5 | 4/7 | 5/5 | 7/7 |

The late 4k linked SelMem and linked RAG contexts both carry receipt, mounting
and scheduled departure in one continuous entry from letter 830. SelMem
passages has these facts in separate rows. The raw RAG context at that
budget contains the organizer's rail length and misses the shipment update.
The table reports exact source coverage and excludes the two unreported
early values. It contains no observations of new Grok behavior.

This pilot is a within-history case study. The linked RAG control tests
whether any advantage is attributable to window extraction alone. The 4k
budget was chosen after the offline coverage trial. A general result
requires additional correspondence histories selected in advance.

## Recorded first pass

`vangogh-brussels-100k-004` recorded 16 valid JSON replies from Grok 4.3.
Each table cell contains one reply. A grounded action must use the expected
action and ground the applicable custody, mounting and departure claims.

| Arm | 4k before | 4k after | 100k before | 100k after |
|---|---:|---:|---:|---:|
| SelMem passages | 1 | 0 | 1 | 0 |
| SelMem linked | 1 | 0 | 0 | 0 |
| Raw RAG | 0 | 0 | 0 | 0 |
| RAG plus linked windows | 1 | 0 | 0 | 0 |

Zero of eight arm-and-budget pairs grounded the action at both cutoffs.
The scorer found the receipt available in seven of eight late contexts.
All eight late replies missed the change from sent to received. Two replies
nevertheless proposed coordinating mounting and dispatch. Both failed the
custody requirement for a grounded action.

The 4k memory blocks held 3,984–4,000 reference tokens and xAI reported
4,523–4,543 prompt tokens. At 100k those ranges were 99,996–100,000 and
97,611–98,370. The two counts use different tokenizers and apply to different
inputs. These are measurements from one shipment update, with one response
per cutoff, arm and budget.

The original `scores.json` export has SHA-256
`9152c92df58dab2c8c58f49488c0c22a2836ed53ef853a2524d1b79e02482706`.

## Reproduce the frozen runs

From the repository, extract the archive to target and run the supplied
launcher with GROK_API_KEY or XAI_API_KEY exported. The launcher checks
the archive contents and applies the patch to an isolated ca6435a Git worktree
inside the run directory. It requires Rust 1.89 or later, SQLite development
libraries, Git, curl and GNU sha256sum.

    mkdir -p target
    tar -xzf "$HOME/Downloads/vangogh-brussels-100k-004.tar.gz" -C target
    bash target/vangogh-brussels-100k-004/run.sh

The 16 equally matched first-pass jobs cover two cutoffs, two budgets and
four arms. Each attempt counts towards the cumulative cap. A run interrupted
by a transport error can be resumed with a higher cap. One optional matched
review costs at most 16 more attempts and is enabled by arguments 32 1.
The review receives the same original context, the earlier reply and
diagnostics visible from the reply and context. It has no reference answers.
The run writes attempts.json, raw replies, blind.json and scores.json.

To rebuild the contexts from the pinned TEI edition, use `brussels-100k-v3`
in the isolated pilot checkout. The three commands are
`export-letters TEI_DIR LETTERS.json`, `replay LETTERS.json READOUT.json`
and `prepare LETTERS.json READOUT.json RUN`. The original measurements
processed 5,013 events from 831 letters. The early cutoff contains 5,007
events from 830 letters.

The English text comes from the Van Gogh Museum and Huygens Institute
edition edited by Leo Jansen, Hans Luijten and Nienke Bakker. Edition text
is licensed CC BY-NC-SA 4.0.
[Source edition](https://github.com/HuygensING/vangogh/tree/ab158199731faf965b4312ff98815f687b8a6811/tei/2025-03-12/letters)
