# Van Gogh memory transposition

`vangogh-memory-transposition-001` tested whether two histories could assign
different meanings to the same observation and retain those meanings through
sleep. Its planned creative test would exchange the interpretations between
histories while holding the facts and commission fixed.

## What ran

The two histories shared 67 Van Gogh letters, with 375 of 377 chunks admitted,
and eight fictional studio observations. Each history had 32 controlled
co-recall episodes. The schedule changed which observations were paired.
SelMem's association learner recorded the links. The four focal links had
weights between 0.637 and 0.641 at the reconstruction checkpoint.

Grok 4.3 retold each of two focal observations in each history using its
paired observation, then evaluated each retelling in a separate request.
All eight calls completed. The runner wrote the three accepted retellings
into the living gists and recorded their source links. The factual cores
remained available as separate fields. The retelling requests had no design
commission.

| Focal observation | History A | History B |
| --- | --- | --- |
| A print between blue and gray panels | A mark noticed on a second pass suggested that the placement revealed the print gradually. Accepted. | A cloth strip beside a darker ribbon suggested that the neighboring panels changed the perceived tone. Accepted. |
| A model beside a hand mirror | A crease seen under a lamp suggested a new reading of the model. Accepted by the automated check. The relation remained vague on review. | A reflection was compared with the feel of a stone after touching a tile. Rejected because the retelling specified no change in how the model was understood. |

The print offers two distinct interpretations of the same event. One gives
weight to when a detail becomes visible. The other gives weight to how its
neighbors change perception. Both histories used the same model for
retelling and checking, and the paired observations came from a scripted
schedule. The two focal events and their associates were fictional studio
material. The letters supplied common background for the replay.

## Retention and recall

All three accepted gists and their factual cores were identical at days
0, 1, 8 and 30. The runner probed the four known trace IDs through SelMem's
read-only, caller-marked recall path.

| Nights after retelling | Fidelity range across four traces | Narrated text |
| --- | --- | --- |
| 0 | 0.742–0.744 | Living gist on 4/4 traces |
| 1 | 0.716–0.718 | Living gist on 4/4 traces |
| 8 | 0.565–0.567 | Living gist on 4/4 traces |
| 30 | 0.323–0.325 | Factual core on 4/4 traces |

At day 30 the interpretations were still in storage. The rule narrator
returned the available core even with the trace IDs marked. All four
traces were below its fidelity threshold of 0.42. An uncued commission
would additionally test which traces the organ selects.

## Creative test status

The pilot required two accepted, distinct and accessible pairs of gists at
day 30. The rejected model retelling left one history with only one accepted
gist. As a result `actor_gate_passed` was false, and the run produced zero
of 72 planned proposals. The original, own-history and exchanged-history
conditions have no measured originality, utility or signature scores.
Increasing the cap in that run reuses the saved verdict.

A single-episode follow-up can test whether design mechanisms follow the
transposed interpretation on unseen commissions. The print provides an
exploratory pair. A replication can select a letter episode and briefs
before generation, then measure whether a provenance-linked subjective
interpretation reaches the actor through the ordinary recall path. With
the facts and briefs held fixed, independent blind readers can score
mechanism, originality, utility and feasibility.

## Provenance

The audit compared `attempts.json` with the eight raw provider replies and
checked the frozen acquisition files against `SHA256SUMS`. The real
`readout.json` gives the four verdicts and the four checkpoints. The bundle's
`offline-validation.json` records a simulated rehearsal of the runner.
The analyzed readout has SHA-256
`999483fbba98f5d939d0391b5a4cf03a5b4efbad4a2c3c569caba26ec91caa4c`.
[Protocol and runner](vangogh-realistic/MEMORY-TRANSPOSITION.md).
