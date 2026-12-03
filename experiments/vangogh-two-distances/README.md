# Van Gogh at two viewing distances

One poster must show different dominant subjects at 768 and 32 pixels. The
first commission asks for a lighthouse in the thumbnail and hands sewing a
sail in the large image. Grok 4.3 supplies three-ink geometry in JSON. Rust
renders one canvas and area-averages that bitmap for the thumbnail.

`calibrate` produces a key and a fish using the same drawing grammar. The
key changes the fraction of dark ink in each cell. The fish changes the
orientation of the stripes. This fixture calibrates the renderer and uses
different subjects from the six study commissions.

## Memory conditions

The preparer opens the 903 letter files in edition order. It uses up to
two complete English paragraphs of 12 to 85 words per authored letter.
The two selected observations are short excerpts checked against the
edition at preparation time. The corpus and prompt plan have SHA-256
identifiers. Source IDs are available in the audit and omitted from the
actor prompt.

| Condition | Delivered context |
| --- | --- |
| Grok alone | Empty memory |
| RAG with both observations | Both source excerpts followed by ranked original paragraphs |
| SelMem | Both preserved observations followed by surviving lived trace text sampled across the history |
| SelMem with distance observation removed | Exact SelMem packet with its second entry replaced by token-matched administrative prose |

The replay uses one simulated night per 48 events and a deep night every
fourth night. The two observations are pinned so this study can test the
effect of their delivery. The rendered memories come from the lived store.
The planner omits additional traces linked to either pinned observation by
recorded operations. The original and ablated SelMem packets have the same
token count and place the edited entry in the same position. The RAG packet
is matched within 1% of that count using whole paragraphs. The reference
tokenizer is `cl100k_base`.

The default RAG blends BM25 and cosine on lexical hash sketches by
reciprocal rank fusion. To use actual semantic vectors, run
`embedding-inputs RUN OUT.json`. Embed each value in that SHA-256-to-text
map with the same model. Pass a cache shaped like
`{"model":"embedding model name","vectors":{"<sha256>":[0.21,-0.14]}}`
as the last argument to `plan RUN 8000 CACHE.json`. The planner requires a
valid vector for each text. Both RAG variants reserve the two observations.

This design tests transfer under controlled evidence delivery. It can measure
the effect of replacing the distance observation in the delivered prompt.
The result would be scoped to the readout, briefs, drawing grammar and
viewer protocol used here.

## Run from the SelMem repository root

Use Rust 1.89 or newer and the pinned letter edition from the Van Gogh data
preparation. Each preparation command takes a new output directory.

```sh
manifest=experiments/vangogh-two-distances/Cargo.toml
letters=experiments/vangogh-realistic/source/vangogh/tei/2025-03-12/letters
run=target/vangogh-two-distances-001

cargo run --release --locked --manifest-path "$manifest" -- calibrate target/vangogh-distance-calibration
cargo run --release --locked --manifest-path "$manifest" -- prepare "$letters" "$run"
cargo run --release --locked --manifest-path "$manifest" -- plan "$run"
```

The prepared bundle already contains the frozen `plan.json` and
`plan.sha256`. An existing Grok key is used from `GROK_API_KEY`.

```sh
cargo run --release --locked --manifest-path "$manifest" -- actor "$run" --max-http-calls 48
```

The cumulative cap counts attempted provider requests. A completed drawing
is recorded once and an invalid drawing counts as a failed design. Resume
with the same run directory and cap. Raise the cap explicitly if transport
errors consumed attempts. A rehearsal uses a separate copy of the plan and
`actor RUN --max-http-calls 48 --mock`. The rehearsal renders the calibration
fixture and marks the journal as mock.

## Revise the posters with visual feedback

The revision targets a failure seen in the pilot. The subject intended for
32 pixels often remained dominant in the 768-pixel view. Every condition
gets one extra turn with its original prompt, geometry, and both rendered
PNGs. Grok 4.3 revises the geometry to strengthen the near subject while
preserving the far reading. The original briefs, memory conditions, and
renderer define both passes.

Start from the complete original run with valid drawings. Skip
`refine-plan` when using the already frozen revision bundle. The plan
records the hashes of the draft plan and journal for pairing.

```sh
draft=target/vangogh-two-distances-001
revised=target/vangogh-two-distances-002
cargo run --release --locked --manifest-path "$manifest" -- refine-plan "$draft" "$revised"
cargo run --release --locked --manifest-path "$manifest" -- actor "$revised" --max-http-calls 48
```

The revision uses up to 48 new HTTP attempts. Resume with the same revision
directory and cap. Transport errors count toward the cap.

To measure the gain, score both passes under one blinded protocol.

```sh
panels=target/vangogh-two-distances-002-panels
cargo run --release --locked --manifest-path "$manifest" -- compare-panels "$draft" "$revised" "$panels"
cargo run --release --locked --manifest-path "$manifest" -- compare-score "$draft" "$revised" ratings.json
```

Assign each reader exactly one of `a/near`, `b/near`, `a/far`, or
`b/far` from the combined export. Each panel mixes drafts and revisions
under opaque IDs and contains at most one member of each pair. With valid
drawings in both passes, five unique readers per panel cover all views.
The response "two subjects are equally prominent" counts against sole
dominance. The same recognition rule applies to both passes.

`revision-scores.json` reports near, far, and double recognition by
condition and the paired gains and losses for each outcome. Use the
near gains, far losses, and joint gains together to interpret the change.
This comparison measures a second turn with visual feedback as a package.

## Compare the original renderer with balanced textures

The visual revision pilot left the dominant subject unchanged in most
drawings. The balanced texture renderer lets a mark change the direction
of its bands and preserve their mean color. It paints each 12-pixel square
from the same three inks. Rotating its bands permutes those pixels. Every
thumbnail pixel averages four complete squares, so changing grain alone
leaves the thumbnail exactly identical. Tone separately changes the ink
proportions. Both views come from the single printed surface.

`texture-calibrate` renders a key whose grain reveals a fish at close
range. It also produces the two views with uniform grain. The command
checks exact thumbnail equality and a changed large image.

The paired trial starts from the original frozen prompt plan. It makes
one fresh drawing for each of six briefs, four memory arms, and two
renderers, for 48 Grok attempts. Each pair keeps the original user
prompt, memory packet, model, and sampling settings. The system prompt
describes the corresponding drawing grammar. All four arms receive the
same instructions for each renderer. The comparison estimates the
effect of the drawing interface as a whole. Read memory comparisons
within each renderer and treat the six briefs as the unit of replication.

```sh
source=target/vangogh-two-distances-001
trial=target/vangogh-two-distances-003
cargo run --release --locked --manifest-path "$manifest" -- texture-calibrate target/vangogh-texture-calibration
cargo run --release --locked --manifest-path "$manifest" -- texture-plan "$source" "$trial"
cargo run --release --locked --manifest-path "$manifest" -- actor "$trial" --max-http-calls 48
```

Skip `texture-plan` when using the frozen bundle. Use the same actor
command to resume. When generation finishes, `texture-coverage.json`
counts how many of the 4096 visible texture cells use each tone and
grain in each valid balanced drawing.

Give each reader one of `blind/a/near`, `blind/b/near`, `blind/a/far`,
or `blind/b/far`. Each panel mixes the four memory arms and the two
renderers and includes at most one member of each pair. Arm labels are
hidden. The renderer styles remain visually distinguishable. Use at
least five independent readers per panel. The equal-dominance option
counts as a failure, alongside an incorrect subject or an invalid
drawing.

```sh
cargo run --release --locked --manifest-path "$manifest" -- score "$trial" ratings.json
```

`renderer-scores.json` reports near, far, and joint recognition by
memory arm and renderer and the paired gains and losses. It also counts
drawings where the far subject dominates at both sizes, using the same
80% recognition threshold in each panel. Compare joint recognition
first. Grain coverage shows which balanced drawings used both
orientations, and the near and far results show which reading changed.

## Score recognition

After generation, give each reader one of `blind/near/` or `blind/far/`
with its `index.html` and images. Give them the panel alone and use 100%
browser zoom. Each reader chooses a dominant subject per view, including
an unclear option. Collect at least five distinct readers per view.
Each valid drawing succeeds at a size if at least 80% of readers choose
the intended subject. The main endpoint requires success at both sizes.

Supply all ballots in one JSON array and use anonymous reader IDs.

```json
[{"id":"view-id-from-the-panel","reader":"reader-01","choice":"a lighthouse"}]
```

```sh
cargo run --release --locked --manifest-path "$manifest" -- score "$run" ratings.json
```

`scores.json` gives near, far and double-recognition counts by arm, all
brief and draw pairs, and the count of intact successes that lose only the
far reading under ablation. Treat the two draws per brief as related.

## Pilot results

The completed pilots used Grok 4.3 and one exploratory assistant reader.
Recognition counts reflect the reader's dominant-subject choices at both
sizes. The planned reader panel requires five distinct voters per view.

| Run | Recorded work | Dual recognition |
| --- | --- | --- |
| `vangogh-two-distances-001` | 48 valid drawings, 12 per memory condition | 1/12 with Grok alone, 0/12 with lexical RAG, 1/12 with intact SelMem, 0/12 with the distance observation replaced |
| `vangogh-two-distances-002` | 48 image-feedback revisions, 47 valid | 2/48 drafts to 1/48 revisions when both passes were rated together |
| `vangogh-two-distances-003` | 24 paired briefs and memory packets, 48 responses across the two renderers | Classic 1/24. Texture 0/24 as collected and 1/24 after offline recovery. |

The texture renderer accepted 11/24 drawings as collected. Offline repair
closed malformed objects or moved misplaced fields on the other 13.
All repairs preserved the numeric and categorical drawing values. On the
recovered set, the minority texture direction covered a median of 2.6%
of the canvas. The one dual success for each renderer occurred on the
same lock-and-owl brief under different memory conditions. These runs
expose a rendering and recognition bottleneck for the assay. A creative
benefit attributable to memory remains unmeasured.

## Letter sources

The edition is *Vincent van Gogh: The Letters*, edited by Leo Jansen,
Hans Luijten and Nienke Bakker, Van Gogh Museum and Huygens ING. The English
source passages follow the edition's CC BY-NC-SA 4.0 license.
[Pinned TEI edition](https://github.com/HuygensING/vangogh/tree/ab158199731faf965b4312ff98815f687b8a6811/tei/2025-03-12/letters).

Letter 260 describes rendering figures in a few firm strokes. Letter 827
describes adding green strokes that soften the sky from a distance.
[Letter 260](https://vangoghletters.org/vg/letters/let260/letter.html) and
[letter 827](https://vangoghletters.org/vg/letters/let827/letter.html).
