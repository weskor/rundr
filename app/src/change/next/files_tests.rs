//! The file jump, the whole-file buffer and the repository search of the `next` view, in process: each opens by its key and by its palette command, has the
//! measures OpenCode's presets give (rows of 32, the palette's 12 pt corners, a dialog at most the window less 64 high), closes with Escape and leaves nothing
//! holding the keyboard, and does what the classic view's does with the same model (a file chosen opens the buffer, a result opens it on its line, `q` is the way back).
//! The fixture is `change-review`: seven files at the head (parse.rs and fold.rs touched by the change), `parse.rs` with lines 10 and 13 added.

use super::super::rows::Row;
use super::super::tests::scene;
use super::buffer::{FILE_KEY, HEAD_H, SCROLL_KEY};
use super::tests::{rect, settle, view};
use crate::state::Rundr;
use opencode_ui::palette::pal;
use rune::{ElementInfo, Env, Key, KeyEvent, Mods, Runtime, Tx};

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// A window of `size` over `scene_name`, drawn a few frames in.
fn window(name: &str, scene_name: &str, size: (f32, f32)) -> Runtime<Rundr> {
    let mut s = scene(name, scene_name);
    settle(&mut s);
    drawn(s, size)
}

/// A window over `s`, with the app's own chords (what a key no control took does: `handle_key`) as the window gives them.
fn drawn(s: Rundr, size: (f32, f32)) -> Runtime<Rundr> {
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, size, Env::new(true, 1.0), text);
    rt.on_key = Some(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.handle_key(ev, tx, false));
    // The app's clock, as the window runs it: the models' poll, with the frame's own `Tx` (what it scrolls to is asked of that).
    rt.poll = Some(|s: &mut Rundr, _t: f64, tx: &mut Tx| {
        tx.animated();
        s.poll(tx)
    });
    frames(&mut rt, 6);
    rt
}

fn settled(rt: &mut Runtime<Rundr>) {
    frames(rt, 6);
    rt.invalidate();
    frames(rt, 6);
}

fn send(rt: &mut Runtime<Rundr>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    settled(rt);
}

/// A key as the person types it, plain.
fn press(rt: &mut Runtime<Rundr>, key: Key) {
    send(rt, key, Mods::default());
}

fn text(rt: &mut Runtime<Rundr>, words: &str) {
    for c in words.chars() {
        press(rt, Key::Text(c.to_string()));
    }
}

/// `space` and then `key`, as the sequencer takes them.
fn leader(rt: &mut Runtime<Rundr>, key: &str) {
    press(rt, Key::Text(" ".into()));
    press(rt, Key::Text(key.into()));
}

fn ctrl(rt: &mut Runtime<Rundr>, key: &str) {
    send(rt, Key::Text(key.into()), Mods { ctrl: true, ..Mods::default() });
}

fn els(rt: &Runtime<Rundr>) -> Vec<ElementInfo> {
    rt.elements()
}

fn find(rt: &Runtime<Rundr>, key: &str) -> ElementInfo {
    els(rt).into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no element {key:?}"))
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    els(rt).iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

/// A press in the middle of the element keyed `key` inside the one keyed `scope` (a key several things have, like a dialog's cross).
fn click_in(rt: &mut Runtime<Rundr>, scope: &str, key: &str) {
    let scope = find(rt, scope);
    let target = els(rt).into_iter().find(|e| e.key.as_deref() == Some(key) && e.path.starts_with(&format!("{}/", scope.path))).unwrap_or_else(|| panic!("no {key} in {}", scope.path));
    let r = target.rect;
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settled(rt);
}

/// A press and release in the middle of the element keyed `key`.
fn click(rt: &mut Runtime<Rundr>, key: &str) {
    let r = rect(rt, key);
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settled(rt);
}

fn escape(rt: &mut Runtime<Rundr>) {
    press(rt, Key::Escape);
}

/// What "nothing holds the keyboard" means: the view has the keys, and no element has the focus.
fn keys_are_the_view_s(rt: &Runtime<Rundr>) {
    assert!(rt.state.change_has_keys(), "the keys are the view's");
    assert!(rt.elements().iter().all(|e| !e.focused), "nothing holds the keyboard: {:?}", rt.elements().iter().filter(|e| e.focused).map(|e| e.path.clone()).collect::<Vec<_>>());
}

fn cursor(rt: &Runtime<Rundr>) -> usize {
    view(&rt.state).cursor
}

const SIZES: [(f32, f32); 3] = [(1280.0, 800.0), (1000.0, 700.0), (900.0, 600.0)];

// ---- the file jump ----------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_file_jump_opens_by_space_f_ctrl_p_and_its_command_as_a_palette_of_the_lists_look() {
    for size in SIZES {
        let mut rt = window("jump-open", "next-review", size);
        assert!(!has(&rt, "next-files-surface"));
        leader(&mut rt, "f");
        assert!(rt.state.change_picker.is_open(), "space f opens it");
        let surface = find(&rt, "next-files-surface");
        assert_eq!(surface.radius, 12.0, "the list look's surface has 12 pt corners");
        assert_eq!(surface.fill, pal(true).layer1, "on layer1");
        assert_eq!(surface.rect[2], 560.0, "560 wide");
        assert!(surface.rect[3] <= size.1 - 64.0, "{size:?}: at most the window less 64 high, not {}", surface.rect[3]);
        assert!((surface.rect[0] + surface.rect[2] / 2.0 - size.0 / 2.0).abs() < 1.0, "centred");
        assert!(surface.rect[1] < size.1 / 4.0, "under the window's top, not in its middle: {:?}", surface.rect);
        assert!(find(&rt, "next-files-search").rect[3] >= 36.0, "a search row of 36 over its rule");
        assert!(els(&rt).iter().any(|e| e.focused && e.key.as_deref() == Some("search")), "the field has the keys");
        escape(&mut rt);
        ctrl(&mut rt, "p");
        assert!(rt.state.change_picker.is_open() && has(&rt, "next-files-surface"), "ctrl-p opens it");
        escape(&mut rt);
        let mut tx = Tx::default();
        rt.state.run("change.files", serde_json::Value::Null, &mut tx);
        settled(&mut rt);
        assert!(rt.state.change_picker.is_open() && has(&rt, "next-files-surface"), "the command change.files opens it");
    }
}

#[test]
fn its_rows_are_32_high_name_then_folder_with_plus_and_minus_for_what_the_change_touches() {
    let mut rt = window("jump-rows", "next-review", (1280.0, 800.0));
    leader(&mut rt, "f");
    let paths = ["src/review/parse.rs", "src/review/fold.rs", "Cargo.lock", "README.md", "src/main.rs", "src/model.rs", "src/review/mod.rs"];
    let mut last = f32::MIN;
    for path in paths {
        let row = find(&rt, &format!("next-files-option-{path}"));
        assert_eq!(row.rect[3], 32.0, "{path}: a row of 32");
        assert!(row.rect[1] > last, "{path}: the change's own files first, then the rest");
        last = row.rect[1];
    }
    // The first row is lit (`row_active`), as the first of a list is.
    assert_eq!(find(&rt, "next-files-option-src/review/parse.rs").fill, pal(true).row_active);
    assert_eq!(find(&rt, "next-files-option-Cargo.lock").fill, rune::Color::TRANSPARENT);
    let all = els(&rt);
    // What is in a row: the elements of that key whose box is the row's (a key with a slash in it is not a path to search).
    let in_row = |path: &str, key: &str| {
        let r = find(&rt, &format!("next-files-option-{path}")).rect;
        all.iter().find(|e| e.key.as_deref() == Some(key) && e.path.contains("next-files-modal") && e.rect[1] >= r[1] - 0.5 && e.rect[1] + e.rect[3] <= r[1] + r[3] + 0.5 && e.rect[0] >= r[0]).cloned()
    };
    let name = in_row("src/review/parse.rs", "label").expect("the name");
    let dir = in_row("src/review/parse.rs", "dir").expect("the folder");
    assert_eq!(name.text.as_deref(), Some("parse.rs"));
    assert_eq!(dir.text.as_deref(), Some("src/review/"));
    assert!(dir.rect[0] > name.rect[0] + name.rect[2] - 0.5, "the folder is after the name");
    assert_eq!(dir.text_color, Some(pal(true).muted), "muted");
    assert_eq!(name.text_style.as_ref().map(|t| t.weight), Some(440.0), "the name is 13/440");
    let adds = in_row("src/review/parse.rs", "adds").expect("+N");
    let dels = in_row("src/review/parse.rs", "dels").expect("\u{2212}M");
    assert_eq!((adds.text.as_deref(), dels.text.as_deref()), (Some("+4"), Some("\u{2212}3")));
    let row = find(&rt, "next-files-option-src/review/parse.rs");
    assert!(dels.rect[0] + dels.rect[2] <= row.rect[0] + row.rect[2] + 0.5 && dels.rect[0] + dels.rect[2] > row.rect[0] + row.rect[2] - 12.0, "at the right end of the row");
    assert!(in_row("README.md", "adds").is_none(), "a file the change does not touch has none");
    // Typing narrows by the classic picker's scoring: a run that starts a word, in the shorter path, first.
    text(&mut rt, "rev");
    let order = |rt: &Runtime<Rundr>| {
        let mut rows: Vec<(f32, String)> = els(rt).iter().filter_map(|e| Some((e.rect[1], e.key.as_deref()?.strip_prefix("next-files-option-")?.to_owned()))).collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|r| r.1).collect::<Vec<_>>()
    };
    assert_eq!(order(&rt), ["src/review/mod.rs", "src/review/fold.rs", "src/review/parse.rs"]);
    text(&mut rt, "zzzz");
    assert!(order(&rt).is_empty() && has(&rt, "empty-text"), "no file matches says so");
    let said: Vec<String> = els(&rt).iter().filter(|e| e.key.as_deref() == Some("empty-text")).filter_map(|e| e.text.clone()).collect();
    assert_eq!(said, ["No file matches"]);
}

#[test]
fn the_keys_in_the_field_move_wrap_choose_and_close() {
    let mut rt = window("jump-keys", "next-review", (1280.0, 800.0));
    leader(&mut rt, "f");
    let lit = |rt: &Runtime<Rundr>| rt.state.next_files.highlight.clone().unwrap_or_default();
    press(&mut rt, Key::Down);
    assert_eq!(lit(&rt), "src/review/fold.rs");
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Up);
    assert_eq!(lit(&rt), "src/review/mod.rs", "Up wraps from the first to the last");
    press(&mut rt, Key::Down);
    assert_eq!(lit(&rt), "src/review/parse.rs", "and Down from the last to the first");
    ctrl(&mut rt, "n");
    assert_eq!(lit(&rt), "src/review/fold.rs", "ctrl-n is Down");
    ctrl(&mut rt, "p");
    assert_eq!(lit(&rt), "src/review/parse.rs", "ctrl-p is Up");
    press(&mut rt, Key::End);
    assert_eq!(lit(&rt), "src/review/mod.rs", "End goes to the last");
    press(&mut rt, Key::Home);
    assert_eq!(lit(&rt), "src/review/parse.rs", "Home to the first");
    press(&mut rt, Key::PageDown);
    assert_eq!(lit(&rt), "src/review/mod.rs", "a page down stops at the end");
    // Enter chooses the lit row: the file opens in the buffer, the palette is gone and the keys are the view's.
    press(&mut rt, Key::Enter);
    assert!(!rt.state.change_picker.is_open() && !has(&rt, "next-files-surface"));
    assert_eq!(view(&rt.state).buffer.as_ref().map(|b| b.path.as_str()), Some("src/review/mod.rs"));
    keys_are_the_view_s(&rt);
}

#[test]
fn the_pointer_lights_a_row_and_a_press_chooses_it() {
    let mut rt = window("jump-pointer", "next-review", (1280.0, 800.0));
    leader(&mut rt, "f");
    let r = rect(&rt, "next-files-option-README.md");
    rt.pointer_move(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    settled(&mut rt);
    assert_eq!(rt.state.next_files.highlight.as_deref(), Some("README.md"), "hover lights it");
    assert_eq!(find(&rt, "next-files-option-README.md").fill, pal(true).row_active);
    assert_eq!(find(&rt, "next-files-option-src/review/parse.rs").fill, rune::Color::TRANSPARENT, "and only it");
    click(&mut rt, "next-files-option-README.md");
    assert_eq!(view(&rt.state).buffer.as_ref().map(|b| b.path.as_str()), Some("README.md"), "a press chooses it");
    assert!(!rt.state.change_picker.is_open());
    keys_are_the_view_s(&rt);
}

#[test]
fn escape_and_a_press_outside_close_the_file_jump_and_the_keys_are_the_view_s() {
    let mut rt = window("jump-escape", "next-review", (1280.0, 800.0));
    let before = cursor(&rt);
    leader(&mut rt, "f");
    text(&mut rt, "pa");
    escape(&mut rt);
    assert!(!rt.state.change_picker.is_open() && !has(&rt, "next-files-surface"), "Escape closes it");
    assert!(view(&rt.state).buffer.is_none(), "and chooses nothing");
    keys_are_the_view_s(&rt);
    press(&mut rt, Key::Text("j".into()));
    assert_eq!(cursor(&rt), before + 1, "j is the view's next");
    // Opened again it is empty (the field starts over), and a press on the scrim closes it as Escape does.
    leader(&mut rt, "f");
    assert!(rt.state.next_files.search.text.is_empty(), "it opens on an empty field");
    let scrim = rect(&rt, "next-files-scrim");
    rt.pointer_move(scrim[0] + 20.0, scrim[1] + 700.0);
    rt.pointer_down(scrim[0] + 20.0, scrim[1] + 700.0);
    rt.pointer_up(scrim[0] + 20.0, scrim[1] + 700.0);
    settled(&mut rt);
    assert!(!rt.state.change_picker.is_open(), "a press outside closes it");
    keys_are_the_view_s(&rt);
}

// ---- the whole-file buffer --------------------------------------------------------------------------------------------------------------------

/// `parse.rs` open through the jump, as a person opens it.
fn parse_open(name: &str, size: (f32, f32)) -> Runtime<Rundr> {
    let mut rt = window(name, "next-review", size);
    leader(&mut rt, "f");
    text(&mut rt, "parse");
    press(&mut rt, Key::Enter);
    rt
}

#[test]
fn a_file_chosen_in_the_jump_is_drawn_in_the_code_view_in_place_of_the_diff_with_its_head() {
    for size in SIZES {
        let rt = parse_open("buffer-open", size);
        let v = view(&rt.state);
        assert!(v.buffer.is_some(), "the buffer is open");
        assert!(!has(&rt, "chg-diff") && has(&rt, FILE_KEY), "{size:?}: the file is drawn, not the diff");
        // The head: 32, the grey badge, the folder muted before the name in the medium weight, the count of lines, and the way back at the right.
        let head = find(&rt, "buffer-head");
        assert_eq!(head.rect[3], HEAD_H);
        let all = els(&rt);
        let inside = |key: &str| all.iter().find(|e| e.key.as_deref() == Some(key) && e.path.contains("buffer-head")).cloned().unwrap_or_else(|| panic!("no {key} in the head"));
        let (dir, name, lines, back) = (inside("dir"), inside("name"), inside("buffer-said"), inside("buffer-back"));
        assert_eq!((dir.text.as_deref(), name.text.as_deref()), (Some("src/review/"), Some("parse.rs")));
        assert_eq!(name.text_style.as_ref().map(|t| t.weight), Some(530.0), "the name is medium");
        assert_eq!(dir.text_color, Some(pal(true).muted));
        assert!(dir.rect[0] < name.rect[0]);
        assert_eq!(lines.text.as_deref(), Some("46 lines"));
        assert_eq!(back.label.as_deref(), Some("Back to the diff"));
        assert!(back.rect[0] + back.rect[2] > head.rect[0] + head.rect[2] - 16.0, "at the right end");
        assert!(!all.iter().any(|e| e.key.as_deref() == Some("caveat-buffer")), "a file read whole has no caveat mark");
        // The lines are rows of 24 with one number column; the first starts at the top of the scroll area.
        let first = find(&rt, "cl1");
        assert_eq!(first.rect[3], 24.0, "a row of 24");
        let scroll = find(&rt, SCROLL_KEY);
        assert!((first.rect[1] - scroll.rect[1]).abs() < 0.5, "the file starts at its first line");
        assert!(v.next.file.wrap(), "long lines wrap as settings.change_next_wrap says");
        assert_eq!(v.next.file.line_count(), 47, "the 46 lines and the empty one after the last newline");
        assert_eq!(v.next.file.line(10).map(str::trim), Some("let (new, section) = rest.split_once(\" @@\")?;"));
    }
}

#[test]
fn the_lines_this_change_added_have_the_diff_s_bar_and_tint_and_the_cursor_line_its_mark() {
    let rt = parse_open("buffer-marks", (1280.0, 800.0));
    let p = pal(true);
    let all = els(&rt);
    let line = |n: u32| find(&rt, &format!("cl{n}"));
    let within = |n: u32, key: &str| {
        let row = line(n);
        all.iter().find(|e| e.key.as_deref() == Some(key) && e.path.starts_with(&format!("{}/", row.path))).cloned()
    };
    // Lines 10 and 13 were added by the change: the added tint, a bar of 2 in the diff's bar colour; 9 and 12 are plain.
    for n in [10, 13] {
        assert_eq!(line(n).fill, p.diff.add_row, "line {n} has the added tint");
        let bar = within(n, "bar").unwrap_or_else(|| panic!("line {n} has a bar"));
        assert_eq!((bar.fill, bar.rect[2]), (p.diff.add_bar, 2.0), "line {n}: the diff's add bar, 2 wide");
    }
    for n in [9, 12] {
        assert_eq!(line(n).fill, p.code_bg, "line {n} is plain");
        assert!(within(n, "bar").is_none());
    }
    // The cursor (line 1 on opening through the jump) is marked as the diff marks its own: a fill and a 2 pt accent bar.
    assert_eq!(cursor(&rt), 0);
    let mark = within(1, "cursor").expect("the cursor's line is marked");
    assert_eq!(mark.fill, p.hover);
    let bar = within(1, "cursor-bar").expect("with a bar");
    assert_eq!((bar.fill, bar.rect[2]), (p.accent, 2.0));
    assert!(within(2, "cursor").is_none(), "and only it");
}

#[test]
fn the_buffer_keeps_the_models_keys_the_cursor_line_follows_and_q_goes_back_to_the_diff() {
    let mut rt = parse_open("buffer-keys", (1280.0, 800.0));
    press(&mut rt, Key::Text("j".into()));
    press(&mut rt, Key::Text("j".into()));
    assert_eq!(cursor(&rt), 2, "j moves the cursor, as in the diff");
    assert_eq!(view(&rt.state).next.file.mark(), Some(3), "the code view's mark is the model's cursor, line 3");
    // `]c` goes to the first line of the next run this change added: 10, then 13.
    send(&mut rt, Key::Text("]".into()), Mods::default());
    press(&mut rt, Key::Text("c".into()));
    assert_eq!(cursor(&rt), 9, "]c: line 10");
    send(&mut rt, Key::Text("]".into()), Mods::default());
    press(&mut rt, Key::Text("c".into()));
    assert_eq!(cursor(&rt), 12, "]c: line 13");
    send(&mut rt, Key::Text("G".into()), Mods { shift: true, ..Mods::default() });
    assert_eq!(cursor(&rt), view(&rt.state).rows.len() - 1, "G: the last line");
    // The code view scrolled to it: the cursor's line is in the scroll area.
    let scroll = find(&rt, SCROLL_KEY);
    let last = view(&rt.state).rows.len();
    let at = find(&rt, &format!("cl{last}"));
    assert!(at.rect[1] >= scroll.rect[1] - 0.5 && at.rect[1] + at.rect[3] <= scroll.rect[1] + scroll.rect[3] + 0.5, "line {last} is in view after G: {:?} in {:?}", at.rect, scroll.rect);
    press(&mut rt, Key::Text("g".into()));
    press(&mut rt, Key::Text("g".into()));
    assert_eq!(cursor(&rt), 0, "gg: the first");
    let first = find(&rt, "cl1");
    assert!(first.rect[1] >= find(&rt, SCROLL_KEY).rect[1] - 0.5, "and is in view again");
    ctrl(&mut rt, "d");
    assert!(cursor(&rt) > 1, "ctrl-d moves a half page, not a line: {}", cursor(&rt));
    // Reading the file counts for nothing, and `q` is the way back: the diff's rows and cursor are what they were.
    press(&mut rt, Key::Text("q".into()));
    assert!(view(&rt.state).buffer.is_none() && has(&rt, "chg-diff") && !has(&rt, FILE_KEY));
    assert_eq!(super::tests::at(&rt.state), Row::File(0), "the diff's cursor is where it was");
    keys_are_the_view_s(&rt);
}

#[test]
fn back_to_the_diff_is_q_and_enter_on_an_added_line_jumps_to_it_in_the_diff() {
    let mut rt = parse_open("buffer-back", (1280.0, 800.0));
    click(&mut rt, "buffer-back");
    assert!(view(&rt.state).buffer.is_none() && has(&rt, "chg-diff"), "the button is q");
    keys_are_the_view_s(&rt);
    let mut rt = parse_open("buffer-enter", (1280.0, 800.0));
    for _ in 0..12 {
        press(&mut rt, Key::Text("j".into()));
    }
    press(&mut rt, Key::Enter);
    assert!(view(&rt.state).buffer.is_none());
    assert_eq!(super::tests::at(&rt.state), Row::Line { f: 0, h: 0, i: 8 }, "line 13 of the new file is the diff's ninth line of the first hunk");
    // On a line the change did not add, Enter says so and stays.
    let mut rt = parse_open("buffer-enter-plain", (1280.0, 800.0));
    press(&mut rt, Key::Enter);
    assert!(view(&rt.state).buffer.is_some(), "line 1 is not one the change added");
}

#[test]
fn find_in_the_buffer_is_the_code_view_s_and_the_cursor_goes_to_the_lit_match() {
    let mut rt = parse_open("buffer-find", (1280.0, 800.0));
    press(&mut rt, Key::Text("/".into()));
    assert!(view(&rt.state).search.open && view(&rt.state).next.file.find_open(), "the bar is open over the file");
    assert!(has(&rt, super::find::BAR));
    text(&mut rt, "section");
    assert!(view(&rt.state).next.file.match_count() >= 2, "{} matches", view(&rt.state).next.file.match_count());
    assert_eq!(cursor(&rt), 9, "the first match, on line 10, has the cursor");
    press(&mut rt, Key::Enter);
    assert_ne!(cursor(&rt), 9, "Enter lights the next");
    press(&mut rt, Key::Escape);
    assert!(!view(&rt.state).search.open && !view(&rt.state).next.file.find_open());
    keys_are_the_view_s(&rt);
}

#[test]
fn a_file_cut_at_the_cap_says_so_by_the_caveat_mark_in_its_head_and_a_stopped_search_by_the_mark_in_its_status() {
    let caveats = |name: &str| {
        let mut s = scene(name, "change-caveats-review");
        s.settings.changes_ui = crate::settings::ChangesUi::Next;
        s.next_apply();
        settle(&mut s);
        drawn(s, (1280.0, 800.0))
    };
    let mut rt = caveats("buffer-cut");
    leader(&mut rt, "f");
    text(&mut rt, "log");
    press(&mut rt, Key::Enter);
    let all = els(&rt);
    let mark = all.iter().find(|e| e.key.as_deref() == Some("caveat-buffer") && e.path.contains("buffer-head")).expect("the mark is in the head");
    assert_eq!(mark.label.as_deref(), Some("Caveat: Only the first 2 MB of this file are shown"));
    let mut rt = caveats("grep-cut");
    leader(&mut rt, "g");
    text(&mut rt, "needle");
    press(&mut rt, Key::Enter);
    let all = els(&rt);
    assert!(all.iter().any(|e| e.key.as_deref() == Some("caveat-grep") && e.path.contains("grep-status")), "the mark is by the count");
    let said = all.iter().find(|e| e.key.as_deref() == Some("grep-status-text")).and_then(|e| e.text.clone());
    assert_eq!(said.as_deref(), Some("The first 3 matches, in 1 file: the search stopped there. Narrow the query."));
    // A search that found them all has none.
    let mut rt = caveats("grep-whole");
    leader(&mut rt, "g");
    text(&mut rt, "needle one");
    press(&mut rt, Key::Enter);
    assert!(!has(&rt, "caveat-grep"));
}

// ---- the repository search --------------------------------------------------------------------------------------------------------------------

fn searched(name: &str, size: (f32, f32)) -> Runtime<Rundr> {
    let mut rt = window(name, "next-review", size);
    leader(&mut rt, "g");
    text(&mut rt, "Header");
    press(&mut rt, Key::Enter);
    rt
}

#[test]
fn the_repository_search_opens_by_space_g_and_its_command_as_a_large_dialog_with_a_pinned_field() {
    for size in SIZES {
        let mut rt = window("grep-open", "next-review", size);
        leader(&mut rt, "g");
        assert!(view(&rt.state).panel == super::super::Panel::Grep, "space g opens it");
        let dialog = find(&rt, "change-grep-dialog");
        assert_eq!(dialog.rect[2], 680f32.min(size.0 - 32.0), "{size:?}: a Large dialog is 680 wide");
        assert!(dialog.rect[3] <= size.1 - 64.0, "{size:?}: at most the window less 64 high, not {}", dialog.rect[3]);
        assert_eq!(dialog.radius, 12.0);
        let title = els(&rt).into_iter().find(|e| e.key.as_deref() == Some("title") && e.path.contains("change-grep-dialog")).expect("the title");
        assert_eq!(title.text.as_deref(), Some("Search the repository"));
        let field = find(&rt, "grep-input-row");
        assert_eq!((field.rect[3], field.radius, field.fill), (36.0, 6.0, pal(true).layer2), "the field: 36 high, r6, on layer2");
        let input = find(&rt, "change-grep-input");
        assert!(input.focused, "the input has the keyboard");
        let all = els(&rt);
        assert_eq!(input.label.as_deref(), Some("Search the repository"));
        let status = all.iter().find(|e| e.key.as_deref() == Some("grep-status-text")).and_then(|e| e.text.clone()).expect("the status line");
        assert!(status.starts_with("Enter searches"), "{status}");
        // The footer is one ghost button, Close: no filled button in the dialog.
        let buttons: Vec<&ElementInfo> = all.iter().filter(|e| e.role == "button" && e.path.contains("change-grep-dialog") && e.key.as_deref() != Some("close")).collect();
        assert_eq!(buttons.len(), 1, "{:?}", buttons.iter().map(|b| b.key.clone()).collect::<Vec<_>>());
        assert_eq!((buttons[0].label.as_deref(), buttons[0].fill.a), (Some("Close"), 0.0), "Close, a ghost");
        escape(&mut rt);
        assert!(view(&rt.state).panel == super::super::Panel::None);
        let mut tx = Tx::default();
        rt.state.run("change.grep", serde_json::Value::Null, &mut tx);
        settled(&mut rt);
        assert!(view(&rt.state).panel == super::super::Panel::Grep && has(&rt, "change-grep-dialog"), "the command change.grep opens it");
    }
}

#[test]
fn results_are_grouped_by_file_in_rows_of_32_with_the_lit_one_on_row_active_and_the_keys_of_the_classic_panel() {
    let mut rt = searched("grep-rows", (1280.0, 800.0));
    let status = els(&rt).into_iter().find(|e| e.key.as_deref() == Some("grep-status-text")).and_then(|e| e.text);
    assert_eq!(status.as_deref(), Some("6 matches in 3 files"));
    // Three heads and six hits: rows 0 to 8, each 32 high, keyed as the classic panel keys them.
    for at in 0..9 {
        assert_eq!(find(&rt, &format!("grep-row-{at}")).rect[3], 32.0, "row {at}");
    }
    let all = els(&rt);
    let texts = |key: &str| -> Vec<String> { all.iter().filter(|e| e.key.as_deref() == Some(key) && e.path.contains("grep-list")).filter_map(|e| e.text.clone()).collect() };
    assert_eq!(texts("line"), ["5", "6", "10", "3", "6", "13"], "line numbers, grouped by file in path order");
    assert_eq!(texts("name"), ["model.rs", "mod.rs", "parse.rs"]);
    assert_eq!(texts("dir"), ["src/", "src/review/", "src/review/"]);
    assert_eq!(texts("count"), ["1", "2", "3"]);
    let p = pal(true);
    let first = all.iter().find(|e| e.key.as_deref() == Some("name") && e.path.contains("grep-row-0")).unwrap();
    assert_eq!(first.text_style.as_ref().map(|t| t.weight), Some(530.0), "a head's name is medium");
    let number = all.iter().find(|e| e.key.as_deref() == Some("line") && e.path.contains("grep-row-1")).unwrap();
    assert_eq!((number.text_color, number.text_style.as_ref().map(|t| t.size)), (Some(p.muted), Some(12.0)), "the line number: mono 12, muted");
    // The numbers are right aligned to the widest: the 10 and the 6 end at the same x.
    let ends = |text: &str| all.iter().filter(|e| e.key.as_deref() == Some("line") && e.text.as_deref() == Some(text)).map(|e| e.rect[0] + e.rect[2]).collect::<Vec<f32>>();
    assert!((ends("10")[0] - ends("6")[0]).abs() < 0.5, "{:?} {:?}", ends("10"), ends("6"));
    assert_eq!(find(&rt, "grep-row-1").fill, p.row_active, "the first hit is lit");
    assert_eq!(find(&rt, "grep-row-4").fill, rune::Color::TRANSPARENT);
    // ctrl-n twice: the third hit, src/review/mod.rs line 10, which is the fifth row; Enter opens it there.
    ctrl(&mut rt, "n");
    ctrl(&mut rt, "n");
    assert!((find(&rt, "grep-row-4").fill.a - p.row_active.a).abs() < 0.02, "the highlight moved to the third hit, the fifth row");
    assert_eq!(find(&rt, "grep-row-1").fill, rune::Color::TRANSPARENT);
    press(&mut rt, Key::Enter);
    let v = view(&rt.state);
    assert_eq!(v.buffer.as_ref().map(|b| b.path.as_str()), Some("src/review/mod.rs"));
    assert_eq!(v.cursor, 9, "on line 10");
    assert!(!has(&rt, "change-grep-dialog") && has(&rt, FILE_KEY));
    assert_eq!(v.next.file.mark(), Some(10));
}

#[test]
fn a_press_on_a_hit_opens_the_file_on_its_line_and_escape_closes_the_search_with_the_keys_the_view_s() {
    let mut rt = searched("grep-press", (1280.0, 800.0));
    click(&mut rt, "grep-row-8");
    let v = view(&rt.state);
    assert_eq!(v.buffer.as_ref().map(|b| b.path.as_str()), Some("src/review/parse.rs"));
    assert_eq!(v.cursor, 12, "the hit on line 13");
    // Line 13 is one this change added: the buffer draws it with the bar.
    let all = els(&rt);
    let row = find(&rt, "cl13");
    assert!(all.iter().any(|e| e.key.as_deref() == Some("bar") && e.path.starts_with(&format!("{}/", row.path))));
    keys_are_the_view_s(&rt);
    let mut rt = window("grep-escape", "next-review", (1280.0, 800.0));
    let before = cursor(&rt);
    leader(&mut rt, "g");
    text(&mut rt, "Hea");
    escape(&mut rt);
    assert!(view(&rt.state).panel == super::super::Panel::None && !has(&rt, "change-grep-dialog"), "Escape closes it");
    keys_are_the_view_s(&rt);
    press(&mut rt, Key::Text("j".into()));
    assert_eq!(cursor(&rt), before + 1, "j is the view's next");
    // The cross and Close close it too.
    leader(&mut rt, "g");
    click(&mut rt, "grep-close");
    assert!(view(&rt.state).panel == super::super::Panel::None);
    leader(&mut rt, "g");
    click_in(&mut rt, "change-grep-dialog", "close");
    assert!(view(&rt.state).panel == super::super::Panel::None);
    keys_are_the_view_s(&rt);
}

#[test]
fn a_failed_search_says_so_in_the_danger_ink_and_the_dialog_stays_inside_the_window() {
    for size in [(1000.0, 700.0), (900.0, 600.0)] {
        let mut rt = searched("grep-small", size);
        let dialog = find(&rt, "change-grep-dialog");
        assert!(dialog.rect[3] <= size.1 - 64.0, "{size:?}: {}", dialog.rect[3]);
        assert!(dialog.rect[1] >= 31.0 && dialog.rect[1] + dialog.rect[3] <= size.1 - 31.0, "{size:?}: {:?}", dialog.rect);
        escape(&mut rt);
    }
    let mut rt = window("grep-error", "next-review", (1280.0, 800.0));
    leader(&mut rt, "g");
    text(&mut rt, "re:Hea+der");
    press(&mut rt, Key::Enter);
    let said = els(&rt).into_iter().find(|e| e.key.as_deref() == Some("grep-status-text")).expect("the status line");
    assert!(said.text.as_deref().is_some_and(|t| t.contains("regular expressions")), "{:?}", said.text);
    let ink = said.text_color.expect("an ink");
    let danger = pal(true).danger;
    assert!((ink.r - danger.r).abs() < 0.01 && (ink.g - danger.g).abs() < 0.01 && (ink.b - danger.b).abs() < 0.01, "the failure is in the danger ink: {ink:?}");
}
