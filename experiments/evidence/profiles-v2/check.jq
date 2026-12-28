# Count all sign flips of the 30 paired sums using their frequency distribution.
def paired:
  . as $d
  | if length != 30 then error("Expected 30 paired sums") else . end
  | (add) as $total
  | (reduce $d[] as $x ({"0": 1};
      reduce to_entries[] as $pair ({};
        .[(($pair.key | tonumber) + $x) | tostring] += $pair.value
        | .[(($pair.key | tonumber) - $x) | tostring] += $pair.value
      ))) as $counts
  | {gap: ($total / 90),
     wins_ties_losses: [($d | map(select(. > 0)) | length),
                        ($d | map(select(. == 0)) | length),
                        ($d | map(select(. < 0)) | length)],
     p: ([$counts | to_entries[] | select((.key | tonumber) as $v |
            ($v * $v) >= ($total * $total)) | .value] | add / pow(2; 30))};

.runs as $r
| if (.briefs != 30 or .rounds != 3 or .answers != 540 or
      .profile_order != ["Adaptive","Minimal","Raw BM25"] or
      ($r | map(.model)) != ["Grok 4.3","GPT-6 Luna"])
  then error("Unexpected design") else . end
| [$r[] | . as $run
   | (.originality_totals_by_round | map(add)) as $totals
   | if ($totals | map(. / 90 * 100 | round)) != (.mean_scores | map(.[0] * 100 | round))
     then error("Mean and round totals disagree") else . end
   | (.contrast_sum_by_brief | paired) as $test
   | if ($test.wins_ties_losses != $run.wins_ties_losses or
         ($test.p * 100000 | round) != ($run.paired_p * 100000 | round) or
         ($run.contrast_sum_by_brief | add) != ($totals[0] - $totals[2]))
     then error("Contrast mismatch") else {model} + $test end] as $runs
| {originality: $runs,
   grok_minus_luna: ([range(30) as $i |
     $r[0].contrast_sum_by_brief[$i] - $r[1].contrast_sum_by_brief[$i]] | paired),
   grok_minimal_minus_bm25_relevance:
     ($r[0].minimal_minus_bm25_relevance_sum_by_brief | paired),
   motif_rates: [$r[] | .motif_matches_same_different as $m |
     {model, same: ($m[0]/270), different: ($m[1]/540)}]}
