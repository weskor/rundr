// theme-tokens: a colour in the window comes from the theme (`theme::kit(dark)`, `theme::pal(dark)`), never from a literal.
//
// In app/src, crates/rundr-ui/src and crates/features, outside the two token modules (TOKENS: crates/rundr-ui/src/theme.rs, and app/src/look.rs, which maps the theme onto the terminal) and outside test code, these are violations: a hex colour in a string (`"#1d4ed8"`, `#rgb`, `#rrggbb`,
// `#rrggbbaa`), an `0xRRGGBB` / `0xRRGGBBAA` number, the type `Rgba`, a call of `rgb(` or `rgba(`, and the colour constants and constructors
// `Color::WHITE`, `Color::BLACK`, `Color::rgb…`, `Color::from_rgb…`, `Color::from_u8…`, `Color::from_hex…`. `Color::TRANSPARENT` is no colour (it is
// the absence of a fill) and a mix of two theme colours (`Color::from_oklab`) holds no literal; neither is flagged.
// The leftovers are a ratchet per file (theme-tokens-exceptions.txt, `path | occurrences | why it stays`).
// Usage: scripts/guardrails.sh theme-tokens [-v] [--update [--allow-raise]]
import { Report, dropTests, files, isTestPath, lineIndex, lineText, ratchet, text } from "./lib.mjs";

const IN_STRINGS = [
  [/#[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?(?![0-9a-zA-Z_])/g, "a hex colour"],
  [/"#[0-9a-fA-F]{3,4}"/g, "a short hex colour"],
];
const IN_CODE = [
  [/\b0x[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?\b/g, "a 0xRRGGBB number"],
  [/\bRgba\b/g, "an Rgba"],
  [/(?<![\w:])rgba?\s*\(/g, "an rgb( call"],
  [/\bColor::(?:WHITE|BLACK)\b/g, "a Color constant"],
  [/\bColor::(?:rgb|from_rgb|from_u8|from_hex)\w*/g, "a Color constructor from numbers"],
];

const TOKENS = new Set(["crates/rundr-ui/src/theme.rs", "app/src/look.rs"]);
const ROOTS = ["app/src/", "crates/rundr-ui/src/", "crates/features/"];

const report = new Report("theme-tokens");
const found = new Map();
let scanned = 0;
for (const file of files()) {
  if (!file.endsWith(".rs") || !ROOTS.some((r) => file.startsWith(r)) || TOKENS.has(file) || isTestPath(file)) continue;
  scanned++;
  const src = text(file);
  const { code, bare } = dropTests(src);
  const lineOf = lineIndex(src);
  const hits = [];
  for (const [re, what] of IN_STRINGS) for (const m of code.matchAll(re)) hits.push([m.index, what]);
  for (const [re, what] of IN_CODE) for (const m of bare.matchAll(re)) hits.push([m.index, what]);
  if (!hits.length) continue;
  hits.sort((a, b) => a[0] - b[0]);
  found.set(file, { count: hits.length, lines: hits.map(([i, what]) => `  ${file}:${lineOf(i)}  ${what}: ${lineText(src, lineOf(i))}`) });
}

const listed = ratchet(report, {
  found,
  file: "scripts/guardrails/theme-tokens-exceptions.txt",
  unit: "colour literals",
  header: `# path | occurrences | why it stays: colour literals in app/src, crates/rundr-ui and crates/features outside the token modules and test code. A listed file may not get worse.\n# Refresh with scripts/guardrails.sh theme-tokens --update.`,
});
report.finish(`${scanned} source files, ${listed} files with leftover colour literals ratcheted`);
