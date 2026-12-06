// How many Tabs a pose's `Focus` step takes (`rundr_kernel::poses`): the runner presses Tab until the key has the keyboard, to a cap, and fails if it never does.
// `rundr --pose NAME --pose-probe --tree P.json` writes the tree after each Tab (`P.0.json` is before the first Tab, `P.3.json` after the third): the first in which the element with the keyboard
// visibly on it has the key of `pose-expect.json` is the number.
//   node scripts/pose-tabs.mjs <tree prefix, as given to --tree> <pose-expect.json>     prints the number; exit 1 (with why) if the keyboard never reaches the key
// A pose with no `Focus` step (no `tab` in its expect file) prints nothing and exits 0.
import { readFileSync, existsSync } from "node:fs";

const [prefix, expectFile] = process.argv.slice(2);
if (!expectFile || !existsSync(expectFile)) process.exit(0);
const expected = JSON.parse(readFileSync(expectFile, "utf8"));
// The key the Tabs are counted to: a pose of the arrows ends on another one (`focus`), the Focus step's is `tab`.
if (!expected.tab) process.exit(0);
const want = expected.tab;
const stem = prefix.replace(/\.json$/, "");
let last = [];
for (let n = 0; ; n++) {
  const file = `${stem}.${n}.json`;
  if (!existsSync(file)) {
    console.error(`pose: the keyboard never reached \`${want}\` in ${n} Tabs (it ended on ${last.length ? last.map((k) => `\`${k}\``).join(", ") : "nothing"}): the element is not a Tab stop, or not on screen`);
    process.exit(1);
  }
  const tree = JSON.parse(readFileSync(file, "utf8"));
  last = (tree.elements ?? []).filter((e) => e.focusVisible).map((e) => e.key);
  if (last.includes(want)) {
    console.log(n);
    process.exit(0);
  }
}
