// tokens: a border, radius, shadow, duration, colour or type style in the window comes from `rundr_ui::tokens`, never from a literal (docs/design-system.md, "Tokens").
//
// In app/src, crates/rundr-ui/src and crates/features, outside the tokens module (crates/rundr-ui/src/tokens/), the theme module (the 16 ANSI colours,
// the kit's mapping onto the Pal), app/src/look.rs (the terminal's colours) and outside test code, each of these is a violation, counted per file and kind:
//   border       a call of `.border(` or `.border_sides(`: a width and a colour chosen at the call. A hairline, a ring or a rule is `tokens::border::Borders`
//                (`.edge(c)`, `.line(c)`, `.ring(c)`, `.selected(c)`, `.rule_bottom(c)`, `rule_h(c)`), the one place that names 0.5 pt.
//   border_weak  the name of the kit's solid, unthemed grey. The theme module maps it to the themed hairline `border_muted`, which a view names.
//   radius       a number as the argument of `.radius(` or `.clip_rounded(` (a zero, no radius, is none). A radius is `tokens::radius::*`, by the role it is for
//                (MARK 2, SMALL 4, CONTROL 6, CARD_INNER 8, CARD 10, POPOVER 12, SHEET 16) or `radius::round(size)`.
//   shadow       a `Shadow` built by hand (a struct literal, `Shadow::default()`): a shadow is one of `tokens::elevation::{raised, floating, overlay, lift, ring_in, ring_out}`.
//   duration     a `Duration::from_*` in a function body, or a `Curve::tween(` / `Spring::new(` / `Anim::new(`: a time is a named constant (a `const` or `static`
//                item is its own name) or a `tokens::motion::*` token.
//   hex          a `#rrggbb` string or an `0xRRGGBB` number (the colour literals `theme-tokens` also lists; the tokens module and theme.rs hold them).
//   rule_fill    a rule drawn as a fill: one element chain that makes a box full-width (or full-height) 0.5 or 1 pt thin and `.fill(`s it. A fill snaps its two edges to the pixel grid one by one
//                and a 0.5 pt one that lands on a half pixel at 1x is not drawn; a rule is `border::rule_h`/`rule_v` (0.5 pt) or `line_h`/`line_v` (1 pt), or a side's `rule_*`/`line_*`, which are
//                borders of rune's (snapped to whole device pixels like a CSS border: one crisp pixel at 1x, 1.25x, 1.5x and 2x).
//   rule_literal `rune::rule(`, `rune::hairline(`, `.hairline(`, or `rule(<number>`: the width is the token's (docs/design-system.md, "Borders", rule 8).
//   type         a type style set at the call site: `TextStyle::new(` or a `TextStyle { .. }` literal, `.lh(`, `.tracking(`, `.features("..")`, `.weight(<number>)` or a Span's `.size(<number>)`. A text is
//                one of the roles of `tokens::ty` (`UI`, `UI_MED`, `BODY`, `SECTION`, `COUNT`, `SMALL`, `NOTE`, `MONO`, `TITLE`, ...; docs/design-system.md, "Type"); a row's height is the row's, not its text's line height.
//   rule_ink     a rule or an edge (`rule_*`, `line_*`, `rule_h/v`, `line_h/v`, `.edge(`) drawn in a text, icon, fill or status colour: a rule is `border`, `border_muted`, `border_strong` or `focus`.
// The leftovers are a ratchet per kind and file (tokens-exceptions.txt, `kind:path | occurrences | why it stays`): the numbers only go down.
// Usage: scripts/guardrails.sh tokens [-v] [--update [--allow-raise]]
import { Report, dropTests, files, isTestPath, lineIndex, lineText, ratchet, text } from "./lib.mjs";

const ROOTS = ["app/src/", "crates/rundr-ui/src/", "crates/features/"];
const EXEMPT = (file) => file.startsWith("crates/rundr-ui/src/tokens/") || file === "crates/rundr-ui/src/tokens.rs" || file === "crates/rundr-ui/src/theme.rs" || file === "app/src/look.rs";

// A box that is thin (0.5, 1 or 1.0 pt), full-width or full-height, and filled, the three in any order within one element chain (no `.child(` between them).
const RULE_FILL = (() => {
  const near = String.raw`(?:(?!\.child\()[^\n;]){0,70}?`;
  const [thin, full, fill] = [String.raw`\.(?:h|w)\(\s*(?:0\.5|1\.0|1)\s*\)`, String.raw`\.(?:w_full|h_full)\(\)`, String.raw`\.fill\(`];
  const orders = [[thin, full, fill], [full, thin, fill], [thin, fill, full], [full, fill, thin], [fill, thin, full], [fill, full, thin]];
  return new RegExp(orders.map(([a, b, c]) => a + near + b + near + c).join("|"), "g");
})();

// [kind, regex over the source with strings blanked, what it is]
const IN_CODE = [
  ["border", /\.border(?:_sides)?\s*\(/g, "a border with its own width and colour"],
  ["border_weak", /\bborder_weak\b/g, "border_weak"],
  ["radius", /\.(?:radius|clip_rounded)\(\s*(?:[1-9]|0\.\d*[1-9])/g, "a radius literal"],
  ["shadow", /\bShadow\s*(?:\{|::)/g, "a shadow built by hand"],
  ["duration", /\b(?:Curve::tween|Spring::new|Anim::new)\s*\(/g, "a motion curve built by hand"],
  ["hex", /\b0x[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?\b/g, "a 0xRRGGBB number"],
  ["rule_fill", RULE_FILL, "a rule drawn as a fill (use border::rule_h / rule_v / line_h / line_v)"],
  ["rule_literal", /\brune::(?:rule|hairline)\s*\(|\.hairline\s*\(|\brule\s*\(\s*[0-9]/g, "a rule with a width chosen at the call"],
  ["type", /(?<!->\s)(?<!\bfor\s)\bTextStyle\s*(?:::new\s*\(|\{)|\.(?:lh|tracking)\s*\(|\.features\s*\(\s*"|\.weight\s*\(\s*[0-9]|\bSpan::new\s*\([^()]*\)(?:\s*\.\w+\([^()]*\))*\s*\.size\s*\(\s*[0-9]/g, "a type style set at the call site (a role of tokens::ty)"],
  ["rule_ink", /\b(?:rule_(?:top|bottom|start|end|cell|h|v)|line_(?:top|bottom|start|end|h|v)|edge)\s*\(\s*(?:[A-Za-z_][A-Za-z_0-9]*\.)*(?:text|text_base|text_muted|text_faint|muted|faint|icon|icon_muted|icon_faint|base|deep|bg_base|bg_deep|layer1|layer2|layer3|layer4|layer_0[1-4]|hover|pressed|accent|success|warning|danger|info|code_bg)\b/g, "a rule drawn in a text, icon or fill colour (a rule is a border token)"],
];
// A duration on a `const` or `static` item is that item's name: the declaration is the token, its uses are not literals.
const DURATION = /\bDuration::from_(?:millis|secs|secs_f32|secs_f64|micros|nanos)\s*\(\s*[0-9]/g;
const DECLARATION = /^\s*(?:pub(?:\([a-z]+\))?\s+)?(?:const|static)\b/;
const IN_STRINGS = [["hex", /#[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?(?![0-9a-zA-Z_])/g, "a hex colour"]];

const report = new Report("tokens");
const found = new Map();
let scanned = 0;
for (const file of files()) {
  if (!file.endsWith(".rs") || !ROOTS.some((r) => file.startsWith(r)) || EXEMPT(file) || isTestPath(file)) continue;
  scanned++;
  const src = text(file);
  const { code, bare } = dropTests(src);
  const lineOf = lineIndex(src);
  const lines = src.split("\n");
  const hits = [];
  for (const [kind, re, what] of IN_CODE) for (const m of bare.matchAll(re)) hits.push([m.index, kind, what]);
  for (const [kind, re, what] of IN_STRINGS) for (const m of code.matchAll(re)) hits.push([m.index, kind, what]);
  for (const m of bare.matchAll(DURATION)) {
    if (!DECLARATION.test(lines[lineOf(m.index) - 1] ?? "")) hits.push([m.index, "duration", "a duration literal in a body"]);
  }
  hits.sort((a, b) => a[0] - b[0]);
  for (const [idx, kind, what] of hits) {
    const key = `${kind}:${file}`;
    const f = found.get(key) ?? { count: 0, lines: [] };
    f.count++;
    f.lines.push(`  ${file}:${lineOf(idx)}  ${what}: ${lineText(src, lineOf(idx))}`);
    found.set(key, f);
  }
}

// Why a leftover stays, by kind (a new line under `--update --allow-raise` gets it; a reviewer should still read it).
const WHY = {
  duration: "an I/O deadline or a poll's pause of the engine, not a motion; its argument names it at the call",
  shadow: "the play button's `submit_surface` (OpenCode's primary button lift), not one of the three levels; moves into tokens::elevation with the primary button",
  hex: "the fixture diagram a scene shows as a file's content: data, not window chrome",
  border: "",
  rule_fill: "",
  rule_literal: "",
  rule_ink: "",
  type: "",
  border_weak: "",
  radius: "",
};

const listed = ratchet(report, {
  found,
  file: "scripts/guardrails/tokens-exceptions.txt",
  unit: "literals",
  noteFor: (key) => WHY[key.split(":")[0]] ?? "",
  header: `# kind:path | occurrences | why it stays: borders, radii, shadows, durations and colours chosen at the call site in app/src, crates/rundr-ui and crates/features, outside the tokens module, theme.rs, look.rs and test code. A listed file may not get worse.\n# Refresh with scripts/guardrails.sh tokens --update.`,
});
report.finish(`${scanned} source files, ${listed} kind and file pairs with leftover literals ratcheted`);
