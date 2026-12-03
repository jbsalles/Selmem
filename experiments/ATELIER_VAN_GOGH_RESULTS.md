# Atelier 004 and Van Gogh pilot results

These are Grok 4.3 runs from November–December 2026. Each result uses the
scoring rule and denominator of its own pilot.

## Atelier 004

`atelier-004-pilot-001` returned 48 layouts across two held-out workshops.
Both trial reports reached all 48 prompts and every layout passed the grid
check. Both arms used BM25. One ranked surviving SelMem cores and the other
ranked complete source reports. One blind assistant rated the layouts.

| Memory cap | Ranked entries | Mean delivered tokens | Feasible forward pairs with a route | Mean utility /5 | Mean originality /5 |
| ---: | --- | ---: | ---: | ---: | ---: |
| 512 | SelMem cores | 485 | 0/6 | 3.17 | 2.42 |
| 512 | Raw reports | 491 | 3/6 | 3.83 | 2.25 |
| 4,096 | SelMem cores | 1,037 | 2/6 | 3.58 | 2.42 |
| 4,096 | Raw reports | 4,085 | 4/6 | 3.58 | 2.25 |

A successful pair changes its first-glance device to follow the swapped
trial outcome, meets the brief on both sides and retains a plausible route
to the second target. At the wider cap, both arms delivered the reports with
mean utility 3.58/5. The core arm used about a quarter of the delivered
tokens and had fewer strict transfer successes. Alternative device labels
overlap the pair counts. The comparison used one draw per cell and one
rater, with different delivered lengths and trial positions.

## Brussels exhibition and shipment state

- `vangogh-brussels-100k-002` returned 12 proposals. The raw RAG arm found
  1/4 valid layouts. SelMem and the chronological extract each found 0/4.
- `vangogh-brussels-100k-003` returned 16 proposals. SelMem source passages
  and raw RAG each scored 23/28 correct fact values. The original scorer
  grounded 20/28 and 13/28 values respectively. All four arms found 0/4
  valid layouts.
- `vangogh-brussels-100k-004` returned 16 replies at two history cutoffs.
  The earlier cutoff includes Vincent's report that he sent the Wheatfield.
  The later cutoff includes Theo's confirmation of receipt.

| Brussels 004 arm | 4k before | 4k after | 100k before | 100k after |
| --- | ---: | ---: | ---: | ---: |
| SelMem passages | 1 | 0 | 1 | 0 |
| SelMem linked | 1 | 0 | 0 | 0 |
| Raw RAG | 0 | 0 | 0 | 0 |
| RAG plus linked windows | 1 | 0 | 0 | 0 |

Each cell is one reply and records whether the action and applicable custody,
mounting and departure claims were grounded. **Zero of eight arm-and-budget
pairs succeeded at both cutoffs.** Seven of eight later contexts contained
the receipt confirmation. All eight later replies missed the change from
sent to received. Two chose the expected action and failed the custody
requirement. This is one shipment transition with one reply per cell.

## Memory transposition

`vangogh-memory-transposition-001` gave two rehearsal histories the same
studio events and different co-recall pairings. A remembered print placement
emphasized gradual revelation in one history and contrast between neighboring
objects in the other. The 67 Van Gogh letters supplied shared background.

Three of four retellings passed the automated check. Their gists and factual
cores persisted through 30 simulated nights. The narrator returned the gist
for all four marked probes at day 8 and the factual core for all four at
day 30, when fidelity had fallen to 0.323–0.325. The rejected retelling left
one history with an incomplete pair. The creative phase stopped at the
acceptance gate with **0 of 72 planned proposals** collected.

## Attribution and visual follow-ups

- In `vangogh-delacroix-replay-001`, changing the credited painter from
  Vincent to Delacroix changed the first action in 2/4 matched briefs.
  Neither changed pair met the feasibility requirement in both conditions.
  Feasibility was judged by one exploratory reader.
- In `vangogh-two-distances-002`, recognition at both distances went from
  2/48 drafts to 1/48 image-feedback revisions in an exploratory reread.
  In the separate renderer comparison `vangogh-two-distances-003`, the
  classic renderer reached 1/24 and the texture renderer reached 0/24 as
  collected and 1/24 after offline repair of malformed drawing responses.

The measured outcomes include more compact report delivery, changes to
remembered meaning and some changes in a proposed action. Useful creative
transfer attributable to reconstructed memory remains unestablished.
