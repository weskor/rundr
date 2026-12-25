#!/usr/bin/env bash
# Tests the guardrail checks themselves. For every check it builds a tiny tree under /var/tmp (GUARD_ROOT points the checks at it), asserts that a
# planted violation fails and names it, that the clean tree passes, and that the ratchet rules hold (a listed violation passes, a worse one fails,
# a better one fails with "ratchet can be lowered", `--update` lowers it). Reads nothing of the real repository; needs bash, awk and Node >= 18.
#
# Usage: scripts/guardrails/selftest.sh [-v]    (-v prints the output of every failed assertion's run; a failed assertion always prints it)
set -u
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
base=/var/tmp
[ -d "$base" ] || base="${TMPDIR:-/tmp}"
scratch="$(mktemp -d "$base/guardrails-selftest.XXXXXX")" || exit 2
trap 'rm -rf "$scratch"' EXIT
export GUARDRAILS_NO_CARGO=1
export GUARD_ARCH_METADATA=arch-meta.json
unset RUNDR_RATCHET_BASE
export GUARD_CONTRAST_TOKENS=contrast-tokens.json

total=0
failed=0
out=""
rc=0
T=""

REV=0123456789abcdef0123456789abcdef01234567
RUNE=fedcba9876543210fedcba9876543210fedcba98

# put <path> : writes stdin to $T/<path>
put() {
  mkdir -p "$(dirname "$T/$1")"
  cat >"$T/$1"
}

# lines <n> [text] : n lines of text on stdout
lines() { awk -v n="$1" -v t="${2:-// line}" 'BEGIN { for (i = 0; i < n; i++) print t }'; }

# The tokens of one theme (oc-2, the real values of both halves) in the scratch tree, which contrast.mjs reads through GUARD_CONTRAST_TOKENS. `contrast_tokens <node expression over t>` changes
# the theme before it is written: `t.dark` and `t.light` are the two halves' colours.
contrast_tokens() {
  GUARD_TOKENS_JSON='{"themes": [{"id": "oc-2", "appearance": "dark", "c": {"deep": "#080808ff", "base": "#161616ff", "layer1": "#242424ff", "layer2": "#2e2e2eff", "text": "#fafafaff", "muted": "#aeaeaeff", "faint": "#808080ff", "accent": "#a2bcffff", "success": "#6bd586ff", "warning": "#f2cf76ff", "danger": "#f17471ff", "info": "#7698fdff", "selection": "#a2bcff4d", "border_muted": "#ffffff14", "border": "#ffffff1a", "on_fill": "#ffffffff", "interactive": "#1456f7ff", "row_active": "#ffffff1a", "code_bg": "#151515ff", "add_line": "#16211aff", "add_word": "#49c97066", "add_word_text": "#fafafaff", "add_number": "#96e3a6ff", "del_line": "#2b1a1bff", "del_word": "#f1484f66", "del_word_text": "#fafafaff", "del_number": "#f17471ff", "selected_row": "#1d2342ff", "match_bg": "#4a432fff", "active_match_bg": "#756743ff", "hit_wash": "#f2cf7657"}}, {"id": "oc-2", "appearance": "light", "c": {"deep": "#fafafaff", "base": "#ffffffff", "layer1": "#fafafaff", "layer2": "#f2f2f2ff", "text": "#161616ff", "muted": "#5c5c5cff", "faint": "#808080ff", "accent": "#3b5cf6ff", "success": "#198b43ff", "warning": "#cb9f34ff", "danger": "#b82d35ff", "info": "#3250dfff", "selection": "#3b5cf64d", "border_muted": "#00000014", "border": "#0000001a", "on_fill": "#ffffffff", "interactive": "#054dfdff", "row_active": "#0000000a", "code_bg": "#fcfcfcff", "add_line": "#f3f9f5ff", "add_word": "#49c97033", "add_word_text": "#14361dff", "add_number": "#1d783cff", "del_line": "#fbf3f3ff", "del_word": "#f1484f33", "del_word_text": "#461516ff", "del_number": "#b82d35ff", "selected_row": "#d6dcfbff", "match_bg": "#f1e8d4ff", "active_match_bg": "#ead9b6ff", "hit_wash": "#cb9f346b"}}]}' GUARD_EDIT="${1:-}" node -e '
    const d = JSON.parse(process.env.GUARD_TOKENS_JSON);
    const t = { dark: d.themes[0].c, light: d.themes[1].c };
    // oc-2 as it ships has three shortfalls in its light half (a warning ink on a white card, the find-match wash); the fixture mends them so the clean tree is clean.
    Object.assign(t.light, { warning: "#8a6100ff", match_bg: "#eadfb8ff" });
    eval(process.env.GUARD_EDIT);
    process.stdout.write(JSON.stringify(d));
  ' | put contrast-tokens.json
}

# A tree every check is happy with. Each test copies it, plants one thing and runs one check.
clean_tree() {
  T="$(mktemp -d "$scratch/tree.XXXXXX")"
  put app/src/main.rs <<'EOF'
mod ok;
fn main() {
    println!("a command line program may print");
}
EOF
  put app/src/ok.rs <<'EOF'
//! Ordinary code.
pub fn add(a: u32, b: u32) -> u32 {
    a + b
}
EOF
  put app/src/commands.rs <<'EOF'
pub const COMMANDS: &[Command] = &[
    cmd("a.one", &[], "one"),
    cmd("a.two", &[opt("id")], "two"),
];

pub fn palette_entries() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |title: &str, action: &str| out.push((title.to_owned(), action.to_owned()));
    add("One", "a.one");
    add("Two", "a.two");
    out
}
EOF
  put app/assets/keys.json <<'EOF'
{ "global": { "ctrl-1": "a.one" }, "terminal": { "ctrl-v": "send:x" }, "change": {} }
EOF
  put app/assets/keys.macos.json <<'EOF'
{ "global": { "cmd-1": "a.one" }, "terminal": { "cmd-v": "send:x" }, "change": {} }
EOF
  put app/src/scenes.rs <<'EOF'
pub const SCENES: &[Scene] = &[
    ("one", scene_one),
];
EOF
  put app/tests/scene.rs <<'EOF'
#[test]
fn draws_one() {
    check("one");
}
EOF
  printf '%s\n' "$REV" | put vendor/opencode/REV
  put Cargo.toml <<EOF
[workspace.dependencies]
opencode-search = { git = "https://github.com/anomalyco/opencode-rune", rev = "$REV" }
rune = { git = "https://github.com/anomalyco/rune", rev = "$RUNE" }
[patch.crates-io]
winit = { git = "https://github.com/anomalyco/rune", rev = "$RUNE" }
EOF
  put Cargo.lock <<EOF
[[package]]
name = "opencode-search"
source = "git+https://github.com/anomalyco/opencode-rune?rev=$REV#$REV"
[[package]]
name = "winit"
source = "git+https://github.com/anomalyco/rune?rev=$RUNE#$RUNE"
EOF
  put scripts/guardrails/forbidden-allow.txt <<'EOF'
name: dev
EOF
  contrast_tokens ''
  put README.md <<'EOF'
A readme with a placeholder path, /home/dev/work, and nothing personal.
EOF
}

# run <check> [flags] : the check on $T; sets out and rc
run() {
  local check="$1"
  shift
  out="$(GUARD_ROOT="$T" node "$here/$check.mjs" "$@" 2>&1)"
  rc=$?
}

# verdict <label> <ok|fail> [why]
verdict() {
  total=$((total + 1))
  if [ "$2" = ok ]; then
    printf 'ok    %s\n' "$1"
  else
    failed=$((failed + 1))
    printf 'FAIL  %s: %s\n' "$1" "${3:-}"
    printf '%s\n' "$out" | sed 's/^/        | /'
  fi
}

# passes <label> : the last run exited 0
passes() { [ "$rc" -eq 0 ] && verdict "$1" ok || verdict "$1" fail "expected exit 0, got $rc"; }

# fails <label> <pattern> : the last run exited non-zero and its output has the pattern
fails() {
  if [ "$rc" -eq 0 ]; then
    verdict "$1" fail "expected a failure, got exit 0"
  elif ! printf '%s' "$out" | grep -q -- "$2"; then
    verdict "$1" fail "failed, but the output does not say \`$2\`"
  else
    verdict "$1" ok
  fi
}

# ---- file-size --------------------------------------------------------------------------------------------------------------------------

clean_tree
run file-size
passes "file-size: the clean tree passes"

lines 1500 >"$T/app/src/edge.rs"
run file-size
passes "file-size: 1500 lines is the limit, not over it"

lines 1501 >"$T/app/src/big.rs"
run file-size
fails "file-size: a 1501-line source file fails as new" "NEW .*app/src/big.rs"

printf 'app/src/big.rs | 1501 | listed\n' >"$T/scripts/guardrails/file-size-exceptions.txt"
run file-size
passes "file-size: the same file passes when it is ratcheted at 1501"

lines 1502 >"$T/app/src/big.rs"
run file-size
fails "file-size: a ratcheted file that grew fails as WORSE" "WORSE .*app/src/big.rs"

lines 1600 >"$T/app/src/big.rs"
printf 'app/src/big.rs | 1700 | listed\n' >"$T/scripts/guardrails/file-size-exceptions.txt"
run file-size
fails "file-size: a ratcheted file under its number fails with 'ratchet can be lowered'" "ratchet can be lowered"
run file-size --update
passes "file-size: --update lowers it"
grep -q '^app/src/big.rs | 1600' "$T/scripts/guardrails/file-size-exceptions.txt" && ok=ok || ok=fail
verdict "file-size: the exceptions file now says 1600" "$ok" "$(cat "$T/scripts/guardrails/file-size-exceptions.txt")"
run file-size
passes "file-size: and the check passes with it"

lines 1400 >"$T/app/src/big.rs"
run file-size
fails "file-size: a ratcheted file back under the limit fails with 'ratchet can be lowered'" "has none left"
run file-size --update
passes "file-size: --update removes it"
grep -q 'big.rs' "$T/scripts/guardrails/file-size-exceptions.txt" && ok=fail || ok=ok
verdict "file-size: the exceptions file no longer lists it" "$ok" "$(cat "$T/scripts/guardrails/file-size-exceptions.txt")"

lines 1400 >"$T/app/src/other.rs"
lines 1501 >"$T/app/src/more.rs"
run file-size --update
fails "file-size: --update refuses to list a new oversized file" "not listing new violation"
rm "$T/app/src/more.rs"

clean_tree
lines 2000 >"$T/app/tests/long.rs"
run file-size
passes "file-size: a 2000-line test file is only a warning (test limit 3000)"
lines 3001 >"$T/app/tests/long.rs"
run file-size
fails "file-size: a 3001-line test file fails" "a test file"
rm "$T/app/tests/long.rs"
lines 1600 >"$T/app/src/change_tests.rs"
run file-size
passes "file-size: *_tests.rs counts as a test file"

clean_tree
lines 5000 >"$T/vendor/opencode/big.rs"
lines 5000 >"$T/target_x.rs"
run file-size
passes "file-size: vendor/ and files outside app/ and crates/ are not looked at"

# ---- dialog-size ------------------------------------------------------------------------------------------------------------------------

clean_tree
put app/src/dlg.rs <<'EOF'
pub fn card(s: &Rundr) -> El {
    let spec = Spec::new("confirm", "Close?", DialogSize::Normal, Rundr::close);
    let card = col().role("dialog").label("Close?");
    opencode_ui::widgets::sized_modal("confirm", p, DialogSize::Normal, Fit::Content, win, card)
}
EOF
run dialog-size
passes "dialog-size: a dialog through a preset passes"

put app/src/pop.rs <<'EOF'
pub fn popover(s: &Rundr) -> El {
    col().role("dialog").label("Mine").w(360.0)
}
EOF
run dialog-size
fails "dialog-size: a dialog surface with no preset fails" "role dialog drawn in \`popover\`"

printf 'app/src/pop.rs | 1 | popover\n' >"$T/scripts/guardrails/dialog-size-exceptions.txt"
run dialog-size
passes "dialog-size: ratcheted, it passes"

put app/src/pop.rs <<'EOF'
pub fn popover(s: &Rundr) -> El {
    col().role("dialog").label("Mine").w(480.0)
}
EOF
run dialog-size
fails "dialog-size: a width literal on top of it is WORSE" "WORSE"

put app/src/pop.rs <<'EOF'
pub fn dialog(s: &Rundr) -> El {
    col().role("dialog").w(680.0)
}
EOF
printf '' >"$T/scripts/guardrails/dialog-size-exceptions.txt"
run dialog-size
fails "dialog-size: a size literal inside a dialog's function fails" "a dialog's own size"

put app/src/pop.rs <<'EOF'
pub fn dialog(s: &Rundr) -> El {
    col().role("dialog").w(680.0) // dialog-size: ok
}
EOF
run dialog-size
passes "dialog-size: a line ending in '// dialog-size: ok' is let through"

put app/src/pop.rs <<'EOF'
fn sheet(s: &Rundr) -> El {
    col().role("dialog").label("Files").absolute(0.0, 0.0)
}
EOF
run dialog-size
passes "dialog-size: the sheet is allowed"

put app/src/pop.rs <<'EOF'
pub fn ok() {}
#[cfg(test)]
mod tests {
    fn popover() -> El {
        col().role("dialog").w(480.0)
    }
}
EOF
run dialog-size
passes "dialog-size: test code is not looked at"

put app/src/pop.rs <<'EOF'
pub fn dialog(s: &Rundr) -> Spec {
    Spec::new("mine", "Mine", 480.0, Rundr::close)
}
EOF
run dialog-size
fails "dialog-size: Spec::new without a DialogSize preset fails" "Spec::new without a DialogSize preset"

# ---- tables-check -----------------------------------------------------------------------------------------------------------------------

clean_tree
run tables-check
passes "tables-check: the clean tree passes (and says the Settings test was skipped)"
printf '%s' "$out" | grep -q "skipped" && ok=ok || ok=fail
verdict "tables-check: a skipped cargo step says so on its line" "$ok" "no 'skipped' in the summary"

put app/src/commands.rs <<'EOF'
pub const COMMANDS: &[Command] = &[
    cmd("a.one", &[], "one"),
    cmd("a.two", &[opt("id")], "two"),
    cmd("a.three", &[], "three"),
];

pub fn palette_entries() -> Vec<(String, String)> {
    let mut add = |title: &str, action: &str| out.push((title.to_owned(), action.to_owned()));
    add("One", "a.one");
    add("Two", "a.two");
    out
}
EOF
run tables-check
fails "tables-check: a command missing from the palette fails" "palette:a.three"
fails "tables-check: and from the shortcut editor" "editor:a.three"
printf 'palette:a.three | 1 | run by name\neditor:a.three | 1 | run by name\n' >"$T/scripts/guardrails/tables-exceptions.txt"
run tables-check
passes "tables-check: listed, they pass"
put app/assets/keys.json <<'EOF'
{ "global": { "ctrl-1": "a.one", "ctrl-3": "a.three" }, "terminal": {}, "change": {} }
EOF
put app/assets/keys.macos.json <<'EOF'
{ "global": { "cmd-1": "a.one", "cmd-3": "a.three" }, "terminal": {}, "change": {} }
EOF
run tables-check
fails "tables-check: a listed gap that a key now fills fails with 'ratchet can be lowered'" "ratchet can be lowered: editor:a.three"

clean_tree
put app/assets/keys.json <<'EOF'
{ "global": { "ctrl-1": "a.one", "ctrl-2": "a.two" }, "terminal": {}, "change": {} }
EOF
run tables-check
fails "tables-check: a command bound in keys.json and not in keys.macos.json fails" "keys:linux-only:a.two"

clean_tree
put app/src/commands.rs <<'EOF'
pub const COMMANDS: &[Command] = &[
    cmd("a.one", &[], "one"),
    cmd("a.two", &[opt("id")], "two"),
    internal("a.three", &[req("id")], "needs a target the palette cannot give"),
    unkeyed("a.four", &[], "writes somewhere"),
];

pub fn palette_entries() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |title: &str, action: &str| out.push((title.to_owned(), action.to_owned()));
    add("One", "a.one");
    add("Two", "a.two");
    add("Four", "a.four");
    out
}
EOF
run tables-check
passes "tables-check: an internal command needs no palette entry and no editor row; an unkeyed one has a palette entry and no key"
put app/src/commands.rs <<'EOF'
pub const COMMANDS: &[Command] = &[
    cmd("a.one", &[], "one"),
    cmd("a.two", &[opt("id")], "two"),
    internal("a.three", &[req("id")], "needs a target the palette cannot give"),
    unkeyed("a.four", &[], "writes somewhere"),
];

pub fn palette_entries() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |title: &str, action: &str| out.push((title.to_owned(), action.to_owned()));
    add("One", "a.one");
    add("Two", "a.two");
    add("Three", "a.three");
    out
}
EOF
run tables-check
fails "tables-check: an internal command that has a palette entry fails" "a.three is internal in COMMANDS"
fails "tables-check: an unkeyed command with no palette entry fails" "palette:a.four"
put app/src/commands.rs <<'EOF'
pub const COMMANDS: &[Command] = &[
    cmd("a.one", &[], "one"),
    cmd("a.two", &[opt("id")], "two"),
    unkeyed("a.four", &[], "writes somewhere"),
];

pub fn palette_entries() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |title: &str, action: &str| out.push((title.to_owned(), action.to_owned()));
    add("One", "a.one");
    add("Two", "a.two");
    add("Four", "a.four");
    out
}
EOF
put app/assets/keys.json <<'EOF'
{ "global": { "ctrl-1": "a.one", "ctrl-4": "a.four" }, "terminal": {}, "change": {} }
EOF
run tables-check
fails "tables-check: an unkeyed command that a shipped key runs fails" "a.four is unkeyed in COMMANDS"

clean_tree
put app/assets/keys.json <<'EOF'
{ "global": { "ctrl-1": "a.one", "ctrl-2": "a.two", "ctrl-5": "a.five" }, "terminal": {}, "change": {} }
EOF
put app/assets/keys.macos.json <<'EOF'
{ "global": { "cmd-1": "a.one", "cmd-2": "a.two", "cmd-5": "a.five" }, "terminal": {}, "change": {} }
EOF
put crates/features/five/src/lib.rs <<'EOF'
pub fn register(r: &mut Registry) {
    r.command(cmd("a.five", &[opt("with")], "five"));
    r.command(cmd("a.six", &[], "six"));
    r.palette("Five", "a.five", Some("a.two"));
}
EOF
run tables-check
fails "tables-check: a command a feature registers is held to the tables too (no palette entry: flagged)" "palette:a.six"
put crates/features/five/src/lib.rs <<'EOF'
pub fn register(r: &mut Registry) {
    r.command(cmd("a.five", &[opt("with")], "five"));
    r.command(unkeyed("a.six", &[], "six"));
    r.palette("Five", "a.five", Some("a.two"));
    r.palette("Six", "a.six", Some("a.five"));
}
EOF
run tables-check
passes "tables-check: a feature's registered command, flagged and palette entries are read from its register function"

clean_tree
put app/assets/keys.macos.json <<'EOF'
{ "global": { "cmd-1": "a.one", "cmd-h": "app.hide" }, "terminal": {}, "change": {} }
EOF
run tables-check
fails "tables-check: a key file naming a command rundr does not have fails" "keys:unknown:app.hide"

clean_tree
put app/src/scenes.rs <<'EOF'
pub const SCENES: &[Scene] = &[
    ("one", scene_one),
    ("two", scene_two),
];
EOF
run tables-check
fails "tables-check: a scene no test draws fails" "NEW  *two"
put crates/features/five/src/lib.rs <<'EOF'
pub fn register<H, S>(r: &mut Registry<H, S>) {
    r.scene("five-one", scenes::one::<H>);
}
EOF
run tables-check
fails "tables-check: a scene a feature registers is held to being drawn too" "NEW  *five-one"
rm -rf "$T/crates/features/five"
put app/tests/scene.rs <<'EOF'
#[test]
fn draws_both() {
    check("one");
    check("two");
}
EOF
run tables-check
passes "tables-check: drawn by a test literal, it passes"
put app/tests/scene.rs <<'EOF'
#[test]
fn draws_one() {
    check("one");
}
#[cfg(test)]
mod inner {
    fn sweep() {
        let listed = run("--list-scenes");
        for s in listed.split_whitespace().filter(|s| s.starts_with("tw")) {}
    }
}
EOF
run tables-check
passes "tables-check: a test that sweeps a name prefix of the scene list covers it"
put app/tests/scene.rs <<'EOF'
fn draws_one() {
    check("one");
}
EOF
printf 'two | 1 | proof-only\n' >"$T/scripts/guardrails/scenes-proof-only.txt"
run tables-check
passes "tables-check: listed as proof-only, it passes"
put app/tests/scene.rs <<'EOF'
fn draws_both() {
    check("one");
    check("two");
}
EOF
run tables-check
fails "tables-check: a proof-only scene a test now draws fails with 'ratchet can be lowered'" "ratchet can be lowered: two"

# The smoke test draws every scene: test code that reads SCENES, says how many shards it has and has a test for each.
clean_tree
put app/src/scenes.rs <<'EOF'
pub const SCENES: &[Scene] = &[
    ("one", scene_one),
    ("two", scene_two),
];
EOF
put app/src/smoke_tests.rs <<'EOF'
const SHARDS: usize = 2;
fn draw_shard(k: usize) { for (n, _) in crate::scenes::SCENES.iter().skip(k).step_by(SHARDS) {} }
mod slow {
    #[test]
    fn smoke_scenes_0() { super::draw_shard(0); }
    #[test]
    fn smoke_scenes_1() { super::draw_shard(1); }
}
EOF
run tables-check
passes "tables-check: the smoke test with a test for each of its shards draws every scene"
grep -q "the smoke test" <<<"$out" && ok=ok || ok=fail
verdict "tables-check: and the line says the scenes are the smoke test's" "$ok" "$out"
put app/src/smoke_tests.rs <<'EOF'
const SHARDS: usize = 3;
fn draw_shard(k: usize) { for (n, _) in crate::scenes::SCENES.iter().skip(k).step_by(SHARDS) {} }
mod slow {
    #[test]
    fn smoke_scenes_0() { super::draw_shard(0); }
    #[test]
    fn smoke_scenes_1() { super::draw_shard(1); }
}
EOF
run tables-check
fails "tables-check: a shard of the smoke test with no test of its own fails" "has no .fn smoke_scenes_2"
put app/src/smoke_tests.rs <<'EOF'
const SHARDS: usize = 2;
mod slow {
    #[test]
    fn smoke_scenes_0() { check("one"); }
    #[test]
    fn smoke_scenes_1() { check("one"); }
}
EOF
run tables-check
fails "tables-check: shard tests that never read SCENES are not the smoke test" "NEW  *two"

clean_tree
printf '%s\n' "ffffffffffffffffffffffffffffffffffffffff" | put vendor/opencode/REV
run tables-check
fails "tables-check: opencode-search off vendor/opencode/REV fails" "is not vendor/opencode/REV"

clean_tree
printf '%s\n' "ffffffffffffffffffffffffffffffffffffffff" | put vendor/opencode/GIT_REV
run tables-check
fails "tables-check: opencode-search off vendor/opencode/GIT_REV fails" "is not vendor/opencode/GIT_REV"

clean_tree
printf '[package]\nname = "opencode-i18n"\n' | put vendor/opencode/crates/opencode-i18n/Cargo.toml
printf '%s\n' "$REV" | put vendor/opencode/I18N_REV
run tables-check
passes "tables-check: a vendored opencode-i18n taken at the git dependencies' revision passes"
printf '%s\n' "ffffffffffffffffffffffffffffffffffffffff" | put vendor/opencode/I18N_REV
run tables-check
fails "tables-check: a vendored opencode-i18n from another revision fails" "vendor/opencode/I18N_REV (ffff"
rm "$T/vendor/opencode/I18N_REV"
run tables-check
fails "tables-check: a vendored opencode-i18n with no revision written down fails" "I18N_REV is missing"

clean_tree
put Cargo.toml <<EOF
[workspace.dependencies]
opencode-search = { git = "https://github.com/anomalyco/opencode-rune", rev = "$REV" }
rune = { git = "https://github.com/anomalyco/rune", rev = "$RUNE" }
[patch.crates-io]
winit = { git = "https://github.com/anomalyco/rune", rev = "1111111111111111111111111111111111111111" }
EOF
run tables-check
fails "tables-check: a rune patch on another rev fails" "anomalyco/rune is on 2 revs"

clean_tree
put Cargo.toml <<EOF
[workspace.dependencies]
opencode-search = { git = "https://github.com/anomalyco/opencode-rune", rev = "$REV" }
rune = { git = "https://github.com/anomalyco/rune", branch = "dev" }
EOF
run tables-check
fails "tables-check: a rune dependency without a rev fails" "without \`rev"

# ---- theme-tokens -----------------------------------------------------------------------------------------------------------------------

clean_tree
put app/src/view.rs <<'EOF'
pub fn draw(p: &Pal) -> El {
    // a comment with #abcdef and Color::WHITE in it
    el().fill(p.layer1).border(Color::TRANSPARENT).label("issue #123456789")
}
EOF
run theme-tokens
passes "theme-tokens: theme colours, TRANSPARENT and a comment pass"

put app/src/view.rs <<'EOF'
pub fn draw(p: &Pal) -> El {
    el().fill(hex("#ff00aa"))
}
EOF
run theme-tokens
fails "theme-tokens: a hex colour in app/src fails" "a hex colour"

put app/src/view.rs <<'EOF'
pub fn draw() -> El {
    el().fill(Color::WHITE).fill(Color::rgb(1, 2, 3)).fill(rgba(0, 0, 0, 0.5)).fill(0x336699)
}
EOF
run theme-tokens
fails "theme-tokens: Color::WHITE, rgb and 0x literals fail" "Color constant"
printf 'app/src/view.rs | 4 | leftover\n' >"$T/scripts/guardrails/theme-tokens-exceptions.txt"
run theme-tokens
passes "theme-tokens: ratcheted at 4, they pass"
put app/src/view.rs <<'EOF'
pub fn draw() -> El {
    el().fill(Color::WHITE)
}
EOF
run theme-tokens
fails "theme-tokens: fewer than the ratchet fails with 'ratchet can be lowered'" "ratchet can be lowered"

clean_tree
put crates/rundr-ui/src/theme.rs <<'EOF'
const ANSI: [u32; 2] = [0x45484f, 0xff5555];
const BRAND: &str = "#1d4ed8";
EOF
put app/src/look.rs <<'EOF'
fn rgb(c: u32) -> u32 { c }
EOF
put app/src/view.rs <<'EOF'
pub fn draw() {}
#[cfg(test)]
mod tests {
    fn fixture() -> &'static str { "#abcdef" }
}
EOF
put app/src/view_tests.rs <<'EOF'
fn fixture() -> &'static str { "#fedcba" }
EOF
run theme-tokens
passes "theme-tokens: the token modules (rundr-ui's theme.rs, look.rs) and test code may hold literals"

put crates/features/open-in/src/lib.rs <<'EOF'
pub const BAD: &str = "#1d4ed8";
EOF
run theme-tokens
fails "theme-tokens: a feature crate holding a colour literal fails" "crates/features/open-in/src/lib.rs"

# ---- tokens -----------------------------------------------------------------------------------------------------------------------------

clean_tree
put app/src/view.rs <<'EOF'
use rundr_ui::tokens::{border::Borders as _, radius};
// a comment with .border(1.0, c), border_weak, .radius(6.0), Shadow { y: 1.0 } and Duration::from_millis(5) in it
const FADE: Duration = Duration::from_millis(150);
pub fn wait(secs: f64) -> Duration {
    Duration::from_secs_f64(secs)
}
pub fn draw(p: &Pal) -> El {
    el().radius(radius::CARD).radius(0.0).clip_rounded(radius::round(8.0)).edge(p.border_muted).fill(p.layer1)
}
EOF
run tokens
passes "tokens: tokens, comments, no radius, a named duration and a computed one pass"

put app/src/view.rs <<'EOF'
pub fn draw(p: &Pal) -> El {
    el().border(1.0, p.border).fill(p.layer1)
}
EOF
run tokens
fails "tokens: a border with its own width and colour fails" "a border with its own width and colour"

put app/src/view.rs <<'EOF'
pub fn draw(p: &Pal) -> El {
    el().border_sides([0.0, 0.0, 1.0, 0.0], p.border)
}
EOF
run tokens
fails "tokens: border_sides fails too" "border:app/src/view.rs"

put app/src/view.rs <<'EOF'
pub fn draw(k: &Kit) -> El {
    el().fill(k.c.border_weak)
}
EOF
run tokens
fails "tokens: the retired border_weak fails" "border_weak:app/src/view.rs"

put app/src/view.rs <<'EOF'
pub fn draw() -> El {
    el().radius(6.0).clip_rounded(10.0)
}
EOF
run tokens
fails "tokens: radius and clip_rounded literals fail" "a radius literal"

put app/src/view.rs <<'EOF'
pub fn draw() -> El {
    el().box_shadow(Shadow { y: 1.0, blur: 2.0, ..Shadow::default() })
}
EOF
run tokens
fails "tokens: a shadow built by hand fails" "a shadow built by hand"

put app/src/view.rs <<'EOF'
pub fn draw(tx: &mut Tx) {
    tx.wake_after(Duration::from_millis(150));
}
EOF
run tokens
fails "tokens: a duration literal in a function body fails" "a duration literal in a body"

put app/src/view.rs <<'EOF'
pub fn draw() -> El {
    el().motion(Curve::tween(0.15, Easing::EASE))
}
EOF
run tokens
fails "tokens: a motion curve built by hand fails" "a motion curve built by hand"

put app/src/view.rs <<'EOF'
pub fn draw() -> El {
    el().fill(hex("#ff00aa")).fill(color_u32(0x336699))
}
EOF
run tokens
fails "tokens: a hex colour and a 0xRRGGBB number fail" "hex:app/src/view.rs"

put app/src/view.rs <<'EOF'
pub fn draw(p: &Pal) -> El {
    el().key("seam").w_full().h(0.5).fill(p.border)
}
EOF
run tokens
fails "tokens: a rule drawn as a fill (a full-width box 0.5 pt thin) fails" "a rule drawn as a fill"

put app/src/view.rs <<'EOF'
pub fn draw(p: &Pal) -> El {
    el().key("seam").h_full().fill(p.border).w(1.0)
}
EOF
run tokens
fails "tokens: a full-height 1 pt box that is filled fails whichever order the calls come in" "rule_fill:app/src/view.rs"

put app/src/view.rs <<'EOF'
pub fn draw(p: &Pal) -> El {
    row().w_full().h(24.0).child(el().w(8.0).h(1.0).fill(p.layer2)).child(rundr_ui::tokens::border::rule_h(p.border)).child(el().size(1.0, 1.0))
}
EOF
run tokens
passes "tokens: a dash that is not full-width, the rule helpers and a 1 by 1 marker pass"

put app/src/view.rs <<'EOF'
pub fn draw(p: &Pal) -> El {
    rune::rule(0.5, p.border).w_full()
}
EOF
run tokens
fails "tokens: rune::rule with a width chosen at the call fails" "a rule with a width chosen at the call"

put app/src/view.rs <<'EOF'
pub fn draw(p: &Pal) -> El {
    el().hairline().fill(p.border)
}
EOF
run tokens
fails "tokens: a hairline() box fails" "rule_literal:app/src/view.rs"

put app/src/view.rs <<'EOF'
use rundr_ui::tokens::border::Borders as _;
pub fn draw(p: &Pal) -> El {
    el().rule_bottom(p.text).edge(p.layer2)
}
EOF
run tokens
fails "tokens: a rule drawn in a text colour or an edge in a fill colour fails" "a rule drawn in a text, icon or fill colour"

put app/src/view.rs <<'EOF'
use rundr_ui::tokens::border::{self, Borders as _};
pub fn draw(p: &Pal, k: &Kit) -> El {
    el().rule_bottom(p.border_muted).line_end(p.border).edge(k.c.border_strong).rule_top(p.v2.border_focus).child(border::line_h(p.border_muted))
}
EOF
run tokens
passes "tokens: rules in border, border_muted, border_strong and focus pass"

put app/src/view.rs <<'EOF'
pub fn draw() -> El {
    el().radius(6.0).radius(4.0).radius(8.0)
}
EOF
printf 'radius:app/src/view.rs | 3 | leftover\n' >"$T/scripts/guardrails/tokens-exceptions.txt"
run tokens
passes "tokens: ratcheted at 3, they pass"
put app/src/view.rs <<'EOF'
pub fn draw() -> El {
    el().radius(6.0).radius(4.0)
}
EOF
run tokens
fails "tokens: fewer than the ratchet fails with 'ratchet can be lowered'" "ratchet can be lowered"
run tokens --update
passes "tokens: --update lowers the ratchet"
grep -q 'radius:app/src/view.rs | 2' "$T/scripts/guardrails/tokens-exceptions.txt" && verdict "tokens: the file says 2 now" ok || verdict "tokens: the file says 2 now" fail "$(cat "$T/scripts/guardrails/tokens-exceptions.txt")"
put app/src/view.rs <<'EOF'
pub fn draw() -> El {
    el().radius(6.0).radius(4.0).radius(8.0)
}
EOF
run tokens
fails "tokens: more than the ratchet fails" "WORSE"

clean_tree
put crates/rundr-ui/src/tokens/border.rs <<'EOF'
pub const HAIR: f32 = 0.5;
pub fn edge(e: El, c: Color) -> El { e.border(HAIR, c).radius(6.0).box_shadow(Shadow { y: 1.0, ..Shadow::default() }) }
pub const FADE: Anim = Anim::new(Curve::tween(0.15, Easing::EASE));
EOF
put crates/rundr-ui/src/theme.rs <<'EOF'
const ANSI: [u32; 2] = [0x45484f, 0xff5555];
fn kit(k: &mut Kit, p: &Pal) { k.c.border_weak = p.border_muted; }
EOF
put app/src/look.rs <<'EOF'
const FALLBACK: u32 = 0x1d4ed8;
EOF
put app/src/view.rs <<'EOF'
pub fn draw() {}
#[cfg(test)]
mod tests {
    fn fixture() -> El { el().border(1.0, c).radius(6.0).fill(hex("#abcdef")) }
}
EOF
put app/src/view_tests.rs <<'EOF'
fn fixture() -> El { el().border(1.0, c).radius(6.0) }
EOF
run tokens
passes "tokens: the tokens module, theme.rs, look.rs and test code may hold literals"

put crates/features/open-in/src/lib.rs <<'EOF'
pub fn draw() -> El { el().radius(6.0) }
EOF
run tokens
fails "tokens: a feature crate holding a radius literal fails" "radius:crates/features/open-in/src/lib.rs"

clean_tree
put app/src/view.rs <<'EOF'
use rundr_ui::tokens::ty;
// a comment with TextStyle::new(13.0, 440.0).lh(20.0).tracking(-0.04) and .weight(530.0) in it
pub fn font() -> TextStyle { ty::UI }
impl Mark for TextStyle { fn on(&self) {} }
pub fn draw(p: &Pal) -> El {
    let said = ty::UI_MED.features(ty::TNUM);
    rich("a b", vec![Span::new(0, 1).weight(ty::UI.weight).size(ty::COUNT.size)]);
    text("TextStyle::new(11.0, 530.0) in a string").font(ty::NOTE).color(p.muted)
}
EOF
run tokens
passes "tokens: roles, a TextStyle in a signature or an impl, and a style named in a comment or a string pass"

put app/src/view.rs <<'EOF'
pub fn draw() -> El { text("a").font(rune::TextStyle::new(13.0, 440.0).lh(20.0)) }
EOF
run tokens
fails "tokens: a TextStyle::new at the call site fails" "type:app/src/view.rs"
put app/src/view.rs <<'EOF'
pub fn draw() -> El { text("a").font(TextStyle { weight: 560.0, ..ty::UI }) }
EOF
run tokens
fails "tokens: a TextStyle literal with struct update fails" "a type style set at the call site"
put app/src/view.rs <<'EOF'
pub fn draw() -> El { text("a").font(ty::UI.lh(20.0)) }
EOF
run tokens
fails "tokens: a role with its own line height fails" "type:app/src/view.rs"
put app/src/view.rs <<'EOF'
pub fn draw() -> El { text("a").font(ty::UI.tracking(0.5)) }
EOF
run tokens
fails "tokens: a role with its own tracking fails" "type:app/src/view.rs"
put app/src/view.rs <<'EOF'
pub fn draw() -> El { text("a").font(ty::UI.features("'tnum' 1")) }
EOF
run tokens
fails "tokens: a role with its own features string fails" "type:app/src/view.rs"
put app/src/view.rs <<'EOF'
pub fn draw() -> El { rich("a b", vec![Span::new(0, 1).color(c).weight(600.0).size(12.0)]) }
EOF
run tokens
fails "tokens: a span with its own weight and size fails" "type:app/src/view.rs"
clean_tree
put crates/rundr-ui/src/tokens/ty.rs <<'EOF'
pub const COUNT: TextStyle = TextStyle::new(11.0, 530.0).lh(16.0).tracking(0.05);
EOF
run tokens
passes "tokens: the tokens module may define the roles"

# ---- motion -----------------------------------------------------------------------------------------------------------------------------

clean_tree
put app/src/view.rs <<'EOT'
// a comment with tx.animated(), Curve::tween(0.2, Easing::EASE) and .transition(Transition::opacity()) in it
pub fn draw(k: &Kit) -> El {
    el().transition(Transition::none()).motion(Spring::NONE).hover_motion(INSTANT, INSTANT).opacity_motion(Anim::INSTANT).label("tx.animated()")
}
pub fn go(tx: &mut Tx) {
    tx.instant();
}
EOT
run motion
passes "motion: instant elements, Transition::none, Spring::NONE, INSTANT tracks, a comment and a string pass"

put app/src/view.rs <<'EOT'
pub fn go(tx: &mut Tx) {
    tx.animated();
}
EOT
run motion
fails "motion: a commit made animated by hand fails (it goes through motion::animate with a reason)" "a commit made animated by hand"

put app/src/view.rs <<'EOT'
pub fn draw() -> El {
    el().motion(Spring::new(0.2, 0.0)).opacity_motion(Anim::new(Curve::tween(0.15, Easing::EASE)))
}
EOT
run motion
fails "motion: a curve, a spring or an easing written at a call site fails" "a curve, spring or easing written at a call site"

put app/src/view.rs <<'EOT'
pub fn draw(k: &Kit) -> El {
    el().transition(Transition::opacity())
}
EOT
run motion
fails "motion: an element with a transition that is not listed fails" "transition:app/src/view.rs"

put app/src/view.rs <<'EOT'
pub fn draw(k: &Kit) -> El {
    el().motion(k.motion.disclosure)
}
EOT
run motion
fails "motion: an element that moves on a spring that is not listed fails" "motion:app/src/view.rs"

put app/src/view.rs <<'EOT'
pub fn draw(k: &Kit) -> El {
    el().hover_motion(motion::HOVER_FADE, motion::HOVER_FADE).matched("a")
}
EOT
run motion
fails "motion: a hover curve that is not INSTANT and a matched flight are counted" "track:app/src/view.rs"

put app/src/view.rs <<'EOT'
pub fn go(tx: &mut Tx) {
    motion::animate(tx, Reason::Toast);
}
EOT
run motion
fails "motion: a commit that asks for motion must be listed" "animate:app/src/view.rs"

printf 'animate:app/src/view.rs | 1 | a toast arrives\n' >"$T/scripts/guardrails/motion-exceptions.txt"
run motion
passes "motion: listed with its reason, it passes"

printf 'animate:app/src/view.rs | 1\n' >"$T/scripts/guardrails/motion-exceptions.txt"
run motion
fails "motion: a listed line with no reason fails" "no reason"

printf 'animate:app/src/view.rs | 3 | a toast arrives\n' >"$T/scripts/guardrails/motion-exceptions.txt"
run motion
fails "motion: fewer than the ratchet fails with 'ratchet can be lowered'" "ratchet can be lowered"

put app/src/view.rs <<'EOT'
pub fn go(tx: &mut Tx) {
    motion::animate(tx, Reason::Toast);
    motion::animate(tx, Reason::Drag);
}
EOT
printf 'animate:app/src/view.rs | 1 | a toast arrives\n' >"$T/scripts/guardrails/motion-exceptions.txt"
run motion
fails "motion: more than the ratchet fails" "WORSE"

clean_tree
put crates/rundr-ui/src/tokens/motion.rs <<'EOT'
pub const FADE: Anim = Anim::new(Curve::tween(0.15, Easing::EASE));
EOT
put crates/rundr-ui/src/motion.rs <<'EOT'
pub fn animate(tx: &mut Tx, _why: Reason) { tx.animated(); }
pub fn animated(e: El, _why: Reason) -> El { e.animated_changes().transition(Transition::opacity()) }
EOT
put app/src/view.rs <<'EOT'
pub fn draw() {}
#[cfg(test)]
mod tests {
    fn fixture(tx: &mut Tx) { tx.animated(); el().transition(Transition::opacity()); }
}
EOT
put app/src/view_tests.rs <<'EOT'
fn fixture(tx: &mut Tx) { tx.animated(); Curve::tween(1.0, Easing::EASE); }
EOT
run motion
passes "motion: the tokens module, the motion module and test code may hold curves, transitions and the raw switch"

put crates/features/open-in/src/lib.rs <<'EOT'
pub fn go(tx: &mut Tx) { tx.animated(); }
EOT
run motion
fails "motion: a feature crate that animates a commit by hand fails" "crates/features/open-in/src/lib.rs"

# ---- no-direct-spawn --------------------------------------------------------------------------------------------------------------------

clean_tree
put app/src/seam.rs <<'EOF'
pub fn run() {
    let _ = "Command::new(\"ls\") in a string";
    // Command::new("ls") in a comment
    git::run("/x", &["status"]);
}
#[cfg(test)]
mod tests {
    #[test]
    fn t() {
        std::process::Command::new("sh").output().unwrap();
    }
}
EOF
run no-direct-spawn
passes "no-direct-spawn: strings, comments, test code and seam calls are not launches"

put app/src/launch.rs <<'EOF'
pub fn go() {
    let _ = std::process::Command::new("xdg-open").arg("x").spawn();
}
EOF
run no-direct-spawn
fails "no-direct-spawn: a new Command::new in app/src fails" "NEW .*app/src/launch.rs"

printf 'app/src/launch.rs | 1 | the launcher\n' >"$T/scripts/guardrails/spawn-seams.txt"
run no-direct-spawn
fails "no-direct-spawn: a listed file must name its seam" "must say"

printf 'app/src/launch.rs | 1 | seam: open_in::launch\n' >"$T/scripts/guardrails/spawn-seams.txt"
run no-direct-spawn
passes "no-direct-spawn: a listed seam file passes"

put app/src/launch.rs <<'EOF'
pub fn go() {
    let _ = std::process::Command::new("xdg-open").arg("x").spawn();
    let _ = rundr_core::spawn::command("git");
}
EOF
run no-direct-spawn
fails "no-direct-spawn: a second site in a seam file is WORSE" "WORSE"

# ---- no-blocking-ui ---------------------------------------------------------------------------------------------------------------------

clean_tree
put app/src/ui.rs <<'EOF'
pub fn press(s: &mut State) {
    // std::fs::read_to_string("a") in a comment, and "std::fs::read_to_string" in a string
    let _ = "client.pause(id) and UnixStream";
    s.host.spawn("rundr-read", move |host| {
        let _ = std::fs::read_to_string("a");
        let _ = std::os::unix::net::UnixStream::connect("b");
        client.pause("id", now);
    });
    for e in entries {
        if e.is_dir() {}
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn t() {
        std::fs::write("a", "b").unwrap();
    }
}
EOF
put app/src/scenes/demo.rs <<'EOF'
pub fn scene() {
    let _ = std::fs::read_to_string("a");
}
EOF
put crates/features/files/src/scenes.rs <<'EOF'
pub fn scene() {
    let _ = std::fs::read_to_string("a");
}
EOF
run no-blocking-ui
passes "no-blocking-ui: a worker's closure, a string, a comment, test code, a scene and an entry's own is_dir are not the window's thread"

put app/src/ui.rs <<'EOF'
pub fn press(s: &mut State) {
    let text = std::fs::read_to_string("a");
}
EOF
run no-blocking-ui
fails "no-blocking-ui: a disk read on the window's thread fails" "NEW .*app/src/ui.rs"

put crates/features/automations-ui/src/act.rs <<'EOF'
pub fn pause(s: &mut dyn Host) {
    let r = s.engine_mut().map(|e| e.client.pause("id", None, 0));
}
EOF
run no-blocking-ui
fails "no-blocking-ui: the engine's blocking client called from a feature fails" "NEW .*crates/features/automations-ui/src/act.rs"
rm "$T/crates/features/automations-ui/src/act.rs"

put crates/features/automations-ui/src/act.rs <<'EOF'
pub fn watch() {
    let s = std::os::unix::net::UnixStream::connect("engine.sock");
    let core = self.core.run(argv, cwd, labels, None);
}
EOF
run no-blocking-ui
fails "no-blocking-ui: a socket and a call to herdr-core count" "act.rs: 2 blocking sites"
rm "$T/crates/features/automations-ui/src/act.rs"

put app/src/starts.rs <<'EOF'
pub fn press(s: &mut State) {
    let a = s.core.run(argv, cwd, labels, None);
    let b = core.read("t1", 5);
    let c = core.wait("t1", &options);
    let d = core.templates();
    let e = core.attach("t1", 80, 24, facts);
    let f = core.get("t1");
    let g = mirror_sync::round_timeout(&core, work, limit);
    s.host.spawn("rundr-ok", move |host| {
        let _ = core.run(argv, cwd, labels, None);
    });
    bye.add("layout", move || {
        let _ = mirror_sync::round_timeout(&core, work, limit);
    });
}
EOF
run no-blocking-ui
fails "no-blocking-ui: every blocking function of the core's client and the layout round count on the window's thread; a worker's and the goodbye's do not" "starts.rs: 7 blocking sites"
rm "$T/app/src/starts.rs"

printf 'app/src/ui.rs | 1 | the person'"'"'s file\n' >"$T/scripts/guardrails/no-blocking-ui-seams.txt"
run no-blocking-ui
fails "no-blocking-ui: a listed file must name its seam and why it is bounded" "must say"

printf 'app/src/ui.rs | 1 | seam: one small file of rundr'"'"'s own, read at the start\n' >"$T/scripts/guardrails/no-blocking-ui-seams.txt"
run no-blocking-ui
passes "no-blocking-ui: a listed seam file passes"

put app/src/ui.rs <<'EOF'
pub fn press(s: &mut State) {
    let text = std::fs::read_to_string("a");
    let more = std::fs::read("b");
}
EOF
run no-blocking-ui
fails "no-blocking-ui: a second site in a seam file is WORSE" "WORSE"

put app/src/ui.rs <<'EOF'
pub fn press(s: &mut State) {}
EOF
run no-blocking-ui
fails "no-blocking-ui: a seam whose sites are gone fails with 'ratchet can be lowered'" "ratchet can be lowered"
run no-blocking-ui --update
run no-blocking-ui
passes "no-blocking-ui: --update lowers the list"

# The scanner under all of them: what is code, what is a string or a comment, what is test-only.
clean_tree
put app/src/scan.rs <<'EOF'
pub fn lifetimes<'a>(x: &'a str) -> &'a str {
    let quote = '"';
    let escaped = '\'';
    let raw = r#"Command::new("not a launch") "#;
    let bytes = b"Command::new(\"nor this\")";
    /* Command::new("nor a block comment") /* nested */ still a comment Command::new("x") */
    x
}
#[cfg(not(windows))]
fn run(program: &str) {
    let _ = std::process::Command::new(program);
}
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests {
    fn t() {
        std::process::Command::new("sh");
    }
}
#[cfg(any(test, feature = "x"))]
fn both() {
    std::process::Command::new("sh");
}
#[cfg(not(test))]
fn live() {
    std::process::Command::new("sh");
}
EOF
run no-direct-spawn -v
fails "scanner: finds exactly the three real launches (cfg(not(windows)), cfg(any(test, ..)), cfg(not(test))) after quotes, raw strings, lifetimes and nested comments" "app/src/scan.rs: 3 process launches"
printf '%s' "$out" | grep -q "scan.rs:11" && printf '%s' "$out" | grep -q "scan.rs:21" && printf '%s' "$out" | grep -q "scan.rs:25" && ok=ok || ok=fail
verdict "scanner: and they are on lines 11, 21 and 25" "$ok" "wrong lines"

# ---- forbidden --------------------------------------------------------------------------------------------------------------------------

clean_tree
put app/src/lib.rs <<'EOF'
//! todo! and dbg! in docs are fine; so is "todo!" in a string and println!("x") in a doc.
pub fn f() -> &'static str {
    "todo!() unimplemented!() #[ignore]"
}
#[test]
#[ignore = "needs a network"]
fn slow() {}
EOF
run forbidden
passes "forbidden: macros in comments and strings and #[ignore = \"why\"] pass"

put app/src/lib.rs <<'EOF'
pub fn f() {
    todo!()
}
EOF
run forbidden
fails "forbidden: todo! fails" "todo:app/src/lib.rs"

put app/src/lib.rs <<'EOF'
pub fn f(x: u32) -> u32 {
    dbg!(x)
}
pub fn g() {
    unimplemented!()
}
EOF
run forbidden
fails "forbidden: dbg! fails" "dbg:app/src/lib.rs"
fails "forbidden: unimplemented! fails" "unimplemented:app/src/lib.rs"

put app/src/lib.rs <<'EOF'
#[test]
#[ignore]
fn slow() {}
EOF
run forbidden
fails "forbidden: a bare #[ignore] fails" "ignore:app/src/lib.rs"

put app/src/lib.rs <<'EOF'
#[test]
#[ignore = ""]
fn slow() {}
EOF
run forbidden
fails "forbidden: #[ignore = \"\"] (no reason) fails" "ignore:app/src/lib.rs"

put app/src/lib.rs <<'EOF'
//! ```ignore
//! let x = 1;
//! ```
pub fn f() {}
EOF
run forbidden
fails "forbidden: a doc test fenced ignore fails" "ignore:app/src/lib.rs"

put app/src/lib.rs <<'EOF'
pub fn f() {
    println!("hello");
}
EOF
run forbidden
fails "forbidden: println! in library code fails" "println:app/src/lib.rs"

clean_tree
put app/src/lib.rs <<'EOF'
pub fn f() {
    eprintln!("a diagnostic");
}
#[cfg(test)]
mod tests {
    fn t() { println!("in a test"); }
}
EOF
put app/src/bin/tool.rs <<'EOF'
fn main() { println!("cli"); }
EOF
put app/tests/it.rs <<'EOF'
#[test]
fn t() { println!("in a test"); }
EOF
run forbidden
passes "forbidden: eprintln!, println! in tests, main.rs and src/bin/ pass"

clean_tree
put app/src/scenes.rs <<'EOF'
fn change_review(s: &mut Rundr) {
    let v = ChangeView::ready(1, loaded(), None);
    s.changes.insert("sp1".into(), v);
}
EOF
run forbidden
fails "forbidden: a scene that builds a Changes view itself, not by the window's own constructor, fails" "scene-view:app/src/scenes.rs"

clean_tree
put app/src/scenes/since.rs <<'EOF'
fn since_of(s: &mut Rundr) {
    let v = s.change_view(1, loaded());
    let loading = s.change_fresh_view(2);
}
EOF
put app/src/change/tests.rs <<'EOF'
fn t() { let v = ChangeView::new(1); }
EOF
run forbidden
passes "forbidden: a scene that uses the window's constructor, and a test that builds a view itself, pass"

clean_tree
put docs/notes.md <<'EOF'
Work happens in /home/alice/work and C:\Users\bob\src.
EOF
run forbidden
fails "forbidden: a personal /home path fails" "personal-path:docs/notes.md"
printf '%s' "$out" | grep -q "alice" && printf '%s' "$out" | grep -q "bob" && ok=ok || ok=fail
verdict "forbidden: it names the paths (a Unix and a Windows one)" "$ok" "alice/bob missing"

put docs/notes.md <<'EOF'
Work happens in /home/dev/work, /Users/dev/work and ~/.herdr/worktrees.
EOF
run forbidden
passes "forbidden: a placeholder name and ~/.herdr pass"

put docs/notes.md <<'EOF'
The convention is /home/wes/.herdr/worktrees/<repo>/<branch>.
EOF
run forbidden
fails "forbidden: /home/<name>/.herdr fails where no file is listed for it" "personal .herdr path"
printf 'herdr: docs/notes.md | documents the worktree convention\n' >>"$T/scripts/guardrails/forbidden-allow.txt"
run forbidden
passes "forbidden: and passes in a file forbidden-allow.txt lists"

put docs/notes.md <<'EOF'
Reach it at build-box.tail1234.ts.net or docs.example.ts.net.
EOF
run forbidden
fails "forbidden: a .ts.net hostname fails" "tailnet:docs/notes.md"
put docs/notes.md <<'EOF'
Only docs.example.ts.net here.
EOF
run forbidden
passes "forbidden: *.example.ts.net passes"

clean_tree
put vendor/opencode/x.rs <<'EOF'
fn f() { todo!(); dbg!(1); println!("x"); let _ = "/home/alice"; }
EOF
run forbidden
passes "forbidden: vendor/ is not looked at"

# ---- no-desk ----------------------------------------------------------------------------------------------------------------------------

clean_tree
run no-desk
passes "no-desk: the clean tree passes"

put app/tests/reads.rs <<'EOF'
const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../.desk/proof/m1/walkthrough.json");
EOF
run no-desk
fails "no-desk: a test that reads .desk fails as new" "NEW .*app/tests/reads.rs"
put app/tests/reads.rs <<'EOF'
// A comment is a reference too: `.desk/proof/m1/` says where the input came from, and that place is not in git.
EOF
run no-desk
fails "no-desk: so does a comment" "NEW .*app/tests/reads.rs"
rm "$T/app/tests/reads.rs"

put docs/proof.md <<'EOF'
The round was proven in `.desk/proof/m1/`; `anomaly.hex.desktop` is a desktop file, not a folder.
EOF
run no-desk
fails "no-desk: a document that names .desk fails until it is listed" "NEW .*docs/proof.md: 1 mentions"
printf 'docs/proof.md | 1 | says where a round was proven\n' >"$T/scripts/guardrails/no-desk-allow.txt"
run no-desk
passes "no-desk: listed, it passes (and a .desktop file is not .desk)"
put docs/proof.md <<'EOF'
The round was proven in `.desk/proof/m1/` and `.desk/proof/m2/`.
EOF
run no-desk
fails "no-desk: a listed document that names it more often fails as WORSE" "WORSE .*docs/proof.md"
put docs/proof.md <<'EOF'
Nothing here any more.
EOF
run no-desk
fails "no-desk: a listed document that no longer names it fails with 'ratchet can be lowered'" "ratchet can be lowered: docs/proof.md"

clean_tree
put scripts/guardrails/README.md <<'EOF'
The guardrails' own words may name .desk/.
EOF
run no-desk
passes "no-desk: scripts/guardrails/ itself is not looked at"

# ---- machines ---------------------------------------------------------------------------------------------------------------------------

clean_tree
run machines
passes "machines: the clean tree (no machine, no flag) passes"

put app/src/door.rs <<'EOF'
#[derive(Clone, Copy)]
pub enum State { Shut, Open }
pub enum Event { Push }
pub fn step(state: &mut State, event: Event) -> Vec<()> { let _ = (state, event); Vec::new() }
EOF
run machines
fails "machines: a module with an Event and a step that is not listed fails" "app/src/door.rs: looks like a state machine"

printf 'app/src/door.rs | app/src/door_tests.rs | a door\n' >"$T/scripts/guardrails/machines.txt"
run machines
fails "machines: a listed machine whose table test is not there fails" "its transition-table test app/src/door_tests.rs is not there"
put app/src/door_tests.rs <<'EOF'
#[test]
fn it_opens() {}
EOF
run machines
fails "machines: a table test file with no every_state_meets_every_event fails" "must hold .fn every_state_meets_every_event"
put app/src/door_tests.rs <<'EOF'
#[test]
fn every_state_meets_every_event() {
    machine_table::check(spec());
}
EOF
run machines
passes "machines: a listed machine with its table passes"

put app/src/door.rs <<'EOF'
pub enum Mode { Shut, Open }
pub fn step(mode: &mut Mode) {}
EOF
run machines
fails "machines: a listed module with no State, Event or step fails" "exports its state"

clean_tree
put app/src/loader.rs <<'EOF'
pub struct Loader {
    pub loading: bool,
    pub(super) pending: bool,
    ready: bool,
}
#[cfg(test)]
mod tests {
    struct T { running: bool, }
}
EOF
run machines
fails "machines: a bool in a phase's name is a new flag (test code and other names are not)" "NEW .*app/src/loader.rs: 2 phase flags"
printf 'app/src/loader.rs | 2 | the loader\n' >"$T/scripts/guardrails/machines-flags.txt"
run machines
passes "machines: listed, the flags pass"
put app/src/loader.rs <<'EOF'
pub struct Loader {
    pub loading: bool,
    pub(super) pending: bool,
    pub running: bool,
}
EOF
run machines
fails "machines: a third flag in a listed file is WORSE" "WORSE .*app/src/loader.rs"
put app/src/loader.rs <<'EOF'
pub struct Loader {
    pub loading: bool,
}
EOF
run machines
fails "machines: a flag converted away fails with 'ratchet can be lowered'" "ratchet can be lowered: app/src/loader.rs"
run machines --update
run machines
passes "machines: --update lowers the ratchet"

clean_tree
put crates/features/loader/src/lib.rs <<'EOF'
pub struct Loader {
    pub loading: bool,
}
EOF
run machines
fails "machines: a phase flag in a feature crate is counted like one in app/src" "NEW .*crates/features/loader/src/lib.rs"

clean_tree
put crates/rundr-core/src/held.rs <<'EOF'
pub struct Held {
    started: bool,
    pub armed: bool,
}
EOF
run machines
fails "machines: a phase flag in rundr-core is counted like one in app/src" "NEW .*crates/rundr-core/src/held.rs: 2 phase flags"

# ---- arch -------------------------------------------------------------------------------------------------------------------------------

# arch_meta name=dep,dep[:kind] ... : writes arch-meta.json, a `cargo metadata --no-deps` of the five crates of the arch tree with these normal dependencies
arch_meta() {
  node -e '
    const dirs = { "rundr-core": "crates/rundr-core", "rundr-ui": "crates/rundr-ui", "rundr-feature-a": "crates/features/a", "rundr-feature-b": "crates/features/b", rundr: "app" };
    const deps = Object.fromEntries(process.argv.slice(1).map((a) => { const [k, v] = a.split("="); return [k, v ? v.split(",") : []]; }));
    const packages = Object.keys(dirs).map((name) => ({ name, manifest_path: `${dirs[name]}/Cargo.toml`, dependencies: (deps[name] ?? []).map((d) => { const [n, kind] = d.split(":"); return { name: n, kind: kind ?? null }; }) }));
    console.log(JSON.stringify({ packages }));
  ' "$@" | put arch-meta.json
}

# A tree the arch check is happy with: a domain crate, the ui foundation, two features, the app (not a git repository: the app ratchets are not checked in it).
arch_tree() {
  clean_tree
  arch_meta rundr-ui=rundr-core rundr-feature-a=rundr-ui,rundr-core rundr-feature-b=rundr-ui rundr=rundr-feature-a,rundr-feature-b,rundr-ui,rundr-core
  put scripts/guardrails/arch-layers.txt <<'EOF'
rundr-core | domain | the core
rundr-ui | ui | the foundation
rundr-feature-a | feature | a feature
rundr-feature-b | feature | another feature
rundr | app | the window
EOF
  put scripts/lint.sh <<'EOF'
#!/usr/bin/env bash
exec cargo clippy --workspace --exclude opencode-ui --no-deps --all-targets "$@" -- -D warnings
EOF
  put scripts/guardrails/arch-dev-only.txt <<'EOF'
feature | rundr-ui:dev | the overlay
EOF
  for c in rundr-ui features/a features/b; do put "crates/$c/src/lib.rs" <<'EOF'
#![forbid(unsafe_code)]
pub fn f() {}
EOF
  done
  put app/src/state.rs <<'EOF'
pub struct Rundr {
    pub host: Host,
    pub settings: Settings,
    pub terms: HashMap<String, (u32, u32)>,
    pub callback: Box<dyn Fn(u32) -> u32>,
}
EOF
}

arch_tree
run arch
passes "arch: the clean tree passes"

arch_meta rundr-ui=rundr-core rundr-feature-a=rundr-ui,rundr-core,rundr-feature-b rundr-feature-b=rundr-ui rundr=rundr-feature-a,rundr-feature-b,rundr-ui,rundr-core
run arch
fails "arch: a feature depending on a feature fails" "feature rundr-feature-a depends on feature rundr-feature-b"

arch_meta rundr-ui=rundr-core rundr-feature-a=rundr-ui,rundr-core rundr-feature-b=rundr-ui,rundr:dev rundr=rundr-feature-a,rundr-feature-b,rundr-ui,rundr-core
run arch
fails "arch: a feature depending on the app, even as a dev-dependency, fails" "rundr-feature-b depends on the app crate"

arch_meta rundr-ui=rundr-core rundr-feature-a=rundr-ui,rundr-core rundr-feature-b=rundr-ui rundr=rundr-feature-a,rundr-feature-b,rundr-ui,rundr-core rundr-core=rundr-ui
run arch
fails "arch: a domain crate depending on the ui layer fails (downward only)" "rundr-core (domain) depends on rundr-ui (ui)"

arch_meta rundr-ui=rundr-core rundr-feature-a=rundr-ui,rundr-core rundr-feature-b=rundr-ui rundr=rundr-feature-a,rundr-feature-b,rundr-ui,rundr-core
run arch
passes "arch: the original graph passes again"

# What exists for tests and measurement is not in a release build: a crate, a feature or a module listed in arch-dev-only.txt is reached only behind a feature gate.
# arch_edit <js statement over m, by(name), edge(from, to)> changes the metadata of the clean tree (`optional`, `features` of an edge, the `[features]` of a crate).
arch_edit() {
  arch_meta rundr-ui=rundr-core rundr-feature-a=rundr-ui,rundr-core rundr-feature-b=rundr-ui rundr=rundr-feature-a,rundr-feature-b,rundr-ui,rundr-core
  node -e '
    const m = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"));
    const by = (n) => m.packages.find((p) => p.name === n);
    const edge = (from, to) => by(from).dependencies.find((d) => d.name === to);
    eval(process.argv[2]);
    process.stdout.write(JSON.stringify(m));
  ' "$T/arch-meta.json" "$1" | put arch-meta.next && mv "$T/arch-meta.next" "$T/arch-meta.json"
}
# Two domain crates know each other only where arch-layers.txt says so.
arch_domain() {
  arch_tree
  printf 'rundr-git | domain | git\n%s' "$1" >>"$T/scripts/guardrails/arch-layers.txt"
  GUARD_EDIT="$2" node -e '
    const fs = require("fs"); const f = process.argv[1]; const m = JSON.parse(fs.readFileSync(f, "utf8"));
    m.packages.push({ name: "rundr-git", manifest_path: "crates/rundr-git/Cargo.toml", dependencies: process.env.GUARD_EDIT ? [{ name: process.env.GUARD_EDIT, kind: null }] : [] });
    fs.writeFileSync(f, JSON.stringify(m));
  ' "$T/arch-meta.json"
}
arch_domain '' rundr-core
run arch
fails "arch: a domain crate depending on another domain crate fails unless it is listed" "rundr-git (domain) depends on rundr-core (domain)"
arch_domain $'rundr-git -> rundr-core | edge | why\n' rundr-core
run arch
passes "arch: a listed edge between two domain crates passes"
arch_domain $'rundr-git -> rundr-core | edge | why\n' ''
run arch
fails "arch: a listed edge that is no dependency fails" "lists rundr-git -> rundr-core, which is not a dependency"

# A base crate (rundr-when) is pure: it depends on no workspace crate; the layers above the kernel reach a time through the kernel, never through the crate.
arch_base() { # arch_base <edit over m, by(name), edge(from, to)>
  arch_tree
  printf 'rundr-when | base | the time words\n' >>"$T/scripts/guardrails/arch-layers.txt"
  arch_edit 'm.packages.push({ name: "rundr-when", manifest_path: "crates/rundr-when/Cargo.toml", dependencies: [] }); '"$1"
}
arch_base ''
run arch
passes "arch: a base crate with no workspace dependency passes"
arch_base 'by("rundr-when").dependencies.push({ name: "rundr-core", kind: null })'
run arch
fails "arch: a base crate with a workspace dependency fails" "rundr-when (base) depends on rundr-core (domain): a base crate is pure"
arch_base 'by("rundr-feature-a").dependencies.push({ name: "rundr-when", kind: null })'
run arch
fails "arch: a feature naming rundr-when directly fails" "rundr-feature-a (feature) depends on rundr-when directly"
arch_base 'by("rundr").dependencies.push({ name: "rundr-when", kind: null })'
run arch
fails "arch: the app naming rundr-when directly fails" "rundr (app) depends on rundr-when directly"
arch_base 'by("rundr-ui").dependencies.push({ name: "rundr-when", kind: null })'
run arch
fails "arch: the ui layer naming rundr-when directly fails" "rundr-ui (ui) depends on rundr-when directly"

arch_tree
printf 'crate | rundr-feature-b | a measurement crate\nfeature | rundr-core:fake | a fake core\nfeature | rundr:dev | the developer build\n' >"$T/scripts/guardrails/arch-dev-only.txt"
run arch --update --allow-raise
run arch
fails "arch: a normal dependency on a dev-only crate with no feature gate fails" "rundr depends on rundr-feature-b, which exists for tests and measurement, without a feature gate"
arch_edit 'edge("rundr", "rundr-feature-b").optional = true; by("rundr").features = { dev: ["dep:rundr-feature-b"] }'
run arch
passes "arch: the same dependency, optional and turned on by a dev-only feature, passes"
arch_edit 'edge("rundr", "rundr-feature-b").optional = true; by("rundr").features = { default: ["dev"], dev: ["dep:rundr-feature-b"] }'
run arch
fails "arch: a default feature that turns on a dev-only one fails" "rundr: the default feature enables dev"
arch_edit 'edge("rundr", "rundr-feature-b").optional = true; by("rundr").features = { dev: ["dep:rundr-feature-b"], render: ["dev"] }'
run arch
fails "arch: a feature that is not dev-only turning on a dev-only one fails" "rundr: feature .render. enables dev"
arch_edit 'edge("rundr", "rundr-feature-b").optional = true; by("rundr").features = { dev: ["dep:rundr-feature-b"] }; edge("rundr", "rundr-core").features = ["fake"]'
run arch
fails "arch: a normal dependency that turns on another crate's dev-only feature fails" "rundr turns on rundr-core's dev-only feature .fake. outright"
arch_edit 'edge("rundr", "rundr-feature-b").optional = true; by("rundr").features = { dev: ["dep:rundr-feature-b", "rundr-core/fake"] }'
run arch
passes "arch: a dev-only feature of the dependent turns it on behind the gate"
arch_edit 'edge("rundr", "rundr-feature-b").optional = true; by("rundr").features = { dev: ["dep:rundr-feature-b"] }; by("rundr-ui").features = { loud: ["rundr-core/fake"] }'
run arch
fails "arch: a feature of another crate reaching a dev-only feature fails unless it is listed" "rundr-ui: feature .loud. enables rundr-core/fake"
arch_edit 'edge("rundr", "rundr-feature-b").optional = true; by("rundr").features = { dev: ["dep:rundr-feature-b"] }'
printf 'crate | rundr-feature-b | a measurement crate\nfeature | rundr:dev | the developer build\nmodule | crates/rundr-ui/src/lib.rs | overlay | dev\n' >"$T/scripts/guardrails/arch-dev-only.txt"
put crates/rundr-ui/src/lib.rs <<'EOF'
#![forbid(unsafe_code)]
pub mod overlay;
EOF
run arch
fails "arch: a dev-only module declared with no cfg fails" "crates/rundr-ui/src/lib.rs: .mod overlay. exists for tests and measurement"
put crates/rundr-ui/src/lib.rs <<'EOF'
#![forbid(unsafe_code)]
#[cfg(any(test, feature = "dev"))]
pub mod overlay;
EOF
run arch
passes "arch: the same module behind its feature passes"
put crates/rundr-ui/src/lib.rs <<'EOF'
#![forbid(unsafe_code)]
#[cfg(feature = "other")]
pub mod overlay;
EOF
run arch
fails "arch: a dev-only module behind another feature fails" "must be declared behind"

arch_tree

put scripts/lint.sh <<'EOF'
#!/usr/bin/env bash
exec cargo clippy -p rundr -p rundr-core -p rundr-ui -p rundr-feature-a --no-deps --all-targets "$@" -- -D warnings
EOF
run arch
fails "arch: a crate that scripts/lint.sh does not cover fails the check (lint covers the whole workspace)" "crate rundr-feature-b is not covered by scripts/lint.sh"

put scripts/lint.sh <<'EOF'
#!/usr/bin/env bash
exec cargo clippy --workspace --exclude rundr-feature-b --no-deps --all-targets "$@" -- -D warnings
EOF
run arch
fails "arch: leaving a crate of ours out of the lint with --exclude fails (only vendored OpenCode crates may be)" "crate rundr-feature-b is excluded from scripts/lint.sh"

put scripts/lint.sh <<'EOF'
#!/usr/bin/env bash
exec cargo clippy --workspace --no-deps "$@"
EOF
run arch
fails "arch: a lint that skips the tests and does not make warnings errors fails" "does not lint every target"

put scripts/lint.sh <<'EOF'
#!/usr/bin/env bash
exec cargo clippy --workspace --exclude opencode-ui --no-deps --all-targets "$@" -- -D warnings
EOF
run arch
passes "arch: the whole workspace, vendored crates excluded, passes again"

put crates/features/b/src/lib.rs <<'EOF'
pub fn f() {}
EOF
run arch
fails "arch: a feature without forbid(unsafe_code) fails" "crates/features/b/src/lib.rs: no .#!\[forbid(unsafe_code)\]"
fails "arch: an unlisted exception fails as NEW" "NEW .*unsafe:rundr-feature-b"
printf 'unsafe:rundr-feature-b | 1 | needs a call into the OS\n' >>"$T/scripts/guardrails/arch-exceptions.txt"
run arch
passes "arch: the same crate passes when its exception is listed with a reason"
grep -v '^unsafe:' "$T/scripts/guardrails/arch-exceptions.txt" >"$T/exc.txt"
printf 'unsafe:rundr-feature-b | 1 |\n' >>"$T/exc.txt"
mv "$T/exc.txt" "$T/scripts/guardrails/arch-exceptions.txt"
run arch
fails "arch: an exception with no reason fails" "must say why unsafe code is allowed"
put crates/features/b/src/lib.rs <<'EOF'
#![forbid(unsafe_code)]
EOF
run arch
fails "arch: a listed exception that now forbids unsafe code fails with 'ratchet can be lowered'" "ratchet can be lowered: unsafe:rundr-feature-b"

# The app's three ratchets (lines, root files, fields of `struct Rundr`) are held to their value at the base of the branch, `git merge-base HEAD <main>`, <main> the first that exists of
# $RUNDR_RATCHET_BASE, origin/main, main: nothing is kept in a file. The fixtures are small git repositories (a temp folder; git told who it is with -c, no configuration read or written).
g() { GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 git -C "$T" -c user.name=selftest -c user.email=selftest@example.invalid -c commit.gpgsign=false -c init.defaultBranch=main "$@"; }
# arch_repo : the arch tree as the one commit of `main`; arch_branch : a `feature` branch off it with one empty commit (so HEAD is not the base)
arch_repo() { arch_tree; g init -q; g add -A; g commit -q -m base; }
arch_branch() { g checkout -q -b feature; g commit -q --allow-empty -m wip; }
# summary <pattern> <label> : the last run's output has the pattern
says() { printf '%s' "$out" | grep -q -- "$1" && verdict "$2" ok || verdict "$2" fail "the output does not say \`$1\`"; }

arch_tree
run arch
passes "arch: not a git checkout, the app ratchets pass and say they were not checked"
says "NOT checked against a base: this is not a git checkout" "arch: ... naming why (not a git checkout)"
says "rundr-fields 4\b" "arch: a struct's fields are counted at its own level (a boxed closure type is one)"

arch_repo
run arch
passes "arch: HEAD is the base and the tree is clean: it passes"
L="$(cat "$T"/app/src/*.rs | wc -l | tr -d ' ')"; F="$(ls "$T"/app/src/*.rs | wc -l | tr -d ' ')"
says "app-lines $L (base [0-9a-f]*: $L), app-root-files $F (base [0-9a-f]*: $F), rundr-fields 4 (base [0-9a-f]*: 4)" "arch: ... and prints the three values against the base"
lines 3 >>"$T/app/src/ok.rs"
run arch
fails "arch: HEAD is the base and the tree grew, uncommitted: it fails with the count" "app-lines grew by 3 since the base [0-9a-f]* ($L -> $((L + 3)))"
arch_repo
arch_branch
run arch
passes "arch: a fresh branch with nothing committed passes"
says "app-lines $L (base [0-9a-f]*: $L), app-root-files $F (base [0-9a-f]*: $F), rundr-fields 4 (base [0-9a-f]*: 4)" "arch: equal to the base: ok, the line shows each value and the base's hash"

lines 5 >>"$T/app/src/ok.rs"
run arch
fails "arch: lines grown in the working tree, uncommitted, fail with the count" "app-lines grew by 5 since the base [0-9a-f]* ($L -> $((L + 5))): move 5 lines that do not need the window out of app/src"
g add -A; g commit -q -m grow
run arch
fails "arch: the same lines committed on the branch fail the same" "app-lines grew by 5 since the base"
printf 'pub fn add() {}\n' >"$T/app/src/ok.rs"
run arch
passes "arch: fewer lines than at the base pass (a shrink needs no action)"
says "app-lines $((L - 3)) (base [0-9a-f]*: $L)" "arch: ... and show the lower value against the base"

# The app's test files are not counted, by name and by how they are declared: a module with a test's name that the app ships is code.
arch_tree
put app/src/part/mod.rs <<'EOT'
#[cfg(test)]
mod tests;
#[cfg(test)]
mod window_tests;
mod sly_tests;
EOT
g init -q; g add -A; g commit -q -m base; arch_branch
lines 40 | put app/src/part/tests.rs
lines 40 | put app/src/part/window_tests.rs
run arch
passes "arch: lines in the app's test files are not counted: tests of the window may be written"
says "app-lines $((L + 5)) (base [0-9a-f]*: $((L + 5)))" "arch: ... and the count is the code's, as at the base"
lines 2 | put app/src/part/code.rs
run arch
fails "arch: ... while code beside them still counts" "app-lines grew by 2 since the base"
rm "$T/app/src/part/code.rs"
lines 7 | put app/src/part/sly_tests.rs
run arch
fails "arch: a file with a test's name that is not declared under cfg(test) is code, and is named" "app/src/part/sly_tests.rs is named as a test and is compiled into the app"

arch_repo; arch_branch
put app/src/extra.rs <<'EOT'
pub fn more() {}
EOT
run arch
fails "arch: one more .rs file at the root of app/src fails with the count" "app-root-files grew by 1 since the base [0-9a-f]* ($F -> $((F + 1)))"
mkdir "$T/app/src/sub"; mv "$T/app/src/extra.rs" "$T/app/src/sub/extra.rs"; : >"$T/app/src/sub/extra.rs"
run arch
passes "arch: the same file in a folder of app/src is not at the root"
rm "$T/app/src/commands.rs"
run arch
passes "arch: fewer files at the root pass"

arch_repo; arch_branch
put app/src/state.rs <<'EOT'
pub struct Rundr {
    pub host: Host,
    pub settings: Settings,
    pub terms: HashMap<String, (u32, u32)>,
    pub callback: Box<dyn Fn(u32) -> u32>,
    pub one_more: bool,
}
EOT
run arch
fails "arch: a new field of the state root fails with the count" "rundr-fields grew by 1 since the base [0-9a-f]* (4 -> 5): move 1 field out of struct Rundr"
run arch --update
grep -q 'app-lines\|app-root-files\|rundr-fields' "$T/scripts/guardrails/arch-exceptions.txt" && ok=fail || ok=ok
verdict "arch: --update writes no number for the app's ratchets" "$ok" "$(cat "$T/scripts/guardrails/arch-exceptions.txt")"
run arch
fails "arch: ... and a grown value still fails after it" "rundr-fields grew by 1"

# the base is the merge base, not the tip of main: a branch that did not grow the app passes though main did, in either direction
arch_repo
git_ok=ok
g checkout -q -b feature
lines 7 >>"$T/app/src/ok.rs"; g add -A; g commit -q -m "feature adds 7 lines"
g checkout -q main
lines 30 >>"$T/app/src/ok.rs"; g add -A; g commit -q -m "main moves on by 30 lines"
g checkout -q feature
run arch
fails "arch: the base is the merge base: the branch's own 7 lines fail, main's 30 are not its" "app-lines grew by 7 since the base"

# RUNDR_RATCHET_BASE: a revision for a test or an unusual flow, ahead of origin/main and main
arch_repo
first="$(g rev-parse HEAD)"
lines 6 >>"$T/app/src/ok.rs"; g add -A; g commit -q -m "main grew"
run arch
passes "arch: on main itself (HEAD is the base) a grown app passes"
RUNDR_RATCHET_BASE="$first" run arch
fails "arch: RUNDR_RATCHET_BASE is honoured: against the first commit the app grew by 6" "app-lines grew by 6 since the base ${first:0:7}"
RUNDR_RATCHET_BASE=nosuchref run arch
passes "arch: a RUNDR_RATCHET_BASE that does not exist falls through to the next candidate"
says "app-lines [0-9]* (base [0-9a-f]*: " "arch: ... which is main"

# no base: no ref of the three, no commit yet; it passes, once, in the summary
g branch -q -m main trunk
run arch
passes "arch: no origin/main and no main: the ratchets are not checked, and it passes"
says "NOT checked against a base: none of origin/main, main exists" "arch: ... naming what was looked for"
RUNDR_RATCHET_BASE=trunk run arch
passes "arch: the same branch named by RUNDR_RATCHET_BASE is the base (HEAD is it)"
arch_tree; g init -q
run arch
passes "arch: a repository with no commit yet passes, not checked"
says "NOT checked against a base: HEAD is no commit yet" "arch: ... naming why"

arch_tree
arch_meta rundr-ui=rundr-core rundr-feature-a=rundr-ui,rundr-core rundr-feature-b=rundr-ui rundr=rundr-feature-a,rundr-feature-b,rundr-ui,rundr-core
printf 'rundr-core | domain | the core\nrundr | app | the window\n' >"$T/scripts/guardrails/arch-layers.txt"
run arch
fails "arch: a workspace crate with no layer fails" "crate rundr-ui (crates/rundr-ui) has no layer"

# The size of a host trait: counted by its methods, a ratchet that only shrinks, a ceiling for a new one.
arch_tree
put crates/features/a/src/lib.rs <<'EOF'
#![forbid(unsafe_code)]
pub trait AHost {
    fn one(&self);
    fn two(&mut self, x: [u8; 2]) -> u32;
    fn three(&self) -> u32 {
        3
    }
}
pub trait Acts: AHost {
    fn only_default(&self) {}
}
#[cfg(test)]
pub trait OnlyForTests {
    fn t(&self);
}
EOF
run arch
fails "arch: a host trait that is not in the ratchet file fails as NEW" "NEW .*rundr-feature-a::AHost: 3 methods"
run arch --update --allow-raise
run arch
passes "arch: the host trait is listed with --update --allow-raise"
grep -q '^rundr-feature-a::AHost | 3$' "$T/scripts/guardrails/arch-hosts.txt" && ok=ok || ok=fail
verdict "arch: a host trait is counted by every fn at its own level (a default method counts, a signature with [u8; 2] is one)" "$ok" "rundr-feature-a::AHost is not 3"
grep -q 'Acts\|OnlyForTests' "$T/scripts/guardrails/arch-hosts.txt" && ok=fail || ok=ok
verdict "arch: a trait with no required method, and a trait of test code, are not host traits" "$ok" "listed"
put crates/features/a/src/lib.rs <<'EOF'
#![forbid(unsafe_code)]
pub trait AHost {
    fn one(&self);
    fn two(&mut self, x: [u8; 2]) -> u32;
    fn three(&self) -> u32 {
        3
    }
    fn four(&self);
}
EOF
run arch
fails "arch: one more method of a listed host trait is WORSE" "WORSE .*rundr-feature-a::AHost"
put crates/features/a/src/lib.rs <<'EOF'
#![forbid(unsafe_code)]
pub trait AHost {
    fn one(&self);
}
EOF
run arch
fails "arch: fewer methods in a listed host trait fail with 'ratchet can be lowered'" "ratchet can be lowered: rundr-feature-a::AHost"
run arch --update
run arch
passes "arch: --update lowers a host trait's number"
{ echo '#![forbid(unsafe_code)]'; echo 'pub trait Wide {'; for i in $(seq 1 21); do echo "    fn m$i(&self);"; done; echo '}'; } | put crates/features/b/src/lib.rs
run arch
fails "arch: a new host trait over the ceiling of 20 fails" "host trait rundr-feature-b::Wide: 21 methods.*at most 20"
run arch --update --allow-raise
run arch
fails "arch: --update --allow-raise does not list a new host trait over the ceiling" "host trait rundr-feature-b::Wide: 21 methods"
echo 'rundr-feature-b::Wide | 21 | grandfathered' >>"$T/scripts/guardrails/arch-hosts.txt"
run arch
passes "arch: a wide trait that is listed by hand passes at its number"

# Every path a doc names exists.
arch_tree
put docs/x.md <<'EOF'
The window is `app/src/ok.rs`, in `app/src/`, and `src/ok.rs` and `ok.rs` are its tail and its name.
Not paths of this repository: `opencode:packages/a/b.ts`, `<module>.rs`, `parse.rs:10`, `.desk/proof/a/b.md`, `settings.json` and `Cargo.toml`.
EOF
run arch
passes "arch: a doc that names existing paths, other repositories' paths, placeholders, file:line places and data files passes"
put docs/x.md <<'EOF'
The window is `app/src/gone.rs`.
EOF
run arch
fails "arch: a doc that names a file that does not exist fails" "docs/x.md:1: .app/src/gone.rs. is not a file or folder"
put docs/x.md <<'EOF'
See `gone.rs` and `nowhere/` too, and `app/src/ok.rs`.
EOF
run arch
fails "arch: a bare file name that no file has fails" "docs/x.md:1: .gone.rs."
fails "arch: a folder that does not exist fails" "docs/x.md:1: .nowhere/."

# AGENTS.md at the root is held to the same: its paths (a {a,b} group is each of its paths) and the script of each `scripts/x.sh args` command exist.
arch_tree
put scripts/run.sh <<'EOF'
#!/bin/sh
EOF
put AGENTS.md <<'EOF'
The window is `app/src/{ok,state}.rs`. Run `scripts/run.sh fast` and `scripts/run.sh --watch <area>`. Not paths: `settings.json`, `<module>.rs`.
EOF
run arch
passes "arch: AGENTS.md that names existing paths, a brace group and existing scripts passes"
put AGENTS.md <<'EOF'
The window is `app/src/{ok,gone}.rs`.
EOF
run arch
fails "arch: AGENTS.md naming a path of a brace group that does not exist fails" "AGENTS.md:1: .app/src/gone.rs. is not a file or folder"
put AGENTS.md <<'EOF'
Run `scripts/gone.sh fast` first.
EOF
run arch
fails "arch: AGENTS.md naming a script that does not exist as a command fails" "AGENTS.md:1: .scripts/gone.sh. is not a file or folder"

# ---- contrast ---------------------------------------------------------------------------------------------------------------------------

clean_tree
run contrast
passes "contrast: the real oc-2 tokens pass with no exceptions"

clean_tree
contrast_tokens 't.dark.text = "#2a2a2aff"'
run contrast
fails "contrast: a text ink nobody can read on a dark raised layer fails as new" "NEW .*oc-2 dark text/layer1"

printf 'oc-2 dark text/layer1 | 1 | x\noc-2 dark text/layer2 | 1 | x\noc-2 dark text/selection | 1 | x\noc-2 dark text/diff-add-line | 1 | x\noc-2 dark text/diff-del-line | 1 | x\noc-2 dark text/find-match | 1 | x\noc-2 dark text/find-current | 1 | x\noc-2 dark text/diff-selected-row | 1 | x\noc-2 dark text/hit-wash | 1 | x\n' >"$T/scripts/guardrails/contrast-exceptions.txt"
run contrast
passes "contrast: a listed shortfall passes"

contrast_tokens ''
run contrast
fails "contrast: a listed shortfall that is fixed fails with 'ratchet can be lowered'" "ratchet can be lowered"
run contrast --update
passes "contrast: --update drops it"
run contrast
passes "contrast: and the check passes without it"

clean_tree
contrast_tokens 't.dark.faint = "#1f1f1fff"; t.light.border_muted = "#ffffff00"'
run contrast
fails "contrast: a hairline that is not there fails" "NEW .*oc-2 light hairline/border_muted/base"

clean_tree
contrast_tokens 't.dark.add_word_text = "#4a8f5aff"'
run contrast
fails "contrast: changed-word ink that cannot be read on its fill fails" "NEW .*oc-2 dark text/diff-add-word"

# The bug that happened: the search-hit wash was Pal::search_bg, a wash of layer2 at 60 %. On the dialog surface (layer1) in the light theme that is the surface itself. The old value:
clean_tree
contrast_tokens 't.light.hit_wash = t.light.layer2.slice(0, 7) + "99"'
run contrast
fails "contrast: the old search-hit wash (layer2 at 60 %) is invisible on the light dialog: it fails" "NEW .*oc-2 light wash/hit-wash"
clean_tree
run contrast
passes "contrast: the warning tint that replaced it is told from the surface in both themes"

clean_tree
contrast_tokens 'delete t.dark.on_fill'
run contrast
fails "contrast: a colour missing from the tokens is an error, not a pass" "no colour on_fill"

clean_tree
printf '{"themes":[]}' | put contrast-tokens.json
run contrast
fails "contrast: tokens with no theme fail rather than pass on nothing" "no theme"

# ---- scripts/procs.sh: the helpers of scripts/test.sh are stopped however it ends -------------------------------------------------------

# procs_case <mode> <guarded|unguarded>: a script that starts a helper (a shell with a `sleep` under it, as clippy has rustc under cargo) and ends
# by `mode` (done, failed, int: Ctrl-C, term). Sets rc to the script's exit code and `alive` to whether that `sleep` still runs afterwards (then it is stopped here).
procs_case() {
  local mode="$1" guard="$2" script="$scratch/procs-case.sh" pidfile="$scratch/procs.pid" i
  rm -f "$pidfile"
  {
    echo 'set -u'
    echo ". '$here/../procs.sh'"
    [ "$guard" = guarded ] && echo "procs_guard 'true'"
    echo "track_bg sh -c \"sleep 6173 & echo \\\$! > '$pidfile'; wait\""
    echo "for _ in \$(seq 50); do [ -s '$pidfile' ] && break; sleep 0.1; done"
    case "$mode" in
      done) echo 'exit 0' ;;
      failed) echo 'exit 3' ;;
      int) echo 'kill -INT $$; wait' ;;
      term) echo 'kill -TERM $$; wait' ;;
    esac
  } >"$script"
  bash "$script" >/dev/null 2>&1
  rc=$?
  out="$(cat "$script")"
  alive=no
  [ -s "$pidfile" ] || return 0
  local pid
  pid="$(cat "$pidfile")"
  for i in 1 2 3 4 5 6 7 8 9 10; do
    kill -0 "$pid" 2>/dev/null || return 0
    sleep 0.1
  done
  alive=yes
  kill "$pid" 2>/dev/null
}

for mode in done failed int term; do
  procs_case "$mode" guarded
  [ "$alive" = no ] && verdict "procs: a helper and its child are stopped when the script ends ($mode)" ok || verdict "procs: a helper and its child are stopped when the script ends ($mode)" fail "the sleep under the helper was left running (script exit $rc)"
done
procs_case int guarded
[ "$rc" -eq 130 ] && verdict "procs: Ctrl-C ends the script with 130" ok || verdict "procs: Ctrl-C ends the script with 130" fail "exit $rc"
procs_case term guarded
[ "$rc" -eq 143 ] && verdict "procs: TERM ends the script with 143" ok || verdict "procs: TERM ends the script with 143" fail "exit $rc"
procs_case failed guarded
[ "$rc" -eq 3 ] && verdict "procs: a failing script keeps its own exit code" ok || verdict "procs: a failing script keeps its own exit code" fail "exit $rc"
# The control: without the guard the same script does leave the sleep behind, so the cases above are able to fail.
procs_case failed unguarded
[ "$alive" = yes ] && verdict "procs: without the guard the sleep is left behind (the check can fail)" ok || verdict "procs: without the guard the sleep is left behind (the check can fail)" fail "the sleep was gone: the cases above prove nothing"

# ---- scripts/tripwire.sh: a test that starts a real agent or forge tool is caught and fails the tier -------------------------------------

# tripwire_case <command...>: runs the command in a shell with the tripwire armed in a scratch folder; sets rc (the command's), hits (the log's lines) and report (what the tier prints).
tripwire_case() {
  local dir="$scratch/tripwire-case"
  rm -rf "$dir"
  hits=$(bash -c '. "$1"; tripwire_arm "$2" || exit 99; shift 2; "$@" >/dev/null; echo "rc=$?" >"$TRIPWIRE_RC"; tripwire_hits' _ "$here/../tripwire.sh" "$dir" "$@" 2>/dev/null)
  rc=$?
  report=$(bash -c '. "$1"; RUNDR_TRIPWIRE_LOG="$2/log"; tripwire_report test' _ "$here/../tripwire.sh" "$dir" 2>&1)
  out="$hits"
}

TRIPWIRE_RC="$scratch/tripwire.rc" tripwire_case sh -c 'cd /var/tmp && claude -p "a prompt with spaces" --flag'
tripwire_rc=$(cat "$scratch/tripwire.rc" 2>/dev/null)
[ "$tripwire_rc" = "rc=97" ] && verdict "tripwire: a started claude exits 97" ok || verdict "tripwire: a started claude exits 97" fail "$tripwire_rc"
[ "$(printf '%s\n' "$hits" | grep -c .)" -eq 1 ] && verdict "tripwire: one line in the log for one start" ok || verdict "tripwire: one line in the log for one start" fail "$hits"
printf '%s' "$hits" | grep -q $'claude\037-p a prompt with spaces --flag\037/var/tmp\037' && verdict "tripwire: the log has the name, argv and cwd" ok || verdict "tripwire: the log has the name, argv and cwd" fail "$hits"
printf '%s' "$report" | grep -q 'tried to start a real `claude`: argv \[-p a prompt with spaces --flag\] in /var/tmp' && verdict "tripwire: the report names the tool, argv and cwd" ok || verdict "tripwire: the report names the tool, argv and cwd" fail "$report"
# shellcheck source=../tripwire.sh
. "$here/../tripwire.sh"
for name in $tripwire_names; do
  TRIPWIRE_RC="$scratch/tripwire.rc" tripwire_case sh -c "$name --version"
  [ "$(printf '%s' "$hits" | cut -d$'\037' -f1)" = "$name" ] && verdict "tripwire: $name is caught" ok || verdict "tripwire: $name is caught" fail "$hits"
done
TRIPWIRE_RC="$scratch/tripwire.rc" tripwire_case sh -c 'echo nothing offending'
[ -z "$hits" ] && [ -z "$report" ] && verdict "tripwire: a run that starts nothing leaves no hit" ok || verdict "tripwire: a run that starts nothing leaves no hit" fail "$hits"

# The harness: scripts/test.sh with a stand-in `cargo` whose test run starts a `claude` (or does not). The tier must fail naming it, or pass with its `ok tripwire` line.
tripwire_harness() { # <offend|clean>
  local fake="$scratch/tripwire-cargo" base="$scratch/tripwire-base"
  rm -rf "$fake" "$base"
  mkdir -p "$fake" "$base"
  {
    echo '#!/bin/sh'
    echo 'case " $* " in *" --no-run "*) exit 0 ;; esac'
    [ "$1" = offend ] && echo 'claude -p "a test that starts a real agent"'
    echo 'echo "     Running unittests (stand-in)"'
    echo 'echo "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"'
  } >"$fake/cargo"
  chmod +x "$fake/cargo"
  out=$(PATH="$fake:$PATH" TEST_TMP_BASE="$base" "$here/../test.sh" fast 2>&1)
  rc=$?
}
tripwire_harness offend
if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q 'tried to start a real `claude`: argv \[-p a test that starts a real agent\]' && printf '%s\n' "$out" | grep -q '^FAIL  tripwire'; then
  verdict "tripwire: scripts/test.sh fails a tier whose tests start a claude, and names it" ok
else
  verdict "tripwire: scripts/test.sh fails a tier whose tests start a claude, and names it" fail "exit $rc"
fi
tripwire_harness clean
if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q '^ok    tripwire   no test tried to start a real agent or forge tool'; then
  verdict "tripwire: scripts/test.sh reports ok tripwire when nothing was started" ok
else
  verdict "tripwire: scripts/test.sh reports ok tripwire when nothing was started" fail "exit $rc"
fi
armed=0
for script in test.sh look.sh perf.sh; do grep -q '^tripwire_arm ' "$here/../$script" && armed=$((armed + 1)); done
[ "$armed" -eq 3 ] && verdict "tripwire: test.sh, look.sh and perf.sh each arm it" ok || verdict "tripwire: test.sh, look.sh and perf.sh each arm it" fail "$armed of 3"

# ---- scripts/census-cover.mjs: what the census counts as a cover (the centre, a quarter, a third of a side of a small control), each clause both ways ----------------------

out="$(node "$here/../census-cover.selftest.mjs" 2>&1)"
rc=$?
while IFS= read -r line; do
  case "$line" in
    "ok "*) verdict "census-cover: ${line#ok }" ok ;;
    "FAIL "*) verdict "census-cover: ${line#FAIL }" fail "" ;;
  esac
done <<<"$out"
passes "census-cover: the cases ran and held"

# ---- scripts/census-focus.mjs: focus-unseen is decided from two renders, a ring seen and not seen --------------------------------------------------------------------

out="$(node "$here/../census-focus.selftest.mjs" 2>&1)"
rc=$?
while IFS= read -r line; do
  case "$line" in
    "ok "*) verdict "census-focus: ${line#ok }" ok ;;
    "FAIL "*) verdict "census-focus: ${line#FAIL }" fail "" ;;
  esac
done <<<"$out"
passes "census-focus: the cases ran and held"

# ---- scripts/census-scope.mjs: which areas the gate's census measures in full and which by their scenes; census.mjs --scenes-only leaves the poses alone -------------------

out="$(node "$here/../census-scope.selftest.mjs" 2>&1)"
rc=$?
while IFS= read -r line; do
  case "$line" in
    "ok "*) verdict "census-scope: ${line#ok }" ok ;;
    "FAIL "*) verdict "census-scope: ${line#FAIL }" fail "" ;;
  esac
done <<<"$out"
passes "census-scope: the cases ran and held"

# ---- scripts/pose-check.mjs, scripts/pose-pointer.mjs: a pose whose input never landed fails ------------------------------------------------------------------------

out="$(node "$here/../pose-check.selftest.mjs" 2>&1)"
rc=$?
while IFS= read -r line; do
  case "$line" in
    "ok "*) verdict "pose-check: ${line#ok }" ok ;;
    "FAIL "*) verdict "pose-check: ${line#FAIL }" fail "" ;;
  esac
done <<<"$out"
passes "pose-check: the cases ran and held"

# ---- the entry --------------------------------------------------------------------------------------------------------------------------

# ---- tables-check: a command that says it may destroy declares whether it does -------------------------------------------------------------

clean_tree
put app/src/commands.rs <<'EOF'
pub const COMMANDS: &[Command] = &[
    cmd("a.one", &[], "one"),
    cmd("a.close", &[opt("id")], "Close it (a note with (parens) in it)."),
];

pub fn palette_entries() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |title: &str, action: &str| out.push((title.to_owned(), action.to_owned()));
    add("One", "a.one");
    add("Close", "a.close");
    out
}
EOF
put app/assets/keys.json <<'EOF'
{ "global": { "ctrl-1": "a.one", "ctrl-2": "a.close" }, "terminal": {}, "change": {} }
EOF
put app/assets/keys.macos.json <<'EOF'
{ "global": { "cmd-1": "a.one", "cmd-2": "a.close" }, "terminal": {}, "change": {} }
EOF
run tables-check
fails "tables-check: a command whose name says close and that declares nothing fails" "DESTROYS  a.close"
sed -i 's|(a note with (parens) in it)."),|(a note with (parens) in it).").destroying(),|' "$T/app/src/commands.rs"
run tables-check
passes "tables-check: .destroying() declares it"
sed -i 's|\.destroying(),|.keeping(),|' "$T/app/src/commands.rs"
run tables-check
passes "tables-check: .keeping() declares it too"

# ---- leftovers ---------------------------------------------------------------------------------------------------------------------------

clean_tree
put crates/features/demo/src/view.rs <<'EOF'
pub fn ok(c: &Colors) -> El {
    row().child(icon(&ic::CHECK, 14.0).color(c.success)).child(text("Live").font(UI).color(c.success_text)).child(el().fill(c.danger))
}
EOF
run leftovers
passes "leftovers: a hue on an icon and a fill, a *_text role on a word pass"
put crates/features/demo/src/view.rs <<'EOF'
pub fn bad(c: &Colors) -> El {
    row().child(text(format!("+{}", 3)).font(COUNT).single_line().color(c.success)).child(text("x").color(k.c.text_accent))
}
fn ago(now: u64) -> String { String::new() }
EOF
run leftovers
fails "leftovers: a word in a raw hue, found through the chain after text(..), fails" "word-hue:crates/features/demo/src/view.rs"
fails "leftovers: a feature's own fn ago fails" "time-words:crates/features/demo/src/view.rs"
printf 'word-hue:crates/features/demo/src/view.rs | 2 | a *_text role\ntime-words:crates/features/demo/src/view.rs | 1 | rundr_ui::when\n' >"$T/scripts/guardrails/leftovers-exceptions.txt"
run leftovers
passes "leftovers: listed, they pass"
put crates/features/demo/src/view.rs <<'EOF'
pub fn bad(c: &Colors) -> El {
    row().child(text("x").color(c.success_text))
}
fn ago(now: u64) -> String { String::new() }
EOF
run leftovers
fails "leftovers: one fewer than listed fails with 'ratchet can be lowered'" "ratchet can be lowered: word-hue"
run leftovers --update
run leftovers
passes "leftovers: --update lowers it and the file only shrinks"

# What a kind must not match (a shape that is not the old thing), and what it must still match.
clean_tree
put crates/features/review/src/view.rs <<'EOF'
pub fn fine(c: &Colors, p: &Pal) -> El {
    // A word keyed like a failure is one line of text; a command that copies its result says so in a toast; the one solid accent disc is unread.
    let note = text(error.explain()).font(BODY).key("send-failure");
    let said = help_keys(tip(row(), "Notes of the change"), ["space", "n"]);
    let chord = key_hint(p, "Ctrl+Shift+P", KeySize::Md, KeyTone::Row);
    let dot = el().key("side-tab-dot").size(7.0, 7.0).radius(radius::round(7.0)).fill(p.accent);
    row().child(note).child(dot)
}
fn note_copy(&mut self, tx: &mut Tx) {
    tx.copy(text.clone());
    self.toast("Reference copied", &text, false);
}
EOF
put crates/rundr-ui/src/menu.rs <<'EOF'
pub fn cmd(keys: &str) -> Vec<String> { crate::widgets::keycaps(keys) }
EOF
put app/src/change/header.rs <<'EOF'
pub fn bar() -> El { row().key("change-header").w_full().h(BAR_H) }
EOF
# A view's own toolbar and the menu row's keycaps are what the list holds, one call each.
printf 'keycaps-label:crates/rundr-ui/src/menu.rs | 1 | chord_caps\npage-header:app/src/change/header.rs | 1 | page::Header\n' >"$T/scripts/guardrails/leftovers-exceptions.txt"
run leftovers
passes "leftovers: a keyed word, a listed toolbar, a copy by command, the unread dot and the listed keycaps pass"
put crates/features/review/src/view.rs <<'EOF'
pub fn bad(c: &Colors, k: &Kit) -> El {
    let failed = col().w_full().key("thing-failed").child(text("Could not"));
    let empty = row().key(format!("tree-empty-{n}")).child(text("Nothing"));
    let dot = el().size(7.0, 7.0).fill(c.success);
    let copy = row().key("copy").on_press(move |_: &mut H, tx: &mut Tx| tx.copy(body.clone()));
    let caps = rundr_ui::widgets::keycaps("space w");
    let tip = tip(row(), "Notes of the change (space n)");
    let said = tip(row(), "Search the repository, Ctrl+Shift+G opens it");
    row().child(failed).child(empty).child(dot).child(copy)
}
EOF
run leftovers
fails "leftovers: a column keyed -failed or -empty is an own state" "own-state:crates/features/review/src/view.rs"
fails "leftovers: a 7 by 7 disc that is not the accent is by hand" "by-hand:crates/features/review/src/view.rs"
fails "leftovers: a press that copies is an own command" "own-command:crates/features/review/src/view.rs"
fails "leftovers: keycaps outside rundr-ui is a label split" "keycaps-label:crates/features/review/src/view.rs"
fails "leftovers: a key in parentheses or a chord in a sentence is a key written as text" "keys-as-text:crates/features/review/src/view.rs"
# The shapes the narrowing let through, each alone in an empty list: a key set on a variable, a nested brace before the copy, a header sized another way, keycaps in another file of rundr-ui.
shape() { # shape <file> <kind> <what>, the source on stdin
  clean_tree
  put "$1"
  run leftovers
  fails "leftovers: $3" "$2:$1"
}
shape crates/features/review/src/view.rs own-state "a key set on a variable that holds a composed state is an own state" <<'EOF'
pub fn bad() -> El { let m = col().child(text("Nothing here")); m.key("tasks-empty") }
EOF
shape crates/features/review/src/view.rs own-command "a press whose body has a nested brace before tx.copy is an own command" <<'EOF'
pub fn bad() -> El { row().on_press(move |s: &mut H, tx: &mut Tx| { if let Some(t) = s.text() { tx.copy(t) } }) }
EOF
shape crates/features/review/src/view.rs page-header "a header keyed -header and sized another way is a page header" <<'EOF'
pub fn bad() -> El { row().key("agents-header").h(space::H_HEADER) }
EOF
shape crates/rundr-ui/src/hint.rs keycaps-label "keycaps in another file of rundr-ui is a label split" <<'EOF'
pub fn caps(x: &str) -> Vec<String> { crate::widgets::keycaps(x) }
EOF

arch_tree
out="$(GUARD_ROOT="$T" "$here/../guardrails.sh" --no-cargo 2>&1)"
rc=$?
passes "guardrails.sh: the clean tree passes"
[ "$(printf '%s\n' "$out" | grep -c '^ok  ')" -eq 14 ] && ok=ok || ok=fail
verdict "guardrails.sh: one 'ok' line per check (14)" "$ok" "not fourteen ok lines"

put crates/demo/src/lib.rs <<'EOF'
pub fn f() { todo!() }
EOF
out="$(GUARD_ROOT="$T" "$here/../guardrails.sh" --no-cargo 2>&1)"
rc=$?
fails "guardrails.sh: a planted violation makes it exit non-zero and name the check" "guardrails: 1 of 14 failed: forbidden"

out="$(GUARD_ROOT="$T" "$here/../guardrails.sh" --no-cargo no-such-check 2>&1)"
rc=$?
fails "guardrails.sh: an unknown check name is refused" "unknown check"

printf '\n%s of %s assertions held\n' "$((total - failed))" "$total"
[ "$failed" -eq 0 ]
