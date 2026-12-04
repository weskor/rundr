//! The Files pane's window: the panel's content (the side region's card, `rundr_feature_side::view`, holds it under its strip) holding
//!
//! ```text
//! ┌ strip 48 ─ the tree toggle · the open files as tabs · "Go to file" ──────────────────────────────┐
//! ├ tree column ───────────┬ head 36 ─ path · its size · Source | Preview · tools ────────────────────┤
//! │ filter · scope funnel  ├──────────────────────────────────────────────────────────────────────────┤
//! │ rows of 28             │ the file: the code view, or a preview (`code`, `preview`)               │
//! └────────────────────────┴──────────────────────────────────────────────────────────────────────────┘
//! ```
//!
//! The strip's tabs are OpenCode's file tabs (28 pt, 6 pt corners, the shown one on `layer2`; a preview tab's name in italics, a close button on the shown
//! one and on hover, a middle press closes). The tree is [`super::treeview`], the head and the body are here, a file's code or preview is [`super::code`] and
//! [`super::preview`]. In a narrow window (`crate::narrow`) the pane shows the tree or the file, not both.

use super::kind::Mode;
use super::tabs::{Body, Notice, Tab};
use super::{FilesPane, TREE_DEFAULT, TREE_MAX, TREE_MIN};
use opencode_ui::panel_chrome::BAR_H;
use rundr_ui::buttons::{CONTROL_H};
use crate::*;
use opencode_ui::palette::Pal;
use opencode_ui::style::{INSTANT, UI, UI_MED, UI_SMALL};
use rune::{Color, Cx, Drag, El, Phase, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, SegmentedControl};
use rune_theme_opencode::icons as ic;
use rundr_ui::tokens::border::Borders as _;

/// The file head's height.
pub const HEAD_H: f32 = 36.0;
/// A tab's height and the least and most it is wide.
const TAB_H: f32 = 28.0;
const TAB_MAX_W: f32 = 200.0;
/// The tree toggle's width (OpenCode's 36 x 28 ghost).
const TOGGLE_W: f32 = 36.0;
const TAB_NAME: TextStyle = TextStyle::new(13.0, 530.0).lh(16.0).tracking(-0.04);

/// The key of the card; the pane's width is read from its layout.
pub const CARD: &str = "files-card";

/// What a file is said to be in a few words: `3.4 MB`, `812 B`, as OpenCode's own size words are (decimal kilo).
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 4] = ["B", "kB", "MB", "GB"];
    let (mut v, mut u) = (n as f64, 0);
    while v >= 1000.0 && u < UNITS.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    if u == 0 { format!("{n} B") } else if v >= 100.0 { format!("{v:.0} {}", UNITS[u]) } else { format!("{v:.1} {}", UNITS[u]) }
}

/// A 24 x 24 ghost tool of the head, 6 pt corners, `layer2` while it is on.
pub fn tool(p: &Pal, key: &'static str, glyph: &'static rune::Icon, label: &str, on: bool) -> El {
    let b = el()
        .key(key)
        .size(24.0, 24.0).radius(rundr_ui::tokens::radius::CONTROL)
        .center()
        .fill(if on { p.layer2 } else { Color::TRANSPARENT })
        .hover(if on { p.layer2 } else { p.hover })
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .child(icon(glyph, 16.0).color(if on { p.text } else { p.icon }));
    rundr_ui::buttons::leaves_keys(b)
}

/// Whether a panel `width` points wide (0 before its first layout) is too narrow for the tree beside the file: the Changes view's breakpoint for its tree sheet, measured on the panel.
pub fn panel_narrow(width: f32) -> bool {
    width > 0.0 && width < rundr_ui::dialog::BREAKPOINT
}

/// What the side panel holds under its strip for the selected space. `layer` takes what floats over it.
pub fn content<H: FilesView>(s: &H, cx: &mut Cx<H>, k: &Kit, layer: &mut Vec<El>) -> El {
    let _ = (cx, k);
    let p = rundr_ui::theme::pal(s.dark());
    let space = files_front(s).unwrap_or_default().to_owned();
    let body = match s.files().panes.get(&space) {
        Some(pane) => pane_body(s, pane, p, &space, layer),
        None => rundr_ui::empty::state(p, "files-gone", "Files are not open", "Open the Files pane from the palette.", false, None),
    };
    // The panel's own width decides the layout on the next frame (the first has none: wide).
    col().key(CARD).w_full().grow(1.0).min_h(0.0).child(body)
}

/// The tree column's width: what the person dragged it to (or the default), held to its limits and to 60 % of the pane.
pub fn tree_width<H: FilesView>(s: &H, space: &str, card_w: f32) -> f32 {
    let w = s.ui_files().get(space).and_then(|u| u.tree_width).unwrap_or(TREE_DEFAULT);
    w.clamp(TREE_MIN, TREE_MAX.min((card_w * 0.6).max(TREE_MIN)))
}

fn pane_body<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, space: &str, layer: &mut Vec<El>) -> El {
    let card_w = rune::memo::layout_size(CARD).map_or(f32::MAX, |z| z[0]);
    // Narrow when the panel is: the breakpoint the Changes view's tree sheet uses, measured on the panel (beside the terminals the panel is far narrower than the window).
    let narrow = panel_narrow(s.panel_width());
    let hidden = s.ui_files().get(space).is_some_and(|u| u.tree_hidden);
    let show_tree = if narrow { pane.narrow_tree || pane.tabs.list.is_empty() } else { !hidden };
    let show_file = !(narrow && show_tree);
    let mut body = row().key("files-body").w_full().grow(1.0).min_h(0.0);
    if show_tree {
        let width = if narrow { card_w } else { tree_width(s, space, card_w) };
        body = body.child(super::treeview::column(s, pane, p, space, width, narrow));
        if !narrow {
            body = body.child(resize::<H>(space, width));
        }
    }
    if show_file {
        body = body.child(viewer(s, pane, p, space));
    }
    if let Some(dialog) = super::ask::dialogs(s, pane, p, space) {
        layer.extend(dialog);
    }
    if pane.jump.is_some() {
        super::jump::palette(s, space, p, s.window_size(), layer);
    }
    col().key("files-main").w_full().grow(1.0).min_h(0.0).child(strip(s, pane, p, space, narrow, show_tree)).child(rune::rule(0.5, p.border).w_full().key("files-rule").a11y_hidden()).child(body)
}

/// The grab handle between the tree and the file: a hairline with a 6 pt grab over it.
fn resize<H: FilesView>(space: &str, width: f32) -> El {
    let space = space.to_owned();
    el()
        .key("files-tree-resize")
        .w(6.0)
        .h_full()
        .mx(-3.0)
        .cursor(rune::Cursor::ResizeColumn)
        .on_drag(move |s: &mut H, d: &mut Drag, _tx: &mut Tx| match d.phase {
            Phase::Down => {
                if let Some(p) = s.files_mut().panes.get_mut(&space) {
                    p.drag_from = Some(width);
                }
            }
            Phase::Move => {
                let from = s.files().panes.get(&space).and_then(|p| p.drag_from);
                if let (Some(from), Some(ui)) = (from, s.ui_files_mut().get_mut(&space)) {
                    ui.tree_width = Some((from + d.dx).clamp(TREE_MIN, TREE_MAX));
                }
            }
            Phase::Up => {
                if let Some(p) = s.files_mut().panes.get_mut(&space) {
                    p.drag_from = None;
                }
                s.save_ui();
            }
        })
}

// ---- the strip -----------------------------------------------------------------------------------------------------------------------------------

fn strip<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, space: &str, narrow: bool, tree_on: bool) -> El {
    let hidden = s.ui_files().get(space).is_some_and(|u| u.tree_hidden);
    let on = if narrow { tree_on } else { !hidden };
    let sp = space.to_owned();
    let toggle = tool_wide(p, "files-tree-toggle", &ic::FILETREE, if on { "Hide the file tree" } else { "Show the file tree" }, on).on_press_tx(move |s: &mut H, tx: &mut Tx| files_toggle_tree(s, &sp, tx));
    let toggle = rundr_settings::keys::tip_keys(s.keymap(), toggle, if on { "Hide the file tree" } else { "Show the file tree" }, Some("change.tree"));
    let shown = pane.tabs.active;
    let mut tabs = row().key("files-tabs").grow(1.0).min_w(0.0).h_full().gap(2.0).center_y().scroll_x();
    for (i, t) in pane.tabs.list.iter().enumerate() {
        tabs = tabs.child(tab(s, p, space, i, t, shown == Some(i)));
    }
    let sp = space.to_owned();
    let jump = tool_wide(p, "files-jump-button", &ic::MAGNIFYING_GLASS, "Go to file", false).on_press_tx(move |s: &mut H, tx: &mut Tx| files_jump_open(s, &sp, tx));
    let jump = rundr_settings::keys::tip_keys(s.keymap(), jump, "Go to file", Some("change.files"));
    row().key("files-strip").w_full().h(BAR_H).px(8.0).gap(8.0).center_y().fill(p.bg_base).child(toggle).child(tabs).child(jump)
}

fn tool_wide(p: &Pal, key: &'static str, glyph: &'static rune::Icon, label: &str, on: bool) -> El {
    rundr_ui::buttons::icon_button(p, key, glyph, label, TOGGLE_W, on)
}

/// One tab. A press shows it, a double press keeps it, a middle press closes it, a right press opens its menu.
fn tab<H: FilesView>(s: &H, p: &'static Pal, space: &str, i: usize, t: &Tab, active: bool) -> El {
    let name_font = if t.pinned { TAB_NAME } else { TAB_NAME.italic() };
    let key = format!("files-tab-{}", t.path);
    let (press_sp, double_sp, close_sp, menu_sp, middle_sp) = (space.to_owned(), space.to_owned(), space.to_owned(), space.to_owned(), space.to_owned());
    let path = t.path.clone();
    let (press_path, double_path, close_path, menu_path, middle_path) = (path.clone(), path.clone(), path.clone(), path.clone(), path.clone());
    let changed = matches!(t.notice, Some(Notice::Changed));
    let gone = matches!(t.notice, Some(Notice::Gone));
    let close = el()
        .key(format!("files-tab-close-{}", t.path))
        .size(20.0, 20.0).radius(rundr_ui::tokens::radius::SMALL)
        .center()
        .hover(p.hover)
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label(format!("Close {}", t.name()))
        .help("Close")
        .child(icon(&ic::XMARK_SMALL, 16.0).color(p.icon_muted))
        .on_press_tx(move |s: &mut H, tx: &mut Tx| files_close_tab(s, &close_sp, &close_path, tx));
    let mut label = row().key("files-tab-label").gap(6.0).center_y().min_w(0.0).shrink().child(rundr_ui::icons::badge(&t.path, 14.0, p.icon_muted).key("file-icon").a11y_hidden()).child(
        text(t.name().to_owned())
            .key("files-tab-name")
            .font(name_font)
            .color(if gone { p.faint } else if active { p.text } else { p.muted })
            .single_line().truncate_fade()
            .shrink()
            .min_w(0.0),
    );
    // A file that changed on disk under a reader who had scrolled, or that is gone: a small mark after its name.
    if changed {
        label = label.child(el().key("files-tab-dot").size(6.0, 6.0).radius(rundr_ui::tokens::radius::round(6.0)).fill(p.warning).help("Changed on disk").a11y_hidden());
    }
    let e = row()
        .key(key)
        .h(TAB_H)
        .max_w(TAB_MAX_W)
        .shrink()
        .pl(8.0)
        .pr(4.0)
        .gap(4.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .fill(if active { p.layer2 } else { Color::TRANSPARENT })
        .hover(if active { p.layer2 } else { p.hover })
        .hover_motion(INSTANT, INSTANT)
        .role("tab")
        .focus_selected(active)
        .label(t.name().to_owned())
        .help(t.path.clone())
        .child(label)
        .child(close)
        .on_press_tx(move |s: &mut H, tx: &mut Tx| files_show_tab(s, &press_sp, &press_path, tx))
        .on_double_press_tx(move |s: &mut H, tx: &mut Tx| files_pin_tab(s, &double_sp, &double_path, tx))
        .on_middle_press(move |s: &mut H, tx: &mut Tx| files_close_tab(s, &middle_sp, &middle_path, tx))
        .on_secondary_press(move |s: &mut H, press, tx: &mut Tx| super::menu::tab(s, &menu_sp, &menu_path, [press.x, press.y], tx));
    let _ = (s, i);
    rundr_ui::buttons::leaves_keys(e)
}

// ---- the file ----------------------------------------------------------------------------------------------------------------------------------

/// The file's column: its head, and under it the file, or what stands in for one.
fn viewer<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, space: &str) -> El {
    let col_ = col().key("files-viewer").grow(1.0).min_w(0.0).h_full();
    let Some(tab) = pane.tabs.shown() else {
        return col_.child(empty(p));
    };
    col_.child(head(s, pane, p, space, tab)).child(rune::rule(0.5, p.border_muted).w_full().key("files-head-rule").a11y_hidden()).child(body(s, pane, p, space, tab))
}

/// With no file open: OpenCode's empty pane, a faint glyph over "Open a file" and what to do.
fn empty(p: &Pal) -> El {
    col()
        .key("files-empty")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .justify_center()
        .gap(8.0)
        .pb(120.0)
        .child(icon(&opencode_ui::panel_chrome::FILETREE, 20.0).color(p.faint).key("files-empty-icon"))
        .child(text("Select a file to open").font(UI_MED).color(p.text).key("files-empty-title"))
        .child(text("Press a file in the tree, or search with Go to file.").font(UI.lh(20.0)).color(p.muted).key("files-empty-detail"))
}

/// The head: where the file is (its folder muted, its name in the base ink), what it holds, the lines selected, and the tools.
fn head<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, space: &str, tab: &Tab) -> El {
    let (dir, name) = tab.path.rsplit_once('/').map_or(("", tab.path.as_str()), |(d, n)| (&tab.path[..d.len() + 1], n));
    let mut crumb = row().key("files-crumb").grow(1.0).shrink().min_w(96.0).gap(0.0).center_y();
    if !dir.is_empty() {
        crumb = crumb.child(text(dir.to_owned()).key("files-crumb-dir").font(UI_SMALL.lh(16.0)).color(p.muted).shrink().min_w(0.0).truncate_head());
    }
    crumb = crumb.child(text(name.to_owned()).key("files-crumb-name").font(UI_MED).color(p.text).single_line().shrink().min_w(0.0).truncate_fade());
    if let Some(real) = &tab.real {
        // A file the person let in from outside the folder says where it really is.
        crumb = crumb.child(text(format!("  \u{2192} {}", real.display())).key("files-crumb-real").font(UI_SMALL.lh(16.0)).color(p.faint).single_line().elide_middle());
    }
    let mut meta = Vec::new();
    match &tab.body {
        Body::Text | Body::Table(_) => {
            let n = tab.doc.line_count();
            meta.push(format!("{n} {}", if n == 1 { "line" } else { "lines" }));
            if let Some(st) = tab.stamp {
                meta.push(bytes(st.len));
            }
        }
        Body::Picture(pic) => {
            if let Some([w, h]) = pic.image.size() {
                let (w, h) = if pic.svg { (w / 2, h / 2) } else { (w, h) };
                meta.push(format!("{w} x {h}"));
            }
            meta.push(bytes(pic.bytes));
        }
        Body::Binary(n) | Body::TooLarge(n) => meta.push(bytes(*n)),
        _ => {}
    }
    // What the head says about the file gives way before its name does: with no room (the viewer's width as of the last frame) it is left out.
    let switch = switch(s, pane, p, space, tab);
    let room = rune::memo::layout_size("files-viewer").map_or(f32::MAX, |z| z[0]);
    let need = if switch.is_some() { 640.0 } else { 400.0 };
    let mut row_ = row().key("files-head").role("group").label(format!("{}, {}", tab.path, meta.join(", "))).w_full().h(HEAD_H).px(12.0).gap(8.0).center_y().fill(p.bg_base).child(crumb);
    if !meta.is_empty() && room >= need {
        row_ = row_.child(text(meta.join(" \u{b7} ")).key("files-meta").font(rundr_ui::tokens::ty::UI_SMALL_TNUM).color(p.muted).single_line());
    }
    if let Some(sel) = tab.doc.selection().filter(|_| tab.is_source()) {
        let (a, b) = sel.ordered();
        let words = if a == b { format!("L{a}") } else { format!("L{a}\u{2013}{b}") };
        row_ = row_.child(el().key("files-selection").px(5.0).py(1.0).radius(rundr_ui::tokens::radius::SMALL).fill(p.layer1).child(text(words).font(TextStyle::new(11.0, 450.0).mono().lh(15.0)).color(p.muted)));
    }
    row_ = row_.children(switch);
    row_.children(tools(s, pane, p, space, tab))
}

/// Source | Preview, where the file has both.
fn switch<H: FilesView>(s: &H, _pane: &FilesPane, p: &'static Pal, space: &str, tab: &Tab) -> Option<El> {
    if !tab.kind.has_preview() || !matches!(tab.body, Body::Text | Body::Table(_) | Body::Picture(_)) {
        return None;
    }
    let sp = space.to_owned();
    let selected = if tab.mode == Mode::Preview { 1 } else { 0 };
    let control = SegmentedControl::new(&["Source", "Preview"], Some(selected))
        .label("Show the file as")
        .on_pick(move |s: &mut H, i: usize, tx: &mut Tx| files_set_mode(s, &sp, if i == 1 { Mode::Preview } else { Mode::Source }, tx))
        .build(rundr_ui::theme::kit(p.dark));
    let _ = s;
    Some(row().key("files-mode").child(rundr_ui::buttons::leaves_keys(control)))
}

/// The tools of the head: wrap, find, copy the path, open in the editor, ask the agent.
fn tools<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, space: &str, tab: &Tab) -> Vec<El> {
    let mut out = Vec::new();
    let sp = |space: &str| space.to_owned();
    let source = tab.is_source();
    if source {
        let wrap = tab.doc.wrap();
        let b = tool(p, "files-wrap", &ic::TEXT_WRAP, "Wrap long lines", wrap);
        let sp_ = sp(space);
        out.push(rundr_settings::keys::tip_keys(s.keymap(), b.on_press_tx(move |s: &mut H, tx: &mut Tx| files_toggle_wrap(s, &sp_, tx)), "Wrap long lines", None));
        let find = tool(p, "files-find", &ic::MAGNIFYING_GLASS, "Find in the file", tab.doc.find_open());
        let sp_ = sp(space);
        out.push(rundr_settings::keys::tip_keys(s.keymap(), find.on_press_tx(move |s: &mut H, tx: &mut Tx| files_find_open(s, &sp_, tx)), "Find in the file", Some("change.search:begin")));
        let goto = tool(p, "files-goto", &ic::ARROW_DOWN_TO_LINE, "Go to line", pane.goto_open);
        let sp_ = sp(space);
        out.push(goto.on_press_tx(move |s: &mut H, tx: &mut Tx| files_goto_open(s, &sp_, tx)));
    }
    let copy = tool(p, "files-copy-path", &ic::COPY, "Copy path", false);
    let (sp_, path) = (sp(space), tab.path.clone());
    out.push(copy.on_press_tx(move |s: &mut H, tx: &mut Tx| files_copy_path(s, &sp_, &path, false, tx)));
    let open = tool(p, "files-open-in", &ic::OPEN_FILE, "Open in editor", false);
    let sp_ = sp(space);
    out.push(rundr_settings::keys::tip_keys(s.keymap(), open.on_press_tx(move |s: &mut H, tx: &mut Tx| files_open_in_editor(s, &sp_, tx)), "Open in editor", Some("app.open_in")));
    if source {
        let ask = tool(p, "files-ask", &ic::TERMINAL, "Ask the agent about the selection", false);
        let sp_ = sp(space);
        out.push(rundr_settings::keys::tip_keys(s.keymap(), ask.on_press_tx(move |s: &mut H, tx: &mut Tx| files_ask_open(s, &sp_, tx)), "Ask the agent about the selection", Some("change.ask")));
    }
    out
}

/// What is under the head: the file, the find bar over it, the notice chip, or the one-line state the file is in.
fn body<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, space: &str, tab: &Tab) -> El {
    let said = |key: &'static str, words: String| {
        col().key(key).w_full().grow(1.0).min_h(0.0).items_center().justify_center().pb(80.0).child(text(words).font(UI.lh(20.0)).color(p.muted).key("files-state-text"))
    };
    let reading = rundr_ui::loading::held(&format!("files-body-{}", tab.id), matches!(tab.body, Body::Loading));
    let content = match &tab.body {
        Body::Loading => rundr_ui::motion::loading(said("files-loading", "Reading the file\u{2026}".to_owned())),
        // The file that was read a moment after "Reading the file…" showed waits out its hold (`rundr_ui::loading`).
        _ if reading => rundr_ui::motion::loading(said("files-loading", "Reading the file\u{2026}".to_owned())),
        Body::Missing => said("files-missing", format!("Deleted on disk \u{b7} {}", tab.name())),
        Body::Binary(n) => said("files-binary", format!("Binary file \u{b7} {}", bytes(*n))),
        Body::TooLarge(n) => said("files-too-large", format!("Too large to show \u{b7} {:.1} MiB (the limit is {} MiB)", *n as f64 / 1_048_576.0, tab.kind.cap() / 1_048_576)),
        Body::Refused(why) => said("files-refused", why.clone()),
        Body::Failed(why) => said("files-failed", format!("Could not read this file \u{b7} {why}")),
        Body::Text | Body::Table(_) | Body::Picture(_) => super::code::content(s, pane, p, space, tab),
    };
    let chip = notice::<H>(p, space, tab);
    let mut out = col().key("files-content").w_full().grow(1.0).min_h(0.0).child(content);
    if let Some(chip) = chip {
        out = out.child(chip);
    }
    out
}

/// "Changed on disk · Reload" and "Deleted on disk": a chip at the pane's bottom edge, the pattern of the Changes view's notices (`change::notices`): a
/// small raised pill with the words and, where there is something to do, its button.
fn notice<H: FilesView>(p: &'static Pal, space: &str, tab: &Tab) -> Option<El> {
    let (words, reload) = match tab.notice? {
        Notice::Changed => ("Changed on disk", true),
        Notice::Gone => ("Deleted on disk", false),
    };
    let sp = space.to_owned();
    let path = tab.path.clone();
    let mut pill = row().key("files-notice").h(28.0).px(10.0).gap(8.0).center_y().radius(rundr_ui::tokens::radius::round(28.0)).fill(p.layer1).edge(p.border).child(icon(&ic::WARNING, 14.0).color(p.warning).key("files-notice-icon")).child(text(words).key("files-notice-text").font(UI_MED.lh(16.0)).color(p.text));
    if reload {
        pill = pill.child(text("\u{b7}").font(UI).color(p.faint).key("files-notice-dot")).child(
            rundr_ui::buttons::leaves_keys(row().key("files-reload").h(20.0).px(4.0).radius(rundr_ui::tokens::radius::SMALL).center().hover(p.hover).hover_motion(INSTANT, INSTANT).role("button").label("Reload").child(text("Reload").font(UI_MED.lh(16.0)).color(p.text)))
                .on_press_tx(move |s: &mut H, tx: &mut Tx| files_reload(s, &sp, &path, tx)),
        );
    }
    Some(row().key("files-notice-row").w_full().h(CONTROL_H + 12.0).center().pb(8.0).child(pill))
}

/// The tree toggle: the tree column shows or hides (in a narrow pane, the tree and the file take turns).
pub fn files_toggle_tree(s: &mut dyn FilesHost, space: &str, _tx: &mut Tx) {
    let narrow = panel_narrow(s.panel_width());
    if narrow {
        if let Some(p) = s.files_mut().panes.get_mut(space) {
            p.narrow_tree = !p.narrow_tree;
        }
    } else if let Some(ui) = s.ui_files_mut().get_mut(space) {
        ui.tree_hidden = !ui.tree_hidden;
    }
    s.save_ui();
}

