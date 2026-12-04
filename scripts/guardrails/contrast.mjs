// contrast: every text role is readable on every surface it is used on, in all 47 themes, dark and light, computed from the theme TOKENS (no rendering).
//
// The tokens come from `crates/rundr-ui/examples/theme_tokens.rs`, which prints every theme's colours in both appearances as JSON (the real `theme::pal` and
// `theme::kit`, so a theme edit or a token change is seen at once); `GUARD_CONTRAST_TOKENS=<file>` reads that JSON from a file instead (the self-tests do).
// A colour with alpha is laid over the surface it sits on before the ratio is taken, as it is drawn.
//
//   body        `text` on deep, base, layer1 and layer2, and on the selection wash                                 >= 4.5
//   muted       `muted` on deep, base, layer1 and layer2                                                           >= 3.0
//   faint       `faint` (counts, placeholders, disabled words: nothing that has to be read) on deep, base, layer1   >= 2.0;
//               as a code view's line number (context lines, on base) it must be read, so >= 3.0
//   palette     `muted` (a command's description) on the lit row, `row_active` over the palette's layer1             >= 3.0
//   accent      the accent as text (links, the done mark) on base and layer1                                       >= 4.5
//   status      success, warning, danger and info as text (diff counts, status words) on base and layer1           >= 3.0
//   on-fill     `on_fill` on the `interactive` fill of the primary text button                                       >= 4.5
//   diff        what the Changes view's code view draws (`opencode-code-view`'s `CodeLook`, the real values): `text` on a changed line's row and `word_text` on its
//               word fill (added and removed) >= 4.5; the line number's ink on the row it sits in >= 3.0; a find match and the current match: `text` on the wash
//               >= 4.5 and the wash told from the code ground by 1.25:1 (the same bug as the hit wash below); `text` on the selected row >= 4.5
//   syntax      (Pierre's colours) each syntax ink on a changed word's ground (a word keeps its syntax colour)                                      >= 3.0
//   tree-name   (Pierre's colours) a file's name in the Review tree, tinted by its status, on the row and on the selected row                   >= 4.5
//   hit         `text` on the wash behind a search hit over the dialog surface                                     >= 4.5, and the wash itself is told from
//               the surface by at least 1.25:1 (the bug that happened: `search_bg`, a wash of layer2, was the surface itself in the light themes)
//   hairline    `border_muted` against base, layer1 and deep >= 1.04; `border` against base and layer1 >= 1.06 (what tells a card from its ground)
//
// The roles are the ones `docs/design-system.md` ("Themes") names. Today's shortfalls are a ratchet (contrast-exceptions.txt, one `theme appearance role/surface` a line,
// seeded from app/tests/themes_known.txt (the line numbers and the palette's descriptions) and the token run): a new one fails, and so does one that is fixed and still listed
// ("ratchet can be lowered"). The file only ever shrinks.
// Usage: scripts/guardrails.sh contrast [-v] [--update [--allow-raise]]
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { isAbsolute, join } from "node:path";
import { Report, exists, ratchet, root } from "./lib.mjs";

const report = new Report("contrast");

// ---- colour arithmetic -------------------------------------------------------------------------------------------------------------------

/** `#rrggbb` or `#rrggbbaa` as `{ rgb: [r, g, b] (0..255), a }`. */
export function parse(hex) {
  const m = /^#([0-9a-fA-F]{6})([0-9a-fA-F]{2})?$/.exec(hex);
  if (!m) throw new Error(`not a colour: ${hex}`);
  const n = Number.parseInt(m[1], 16);
  return { rgb: [(n >> 16) & 255, (n >> 8) & 255, n & 255], a: m[2] ? Number.parseInt(m[2], 16) / 255 : 1 };
}

/** `fg` laid over the opaque `bg`, as an opaque colour. */
export function over(fg, bg) {
  return { rgb: fg.rgb.map((v, i) => v * fg.a + bg.rgb[i] * (1 - fg.a)), a: 1 };
}

/** `hue` mixed into `bg` by `t` (the kit's `tint`, an sRGB mix). */
export function mix(bg, hue, t) {
  return over({ rgb: hue.rgb, a: t }, bg);
}

const luminance = ({ rgb }) => {
  const [r, g, b] = rgb.map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};

/** The WCAG contrast ratio of two opaque colours. */
export function ratio(a, b) {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

// ---- the roles ---------------------------------------------------------------------------------------------------------------------------

const BODY = 4.5;
const MUTED = 3.0;
const FAINT = 2.0;
const STATUS = 3.0;
const WASH_SEEN = 1.25;
const HAIR_MUTED = 1.04;
const HAIR_EDGE = 1.06;

/**
 * Every check: `id` (`role/surface`, the key a theme's shortfall is listed under), the least ratio, and the two opaque colours to compare, from the theme's
 * colours `c` (parsed). `hue` mirrors rune-kit's diff tints.
 */
export function checks(c) {
  const out = [];
  const add = (id, min, fg, bg) => out.push({ id, min, fg, bg });
  const flat = (name, surface) => over(c[name], surface);
  for (const s of ["deep", "base", "layer1", "layer2"]) add(`text/${s}`, BODY, flat("text", c[s]), c[s]);
  for (const s of ["deep", "base", "layer1", "layer2"]) add(`muted/${s}`, MUTED, flat("muted", c[s]), c[s]);
  for (const s of ["deep", "base", "layer1"]) add(`faint/${s}`, FAINT, flat("faint", c[s]), c[s]);
  for (const s of ["base", "layer1"]) add(`accent/${s}`, BODY, flat("accent", c[s]), c[s]);
  for (const role of ["success", "warning", "danger", "info"]) for (const s of ["base", "layer1"]) add(`${role}/${s}`, STATUS, flat(role, c[s]), c[s]);
  const selected = over(c.selection, c.base);
  add("text/selection", BODY, flat("text", selected), selected);
  add("on-fill/interactive", BODY, flat("on_fill", c.interactive), c.interactive);
  const lit = over(c.row_active, c.layer1);
  add("muted/palette-lit-row", MUTED, flat("muted", lit), lit);
  const code = c.code_bg;
  for (const kind of ["add", "del"]) {
    const line = over(c[`${kind}_line`], code);
    const word = over(c[`${kind}_word`], code);
    add(`text/diff-${kind}-line`, BODY, flat("code_text", line), line);
    add(`text/diff-${kind}-word`, BODY, over(c[`${kind}_word_text`], word), word);
    add(`number/diff-${kind}`, MUTED, over(c[`${kind}_number`], line), line);
  }
  // Pierre's colours only (the tokens print them for `pierre`): a changed word keeps its syntax colour, so each one is read on the word's ground (the word's alpha over its row).
  for (const kind of ["add", "del"]) {
    const word = over(c[`${kind}_word`], over(c[`${kind}_line`], code));
    for (const [name, ink] of Object.entries(c.syn ?? {})) add(`syntax/diff-${kind}-word-${name}`, MUTED, over(ink, word), word);
  }
  // Pierre's colours only: a file's name in the Review tree is tinted by its status, on the row and on the selected row.
  for (const [kind, ink] of Object.entries(c.marks ?? {})) {
    add(`tree-name/${kind}-row`, BODY, over(ink, c.base), c.base);
    const picked = over(c.tree_pressed, c.base);
    add(`tree-name/${kind}-selected`, BODY, over(ink, picked), picked);
  }
  add("number/diff-context", MUTED, flat("code_number", code), code);
  for (const [id, name] of [["find-match", "match_bg"], ["find-current", "active_match_bg"]]) {
    const wash = over(c[name], code);
    add(`text/${id}`, BODY, flat("code_text", wash), wash);
    add(`wash/${id}`, WASH_SEEN, wash, code);
  }
  const picked = over(c.selected_row, code);
  add("text/diff-selected-row", BODY, flat("code_text", picked), picked);
  const wash = over(c.hit_wash, c.layer1);
  add("text/hit-wash", BODY, flat("text", wash), wash);
  add("wash/hit-wash", WASH_SEEN, wash, c.layer1);
  for (const s of ["base", "layer1", "deep"]) add(`hairline/border_muted/${s}`, HAIR_MUTED, over(c.border_muted, c[s]), c[s]);
  for (const s of ["base", "layer1"]) add(`hairline/border/${s}`, HAIR_EDGE, over(c.border, c[s]), c[s]);
  return out;
}

// ---- the tokens --------------------------------------------------------------------------------------------------------------------------

/** The roles of the code view (`checks`): what Pierre's colours are held to. */
const CODE_ROLES = /^(text\/diff-|number\/|text\/find-|wash\/find-|syntax\/diff-|tree-name\/)/;
const COLOURS = ["deep", "base", "layer1", "layer2", "text", "muted", "faint", "accent", "success", "warning", "danger", "info", "selection", "on_fill", "interactive", "row_active", "code_bg", "add_line", "add_word", "add_word_text", "add_number", "del_line", "del_word", "del_word_text", "del_number", "selected_row", "match_bg", "active_match_bg", "hit_wash", "border_muted", "border"];

function tokens() {
  const given = process.env.GUARD_CONTRAST_TOKENS;
  if (given) return JSON.parse(readFileSync(isAbsolute(given) ? given : join(root, given), "utf8"));
  if (!exists("crates/rundr-ui/examples/theme_tokens.rs")) {
    report.error("crates/rundr-ui/examples/theme_tokens.rs is gone: contrast.mjs reads the tokens it prints");
    return { themes: [] };
  }
  const extra = (process.env.GUARDRAILS_CARGO_ARGS || "").split(/\s+/).filter(Boolean);
  try {
    return JSON.parse(execFileSync("cargo", ["run", "-q", "-p", "rundr-ui", "--example", "theme_tokens", ...extra], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] }));
  } catch (e) {
    report.error(`cargo run --example theme_tokens failed: ${String(e.stderr || e.message).split("\n").slice(-6).join("\n")}`);
    return { themes: [] };
  }
}

const data = tokens();
const found = new Map();
let measured = 0;
const themes = new Set();
const roles = new Set();
for (const t of data.themes) {
  themes.add(t.id);
  const c = { dark: t.appearance === "dark" };
  for (const name of COLOURS) {
    if (!(name in t.c)) report.error(`${t.id} ${t.appearance}: no colour ${name} in the tokens`);
    else c[name] = parse(t.c[name]);
  }
  if (COLOURS.some((n) => !(n in c))) continue;
  // The code's own text and line-number ink (the tokens print them; a file of tokens from before does not): the text and the faint ink, as the checks always read them.
  c.code_text = "code_text" in t.c ? parse(t.c.code_text) : c.text;
  c.code_number = "code_number" in t.c ? parse(t.c.code_number) : c.faint;
  // What only the Pierre entry has (`theme_tokens`): the syntax inks and the status inks of a file's name.
  const part = (prefix, names) => (names.every((n) => `${prefix}${n}` in t.c) ? Object.fromEntries(names.map((n) => [n, parse(t.c[`${prefix}${n}`])])) : undefined);
  c.syn = part("syn_", ["comment", "string", "keyword", "primitive", "property", "ty", "constant", "punctuation", "variable", "parameter", "operator", "regexp"]);
  c.marks = part("mark_", ["added", "modified", "deleted"]);
  if (c.marks) c.tree_pressed = parse(t.c.tree_pressed);
  // Pierre's colours are checked as code only (the roles of the code view): the window around them is the default theme's, which is listed under its own name.
  for (const k of checks(c).filter((k) => t.id !== "pierre" || CODE_ROLES.test(k.id))) {
    measured++;
    roles.add(k.id);
    const got = ratio(k.fg, k.bg);
    if (got < k.min) found.set(`${t.id} ${t.appearance} ${k.id}`, { count: 1, lines: [`  ${t.id} ${t.appearance} ${k.id}: ${got.toFixed(2)}:1, needs ${k.min}`] });
  }
}
if (data.themes.length === 0 && report.errors.length === 0) report.error("the tokens hold no theme");

const listed = ratchet(report, {
  found,
  file: "scripts/guardrails/contrast-exceptions.txt",
  unit: "shortfall",
  noteFor: (key) => (key.endsWith(" number/diff-context") ? "seeded from themes_known.txt: a line number" : key.endsWith(" muted/palette-lit-row") ? "seeded from themes_known.txt: a command's description" : "found by the token run"),
  header: `# theme appearance role/surface | 1 | note: a text role below its least contrast on a surface it is drawn on (scripts/guardrails/contrast.mjs lists the roles and the least ratios).\n# Findings, not choices: the ink is what OpenCode's theme gives the role. Fix the colour and the line goes; the file only shrinks. Refresh with scripts/guardrails.sh contrast --update.`,
});
report.finish(`${themes.size} themes, ${roles.size} role/surface pairs, ${measured} measured, ${listed} shortfalls ratcheted`);
