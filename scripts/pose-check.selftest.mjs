// The rules of scripts/pose-check.mjs and scripts/pose-pointer.mjs, both ways: a pose whose input never landed fails (a key the script names that the tree does not have; a script that moves the pointer and
// a tree with no pointer), one whose input landed passes. Run by scripts/guardrails/selftest.sh.
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const dir = mkdtempSync("/var/tmp/rundr-pose-selftest.");
const write = (name, value) => {
  const file = join(dir, name);
  writeFileSync(file, JSON.stringify(value));
  return file;
};
const run = (script, ...args) => spawnSync("node", [join(here, script), ...args], { encoding: "utf8" });
const tree = (keys, extra = {}) => write("tree.json", { elements: keys.map((key) => ({ key, focusVisible: key === "on" })), ...extra });
const cases = [];
try {
  const check = (expect, keys) => run("pose-check.mjs", tree(keys), write("expect.json", expect)).status;
  cases.push(["a Hover whose key is in the tree passes", check({ focus: null, keys: ["header-p2"] }, ["header-p2"]), 0]);
  cases.push(["a Hover, Tap or Press whose key is not in the tree fails", check({ focus: null, keys: ["header-p2", "menu-p2"] }, ["header-p2"]), 1]);
  cases.push(["a Focus whose key has the keyboard passes", check({ focus: "on", keys: [] }, ["on"]), 0]);
  cases.push(["a Focus whose key has not the keyboard fails", check({ focus: "other", keys: [] }, ["on", "other"]), 1]);
  const focused = write("focused.json", { elements: [{ key: "input", focused: true, focusVisible: false }] });
  cases.push(["a field that opens with the keyboard (focused, no ring yet) passes an Expect on it", run("pose-check.mjs", focused, write("expect.json", { focus: "input", keys: [] })).status, 0]);
  cases.push(["a pose with nothing to expect passes", check({ focus: null, keys: [] }, []), 0]);
  const pointer = (script, treeFile) => run("pose-pointer.mjs", join(dir, "none.png"), treeFile, write("script.json", script)).status;
  const move = [{ t: 0.3, type: "move", key: "header-p2" }];
  cases.push(["a script that moves the pointer and a tree with no pointer fails", pointer(move, tree(["header-p2"])), 1]);
  cases.push(["a script with no pointer event draws none and passes", pointer([{ t: 0.3, type: "key", name: "Tab" }], tree(["header-p2"])), 0]);
} finally {
  rmSync(dir, { recursive: true, force: true });
}
let bad = 0;
for (const [what, got, want] of cases) {
  console.log(`${got === want ? "ok" : "FAIL"} ${what}`);
  if (got !== want) bad++;
}
process.exit(bad ? 1 : 0);
