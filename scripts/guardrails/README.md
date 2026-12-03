# Guardrails

Cheap, static checks for rules a reviewer would otherwise have to remember. They follow OpenCode (Rune)'s `scripts/guardrails.sh`: one entry, one
line per check, a non-zero exit on any failure. Bash, coreutils and Node >= 18 only (no Python); the one step that uses cargo is named below.

## Before pushing

```sh
scripts/guardrails.sh              # eleven checks, about 5 s, plus one cargo test (the Settings rows) that is quick on a warm target/
scripts/guardrails.sh --no-cargo   # the same without that cargo step (the line says "skipped")
scripts/guardrails.sh dialog-size  # one check
scripts/guardrails.sh -v           # every failure and every warning, not the first 40
scripts/guardrails/selftest.sh     # the checks' own tests (a planted violation fails, a clean tree passes), about 4 s; `scripts/test.sh gate` runs them too
scripts/lint.sh -j 1    # clippy over the whole workspace (vendored OpenCode crates left out), every target, -D warnings: it compiles, so it is not in the fast set
```

Then the tests: `scripts/test.sh fast` while you work and `scripts/test.sh gate` before a push (the gate runs these guardrails, their self-tests, clippy, and the suite with the leak check that no test leaves a folder in TMPDIR, in one command), and `scripts/vendor-opencode.sh --check` when
`vendor/opencode/` or its patches changed.

## The checks

| Check | Rule |
|---|---|
| `file-size` | Every tracked `.rs` under `app/` and `crates/` (not `vendor/`, not `target/`): **source** files warn over 800 lines, fail over 1,500. **Test** files (`tests/` folders, `tests.rs`, `*tests.rs`, `*_test.rs`) warn over 1,500, fail over 3,000. |
| `dialog-size` | Every dialog takes an `opencode_ui::dialog::DialogSize` preset (`Spec::new(key, title, DialogSize::…, close)`, laid out by `widgets::sized_modal`), or is the sheet; never its own width or height. A `role("dialog")` surface outside a preset, a size literal of 380 or more in the function that draws one, and a `Spec::new` without a preset fail. `// dialog-size: ok` on a line lets it through. |
| `tables-check` | Tables that must agree: every command of `commands.rs` is in the palette and in the shortcut editor, unless its own line in `COMMANDS` says otherwise: `internal(…)` (it needs a target only the control that runs it knows, or is a key of the Changes view: in neither) or `unkeyed(…)` (palette only: it writes or posts and is never on a key). Those two tables have no exception lines. `keys.json` and `keys.macos.json` name the same commands, all of them rundr's; every `Settings` field has a Settings page row (calls the Rust test `every_field_of_the_settings_has_a_row…`; the one cargo step); every scene of `--list-scenes` is drawn by a test, a script, or is listed as proof-only; `vendor/opencode/REV` is the rev of `opencode-i18n` and `opencode-search`; every `anomalyco/rune` dependency and patch is on one rev (`Cargo.toml` files and `Cargo.lock`). |
| `theme-tokens` | No hex colour, `0xRRGGBB`, `Rgba`, `rgb(`, `Color::WHITE`/`BLACK`/`rgb…` in `app/src`, `crates/rundr-ui/src` or `crates/features` outside the token modules (`crates/rundr-ui/src/theme.rs`, `app/src/look.rs`) and test code. |
| `tokens` | The tokens module (`crates/rundr-ui/src/tokens/`, after OpenCode (Rune)'s tokens; `docs/design-system.md`, "Tokens") is the one place that says a width, a radius, a shadow, a duration or a colour. In `app/src`, `crates/rundr-ui/src` and `crates/features`, outside it, `theme.rs`, `app/src/look.rs` and test code, each of these is counted per kind and file (`tokens-exceptions.txt`, `kind:path \| count \| why it stays`; the numbers only go down): a `.border(` or `.border_sides(` (a hairline is `.edge(c)`, a rule `.rule_bottom(c)` or `rule_h(c)`), the name `border_weak` (the kit's solid grey, mapped to the themed hairline `border_muted`), a number as the argument of `.radius(` or `.clip_rounded(` (a radius is `radius::CARD`, by role, or `radius::round(size)`), a `Shadow` built by hand (a shadow is `elevation::raised`, `floating`, `overlay`, `lift`), a `Duration::from_*` with a number in a function body (a `const` of a module is its own name) or a `Curve::tween(`, `Spring::new(`, `Anim::new(` (a time is `motion::*`), and a `#rrggbb` or `0xRRGGBB` literal. |
| `no-direct-spawn` | Only the files listed in `spawn-seams.txt` start a process (`Command::new`, `spawn::command`) in `app/src` and `crates/features`; each names its seam (`open_in::launch`, the git runner `git::run`/`git::capture`, ...). |
| `forbidden` | `todo!`, `unimplemented!`, `dbg!`; `#[ignore]` without a reason string (and a doc test fenced ` ```ignore `); `println!`/`print!` outside CLI code; personal paths (`/home/<name>`, `/Users/<name>`, `C:\Users\<name>`) other than placeholder names; `*.ts.net` hostnames (not `*.example.ts.net`). `/home/<name>/.herdr` only in the files `forbidden-allow.txt` lists. |
| `no-desk` | Nothing names `.desk` (the git-excluded working folder): a test's input is a fixture in a `fixtures/` folder next to the code that reads it, because a test that reads `.desk/` passes here and fails on a fresh clone. Documents that only say where a round of work was proven are listed with their number in `no-desk-allow.txt`. |
| `machines` | Behaviour with modes or phases is one explicit state machine ([`docs/architecture.md`](../../docs/architecture.md)). Every module in `machines.txt` (`module \| its table test \| note`) has a `pub enum State` (or `Phase`, `Nav`), a `pub enum Event`, a `pub fn step`, and a test file with `fn every_state_meets_every_event` calling `machine_table::check(` (every state against every event). A non-test file with an `enum Event` and a `fn step` that is not listed fails. The bool fields in a phase's name (`pending`, `loading`, `running`, `checking`, ...) in non-test `app/src` code are a ratchet per file in `machines-flags.txt`: they are the behaviours that are not machines yet, a new one fails, a conversion lowers the number. |
| `contrast` | Every text role is readable on every surface it is used on, in all 47 themes, dark and light, **computed from the theme tokens** (`cargo run -p rundr-ui --example theme_tokens` prints the real `theme::pal` of every theme as JSON; nothing is rendered). Body text 4.5:1 on deep, base, layer1, layer2 and the selection; muted 3:1; faint 2:1 (as a code view's line number 3:1); accent text 4.5:1; status inks 3:1; the primary button's ink 4.5:1; the code view's inks on their row, word and match washes; the search-hit wash and the find-match washes must be told from their surface by 1.25:1 (the bug that happened: a wash of `layer2` on the light dialog); `border_muted` 1.04:1 and `border` 1.06:1 against the surfaces they are drawn on. Today's shortfalls are a ratchet (`contrast-exceptions.txt`, `theme appearance role/surface \| 1 \| note`, seeded from the old `app/tests/themes_known.txt`); the file only shrinks. The roles and ratios are the table at the top of `contrast.mjs`. |
| `arch` | The crate graph keeps its layers ([`docs/architecture.md`](../../docs/architecture.md), "Crate map"; after OpenCode (Rune)'s `scripts/arch-check.sh`). From `cargo metadata`: every workspace crate has a layer in `arch-layers.txt` (`crate \| layer \| note`: vendor, domain, engine, kernel, ui, feature, app, testkit) and depends only on a strictly lower one; no cycle; **zero feature → feature dependencies**, transitively and of any kind (a dev-dependency too); nothing but `rundr` depends on `rundr`; `#![forbid(unsafe_code)]` in every kernel, ui and feature crate (an exception is a line `unsafe:<crate> \| 1 \| reason` in `arch-exceptions.txt`); a testkit crate is reached by dev-dependencies only; features live in `crates/features/<id>`. Three ratchets in `arch-exceptions.txt` only shrink: `app-root-files` (`.rs` files directly in `app/src`), `app-lines` (lines of `.rs` under `app/src`) and `rundr-fields` (fields of `struct Rundr`). `GUARD_ARCH_METADATA=<file>` reads a saved metadata instead of running cargo (the self-tests). |

## Ratchets

Each check keeps its known violations in `scripts/guardrails/<check>-exceptions.txt` (`key | count | note`; `spawn-seams.txt`, `scenes-proof-only.txt`,
`no-desk-allow.txt`, `machines-flags.txt` and `tables-exceptions.txt` are the same kind; `machines.txt` is the list of machines, not a ratchet). A check fails when

- a key that is not in its file has a violation (new),
- a listed key has more than its number (worse),
- a listed key has fewer: **ratchet can be lowered**. Run `scripts/guardrails.sh <check> --update`, which writes the lower numbers and drops the keys that are
  gone, and commit the file. So the files only shrink.

Adding a line or raising a number needs `--update --allow-raise`: a reviewer should look at it, and the note says why it stays. A fix that makes a
listed leftover go away is a fix for the file too.

Test code (`tests/` folders, `*tests.rs`, and any `#[cfg(test)]` or `#[cfg(all(test, …))]` item) is blanked before the source checks read a file; so are
comments, and string contents where the rule is about code. The scanner is `lib.mjs` (`scan`, `dropTests`); the self-test pins its edges.
