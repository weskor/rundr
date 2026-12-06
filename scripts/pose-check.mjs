// What a pose must have done is checked against the tree it drew (`pose-expect.json`, written by `rundr --pose`: `rundr_kernel::poses`):
//   - the keyboard on the key a `Focus` or `Expect` step names: a change of the tab order fails the pose instead of drawing another control;
//   - every key a `Hover`, `Tap` or `Press` step names is in the tree: a renamed key means the input never landed and the render is the scene at rest.
//   node scripts/pose-check.mjs <tree.json> <pose-expect.json>     (no expect file: nothing to check)
import { readFileSync, existsSync } from "node:fs";

const [treeFile, expectFile] = process.argv.slice(2);
if (!expectFile || !existsSync(expectFile)) process.exit(0);
const { focus, keys = [] } = JSON.parse(readFileSync(expectFile, "utf8"));
const elements = JSON.parse(readFileSync(treeFile, "utf8")).elements ?? [];
const absent = keys.filter((k) => !elements.some((e) => e.key === k));
if (absent.length) {
  console.error(`pose: ${absent.map((k) => `\`${k}\``).join(", ")} is not in the tree: the input that names it never landed`);
  process.exit(1);
}
// The keyboard is on an element when it has focus (`focused`): a dialog that opens with its field focused has no ring to show yet (`focusVisible` is for what a key moved).
const on = elements.filter((e) => e.focusVisible || e.focused).map((e) => e.key);
if (focus && !on.includes(focus)) {
  console.error(`pose: the keyboard should be on \`${focus}\` and is on ${on.length ? on.map((k) => `\`${k}\``).join(", ") : "nothing"}: the Tab count of its Focus step is stale`);
  process.exit(1);
}
