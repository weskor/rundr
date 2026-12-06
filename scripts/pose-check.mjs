// A pose that says where the keyboard must be (a `Focus` step: `rundr_kernel::poses`) is checked against the tree it drew: the element with the keyboard visibly on it must have that key.
//   node scripts/pose-check.mjs <tree.json> <pose-expect.json>     (no expect file: nothing to check)
// A change of the tab order makes the pose fail loudly instead of drawing another control.
import { readFileSync, existsSync } from "node:fs";

const [treeFile, expectFile] = process.argv.slice(2);
if (!expectFile || !existsSync(expectFile)) process.exit(0);
const want = JSON.parse(readFileSync(expectFile, "utf8")).focus;
const tree = JSON.parse(readFileSync(treeFile, "utf8"));
const on = (tree.elements ?? []).filter((e) => e.focusVisible).map((e) => e.key);
if (!on.includes(want)) {
  console.error(`pose: the keyboard should be on \`${want}\` and is on ${on.length ? on.map((k) => `\`${k}\``).join(", ") : "nothing"}: the Tab count of its Focus step is stale`);
  process.exit(1);
}
