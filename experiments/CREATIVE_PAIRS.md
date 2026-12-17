# Creative recall with a swapped lived episode

The pilot asks whether a distant observation changes a concrete design choice
and whether the change improves originality and usefulness. Three briefs
cover a gallery visit, a kiln room, and a ferry queue.

Each brief has two synthetic histories that share nine observed episodes.
They include a quartz observation with the same salience and word count as
the swapped source. The tenth episode concerns either fitting torn edges
at a coat check or matching pitches during a tool sort. Both histories receive
the same briefs after jumps to days 30 and 90. The organ sleeps after intake and at each
checkpoint. Each probe uses ordinary read-only creative recall.

There are three conditions per brief and checkpoint. The recalled primary
episode stays the same. The second episode is either the coat check, the tool
sort, or the topical episode selected with creative pairs disabled. The runner
requires two complete sourced passages and matches the delivered word count
across conditions within each brief. The request to the actor contains the
same instructions and two observation slots under anonymous IDs. Episode
clock times and internal trace IDs are omitted from this packet.

## Replay and generation

```bash
cargo run --release --bin selmem-creative-pairs -- \
  --out target/creative-pairs-quartz-002
```

The replay verifies all six matched comparisons with the quartz observation
present and prepares 18 requests. It uses local selection and deterministic
replay with durable observed excerpts and the same 96-word memory ceiling.
`design.tsv` records the assignment. Leave
the design key with the analyst while the proposals are being reviewed.

With `GROK_API_KEY` set in the environment, the same command can run the
prepared requests through Grok 4.3. The cap applies to each invocation.
Completed provider replies are reused on restart.

```bash
cargo run --release --bin selmem-creative-pairs -- \
  --out target/creative-pairs-quartz-002 --actor --max-http-calls 18
```

## Readout

Two reviewers can independently describe the first actionable mechanism and
score usefulness and mechanism originality from 1 to 5 in `blind-proposals`.
They should also mark whether each design meets the constraints of the brief.
After unblinding, compare the mechanisms against the swapped detail and
against the relevance control. A switch is persuasive when the operation
changes in a way that follows the swapped observation and both designs meet
the brief. A creativity gain requires useful and original actions relative
to the relevance control. Report the two ages within each brief as repeated
probes of that brief.
