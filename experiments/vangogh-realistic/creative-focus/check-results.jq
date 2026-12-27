# Run with jq -e -f check-results.jq ../../evidence/creative-focus/summary.json
def require_ok($cond; $msg): if $cond then . else error($msg) end;
def sign_test($wins; $losses):
  ($wins + $losses) as $n |
  ([$wins, $losses] | min) as $tail |
  # Sum binomial coefficients in the smaller tail, including zero.
  reduce range(1; $tail + 1) as $i
    ({term:1, total:1};
     .term = (.term * ($n + 1 - $i) / $i) | .total += .term)
  | [1, (2 * .total / pow(2; $n))] | min;
def integer_in($lo; $hi):
  type == "number" and floor == . and . >= $lo and . <= $hi;

require_ok(.briefs == 30 and .draws_per_cell == 3 and
           (.axis_order | length) == 4 and
           (.models | keys) == ["GPT-5.4", "Grok 4.3"]; "unexpected design")
| (.briefs * .draws_per_cell) as $n
| (.draws_per_cell * (.axis_order | length)) as $scale
| .briefs as $b
| .models | map_values(
    .H_minus_A_sum_by_brief as $d
    | require_ok((.arms | keys) == ["A","C","H"] and
        all(.arms[];
          (.axis_totals | length == 4 and all(.[]; integer_in($n; 5*$n))) and
          (.hard_violations | integer_in(0; $n)) and
          (.over_180_words | integer_in(0; $n))); "invalid arm totals")
    | require_ok(($d | length == $b and all(.[]; integer_in(-4*$scale; 4*$scale)))
        and ($d | add) == ((.arms.H.axis_totals | add) - (.arms.A.axis_totals | add));
        "paired and aggregate differences disagree")
    | ($d | map(select(. > 0)) | length) as $w
    | ($d | map(select(. < 0)) | length) as $l
    | {means: (.arms | map_values((.axis_totals | add) / ($b*$scale))),
       H_minus_A: (($d | add) / ($b*$scale)),
       wins: $w, ties: ($b - $w - $l), losses: $l,
       exact_two_sided_p: sign_test($w; $l)}
  )
