// The cases of scripts/census-cover.mjs's rule, each clause both ways. Run by scripts/guardrails/selftest.sh; prints `ok <case>` or `FAIL <case>` and exits 1 on a failure.
import { coverClause } from "./census-cover.mjs";

const cases = [
  // The centre: a small cover on the middle of a big control takes it; the same area off the middle does not.
  ["a cover on the centre point takes a control", [0, 0, 100, 100], [45, 45, 10, 10], "centre"],
  ["a cover of the same size off the centre does not", [0, 0, 100, 100], [0, 0, 10, 10], null],
  // A quarter of the box.
  ["a quarter of the box takes it", [0, 0, 100, 100], [0, 0, 100, 25], "quarter"],
  ["a little under a quarter does not", [0, 0, 100, 100], [0, 0, 100, 24], null],
  // A third of both the width and the height: a corner of a button, or a strip across a third of a row, whatever the control's size.
  ["a 14 by 14 corner on a 33 by 24 button takes it (the review's 196 against 198)", [0, 0, 33, 24], [19, 10, 14, 14], "third"],
  ["a corner over a Close button takes it", [1224, 472, 24, 24], [1237, 485, 11, 11], "third"],
  ["a 10 pt hover strip along a 28 pt row takes it", [0, 0, 200, 28], [0, 18, 200, 10], "quarter"],
  ["a cover of 30 % of the end of a 60 pt chip takes it", [0, 0, 60, 24], [42, 0, 18, 24], "quarter"],
  ["a third of both sides, the edge of the range", [0, 0, 30, 30], [20, 20, 10, 10], "third"],
  ["a little under a third of one side does not", [0, 0, 30, 30], [20, 20, 9.5, 30], null],
  ["under a third of both sides does not", [0, 0, 24, 24], [18, 18, 7, 7], null],
  // By design, not covers: an edge along a side.
  ["a 6 pt edge along the top of a 28 pt header (0.21) does not", [0, 0, 300, 28], [0, 0, 300, 6], null],
  ["a 6 pt edge across the end of a wide header does not", [0, 0, 300, 28], [0, 0, 6, 28], null],
  ["a 6 pt edge along the top of a tall header does not", [0, 0, 300, 40], [0, 0, 300, 6], null],
  ["a strip along the side of a control wider than 32 pt does not (a divider over a button's first points)", [300, 206, 44.8, 24], [296, 140, 8, 650], null],
  ["a 6 pt resize edge across the side of a small button does not either: it takes a quarter of its width only", [1224, 472, 24, 24], [1242, 472, 14, 14], null],
  // Touching is not covering: under 1 pt either way.
  ["boxes that only touch cover nothing", [0, 0, 24, 24], [24, 0, 10, 24], null],
  ["an overlap of half a point (layout rounding) covers nothing, even along the whole side", [0, 0, 24, 24], [23.5, 0, 10, 24], null],
  ["boxes apart cover nothing", [0, 0, 24, 24], [100, 100, 10, 10], null],
];

let failed = 0;
for (const [name, control, cover, want] of cases) {
  const got = coverClause(control, cover);
  if (got === want) console.log(`ok ${name}`);
  else {
    failed++;
    console.log(`FAIL ${name}: wanted ${want}, got ${got}`);
  }
}
process.exit(failed ? 1 : 0);
