//! The Files pane's window: the panel's content (the side region's card, `rundr_feature_side::view`, holds it under its strip) holding
//!
//! ```text
//! ┌ bar 48 ─ the tree toggle · the open files as tabs · Go to file · L12–14 · Source | Preview · Find · ⋯ ──┐
//! ├ tree column ───────────┬ crumb 24 (only where the path is not clear from the tab) ──────────────────────┤
//! │ filter · scope funnel  ├──────────────────────────────────────────────────────────────────────────────┤
//! │ rows of 28             │ the file: the code view, or a preview (`code`, `preview`)                    │
//! └────────────────────────┴──────────────────────────────────────────────────────────────────────────────┘
//! ```
//!
//! The one bar is the file's own: its tabs are OpenCode's file tabs (28 pt, 6 pt corners, the shown one on `layer2`; a preview tab's name in italics, a close button on the shown
//! one and on hover, a middle press closes) and a tab's tooltip is the path and what the file holds (its lines and size). The tools of the file are Find and a `⋯` menu in words (wrap,
//! go to line, copy the path, open in the editor, ask the agent); the path is a row of its own only where the tab does not say it (two open files of one name, or a file from outside the
//! folder). The tree is [`super::treeview`], the body is here, a file's code or preview is [`super::code`] and [`super::preview`]. In a narrow window (`crate::narrow`) the pane shows the
//! tree or the file, not both.

use rundr_ui::tokens::ty;
use super::kind::Mode;
use super::tabs::{Body, Notice, Tab};
use super::{FilesPane, TREE_DEFAULT, TREE_MAX, TREE_MIN};
use opencode_ui::panel_chrome::BAR_H;
use crate::*;
use opencode_ui::palette::Pal;
use opencode_ui::style::{INSTANT, UI, UI_MED};
use rune::{Color, Cx, Drag, El, Phase, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, SegmentedControl};
use rune_theme_opencode::icons as ic;

/// The path row's height, for a file whose tab does not say where it is.
pub const CRUMB_H: f32 = 24.0;
/// A tab's height and the least and most it is wide.
const TAB_H: f32 = 28.0;
const TAB_MAX_W: f32 = 200.0;
/// The tree toggle's width (OpenCode's 36 x 28 ghost).
const TOGGLE_W: f32 = 36.0;
const TAB_NAME: TextStyle = ty::UI_MED;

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

/// The pane width from which "Go to file" is a button in words, not an icon.
const WORDS_FROM: f32 = 1000.0;

/// A limit in size words: "about 2 MB" for what is 2 MiB (a figure that reads as chosen, not as a power of two).
fn limit(n: u64) -> String {
    if n >= 1_000_000 { format!("about {} MB", (n as f64 / 1e6).round()) } else { bytes(n) }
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
    let width = if narrow { card_w } else { tree_width(s, space, card_w) };
    if show_tree {
        body = body.child(super::treeview::column(s, pane, p, space, width, narrow));
    }
    if show_file {
        body = body.child(viewer(s, pane, p, space));
    }
    // The resize handle lies over the tree's edge, above the content beside it.
    if show_tree && !narrow {
        body = body.child(resize::<H>(space, width));
    }
    if let Some(dialog) = super::ask::dialogs(s, pane, p, space) {
        layer.extend(dialog);
    }
    if pane.jump.is_some() {
        super::jump::palette(s, space, p, s.window_size(), layer);
    }
    col().key("files-main").w_full().grow(1.0).min_h(0.0).child(strip(s, pane, p, space, narrow, show_tree, card_w)).child(rundr_ui::tokens::border::rule_h(p.border).key("files-rule")).child(body)
}

/// The grab handle over the tree's edge (OpenCode's `ResizeHandle`: a hit strip and the resize cursor). A drag sets the width, a double press gives the default back.
fn resize<H: FilesView>(space: &str, width: f32) -> El {
    let (drag_space, reset_space) = (space.to_owned(), space.to_owned());
    rundr_ui::pane::edge_handle("files-tree-resize", width)
        .on_drag(move |s: &mut H, d: &mut Drag, _tx: &mut Tx| match d.phase {
            Phase::Down => d.data = width,
            Phase::Move => {
                if let Some(ui) = s.ui_files_mut().get_mut(&drag_space) {
                    ui.tree_width = Some((d.data + d.dx).clamp(TREE_MIN, TREE_MAX));
                }
            }
            Phase::Up => s.save_ui(),
        })
        .on_double_press_tx(move |s: &mut H, _tx: &mut Tx| {
            if let Some(ui) = s.ui_files_mut().get_mut(&reset_space) {
                ui.tree_width = None;
            }
            s.save_ui();
        })
}

// ---- the strip -----------------------------------------------------------------------------------------------------------------------------------

fn strip<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, space: &str, narrow: bool, tree_on: bool, card_w: f32) -> El {
    let hidden = s.ui_files().get(space).is_some_and(|u| u.tree_hidden);
    let on = if narrow { tree_on } else { !hidden };
    let sp = space.to_owned();
    let toggle = tool_wide(p, "files-tree-toggle", &ic::SIDEBAR, if on { "Hide the file tree" } else { "Show the file tree" }, on).on_press_tx(move |s: &mut H, tx: &mut Tx| files_toggle_tree(s, &sp, tx));
    let toggle = rundr_settings::keys::tip_keys(s.keymap(), toggle, if on { "Hide the file tree" } else { "Show the file tree" }, Some("change.tree"));
    let shown = pane.tabs.active;
    let mut tabs = row().key("files-tabs").grow(1.0).min_w(0.0).h_full().gap(2.0).center_y().scroll_x();
    for (i, t) in pane.tabs.list.iter().enumerate() {
        tabs = tabs.child(tab(s, p, space, i, t, shown == Some(i), !tree_on));
    }
    // The tabs are one roving group (← and →, the open file is the stop); a tab's close is the pointer's way, the key does the same.
    let tabs = rundr_ui::roving::tabs(row().key("files-tab-group").grow(1.0).min_w(0.0).h_full().child(tabs.w_full()), "Open files");
    let sp = space.to_owned();
    // With the room, "Go to file" is a ghost button in words; without it, an icon, and Find in the file is then another glyph: never two magnifiers side by side.
    let wide = card_w >= WORDS_FROM;
    let jump = if wide { rundr_ui::buttons::ghost_button(p, "files-jump-button", "Go to file") } else { tool_wide(p, "files-jump-button", &ic::MAGNIFYING_GLASS, "Go to file", false) };
    let jump = jump.on_press_tx(move |s: &mut H, tx: &mut Tx| files_jump_open(s, &sp, tx));
    let jump = rundr_settings::keys::tip_keys(s.keymap(), jump, "Go to file", Some("change.files"));
    let mut bar = row().key("files-strip").w_full().h(BAR_H).px(8.0).gap(8.0).center_y().fill(p.bg_base).child(toggle).child(tabs).child(jump);
    if let Some(tab) = pane.tabs.shown() {
        bar = bar.children(file_tools(s, pane, p, space, tab, wide));
    }
    bar
}

fn tool_wide(p: &Pal, key: &'static str, glyph: &'static rune::Icon, label: &str, on: bool) -> El {
    rundr_ui::buttons::icon_button(p, key, glyph, label, TOGGLE_W, on)
}

/// One tab. A press shows it, a double press keeps it, a middle press closes it, a right press opens its menu.
fn tab<H: FilesView>(s: &H, p: &'static Pal, space: &str, i: usize, t: &Tab, active: bool, folded: bool) -> El {
    let name_font = if t.pinned { TAB_NAME } else { TAB_NAME.italic() };
    let key = format!("files-tab-{}", t.path);
    let (press_sp, double_sp, close_sp, menu_sp, middle_sp) = (space.to_owned(), space.to_owned(), space.to_owned(), space.to_owned(), space.to_owned());
    let path = t.path.clone();
    let (press_path, double_path, close_path, menu_path, middle_path) = (path.clone(), path.clone(), path.clone(), path.clone(), path.clone());
    let changed = matches!(t.notice, Some(Notice::Changed));
    let gone = matches!(t.notice, Some(Notice::Gone));
    // A 20 pt close with the 24 pt hit area of every small pressable (`widgets::hit_box`).
    let close = rundr_ui::widgets::hit_box(icon(&ic::XMARK_SMALL, 16.0).color(p.icon_muted).a11y_hidden(), Some(20.0), 20.0, p.hover, p.pressed, rundr_ui::tokens::radius::SMALL)
        .key(format!("files-tab-close-{}", t.path))
        .role("button")
        .label(format!("Close {}", t.name()))
        .help("Close")
        .on_press_tx(move |s: &mut H, tx: &mut Tx| files_close_tab(s, &close_sp, &close_path, tx));
    let mut label = row().key("files-tab-label").gap(6.0).center_y().min_w(0.0).shrink().child(rundr_ui::icons::grey_badge(&t.path, 14.0, p.icon_muted).key("file-icon").a11y_hidden()).child(
        text(t.name().to_owned())
            .key("files-tab-name")
            .font(name_font)
            .color(if gone { p.faint } else if active { p.text } else { p.muted })
            .single_line().truncate_fade()
            .shrink()
            .min_w(0.0),
    );
    // With the tree folded nothing else says where the shown file lives: its folder before its name, in the dim ink that reads on the shown tab's own fill.
    if let (true, true, Some((dir, _))) = (folded, active, t.path.rsplit_once('/')) {
        let dim = rundr_ui::tokens::colors(p.dark).dim(rundr_ui::tokens::On::LAYER2);
        label = label.child(text(format!("{dir}/")).key("files-tab-dir").font(ty::UI_SMALL).color(dim).single_line().truncate_head().shrink().min_w(0.0));
    }
    // A file that changed on disk while another tab is shown: the row's triangle after its name (the shown tab has the notice row under the bar, which says it).
    if changed && !active {
        label = label.child(icon(&ic::WARNING, 14.0).key("files-tab-changed").color(p.warning).help("Changed on disk"));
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
        .fill(if active { p.pressed } else { Color::TRANSPARENT })
        .hover(if active { p.pressed } else { p.hover })
        .hover_motion(INSTANT, INSTANT)
        .role("tab")
        .focus_selected(active)
        .label(t.name().to_owned())
        // The card is the pointer's (`pointer_tip`): a screen reader hears it as the tab's description.
        .description(tab_tip(t))
        .child(rundr_ui::widgets::pointer_tip(&tab_tip(t), None))
        .child(label)
        .child(close)
        .on_press_tx(move |s: &mut H, tx: &mut Tx| files_show_tab(s, &press_sp, &press_path, tx))
        .on_double_press_tx(move |s: &mut H, tx: &mut Tx| files_pin_tab(s, &double_sp, &double_path, tx))
        .on_middle_press(move |s: &mut H, tx: &mut Tx| files_close_tab(s, &middle_sp, &middle_path, tx))
        .on_secondary_press(move |s: &mut H, press, tx: &mut Tx| super::menu::tab(s, &menu_sp, &menu_path, [press.x, press.y], tx));
    let _ = (s, i);
    rundr_ui::buttons::member(e, p)
}

// ---- the file ----------------------------------------------------------------------------------------------------------------------------------

/// The file's column: where the file is (only where the tab does not say), and under it the file, or what stands in for one.
fn viewer<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, space: &str) -> El {
    let col_ = col().key("files-viewer").grow(1.0).min_w(0.0).h_full();
    let Some(tab) = pane.tabs.shown() else {
        return col_.child(empty(p));
    };
    let ambiguous = tab.real.is_some() || pane.tabs.list.iter().filter(|t| t.name() == tab.name()).count() > 1;
    let col_ = if ambiguous { col_.child(crumb(p, tab)).child(rundr_ui::tokens::border::rule_h(p.border).key("files-head-rule")) } else { col_ };
    col_.child(body(s, pane, p, space, tab))
}

/// With no file open: OpenCode's empty pane, one title and what to do, as every empty state of the window is composed.
fn empty(p: &Pal) -> El {
    rundr_ui::empty::state(p, "files-empty", "Select a file to open", "Press a file in the tree, or search with Go to file.", false, None)
}

/// What a file holds, in a few words: its lines and size, or a picture's size.
pub fn meta_of(tab: &Tab) -> Vec<String> {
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
    meta
}

/// A tab's tooltip: the path, and under it what the file holds.
fn tab_tip(t: &Tab) -> String {
    let meta = meta_of(t);
    if meta.is_empty() { t.path.clone() } else { format!("{}\n{}", t.path, meta.join(" \u{b7} ")) }
}

/// The path row: where the file is (its folder muted, its name in the base ink), and where it really is for a file the person let in from outside the folder.
fn crumb(p: &'static Pal, tab: &Tab) -> El {
    let (dir, name) = tab.path.rsplit_once('/').map_or(("", tab.path.as_str()), |(d, n)| (&tab.path[..d.len() + 1], n));
    let mut crumb = row().key("files-crumb").grow(1.0).shrink().min_w(96.0).gap(0.0).center_y();
    if !dir.is_empty() {
        crumb = crumb.child(text(dir.to_owned()).key("files-crumb-dir").font(ty::UI_SMALL).color(p.muted).shrink().min_w(0.0).truncate_head());
    }
    crumb = crumb.child(text(name.to_owned()).key("files-crumb-name").font(UI_MED).color(p.text).single_line().shrink().min_w(0.0).truncate_fade());
    if let Some(real) = &tab.real {
        crumb = crumb.child(text(format!("  \u{2192} {}", real.display())).key("files-crumb-real").font(ty::UI_SMALL).color(p.muted).single_line().elide_middle());
    }
    row().key("files-head").role("group").label(tab.path.clone()).w_full().h(CRUMB_H).px(12.0).center_y().fill(p.bg_base).child(crumb)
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

/// The file's part of the bar, at its right: the lines selected, Source | Preview, Find in the file, and the `⋯` menu (wrap, go to line, copy the path, open in the editor, ask the agent).
fn file_tools<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, space: &str, tab: &Tab, wide: bool) -> Vec<El> {
    let mut out = Vec::new();
    if let Some(sel) = tab.doc.selection().filter(|_| tab.is_source()) {
        let (a, b) = sel.ordered();
        let words = if a == b { format!("L{a}") } else { format!("L{a}\u{2013}{b}") };
        out.push(el().key("files-selection").px(5.0).py(1.0).radius(rundr_ui::tokens::radius::SMALL).fill(p.layer1).child(text(words).font(ty::MONO).color(p.muted)));
    }
    out.extend(switch(s, pane, p, space, tab));
    if tab.is_source() {
        let find = tool_wide(p, "files-find", if wide { &ic::MAGNIFYING_GLASS_MENU } else { &ic::WINDOW_CURSOR }, "Find in the file", tab.doc.find_open());
        let sp = space.to_owned();
        out.push(rundr_settings::keys::tip_keys(s.keymap(), find.on_press_tx(move |s: &mut H, tx: &mut Tx| files_find_open(s, &sp, tx)), "Find in the file", Some("change.search:begin")));
    }
    let open = s.menu_open_at(super::menu::MORE);
    let sp = space.to_owned();
    out.push(tool_wide(p, super::menu::MORE, &ic::OUTLINE_DOTS, "More", open).expanded(open).on_press_tx(move |s: &mut H, tx: &mut Tx| super::menu::file_under(s, &sp, tx)));
    out
}

/// What is under the bar: the file, with the notice row over it, or the state the file is in.
fn body<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, space: &str, tab: &Tab) -> El {
    let _ = pane;
    let open = |key: &'static str| {
        let sp = space.to_owned();
        rundr_ui::buttons::text_button(p, key, "Open in editor", true).on_press_tx(move |s: &mut H, tx: &mut Tx| files_open_in_editor(s, &sp, tx))
    };
    let state = |key: &'static str, title: &str, detail: &str, action: Option<El>| rundr_ui::empty::state(p, key, title, detail, false, action);
    let waiting = || {
        let k = rundr_ui::theme::kit(p.dark);
        rundr_ui::motion::loading(col().key("files-loading").w_full().grow(1.0).min_h(0.0).items_center().justify_center().pb(80.0).child(rundr_ui::widgets::spinner(k, 16.0).key("files-loading-mark")))
    };
    let reading = rundr_ui::loading::held(&format!("files-body-{}", tab.id), matches!(tab.body, Body::Loading));
    let content = match &tab.body {
        Body::Loading => waiting(),
        // The file that was read a moment after the spinner showed waits out its hold (`rundr_ui::loading`).
        _ if reading => waiting(),
        Body::Missing => state("files-missing", "Deleted on disk", tab.name(), None),
        Body::Binary(n) => state("files-binary", "Binary file", &format!("{}. Files that are not text or a picture are not shown.", bytes(*n)), Some(open("files-binary-open"))),
        Body::TooLarge(n) => state("files-too-large", "Too large to show", &format!("{} is over the limit of {}.", bytes(*n), limit(tab.kind.cap() as u64)), Some(open("files-large-open"))),
        Body::Refused(why) => state("files-refused", "Not shown", why, None),
        Body::Failed(why) => state("files-failed", "Could not read this file", why, None),
        Body::Text | Body::Table(_) | Body::Picture(_) => super::code::content(s, pane, p, space, tab),
    };
    let mut out = col().key("files-content").w_full().grow(1.0).min_h(0.0);
    if let Some(row) = notice::<H>(p, space, tab) {
        out = out.child(row);
    }
    out.child(content)
}

/// "Changed on disk · Reload" and "Deleted on disk": a 32 pt row under the bar, the Walkthrough's notice row (the warning mark, the sentence, a text button).
fn notice<H: FilesView>(p: &'static Pal, space: &str, tab: &Tab) -> Option<El> {
    let (words, reload) = match tab.notice? {
        Notice::Changed => ("Changed on disk", true),
        Notice::Gone => ("Deleted on disk", false),
    };
    let sp = space.to_owned();
    let path = tab.path.clone();
    let mut line = row().key("files-notice").w_full().h(32.0).px(12.0).gap(6.0).center_y().role("status").label(words).child(icon(&ic::WARNING, 13.0).color(p.warning).key("files-notice-icon")).child(text(words).key("files-notice-text").font(UI).color(p.muted).single_line());
    if reload {
        line = line.child(
            rundr_ui::buttons::leaves_keys(row().key("files-reload").h(24.0).px(8.0).radius(rundr_ui::tokens::radius::SMALL).center().hover(p.hover).hover_motion(INSTANT, INSTANT).role("button").label("Reload").child(text("Reload").font(UI_MED).color(p.text)))
                .on_press_tx(move |s: &mut H, tx: &mut Tx| files_reload(s, &sp, &path, tx)),
        );
    }
    Some(line)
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

