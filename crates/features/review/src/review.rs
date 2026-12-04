//! Review in the Changes view, OpenCode's anatomy: a 48 pt toolbar split into two columns that line up with what is under them, the file tree's
//! (the tree toggle, the source of the change, the change's `+N −M`) and the diff's (previous and next file, where the cursor is, the expand-all and
//! collapse-all pair, the layout, and the viewed toggle of the file being read), then the tree with its filter and the diff. Every control is an icon
//! button of one height; every key is in a tooltip, nothing is printed under the diff.
//!
//! Where the width is short the diff's half gives controls up in a fixed order ([`Folded`]) and they are items of the header's `⋯` menu instead, and
//! below OpenCode's breakpoint (768 pt, `features/narrow`) the tree is not beside the diff but a sheet over it, which the toggle opens.

use crate::prelude::*;
use rundr_ui::tokens::border::Borders as _;
use rundr_ui::caveat;
use rundr_change::options::SPLIT_CRAMPED;
use rundr_change::tree::{Pref, followed};
use rundr_ui::layout::bar::{BAR_H, BAR_PAD};
use rundr_change::layout::TREE_W;
use rundr_ui::buttons::{CONTROL_H, icon_button};
use rundr_settings::ChangeLayout;
use opencode_ui::palette::{Elevate as _, Pal};
use opencode_ui::style::INSTANT;
use rune::{Color, Cx, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;
use rundr_explain::coverage::Tick;
use serde_json::json;

/// OpenCode's narrow breakpoint (`features/narrow`, `machine.rs`): under this many points the layout is narrow. The app's narrow layout (`crate::narrow`) measures the window
/// by it; the Changes view and the Files pane measure the *panel* (the side region's card, which beside the terminals is far narrower than the window).
pub const NARROW: f32 = rundr_ui::dialog::BREAKPOINT;

/// The width of the tree column, if it is drawn beside the diff.
pub fn tree_width<H: ReviewHost>(s: &H, v: &CV<H>, space: &str) -> Option<f32> {
    if narrow(s, v) {
        return None;
    }
    s.change_tree_width(v, space).map(|w| if (w - rundr_change::tree::DEFAULT_W).abs() < 0.5 { TREE_W } else { w })
}

/// The weight of the source menu's words ("All changes ▾"): OpenCode's medium, 530 (`plugins/review/panel.luau`: 13/16, `weight = "medium"`).
const SOURCE_WEIGHT: f32 = opencode_ui::style::UI_MED.weight;

/// Whether the panel is under the breakpoint (the tree is a sheet over the diff): the panel's own width, that of the view's card; before the first layout it is not known, so wide.
pub fn narrow<H: ReviewHost>(_s: &H, v: &CV<H>) -> bool {
    v.browse.tree.card_w > 0.0 && v.browse.tree.card_w < NARROW
}

/// Whether the tree is open as a sheet over the diff: the window is narrow and the person opened it (the toggle, `space t`, `space o`).
pub fn sheet_open<H: ReviewHost>(s: &H, v: &CV<H>, space: &str) -> bool {
    narrow(s, v) && s.change_ui(space).is_some_and(|c| c.tree == Pref::Shown)
}

/// What a faint link beside the index does when it is pressed.
type Press<H> = Box<dyn Fn(&mut H, &mut Tx)>;

/// Review: the toolbar over the tree and the diff.
pub fn build<H: ReviewHost>(s: &H, _cx: &mut Cx<H>, k: &Kit, v: &CV<H>, space: &str, layer: &mut Vec<El>) -> El {
    let p = crate::pal(s);
    let tree_w = tree_width(s, v, space);
    let toolbar = toolbar(s, k, v, space, p, tree_w, layer);
    let mut body = row().key("chg-body").w_full().grow(1.0).min_h(0.0);
    if let Some(w) = tree_w {
        body = body.child(crate::treeview::column(s, v, p, w));
    }
    body = body.child(crate::diff::column(s, v, space, p));
    if sheet_open(s, v, space) {
        body = body.children(sheet(s, v, p, space));
    }
    // What became of the question just asked about lines (the notes carry their own status): one quiet line under the toolbar while it is going or unseen.
    let asked = v.sends.ask_news().map(|r| row().key("change-ask-result").w_full().px(BAR_PAD).py(4.0).rule_bottom(p.border_muted).child(crate::sends::line::<H>(v, p, "ask-result", r)));
    col().key("chg-review").w_full().grow(1.0).min_h(0.0).child(toolbar).children(asked).child(body)
}

/// The tree as a sheet over the diff's left edge, on a scrim that a press on closes it: the tree is the same column, 240 wide at most and never more
/// than what leaves the diff 56 pt to be seen at its right.
fn sheet<H: ReviewHost>(s: &H, v: &CV<H>, p: &'static Pal, space: &str) -> Vec<El> {
    let w = TREE_W.min((v.browse.tree.card_w - 56.0).max(200.0));
    let scrim = el().key("chg-tree-scrim").absolute(0.0, 0.0).w_full().h_full().fill(p.scrim).a11y_hidden().on_press_tx(|s: &mut H, tx: &mut Tx| s.close_sheet(tx));
    let panel = col().key("chg-tree-sheet").role("dialog").label("Files").absolute(0.0, 0.0).h_full().fill(p.bg_base).elevate(p.overlay).on_press(|_: &mut H| {}).child(crate::treeview::column(s, v, p, w));
    let _ = space;
    vec![scrim, panel]
}

pub trait ReviewActs: ReviewHost {
    /// A press on the scrim, or a file chosen in the sheet: the tree is a sheet no longer, and the keys are the diff's again.
    fn close_sheet(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        self.change_ui_mut(&id).tree = Pref::Hidden;
        self.save_ui();
        if let Some(v) = self.view_mut(&id) {
            v.browse.tree.followed = None;
        }
        tx.blur();
    }
}
impl<H: ReviewHost> ReviewActs for H {}

/// The change's totals, `+7 −8`: 11 pt, in the colours of what they count.
fn totals<V: ReviewViews>(v: &Change<V>, p: &Pal) -> El {
    let (adds, dels) = v.body.diff.files().iter().fold((0, 0), |(a, d), f| (a + f.additions(), d + f.deletions()));
    let font = rune::TextStyle::new(11.0, 440.0).lh(16.0).tracking(0.05).features("'tnum' 1");
    row()
        .key("chg-totals")
        .gap(8.0)
        .center_y()
        .child(opencode_ui::odometer::odometer("adds", format!("+{adds}"), adds as f64, font, p.success))
        .child(opencode_ui::odometer::odometer("dels", format!("\u{2212}{dels}"), dels as f64, font, p.danger))
}

/// The width of [`totals`]: the two figures and the 8 pt between them.
fn totals_w<V: ReviewViews>(v: &Change<V>) -> f32 {
    let (adds, dels) = v.body.diff.files().iter().fold((0, 0), |(a, d), f| (a + f.additions(), d + f.deletions()));
    let said = |words: &str| rune::text::measure(words, &[], rune::TextStyle::new(11.0, 440.0).lh(16.0).tracking(0.05).features("'tnum' 1"), None).0;
    said(&format!("+{adds}")) + 8.0 + said(&format!("\u{2212}{dels}"))
}

/// One 40 pt half of an 80 pt group of `layer1`: its icon, whether it is the half that is on (`bg_base`), what it is called, its tooltip and what a press does.
fn half<H: ReviewHost>(p: &Pal, key: &'static str, glyph: &'static rune::Icon, label: &str, tip: String, on: bool, press: impl Fn(&mut H, &mut Tx) + 'static) -> El {
    let b = el()
        .key(key)
        .size(40.0, CONTROL_H).radius(rundr_ui::tokens::radius::CONTROL)
        .center()
        .fill(if on { p.bg_base } else { Color::TRANSPARENT })
        .hover(if on { p.bg_base } else { p.hover })
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label(label.to_owned())
        .help(tip)
        .child(icon(glyph, 16.0).color(if on { p.icon } else { p.icon_muted }))
        .on_press_tx(move |s: &mut H, tx: &mut Tx| press(s, tx));
    rundr_ui::buttons::leaves_keys(b)
}

/// Two halves in one 80 pt group of `layer1`.
fn group(p: &Pal, key: &'static str, label: &'static str, a: El, b: El) -> El {
    row().key(key).size(80.0, CONTROL_H).radius(rundr_ui::tokens::radius::CONTROL).fill(p.layer1).role("group").label(label).child(a).child(b)
}

/// Expand all and collapse all: every range of unchanged lines open, or folded again (`z R`, `z M`).
fn fold_group<H: ReviewHost>(p: &Pal) -> El {
    group(
        p,
        "change-fold",
        "Unmodified lines",
        half(p, "fold-expand", &ic::EXPAND, "Expand all", "Expand all unmodified lines (z R)".to_owned(), false, |s: &mut H, tx: &mut Tx| s.fold_every_range(true, tx)),
        half(p, "fold-collapse", &ic::COLLAPSE, "Collapse all", "Collapse all unmodified lines (z M)".to_owned(), false, |s: &mut H, tx: &mut Tx| s.fold_every_range(false, tx)),
    )
}

/// Unified and split; the half that is on is `bg_base`: the layout that is drawn, which is the person's choice where there is room for it.
fn layout_group<H: ReviewHost>(s: &H, v: &CV<H>, p: &Pal) -> El {
    let _ = s;
    let now = if v.drawn_split() { ChangeLayout::Split } else { ChangeLayout::Unified };
    let cramped = v.split_wanted_but_cramped(ChangeLayout::Split);
    let side = |key: &'static str, glyph: &'static rune::Icon, label: &'static str, which: ChangeLayout, name: &'static str| {
        let tip = if which == ChangeLayout::Split && cramped { format!("{label}. {SPLIT_CRAMPED}") } else { format!("{label} (space v)") };
        half(p, key, glyph, label, tip, now == which, move |s: &mut H, tx: &mut Tx| s.run("change.option", json!({ "name": "layout", "value": name }), tx))
    };
    group(p, "change-layout", "Layout", side("layout-unified", &ic::UNIFIED, "Unified", ChangeLayout::Unified, "unified"), side("layout-split", &ic::SPLIT, "Split", ChangeLayout::Split, "split"))
}

/// What the diff's half of the toolbar says: the index, the marks, the counts that are links.
pub struct Bits {
    at: Option<usize>,
    index: String,
    /// What the figure leaves out, as the marks beside it say (see [`rundr_change::caveat::figure_marks`]): the whitespace-only lines left out of the totals while whitespace
    /// changes are hidden, the uncommitted changes' coverage that does not carry into commits, the lines carried over a refresh.
    marks: Vec<(&'static str, String)>,
    /// The test files that are not listed.
    unlisted: usize,
    open: usize,
    notes: Option<String>,
    /// The room the totals take in this half (with the gap before them) where the source's long name has the tree's column to itself, else nothing.
    figures: f32,
}

const FONT: rune::TextStyle = rune::TextStyle::new(11.0, 440.0).lh(16.0);

impl Bits {
    pub fn of<V: ReviewViews>(v: &Change<V>) -> Bits {
        let at = followed(&v.body.rows, v.nav.cursor, &v.nav.visible);
        // The files the diff lists: the test files that are hidden are in no row, and the index counts what can be stood on.
        let unlisted = v.hidden_files();
        let listed: Vec<usize> = (0..v.body.diff.files().len()).filter(|f| !unlisted.contains(&(*f as u32))).collect();
        let viewed = listed.iter().filter(|f| v.tick(**f) == Some(Tick::Viewed)).count();
        let mut index = format!("{}/{}", at.and_then(|f| listed.iter().position(|x| *x == f)).map_or(0, |i| i + 1), listed.len());
        if viewed > 0 {
            index.push_str(&format!(" \u{b7} {viewed} viewed"));
        }
        let notes = v.listed_notes().len();
        let notes = (notes > 0 || matches!(v.writing.panel, rundr_change::layers::Panel::Notes { .. })).then(|| match notes {
            0 => "Notes".to_owned(),
            1 => "1 note".to_owned(),
            n => format!("{n} notes"),
        });
        let sum = v.reading.cover.summary();
        let figures = if v.since_text().is_some() { GAP + totals_w(v) } else { 0.0 };
        let marks = rundr_change::caveat::figure_marks(&rundr_change::caveat::Figure { local_tree: v.is_local_tree(), whitespace: if v.body.hide_ws { sum.excluded } else { 0 }, carried: v.reading.cover.carried_in_figure() });
        Bits { at, index, marks, unlisted: unlisted.len(), open: v.all_ref().discuss.unresolved(), notes, figures }
    }

    /// The words of the chip that says how many test files are hidden.
    fn hidden_words(&self) -> String {
        format!("{} {} hidden", self.unlisted, if self.unlisted == 1 { "test file" } else { "test files" })
    }
}

/// What the diff's half of the toolbar has given up for the `⋯` menu at the width it has, in the order controls go when there is not enough: first the
/// expand-all and collapse-all pair, then the layout pair (the menu's Diff options has it all along), then the faint counts ("5 open", "2 notes"), and
/// then the viewed toggle, and, in a panel only a few hundred points wide (beside the terminals), the arrows and the index. The marks stay at any width. A control that has gone is an item
/// of the menu (`menu`), so nothing is out of reach.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Folded {
    pub fold: bool,
    pub layout: bool,
    pub counts: bool,
    pub viewed: bool,
    pub nav: bool,
}

/// The width a control takes in the diff's half, with the 8 pt before it.
const GAP: f32 = 8.0;

impl Folded {
    /// What gives way in a column `avail` points wide (0: not known yet, so nothing).
    pub fn at(avail: f32, bits: &Bits, has_viewed: bool) -> Folded {
        let mut f = Folded::default();
        if avail <= 0.0 {
            return f;
        }
        let said = |words: &str| rune::text::measure(words, &[], FONT, None).0;
        let mut counts = 0.0;
        if bits.open > 0 {
            counts += GAP + 12.0 + said(&format!("{} open", bits.open));
        }
        if let Some(n) = &bits.notes {
            counts += GAP + 12.0 + said(n);
        }
        let nav = 36.0 + GAP + 36.0 + GAP + said(&bits.index);
        let mut need = 2.0 * BAR_PAD + nav + GAP + bits.figures;
        need += bits.marks.len() as f32 * (GAP + rundr_ui::caveat::SIZE);
        if bits.unlisted > 0 {
            need += GAP + 12.0 + 4.0 + rundr_ui::caveat::SIZE + said(&bits.hidden_words());
        }
        let (fold, layout, viewed) = (GAP + 4.0 + 80.0, GAP + 4.0 + 80.0, if has_viewed { GAP + 36.0 } else { 0.0 });
        need += counts + fold + layout + viewed;
        f.fold = need > avail;
        if f.fold {
            need -= fold;
        }
        f.layout = need > avail;
        if f.layout {
            need -= layout;
        }
        f.counts = need > avail && counts > 0.0;
        if f.counts {
            need -= counts;
        }
        f.viewed = need > avail && has_viewed;
        if f.viewed {
            need -= viewed;
        }
        f.nav = need > avail;
        f
    }
}

/// What the toolbar of the view of `space` has given up for the menu (see [`Folded`]).
pub fn folded<H: ReviewHost>(s: &H, v: &CV<H>, space: &str) -> Folded {
    let bits = Bits::of(v);
    // The diff's column is what the tree's column leaves; with no tree beside it, what the left group (toggle, source picker at its narrowest, totals) leaves.
    let left = tree_width(s, v, space).map(|w| left_cell(s, v, w)).unwrap_or_else(|| {
        let (adds, dels) = v.body.diff.files().iter().fold((0, 0), |(a, d), f| (a + f.additions(), d + f.deletions()));
        let said = |words: &str| rune::text::measure(words, &[], rune::TextStyle::new(11.0, 440.0).lh(16.0).tracking(0.05).features("'tnum' 1"), None).0;
        let totals = said(&format!("+{adds}")) + 8.0 + said(&format!("\u{2212}{dels}"));
        BAR_PAD + 36.0 + if v.has_picker() { 8.0 + crate::commitpick::MIN_W } else { 0.0 } + 8.0 + totals + 8.0
    });
    let avail = if v.browse.tree.card_w > 0.0 { v.browse.tree.card_w - left } else { 0.0 };
    Folded::at(avail, &bits, bits.at.is_some_and(|f| v.tick_allowed(f)))
}

/// The width of the toolbar's left cell: the tree's column `w`, or what the source's long name needs where that is more. A snapshot's source ("Since agent stopped") is
/// longer than the column has room for beside the toggle, so it keeps the whole cell and the totals stand in the diff's half (the cell is as wide as the name, never narrower
/// than the column).
fn left_cell<H: ReviewHost>(s: &H, v: &CV<H>, w: f32) -> f32 {
    if v.since_text().is_none() || !v.has_picker() {
        return w;
    }
    let k = rundr_ui::theme::kit(s.dark());
    w.max(2.0 * BAR_PAD + 36.0 + 8.0 + crate::commitpick::natural_w(v, k) - crate::commitpick::LEAD)
}

/// The 48 pt toolbar: the tree's column, then the diff's.
fn toolbar<H: ReviewHost>(s: &H, k: &Kit, v: &CV<H>, space: &str, p: &Pal, tree_w: Option<f32>, layer: &mut Vec<El>) -> El {
    let shown = tree_w.is_some() || sheet_open(s, v, space);
    let toggle = rundr_settings::keys::tip_keys(s.keymap(), icon_button(p, "change-tree-toggle", &opencode_ui::panel_chrome::FILETREE, "Toggle file tree", 36.0, shown).on_press_tx(|s: &mut H, tx: &mut Tx| s.run("change.tree", serde_json::Value::Null, tx)), "Toggle file tree", Some("change.tree"));
    let mut left = row().key("chg-toolbar-tree").h(BAR_H).px(BAR_PAD).gap(8.0).center_y().child(toggle);
    if v.has_picker() {
        left = left.child(row().key("chg-source").shrink().min_w(0.0).child(crate::commitpick::build_with(s, v, k, layer, SOURCE_WEIGHT)));
    }
    let figures_right = v.since_text().is_some();
    if !figures_right {
        left = left.child(row().key("space").grow(1.0).min_w(0.0).a11y_hidden()).child(totals(v, p));
    }
    left = match tree_w {
        Some(w) => left.w(left_cell(s, v, w)),
        None => left.pr(8.0),
    };
    // The diff's column: where the cursor is, in files, and what is still to do.
    let bits = Bits::of(v);
    let gone = folded(s, v, space);
    let mut right = row().key("chg-toolbar-diff").grow(1.0).min_w(0.0).h(BAR_H).px(BAR_PAD).gap(GAP).center_y();
    let nav = |key: &'static str, glyph: &'static rune::Icon, label: &'static str, to: &'static str, keys: &'static str| icon_button(p, key, glyph, &format!("{label} ({keys})"), 36.0, false).on_press_tx(move |s: &mut H, tx: &mut Tx| s.run("change.move", json!({ "to": to }), tx));
    if !gone.nav {
        right = right.child(nav("file-prev", &ic::ARROW_LEFT, "Previous file", "prev-file", "[")).child(nav("file-next", &ic::ARROW_RIGHT, "Next file", "next-file", "]"));
        right = right.child(text(bits.index.clone()).font(FONT.features("'tnum' 1")).color(p.muted).single_line().key("chg-index"));
    }
    // The snapshot's long source ("Since agent stopped") needs the width of the tree's column, so the totals stand here, after the index, instead of beside it.
    if figures_right {
        right = right.child(totals(v, p));
    }
    // A figure that is partial says so, as everywhere in the view: the warning mark is the caveat's.
    let nk = opencode_ui::palette::kit(p);
    // What the working tree is read against, where that is a snapshot ("since 14:02, when the agent stopped"), and a mark where a cap left something out.
    if let Some(words) = v.since_text() {
        let mut chip = row().key("change-since").gap(4.0).center_y().min_w(0.0).shrink().child(text(words).font(FONT).color(p.muted).truncate().min_w(0.0).shrink().key("change-since-text"));
        if let Some(what) = v.since_capped() {
            chip = chip.child(caveat::mark(nk, rundr_change::since::KEY_CAPPED, what));
        }
        right = right.child(chip);
    }
    for (key, what) in &bits.marks {
        right = right.child(caveat::mark(nk, *key, what.clone()));
    }
    if bits.unlisted > 0 {
        // Hiding is not reading: the hidden files are in every total. The chip says so, with a way to show them again ("N test files hidden · show").
        let n = bits.unlisted;
        let words = bits.hidden_words();
        let chip = row()
            .key("change-hidden-tests")
            .h(CONTROL_H)
            .px(6.0)
            .gap(4.0).radius(rundr_ui::tokens::radius::CONTROL)
            .center_y()
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label(format!("{words}. Show them"))
            .help(format!("{} (space h shows them)", rundr_change::caveat::hidden_tests(n)))
            .child(caveat::mark(nk, rundr_change::caveat::KEY_HIDDEN_TESTS, rundr_change::caveat::hidden_tests(n)))
            .child(text(words).font(FONT.features("'tnum' 1")).color(p.muted).single_line());
        right = right.child(rundr_ui::buttons::leaves_keys(chip.on_press_tx(|s: &mut H, tx: &mut Tx| s.run("change.option", json!({ "name": "tests", "value": "off" }), tx))));
    }
    // The counts that are to do something about sit beside the index, muted, and are buttons: "5 open" goes to the first thread that waits for an answer,
    // "2 notes" opens the notes of the change (also while it is open, with none).
    let link = |key: &'static str, words: String, tip: &'static str, on_press: Press<H>| {
        let b = row().key(key).h(CONTROL_H).px(6.0).radius(rundr_ui::tokens::radius::CONTROL).center_y().hover(p.hover).hover_motion(INSTANT, INSTANT).role("button").label(words.clone()).help(tip.to_owned()).child(text(words).font(FONT.features("'tnum' 1")).color(p.muted).single_line());
        rundr_ui::buttons::leaves_keys(b.on_press_tx(move |s: &mut H, tx: &mut Tx| on_press(s, tx)))
    };
    if !gone.counts {
        if bits.open > 0 {
            right = right.child(link("change-open-threads", format!("{} open", bits.open), "Go to the first thread that waits for an answer (] d)", Box::new(|s, tx| s.run("change.discussion", json!({ "to": "unresolved" }), tx))));
        }
        if let Some(words) = bits.notes.clone() {
            right = right.child(link("change-notes-trigger", words, "Notes of the change (space n)", Box::new(|s, tx| s.run("change.notes", serde_json::Value::Null, tx))));
        }
    }
    right = right.child(row().key("space").grow(1.0).min_w(0.0).a11y_hidden());
    // The groups are 12 apart (OpenCode's), the 8 of the row and 4 more.
    if !gone.fold {
        right = right.child(fold_group::<H>(p).mr(4.0));
    }
    if !gone.layout {
        right = right.child(layout_group(s, v, p).mr(4.0));
    }
    // The viewed toggle of the file being read.
    if let Some(f) = bits.at.filter(|_| !gone.viewed) {
        let on = v.tick(f) == Some(Tick::Viewed);
        let allowed = v.tick_allowed(f);
        let b = el()
            .key("change-viewed")
            .size(36.0, CONTROL_H).radius(rundr_ui::tokens::radius::CONTROL)
            .center()
            .fill(if on { p.success.alpha(0.18) } else { Color::TRANSPARENT })
            .hover(if on { p.success.alpha(0.28) } else { p.hover })
            .press(p.pressed)
            .hover_motion(INSTANT, INSTANT)
            .role("checkbox")
            .checked(on)
            .label(if on { "Viewed" } else { "Mark as viewed" })
            .help(if !allowed { "This file is not counted".to_owned() } else if on { "Viewed (M)".to_owned() } else { "Mark as viewed (M)".to_owned() })
            .child(icon(&ic::CHECK, 16.0).color(if on { p.success } else { p.icon }));
        let b = rundr_ui::buttons::leaves_keys(b);
        right = right.child(if allowed { b.on_press_tx(move |s: &mut H, tx: &mut Tx| s.change_tick(f, tx)) } else { b.opacity(0.5).inert() });
    }
    row().key("chg-toolbar").w_full().h(BAR_H).child(left).child(right)
}
