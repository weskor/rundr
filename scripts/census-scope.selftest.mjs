// The cases of scripts/census-scope.mjs (which areas the gate's census measures, and how much of each, for the files a diff touches) and of census.mjs's `--scenes-only` (an area measured
// by its scenes leaves its `pose-` lines alone). Run by scripts/guardrails/selftest.sh; prints `ok <case>` or `FAIL <case>` and exits 1 on a failure. Renders nothing.
import { spawnSync } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { choose, parseAreas } from "./census-scope.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const results = [];
const check = (name, got, want) => results.push([name, JSON.stringify(got) === JSON.stringify(want), got, want]);

// ---- the choice -------------------------------------------------------------------------------------------------------------------------

const areas = parseAreas(
  [
    "perf\tstress\tcrates/rundr-perf/ scripts/perf",
    "changes\tthe Changes view\tcrates/features/review/ app/src/change/",
    "shell\tthe window\tapp/src/views/ docs/design-system.md",
    "tips\tthe tip card\tcrates/features/tips/",
  ].join("\n"),
);
const pick = (touched, branch) => {
  const r = choose(areas, touched, branch);
  return [r.full, r.scenes];
};
check("the gate: a file of review is `changes` in full, the others by their scenes (never perf)", pick(["crates/features/review/src/diff.rs"], true), [["changes"], ["shell", "tips"]]);
check("`--changed`: the same file measures `changes` only, the others are not looked at", pick(["crates/features/review/src/diff.rs"], false), [["changes"], []]);
check("the gate: a diff of docs and of other scripts measures nothing more than the areas it touches", pick(["docs/architecture.md", "scripts/test.sh", "README.md"], true), [[], []]);
check("the gate: a doc that an area lists is that area in full, and no scenes of the others", pick(["docs/design-system.md"], true), [["shell"], []]);
check("the gate: Cargo.lock alone puts every area's scenes under the measure", pick(["Cargo.lock"], true), [[], ["changes", "shell", "tips"]]);
check("the gate: the census's own script does too", pick(["scripts/census.mjs"], true), [[], ["changes", "shell", "tips"]]);
check("the gate: so does its ratchet file", pick(["scripts/guardrails/census.txt"], true), [[], ["changes", "shell", "tips"]]);
check("the gate: a file under vendor/ is code that draws", pick(["vendor/opencode/patches/0026-x.patch"], true), [[], ["changes", "shell", "tips"]]);
check("the gate: the perf area's own files measure nothing (stress fixtures, not designs)", pick(["scripts/perf/budgets.txt"], true), [[], []]);
check("the gate: the scope script and its self-test are census scripts too", pick(["scripts/census-scope.mjs"], true), [[], ["changes", "shell", "tips"]]);
check("the gate: a touched area is never also a scenes-only one", pick(["crates/features/tips/src/lib.rs", "app/src/views/a.rs"], true), [["shell", "tips"], ["changes"]]);

// ---- census.mjs --scenes-only ---------------------------------------------------------------------------------------------------------

const scratch = mkdtempSync("/var/tmp/census-scope-selftest.");
try {
  const root = join(scratch, "root");
  mkdirSync(join(root, "scripts", "guardrails"), { recursive: true });
  for (const f of readdirSync(here).filter((f) => /^census(-colour|-cover|-focus|-png)?\.mjs$/.test(f) || f === "pose-check.mjs")) cpSync(join(here, f), join(root, "scripts", f));
  const trees = join(scratch, "trees");
  mkdirSync(trees);
  const tree = (n) => ({
    viewport: [1280, 800],
    warnings: [],
    elements: Array.from({ length: n }, (_, i) => ({ role: "text", text: `line ${i}`, color: "#ffffffff", rect: [10, 10 + 20 * i, 80, 16], path: `kit-root/t${i}`, opacity: 1, layerOpacity: 1, textStyle: { family: "Inter", size: 12, weight: 440, lineHeight: 16 } })),
    accessibility: {},
  });
  for (const theme of ["dark", "light"]) {
    writeFileSync(join(trees, `scene@s1@${theme}.json`), JSON.stringify(tree(3)));
    writeFileSync(join(trees, `pose@s1+hover@${theme}.json`), JSON.stringify(tree(2)));
  }
  writeFileSync(join(trees, "focus.json"), "[]");
  const areasTsv = join(scratch, "areas.tsv");
  writeFileSync(areasTsv, "a\tscene\ts1\na\tpose\ts1@hover\n");
  const ratchet = join(root, "scripts", "guardrails", "census.txt");
  const run = (...args) => spawnSync("node", [join(root, "scripts", "census.mjs"), trees, areasTsv, "a", ...args], { encoding: "utf8" });
  const lines = () => new Map(readFileSync(ratchet, "utf8").split("\n").filter((l) => l && !l.startsWith("#")).map((l) => l.split("|").map((x) => x.trim())));
  const put = (m) => writeFileSync(ratchet, [...m].map(([k, n]) => `${k} | ${n} | note`).join("\n") + "\n");

  const first = run("--update");
  const written = lines();
  check("the full run writes the area's scene lines and its pose lines", [first.status, written.get("a/trees"), written.get("a/pose-trees"), written.get("a/pose-text-runs:dark")], [0, "2", "2", "2"]);

  // A pose floor that would fall (99 asked, 2 there) and a pose count that would rise: the full run says so, the scenes-only run does not look.
  const base = new Map(written);
  base.set("a/pose-trees", "99");
  put(base);
  const full = run();
  check("control: the same trees, measured in full, fail on the pose floor", [full.status, /FELL\s+a\/pose-trees/.test(full.stderr)], [1, true]);
  const scenes = run("--scenes-only=a");
  check("scenes only: a pose line that would fall is neither checked nor called fallen", [scenes.status, /pose-/.test(scenes.stderr)], [0, false]);
  check("scenes only: the report says its poses were not measured", /scenes and stories only/.test(scenes.stdout), true);
  const kept = run("--scenes-only=a", "--update");
  check("scenes only: --update does not rewrite a pose line (nor drop it)", [kept.status, lines().get("a/pose-trees"), lines().get("a/pose-text-runs:dark")], [0, "99", "2"]);

  // The scene floor of a scenes-only area is checked as ever.
  const fell = new Map(written);
  fell.set("a/text-runs:dark", "5");
  put(fell);
  const gone = run("--scenes-only=a");
  check("scenes only: a scene floor that fell fails, named", [gone.status, /FELL\s+a\/text-runs:dark: 3, it was 5/.test(gone.stderr)], [1, true]);
  put(written);
  check("scenes only: the same run is clean when the floor holds", run("--scenes-only=a").status, 0);

  const stray = run("--scenes-only=b");
  check("--scenes-only naming a scope the run does not have is refused", stray.status, 2);
} finally {
  rmSync(scratch, { recursive: true, force: true });
}

for (const [name, ok, got, want] of results) console.log(`${ok ? "ok" : "FAIL"} ${name}${ok ? "" : ` (got ${JSON.stringify(got)}, wanted ${JSON.stringify(want)})`}`);
process.exit(results.every(([, ok]) => ok) ? 0 : 1);
