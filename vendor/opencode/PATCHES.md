# Patches to OpenCode (Rune)

`vendor/opencode/` is [anomalyco/opencode-rune](https://github.com/anomalyco/opencode-rune) at the revision in `REV`, plus the patches in `patches/`.
`scripts/vendor-opencode.sh --check` clones that revision, applies the patches in order and fails if the tree here differs; without `--check` it rewrites
the tree. To change a vendored file, edit it here, then regenerate the patch file it belongs to with `diff -uN` against the upstream file (the headers are
`a/crates/…` and `b/crates/…`, applied with `patch -p1` from `vendor/opencode/`), and run `--check`.

Why these crates are vendored and not pinned as git dependencies: the viewer needs host hooks that cannot be a patch on a git dependency, and the crates'
own workspace turns on `serde_json/preserve_order`, which cargo unifies into every `serde_json` of the build. With it, every JSON object rundr writes
keeps its insertion order instead of sorted keys: the transcripts of `crates/rundr-explain/tests/forge_post.rs` failed on it. The vendored manifests use
rundr's workspace dependencies (plain `serde_json`).

| Patch | What and why |
| --- | --- |
| `0001-manifests.patch` | `Cargo.toml` of `opencode-ui` and `opencode-code-view` use rundr's workspace dependencies; `opencode-kit`'s is new (below). |
| `0002-kit-cut.patch` | `opencode-kit` is only `path.rs` and `plain_error.rs`, which are all that `opencode-ui` and `opencode-code-view` use of it. The rest of that crate is a client of the OpenCode server (HTTP, sockets, certificates), which rundr does not talk to. `lib.rs` is new, with the one function of upstream's `client.rs` that `path.rs` calls. |
| `0003-code-view-without-the-server-client.patch` | Removes `data/review.rs` (loads diffs from an OpenCode server through `opencode-kit`'s client). Nothing else in the crate or in rundr uses it. |
| `0004-code-view-host-api.patch` | `diff/host.rs` (new) and the fields it needs in `DiffDocState`: what a host that keeps its own cursor and its own record of what was read needs of the rows: `row_count`, `row_loc`, `row_of_line`, `file_row`, `gap_row_of`, `row_at`, `gap_shown` and `set_gap_shown` (folds the host drives), `set_seen`/`seen` (lines read), `set_mark`/`mark` (the host's cursor), `reveal_row`; `find_active()`. |
| `0005-code-view-viewer-hooks.patch` | `DiffViewer` hooks: `header_for` (the host draws a file's sticky header), `on_file_press`, `gap_hint` (the faint hunk signature inside the "N unmodified lines" row), `on_gap` (opening a gap goes through the host's command), `on_rows` (which rows are in view). Lines the host has seen get a dimmer bar; the host's cursor is a translucent fill and a 2 pt accent bar. The memo keys of rows include these, so a changed hook redraws the row. |
| `0006-code-view-note-tint-one-button-host-rows.patch` | Round two of the viewer hooks. **Washes:** a line a note is on keeps its added or removed tint under the accent at 6 %, a line in the selection under it at 20 % (`CodeLook::noted`, `picked`; upstream paints the selection's colour in place of the tint, which hides the green and the red). **One button:** a separator has one 24 pt button with one glyph centred in the gutter; a range with lines at both ends, which upstream gives two stacked 11 pt buttons, gets one that opens twenty lines at each end (`Reveal::Around`, what its words do). **Grey badge:** `default_file_header` draws the tree's grey badge, not the file's coloured logo. **Host rows** (`diff/host.rs`): `set_hidden_files` (files with no rows), `set_quiet` (`Quiet`: removed halves of whitespace-only pairs with no row, changes drawn as unchanged lines, a hunk drawn as one row, pressed through `DiffViewer::on_fold`), `set_signed` (a hunk with no separator above it gets a 24 pt `Label` row with its signature), `DiffViewer::note_for` (the host's words for a file with no lines). The new rows are `DiffRow::Fold` and `DiffRow::Label` (`RowLoc::Fold`, `RowLoc::Label`). |
