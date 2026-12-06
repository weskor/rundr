// leftovers: what the shared pieces of rundr-ui replaced and what still calls the old way (docs/design-system.md; AGENTS.md "Which crate do I touch").
//
// In app/src and crates/ outside test code, each of these is counted per kind and file, in scripts/guardrails/leftovers-exceptions.txt (`kind:path | count | what replaces it`), and only ever shrinks:
//   word-hue     a word (`text(..)`, `rich(..)`, a `Span`) drawn in a raw hue: `.color(c.success)`, `p.danger`, `k.c.text_accent` … A word takes a `*_text` role of `tokens::Colors` (`success_text`, `danger_text`,
//                `warning_text`, `info_text`, `accent_text`, `interactive_text`; `Colors::words_on` on a layer or a wash), or `agent_mark` where it says a state. The hue itself is for a dot, a ring, an icon, a bar, a fill.
//   time-words   a feature's own way to write a time (`fn ago`, `relative`, `age`, `elapsed`, `model::duration`, a `"{n} ago"` format): `rundr_ui::when` (`ago`, `until`, `left`, `duration`, `stamp`, `next_change`; the words are `rundr_kernel::when`).
//   own-state    a hand-built empty or failed state (a key that ends `-empty`, `-failed`, `-failure` or `-error` on anything but a `text(..)` or `rich(..)` chain: a keyed word is one line of text, not a composed state): `rundr_ui::empty` for what has nothing, `rundr_ui::problem` for what failed or waits.
//   page-header  a page's own header (a key that ends `-header`; a view's own toolbar at `BAR_H` is listed, one call): `rundr_ui::page::Header` and `page::split`.
//   own-command  a copy button made by hand (a control's press, `.on_press…(`, whose body runs `tx.copy(` however it is nested): `rundr_ui::command::command_block`, `copy_button`. A command that copies its result and says so in a toast is not one.
//   accent-fill  a fill in the accent blue that is not the unread dot (`.fill(..interactive)`, `bg_accent`): the neutral contrast primary, or `agent_mark` Done (the accent check).
//   keycaps-label `widgets::keycaps(label)` (`rundr_ui`'s menu row adapts a literal sequence: listed, one call): split a label into caps only where no chord is behind it; a chord is `widgets::chord_caps` and `key_caps`; a literal sequence `key_hint`.
//   keys-as-text a key written as text where a cap goes: in a string a tooltip, a hint or a sentence shows, a key in parentheses (`(space n)`, `(] d)`, `(esc)`), a chord in a sentence (`press Ctrl+Shift+G`), or the Esc key
//                as a word after keys (`esc resume`): `widgets::help_keys` (a tooltip), `key_hint`, `key_caps`, `key_line` (a hint or a line of keys). A chord alone as a cap's argument (`key_hint(p, "Ctrl+Enter", ..)`), a command's own description
//                (`cmd(..)`) and the keys' tables are not it.
//   by-hand      a state drawn by hand: a 7×7 disc (`.size(7.0, 7.0)`) that is not filled with the `accent` (the unread dot), `Mark::Dot` and the like: `rundr_ui::agent_mark::agent_mark` (an agent's or a task's state); a solid accent disc is unread, nothing else.
// A listed line says what replaces it. The four area tasks bring their part of the list to zero. `-v` lists every call by file and line with what replaces it.
// Usage: scripts/guardrails.sh leftovers [-v] [--update [--allow-raise]]
import { Report, args, dropTests, files, isTestPath, lineIndex, lineText, ratchet, text } from "./lib.mjs";

const ROOTS = ["app/src/", "crates/"];
// The one place a time is written: the pure words (the kernel's) and the element that draws them (the ui's).
const WHEN = new Set(["crates/rundr-ui/src/when.rs", "crates/rundr-when/src/lib.rs"]);
const SKIP = (file) => file.startsWith("vendor/") || file.startsWith("crates/rundr-ui/src/tokens/") || file === "crates/rundr-ui/src/stories.rs" || file.includes("/scenes") || file.includes("/stories") || file.includes("/examples/");

const HUE = String.raw`[\w.]*\b(?:success|warning|danger|info|accent|interactive|text_accent)(?:\.fg)?(?![\w])`;
const ARGS = String.raw`\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)`;
const CHAIN = String.raw`(?:\s*\.\s*\w+${ARGS})*?`;
// A word is `text(..)` or `rich(..)` and what is chained on it; a key set on one is a keyed word (one line of text), not a composed state. Behind a key it is looked for, so a key set on anything else
// (a column, a row, a box, a variable that holds one) is the state.
const WORD = String.raw`\b(?:text|rich)${ARGS}(?:\s*\.\s*\w+${ARGS})*\s*`;
// The calls of a press handler (`.on_press…(` and its balanced arguments, nested braces and all) that run `tx.copy(`: a copy button made by hand. Found at the `tx.copy`.
function* pressCopies(src) {
  for (const press of src.matchAll(/\.on_press\w*\(/g)) {
    let depth = 1;
    let end = press.index + press[0].length;
    for (; end < src.length && depth > 0; end++) depth += src[end] === "(" ? 1 : src[end] === ")" ? -1 : 0;
    const copy = /\btx\s*\.\s*copy\s*\(/.exec(src.slice(press.index, end));
    if (copy) yield { index: press.index + copy.index, 0: "x" };
  }
}
const WORD_HUE = new RegExp(String.raw`\b(?:text|rich)${ARGS}${CHAIN}\s*\.\s*color\(\s*${HUE}\s*\)|\bSpan::new${ARGS}${CHAIN}\s*\.\s*color\(\s*${HUE}\s*\)`, "g");

// The files whose strings are keys on purpose or are not shown to a person as a hint: the keys' own tables and their tests, the commands' descriptions (`cmd(..)` in the command tables), what the engine types into a terminal.
const KEYS_AS_TEXT_SKIP = (f) => /(?:^|\/)(?:keys|keyfile|seq|recorder)\.rs$|^crates\/rundr-(?:settings|automations|core|term|explain)\/|\/(?:commands|window_commands)\.rs$|\/lib\.rs$/.test(f);

// [kind, regex (or a function of the source that yields `{ index, 0 }` hits), flavour ("bare": strings blanked, "code": strings kept), what replaces it, extra test on the file]
const KINDS = [
  ["word-hue", WORD_HUE, "bare", "a `*_text` role of `tokens::Colors` (`words_on` on a layer or a wash), or `agent_mark` for a state"],
  ["time-words", /\bfn\s+(?:ago|relative|age|elapsed)\b|\bmodel::duration\s*\(/g, "bare", "`rundr_ui::when` (`ago`, `until`, `left`, `duration`, `stamp`, `next_change`)", (f) => !WHEN.has(f)],
  ["time-words", /\bformat!\(\s*"[^"]*\bago"/g, "code", "`rundr_ui::when::ago`", (f) => !WHEN.has(f)],
  ["own-state", new RegExp(String.raw`(?<!${WORD})\.key\(\s*(?:format!\(\s*)?"[a-z0-9-]*(?:-failed|-failure|-empty|-error)["{]`, "g"), "code", "`rundr_ui::empty` (nothing to show) or `rundr_ui::problem::Failed`/`Waiting`", (f) => !f.startsWith("crates/rundr-ui/src/")],
  ["page-header", /\.key\(\s*(?:format!\(\s*)?"[a-z0-9-]*-header["{]/g, "code", "`rundr_ui::page::Header` and `page::split`", (f) => !f.startsWith("crates/rundr-ui/src/") && !/pane|diff|file|walk|queue|peek|section|group|dialog|tab|machine|overview|ask|notes?|tree|sidebar|agent|step|excerpt|titlebar|sheet|cards|bar/.test(f)],
  ["own-command", pressCopies, "bare", "`rundr_ui::command::command_block` or `copy_button` (a copy of text the person selected is the terminal's own)", (f) => f !== "crates/rundr-ui/src/command.rs" && /(?:automations-ui|board|settings|walkthrough|overview|review)\//.test(f)],
  ["accent-fill", /\.fill\(\s*[\w.]*\b(?:interactive|bg_accent)\b/g, "bare", "the neutral contrast primary (`dialog::primary`, `page::primary`) or `agent_mark` Done (the accent check)"],
  ["keycaps-label", /\bwidgets::keycaps\s*\(/g, "bare", "`widgets::chord_caps` + `key_caps` where a chord exists, `key_hint` for a literal sequence"],
  ["keys-as-text", new RegExp(String.raw`(?<=[(,\s=\[{>])"[^"\n]*\((?:space|esc|ctrl|alt|shift|cmd|enter|tab|[\]\[])(?: \S{1,6}){0,2}\)[^"\n]*"`, "g"), "code", "`widgets::help_keys` for a tooltip (the keys as caps), `key_hint` or `key_line` for a hint", (f) => !KEYS_AS_TEXT_SKIP(f)],
  ["keys-as-text", /"[^"\n]*[A-Za-z,.:] (?:Ctrl|Alt|Shift|Cmd|Super|Option)\+[A-Za-z\]\[][^"\n]*"|"[^"\n]*\b(?:←→|⇧|⌥) [a-z][^"\n]* esc [a-z][^"\n]*"/g, "code", "`widgets::help_keys`, `key_hint`, `key_caps` or `key_line`", (f) => !KEYS_AS_TEXT_SKIP(f)],
  ["by-hand", new RegExp(String.raw`\.size\(\s*7\.0\s*,\s*7\.0\s*\)(?!${CHAIN}\s*\.fill\(\s*[\w.]*\baccent\s*\))`, "g"), "bare", "`rundr_ui::agent_mark::agent_mark` (a state) or, for the unread dot, the one solid accent disc", (f) => f !== "crates/rundr-ui/src/agent_mark.rs"],
];

const report = new Report("leftovers");
const found = new Map();
const calls = [];
let scanned = 0;
for (const file of files()) {
  if (!file.endsWith(".rs") || !ROOTS.some((r) => file.startsWith(r)) || SKIP(file) || isTestPath(file)) continue;
  scanned++;
  const src = text(file);
  const { code, bare } = dropTests(src);
  const lineOf = lineIndex(src);
  for (const [kind, re, flavour, replacement, only] of KINDS) {
    if (only && !only(file)) continue;
    const where = flavour === "code" ? code : bare;
    for (const m of typeof re === "function" ? re(where) : where.matchAll(re)) {
      // The match of a chain starts at its `text(`; the line that matters is the one the hue is on.
      const at = m.index + m[0].length - 1;
      const n = lineOf(at);
      const key = `${kind}:${file}`;
      const f = found.get(key) ?? { count: 0, lines: [], replacement };
      f.count++;
      f.lines.push(`  ${file}:${n}  ${kind}: ${lineText(src, n)}`);
      found.set(key, f);
      calls.push(`${file}:${n}  ${kind}  -> ${replacement}`);
    }
  }
}

const FILE = "scripts/guardrails/leftovers-exceptions.txt";
const listed = ratchet(report, {
  found,
  file: FILE,
  unit: "calls of an old thing",
  noteFor: (key, f) => f.replacement,
  header: `# kind:path | calls | what replaces it: what a shared piece of rundr-ui replaced and what still calls the old way (scripts/guardrails/leftovers.mjs says each kind). A listed file may not get worse; the area tasks bring their\n# part to zero. \`scripts/guardrails.sh leftovers -v\` lists the calls with file and line. Refresh with scripts/guardrails.sh leftovers --update.`,
});
if (args.verbose) for (const c of calls) report.note(c);
report.finish(`${scanned} source files, ${found.size} kind and file pairs of old calls ratcheted (${[...found.values()].reduce((n, f) => n + f.count, 0)} calls)`);
