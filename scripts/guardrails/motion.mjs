// motion: the window is instant unless a place is listed (docs/design-system.md, "Motion"; crates/rundr-ui/src/motion.rs).
//
// In app/src, crates/rundr-ui/src and crates/features, outside the tokens module (crates/rundr-ui/src/tokens/), the motion module (crates/rundr-ui/src/motion.rs: the one place that calls rune's
// motion switches) and outside test code:
//   commit    a call of rune's `.animated()` on a `Tx`: a commit that animates must be `motion::animate(tx, Reason::…)`. Zero allowed, no ratchet.
//   literal   a curve, a spring or an easing written at a call site (`Curve::`, `Easing::`, `Spring::` but `NONE`, `Anim::` but `INSTANT`): they are tokens (`rundr_ui::tokens::motion`). Zero allowed, no ratchet.
// and these are counted per file and kind, each listed in scripts/guardrails/motion-exceptions.txt with the reason it moves, and only ever shrink:
//   animate     `motion::animate(tx, Reason::…)`: the commits that mean a motion (the side panel's, the drawer's, a drag's, a toast's, the player's, a menu's).
//   animated    `motion::animated(el, Reason::…)`: a place the window's instant rule stops at, which then plays its transition and motion.
//   transition  `.transition(…)` that is not `Transition::none()`: an element that fades, scales or slides in and out.
//   motion      `.motion(…)` that is not `Spring::NONE`: an element whose layout moves on a spring.
//   matched     `.matched(…)`, `.matched_prefix(…)`: an element that flies to where it lands.
//   track       `.opacity_motion(…)`, `.offset_motion(…)`, `.scale_motion(…)`, `.rotate_motion(…)`, `.frame_motion(…)`, `.hover_motion(…)`, `.group_motion(…)`, `.live_offset(…)` whose curve is not INSTANT.
//   loop        `.sequence(…)`, `.looping(…)`: a keyframed or repeating track.
// A listed line without a reason fails: the reason is the one line of why this thing moves.
// Usage: scripts/guardrails.sh motion [-v] [--update [--allow-raise]]
import { Report, dropTests, files, isTestPath, lineIndex, lineText, ratchet, readExceptions, text } from "./lib.mjs";

const ROOTS = ["app/src/", "crates/rundr-ui/src/", "crates/features/"];
const EXEMPT = (file) => file.startsWith("crates/rundr-ui/src/tokens/") || file === "crates/rundr-ui/src/tokens.rs" || file === "crates/rundr-ui/src/motion.rs";

// [kind, regex over the source with strings blanked]
const COUNTED = [
  ["animate", /\bmotion::animate\s*\(/g],
  ["animated", /\bmotion::animated\s*\(/g],
  ["transition", /\.transition\s*\(\s*(?!Transition::none\s*\(\s*\))/g],
  ["motion", /\.motion\s*\(\s*(?=[^)]*(?:k\.motion\.|motion::|Spring::))(?!(?:rune::)?Spring::NONE\b)/g],
  ["matched", /\.matched(?:_prefix)?\s*\(/g],
  ["track", /\.(?:opacity|offset|scale|rotate|frame|group)_motion\s*\(\s*(?!(?:[A-Za-z_:]*::)?INSTANT\b)/g],
  ["track", /\.hover_motion(?:_within)?\s*\(\s*(?!(?:[A-Za-z_:]*::)?INSTANT\b)/g],
  ["track", /\.live_offset\s*\(/g],
  ["loop", /\.(?:sequence|looping)\s*\(/g],
];
const ZERO = [
  ["commit", /\.animated\s*\(\s*\)/g, "a commit made animated by hand: `motion::animate(tx, Reason::…)`"],
  ["literal", /\b(?:Curve|Easing)::\w+|\bSpring::(?!NONE\b)\w+|\bAnim::(?!INSTANT\b)\w+/g, "a curve, spring or easing written at a call site: a token of `rundr_ui::tokens::motion`"],
];

const report = new Report("motion");
const found = new Map();
let scanned = 0;
const add = (kind, file, src, idx, what) => {
  const key = `${kind}:${file}`;
  const f = found.get(key) ?? { count: 0, lines: [] };
  f.count++;
  const n = lineIndex(src)(idx);
  f.lines.push(`  ${file}:${n}  ${what}: ${lineText(src, n)}`);
  found.set(key, f);
};
for (const file of files()) {
  if (!file.endsWith(".rs") || !ROOTS.some((r) => file.startsWith(r)) || EXEMPT(file) || isTestPath(file)) continue;
  scanned++;
  const src = text(file);
  const { bare } = dropTests(src);
  for (const [kind, re] of COUNTED) for (const m of bare.matchAll(re)) add(kind, file, src, m.index, kind);
  for (const [kind, re, what] of ZERO) {
    for (const m of bare.matchAll(re)) report.error(`${kind.toUpperCase()}  ${file}:${lineIndex(src)(m.index)}  ${what}: ${lineText(src, lineIndex(src)(m.index))}`);
  }
}

const FILE = "scripts/guardrails/motion-exceptions.txt";
const listed = ratchet(report, {
  found,
  file: FILE,
  unit: "sites",
  noteFor: () => "",
  header: `# kind:path | sites | why it moves: the places the window animates (everything else lands at once: crates/rundr-ui/src/motion.rs). A listed file may not get worse, and every line says why.\n# Refresh with scripts/guardrails.sh motion --update.`,
});
for (const [key, e] of readExceptions(FILE)) {
  if (!e.note || !e.note.trim()) report.error(`NO REASON  ${key} is listed with no reason: the line says why it moves`);
}
report.finish(`${scanned} source files, ${listed} kind and file pairs of motion ratcheted, each with its reason`);
