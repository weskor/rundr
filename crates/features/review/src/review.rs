//! Review in the Changes view, OpenCode's anatomy: the file tree beside the diff. Review has no bar of its own: its controls (the tree toggle, the source of the change and its
//! `+N −M`, previous and next file, where the cursor is, the expand-all and collapse-all pair, the layout, and the viewed toggle of the file being read) are the Changes
//! view's one bar (`app/src/change/header.rs`), after the mode switch; this file draws them ([`controls`]) and says how wide each is in each of its forms ([`parts`]), and
//! `rundr_change::bar` says which form each is drawn in at the width there is. Every control is an icon button of one height; every key is in a tooltip, nothing is printed under the diff.
//!
//! Below OpenCode's breakpoint (768 pt, `features/narrow`) the tree is not beside the diff but a sheet over it, which the toggle opens.

use crate::prelude::*;
use rundr_ui::tokens::ty;
use rundr_ui::tokens::border::Borders as _;
use rundr_ui::caveat;
use rundr_change::bar::{GAP, Id, Part, Plan};
use rundr_change::options::split_cramped;
use rundr_change::tree::{Pref, followed};
use rundr_ui::layout::bar::BAR_PAD;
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
    let dragged = s.change_ui(space).is_some_and(|c| c.tree_width.is_some());
    s.change_tree_width(v, space).map(|w| if !dragged && (w - rundr_change::tree::DEFAULT_W).abs() < 0.5 { TREE_W } else { w })
}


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

/// Review: the tree and the diff (its controls are the view's bar: [`controls`]).
pub fn build<H: ReviewHost>(s: &H, _cx: &mut Cx<H>, _k: &Kit, v: &CV<H>, space: &str) -> El {
    let p = crate::pal(s);
    let tree_w = tree_width(s, v, space);
    let mut body = row().key("chg-body").w_full().grow(1.0).min_h(0.0);
    if let Some(w) = tree_w {
        body = body.child(crate::treeview::column(s, v, p, space, w));
    }
    body = body.child(crate::diff::column(s, v, space, p));
    if let Some(w) = tree_w {
        body = body.child(tree_handle::<H>(space, w));
    }
    if sheet_open(s, v, space) {
        body = body.children(sheet(s, v, p, space));
    }
    // What became of the question just asked about lines (the notes carry their own status): one quiet line over the tree and the diff while it is going or unseen.
    let asked = v.sends.ask_news().map(|r| row().key("change-ask-result").w_full().px(BAR_PAD).py(4.0).rule_bottom(p.border).child(crate::sends::line::<H>(v, p, "ask-result", r)));
    col().key("chg-review").w_full().grow(1.0).min_h(0.0).children(asked).child(body)
}

/// OpenCode's `ResizeHandle` over the tree column's edge (`ui.panelSidebar`): a drag sets the width, between the tree's least and most; a double press gives the default back.
fn tree_handle<H: ReviewHost>(space: &str, width: f32) -> El {
    let (drag_space, reset_space) = (space.to_owned(), space.to_owned());
    rundr_ui::pane::edge_handle("change-tree-resize", width)
        .on_drag(move |s: &mut H, d: &mut rune::Drag, _tx: &mut Tx| match d.phase {
            rune::Phase::Down => d.data = width,
            rune::Phase::Move => s.change_ui_mut(&drag_space).tree_width = Some(rundr_change::tree::clamp_width(d.data + d.dx)),
            rune::Phase::Up => s.save_ui(),
        })
        .on_double_press(move |s: &mut H, _tx: &mut Tx| {
            s.change_ui_mut(&reset_space).tree_width = None;
            s.save_ui();
        })
}

/// The tree as a sheet over the diff's left edge, on a scrim that a press on closes it: the tree is the same column, 240 wide at most and never more
/// than what leaves the diff 56 pt to be seen at its right.
fn sheet<H: ReviewHost>(s: &H, v: &CV<H>, p: &'static Pal, space: &str) -> Vec<El> {
    let w = TREE_W.min((v.browse.tree.card_w - 56.0).max(200.0));
    let scrim = el().key("chg-tree-scrim").absolute(0.0, 0.0).w_full().h_full().fill(p.scrim).a11y_hidden().on_press(|s: &mut H, tx: &mut Tx| s.close_sheet(tx));
    let panel = col().key("chg-tree-sheet").role("dialog").label("Files").absolute(0.0, 0.0).h_full().fill(p.bg_base).elevate(p.overlay).on_press(|_: &mut H| {}).child(crate::treeview::column(s, v, p, space, w));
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

/// The change's totals, `+7 \u{2212}8`: 11 pt, in the words of what they count; a side that is 0 is left out (zero is not a change).
fn totals<V: ReviewViews>(v: &Change<V>, p: &Pal) -> El {
    let (adds, dels) = v.body.diff.files().iter().fold((0, 0), |(a, d), f| (a + f.additions(), d + f.deletions()));
    let c = rundr_ui::tokens::colors(p.dark);
    let font = ty::SMALL;
    // The first and the last digit's slot reach `overhang` past the figures; the row has that much padding and margin, so it lays out as the figures do and no box is wider than its parent.
    let hang = opencode_ui::odometer::overhang(font);
    row()
        .key("chg-totals")
        .gap(8.0)
        .px(hang)
        .mx(-hang)
        .center_y()
        .children((adds > 0).then(|| opencode_ui::odometer::odometer("adds", format!("+{adds}"), adds as f64, font, c.success_text)))
        .children((dels > 0).then(|| opencode_ui::odometer::odometer("dels", format!("\u{2212}{dels}"), dels as f64, font, c.danger_text)))
}

/// The width of [`totals`]: the figures and the 8 pt between them.
fn totals_w<V: ReviewViews>(v: &Change<V>) -> f32 {
    let (adds, dels) = v.body.diff.files().iter().fold((0, 0), |(a, d), f| (a + f.additions(), d + f.deletions()));
    let said = |words: &str| rune::text::measure(words, &[], ty::SMALL, None).0;
    let sides = [(adds > 0).then(|| said(&format!("+{adds}"))), (dels > 0).then(|| said(&format!("\u{2212}{dels}")))];
    sides.iter().flatten().sum::<f32>() + 8.0 * (sides.iter().flatten().count().saturating_sub(1)) as f32
}

/// What one half of a group is: its key, its icon, what it is called and its tooltip; whether it is the half that is on (`bg_base`), and whether it has room for its name after the icon.
struct Half<'a> {
    key: &'static str,
    glyph: &'static rune::Icon,
    label: &'a str,
    tip: String,
    /// The keys that do the same, drawn as caps in the tooltip.
    keys: &'a [&'a str],
    on: bool,
    /// The half cannot be had here (split with no room): drawn unavailable, with no wash under the pointer, and its tooltip is the reason alone.
    off: bool,
    words: bool,
}

/// One half of a group of `layer1`: its icon (a 40 pt box) and, where there is room (`words`), its name after it; `press` is what a press does.
fn half<H: ReviewHost>(p: &Pal, h: Half<'_>, press: impl Fn(&mut H, &mut Tx) + 'static) -> El {
    let Half { key, glyph, label, tip, keys, on, off, words } = h;
    let ink = |lit: Color, quiet: Color| if on { lit } else if off { p.icon_faint } else { quiet };
    let b = row()
        .key(key)
        .h(CONTROL_H).radius(rundr_ui::tokens::radius::CONTROL)
        .center()
        .gap(4.0)
        .px(if words { HALF_PAD } else { 12.0 })
        .fill(if on { p.bg_base } else { Color::TRANSPARENT })
        .box_shadow(rundr_ui::tokens::elevation::ring_out(if on { p.q.border_strong } else { Color::TRANSPARENT }))
        .hover(if on { p.bg_base } else if off { Color::TRANSPARENT } else { p.hover })
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label(label.to_owned())
        .help(tip)
        .child(icon(glyph, 16.0).color(ink(p.icon, p.icon_muted)))
        .children(words.then(|| text(label.to_owned()).font(FONT).color(if on { p.text } else { p.muted }).single_line().key("half-words")))
        .on_press(move |s: &mut H, tx: &mut Tx| press(s, tx));
    let b = if keys.is_empty() { b } else { rundr_ui::widgets::help_keys(b, keys.iter().copied()) };
    rundr_ui::buttons::member(b.focus_selected(on), p)
}

/// The side padding of a half that has its words, and what the icon and its gap take: a half's width is these and its words.
const HALF_PAD: f32 = 10.0;
const HALF_ICON: f32 = 16.0 + 4.0;

/// What a group of two halves takes, in icons alone (two 40 pt boxes) or with the words of each.
fn group_w(words: Option<(&str, &str)>) -> f32 {
    words.map_or(80.0, |(a, b)| 4.0 * HALF_PAD + 2.0 * HALF_ICON + said(a) + said(b))
}

/// Two halves in one group of `layer1` (members of the bar's roving toolbar, `change::header`) under a 0.5 pt `border` ring outside it and, on the half that is on, a `border_strong` one (OpenCode's `ui.segmented`).
fn group(p: &Pal, key: &'static str, label: &'static str, a: El, b: El) -> El {
    row().key(key).h(CONTROL_H).radius(rundr_ui::tokens::radius::CONTROL).fill(p.layer1).box_shadow(rundr_ui::tokens::elevation::ring_out(p.border)).label(label).child(a).child(b)
}

/// Expand all and collapse all: every range of unchanged lines open, or folded again (`z R`, `z M`).
fn fold_group<H: ReviewHost>(p: &Pal, words: bool) -> El {
    group(
        p,
        "change-fold",
        "Unchanged lines",
        half(p, Half { key: "fold-expand", glyph: &ic::EXPAND, label: "Expand all", tip: "Open every range of unchanged lines".to_owned(), keys: &["z", "R"], on: false, off: false, words }, |s: &mut H, tx: &mut Tx| s.fold_every_range(true, tx)),
        half(p, Half { key: "fold-collapse", glyph: &ic::COLLAPSE, label: "Collapse all", tip: "Fold every range of unchanged lines".to_owned(), keys: &["z", "M"], on: false, off: false, words }, |s: &mut H, tx: &mut Tx| s.fold_every_range(false, tx)),
    )
}

/// Unified and split; the half that is on is `bg_base`: the layout that is drawn, which is the person's choice where there is room for it.
fn layout_group<H: ReviewHost>(s: &H, v: &CV<H>, p: &Pal, words: bool) -> El {
    let _ = s;
    let now = if v.drawn_split() { ChangeLayout::Split } else { ChangeLayout::Unified };
    let cramped = v.split_no_room();
    let side = |key: &'static str, glyph: &'static rune::Icon, label: &'static str, what: &'static str, which: ChangeLayout, name: &'static str| {
        // A layout the panel has no room for is drawn unavailable: no wash under the pointer, and its tooltip is the reason alone.
        let off = which == ChangeLayout::Split && cramped;
        let (tip, keys): (String, &[&str]) = if off { (split_cramped(v.body.diff_w), &[]) } else { (what.to_owned(), &["space", "v"]) };
        half(p, Half { key, glyph, label, tip, keys, on: now == which, off, words }, move |s: &mut H, tx: &mut Tx| s.run("change.option", json!({ "name": "layout", "value": name }), tx))
    };
    group(p, "change-layout", "Layout", side("layout-unified", &ic::UNIFIED, "Unified", "One column: removed lines above the added", ChangeLayout::Unified, "unified"), side("layout-split", &ic::SPLIT, "Split", "Two columns: before beside after", ChangeLayout::Split, "split"))
}

/// What the bar says of the diff that is not a control: the index, the marks, the counts that are links.
pub struct Bits {
    at: Option<usize>,
    /// Where the cursor is among the files that count (`1/4`), none while it stands on a file that is not counted, and the viewed count (`2 of 4 viewed`), the one figure that
    /// never gives way: its position goes first. Both are of [`rundr_change::count::FileCount`], the one count of files.
    position: Option<String>,
    viewed_words: String,
    /// The figure of it alone (`2 of 4`): what the bar says where there is no room for the word.
    figure: String,
    /// What the count leaves out (`2 not counted (Cargo.lock, legacy.rs)`), the index's tooltip.
    not_counted: Option<String>,
    /// What the figure leaves out, as the marks beside it say (see [`rundr_change::caveat::figure_marks`]): the whitespace-only lines left out of the totals while whitespace
    /// changes are hidden, the uncommitted changes' coverage that does not carry into commits, the lines carried over a refresh.
    marks: Vec<(&'static str, String)>,
    /// The test files that are not listed.
    unlisted: usize,
    open: usize,
    notes: Option<String>,
}

const FONT: rune::TextStyle = ty::SMALL;

impl Bits {
    pub fn of<V: ReviewViews>(v: &Change<V>) -> Bits {
        let at = followed(&v.body.rows, v.nav.cursor, &v.nav.visible);
        // The position is among the files that count, hidden test files included: hiding is not reading, so the figures keep every file (`2 of 10 viewed`), and a position of `3/8` beside them would
        // be a second count. The cursor can only stand on a listed file, so its position may skip the ones that are hidden.
        let unlisted = v.hidden_files();
        let count = v.file_count();
        let counted: Vec<usize> = (0..v.body.diff.files().len()).filter(|f| !count.not_counted.iter().any(|p| p == v.body.diff.files()[*f].path())).collect();
        let position = at.and_then(|f| counted.iter().position(|x| *x == f)).map(|i| format!("{}/{}", i + 1, counted.len()));
        let notes = v.listed_notes().len();
        let notes = (notes > 0 || matches!(v.writing.panel, rundr_change::layers::Panel::Notes { .. })).then(|| match notes {
            0 => "Notes".to_owned(),
            1 => "1 note".to_owned(),
            n => format!("{n} notes"),
        });
        let sum = v.reading.cover.summary();
        let marks = rundr_change::caveat::figure_marks(&rundr_change::caveat::Figure { local_tree: v.is_local_tree(), whitespace: if v.body.hide_ws { sum.excluded } else { 0 }, carried: v.reading.cover.carried_in_figure() });
        Bits { at, position, viewed_words: count.viewed_words(), figure: count.figure(), not_counted: count.not_counted_words(), marks, unlisted: unlisted.len(), open: v.all_ref().discuss.unresolved(), notes }
    }

    /// The bar's viewed figure (`2 of 4 viewed`): the one count of files, written the same at every width.
    pub fn viewed_words(&self) -> &str {
        &self.viewed_words
    }

    /// The bar's position (`3/10`): where the cursor is among the files that count, none while it stands on one that is not counted.
    pub fn position(&self) -> Option<&str> {
        self.position.as_deref()
    }

    /// The words of the chip that says how many test files are hidden.
    fn hidden_words(&self) -> String {
        format!("{} {} hidden", self.unlisted, if self.unlisted == 1 { "test file" } else { "test files" })
    }
}

/// The words of the way back to the step Review was opened from (`w`), where there is one: after "Open in Review" from a step or from the page of the rest.
fn back_words<V: ReviewViews>(v: &Change<V>) -> Option<String> {
    Some(match v.lesson.back? {
        rundr_change::Back::Step(n) => format!("Back to step {}", n + 1),
        rundr_change::Back::Rest => "Back to the rest".to_owned(),
    })
}

/// The way back, a ghost text button after the controls (`w` does the same).
fn back<H: ReviewHost>(p: &Pal, label: String) -> El {
    let b = row()
        .key("step-back")
        .h(24.0)
        .px(8.0).radius(rundr_ui::tokens::radius::CONTROL)
        .center()
        .shrink()
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label(label.clone())
        .child(text(label).font(opencode_ui::style::UI_MED).color(p.muted).single_line());
    rundr_ui::buttons::member(rundr_ui::widgets::tip_keys_only(b, ["w"], false), p).on_press(|s: &mut H, tx: &mut Tx| s.run("change.mode", json!({ "mode": "walkthrough" }), tx))
}

/// The width of a piece of text in the bar's small type.
fn said(words: &str) -> f32 {
    said_in(FONT, words)
}

fn said_in(font: rune::TextStyle, words: &str) -> f32 {
    rune::text::measure(words, &[], font, None).0
}

/// The space between the index (`1/4`) and the viewed count.
const INDEX_GAP: f32 = 8.0;

/// What Review's controls take in the bar in each of their forms (`rundr_change::bar::Id` says what the levels are), and the width of what does not give way: the tree toggle, the
/// marks and the room the source's name has at least. Every width has the gap before it.
pub fn parts<H: ReviewHost>(_s: &H, v: &CV<H>) -> (Vec<Part>, f32) {
    let bits = Bits::of(v);
    let mut counts = 0.0;
    if bits.open > 0 {
        counts += GAP + 12.0 + said(&format!("{} waiting", bits.open));
    }
    if let Some(n) = &bits.notes {
        counts += GAP + 12.0 + said(n);
    }
    let mut parts = vec![
        Part::new(Id::Totals, &[GAP + totals_w(v), 0.0]),
        Part::new(Id::Nav, &[GAP + 36.0 + GAP + 36.0, 0.0]),
        // The viewed count is the one figure that never gives way: its position goes first, the arrows after, its word last (its tooltip says it).
        Part::new(Id::Index, &[GAP + bits.position.as_ref().map_or(0.0, |n| said_in(ty::COUNT, n) + INDEX_GAP) + said(&bits.viewed_words), GAP + said(&bits.viewed_words), GAP + said(&bits.figure)]),
        Part::new(Id::Fold, &[GAP + 4.0 + group_w(Some(("Expand all", "Collapse all"))), GAP + 4.0 + group_w(None), 0.0]),
        Part::new(Id::Layout, &[GAP + 4.0 + group_w(Some(("Unified", "Split"))), GAP + 4.0 + group_w(None), 0.0]),
    ];
    if v.has_picker() {
        parts.push(Part::new(Id::Source, &[GAP + crate::commitpick::natural_w(v).min(SOURCE_MAX), GAP + crate::commitpick::ICON_W]));
    }
    if counts > 0.0 {
        parts.push(Part::new(Id::Counts, &[counts, 0.0]));
    }
    if bits.unlisted > 0 {
        parts.push(Part::new(Id::Hidden, &[GAP + 12.0 + 4.0 + rundr_ui::caveat::SIZE + said(&bits.hidden_words()), GAP + 12.0 + rundr_ui::caveat::SIZE]));
    }
    if bits.at.is_some() {
        parts.push(Part::new(Id::Viewed, &[GAP + 36.0 + 4.0 + said(&viewed_words(false)), GAP + 36.0, 0.0]));
    }
    if let Some(words) = back_words(v) {
        parts.push(Part::new(Id::Back, &[GAP + 16.0 + rune::text::measure(&words, &[], opencode_ui::style::UI_MED, None).0, 0.0]));
    }
    // The tree toggle (36) and the marks do not give way. The bar adds the switch, the menu and the notices' least.
    // What a snapshot's source is read against ("since 14:02, when the agent stopped") takes what is left and is cut with an ellipsis: it is held at least this much.
    let fixed = GAP + 36.0 + if bits.marks.is_empty() { 0.0 } else { GAP + rundr_ui::caveat::SIZE + 4.0 + said(&caveat_word(&bits.marks)) } + if v.since_capped().is_some() { GAP + rundr_ui::caveat::SIZE } else { 0.0 };
    (parts, fixed)
}

/// What the viewed toggle says where the bar has room for words.
fn viewed_words(on: bool) -> String {
    if on { "Viewed" } else { "Mark as viewed" }.to_owned()
}

/// The word of the caveat chip: the one caveat's own, or how many there are.
fn caveat_word(marks: &[(&'static str, String)]) -> String {
    match marks {
        [(key, _)] => rundr_change::caveat::short(key).to_owned(),
        [(key, _), rest @ ..] => format!("{} \u{b7} {} more", rundr_change::caveat::short(key), rest.len()),
        [] => String::new(),
    }
}

/// The most the source's name is counted at: a long subject is cut with an ellipsis before the bar gives anything else up.
const SOURCE_MAX: f32 = 220.0;

/// Review's controls in the bar, as `plan` says, in two runs: the first goes after the mode switch (the tree toggle, the source and its totals, the arrows and the index, the
/// marks and chips), the second at the right (the expand and collapse pair, the layout pair, the viewed toggle). `layer` takes the source's popover.
pub struct Controls {
    pub lead: Vec<El>,
    pub trail: Vec<El>,
}

pub fn controls<H: ReviewHost>(s: &H, k: &Kit, v: &CV<H>, space: &str, p: &Pal, plan: &Plan, layer: &mut Vec<El>) -> Controls {
    let shown = tree_width(s, v, space).is_some() || sheet_open(s, v, space);
    let toggle = rundr_settings::keys::tip_keys(s.keymap(), rundr_ui::buttons::member(icon_button(p, "change-tree-toggle", &opencode_ui::panel_chrome::FILETREE, "Toggle file tree", 36.0, shown), p).on_press(|s: &mut H, tx: &mut Tx| s.run("change.tree", serde_json::Value::Null, tx)), "Toggle file tree", Some("change.tree"));
    let bits = Bits::of(v);
    let mut lead = vec![toggle];
    if v.has_picker() {
        let icon_only = plan.level(Id::Source) == 1;
        let source = row().key("chg-source").ml(-crate::commitpick::LEAD).min_w(0.0).child(crate::commitpick::build_with(s, v, k, layer, icon_only));
        lead.push(if icon_only { source } else { source.shrink() });
    }
    if plan.shown(Id::Totals) {
        lead.push(totals(v, p));
    }
    let nav = |key: &'static str, glyph: &'static rune::Icon, label: &'static str, to: &'static str, keys: &'static str| rundr_ui::buttons::member(rundr_ui::widgets::help_keys(icon_button(p, key, glyph, label, 36.0, false), [keys]), p).on_press(move |s: &mut H, tx: &mut Tx| s.run("change.move", json!({ "to": to }), tx));
    // The viewed figure is the one that never gives way, and its words are its name at every width (`.label`): its run says them while there is room (`2 of 4 viewed`), only the count at the last step
    // (`2 of 4`; the tooltip says the words), and where the index fits, its position stands before it as its own run, `1/4  2 of 4 viewed`.
    let mut index = row()
        .key("chg-index")
        .gap(INDEX_GAP)
        .center_y()
        .children(bits.position.clone().filter(|_| plan.level(Id::Index) == 0).map(|n| text(n).font(ty::COUNT).color(p.muted).single_line().key("chg-position")))
        .child(text(if plan.level(Id::Index) < 2 { bits.viewed_words.clone() } else { bits.figure.clone() }).font(FONT).color(p.muted).single_line().key("chg-viewed-count"));
    // The files that are in the tree and not in the count are said where a person would wonder.
    let help = match (bits.not_counted.clone(), plan.level(Id::Index) == 2) {
        (Some(w), true) => Some(format!("{}. {w}", bits.viewed_words)),
        (Some(w), false) => Some(w),
        (None, true) => Some(bits.viewed_words.clone()),
        (None, false) => None,
    };
    index = index.label(match &bits.not_counted {
        Some(w) => format!("{}. {w}", bits.viewed_words),
        None => bits.viewed_words.clone(),
    });
    if let Some(w) = help {
        index = index.help(w);
    }
    // The arrows hug the index: one unit, `\u{2190} 1/4  2 of 4 viewed \u{2192}`.
    if plan.shown(Id::Nav) {
        lead.push(row().key("chg-nav").gap(2.0).center_y().child(nav("file-prev", &ic::ARROW_LEFT, "Previous file", "prev-file", "[")).child(index).child(nav("file-next", &ic::ARROW_RIGHT, "Next file", "next-file", "]")));
    } else {
        lead.push(index);
    }
    // A figure that is partial says so, as everywhere in the view: the caveat's mark, quiet (it does not need the person).
    // A snapshot's time is in the source's name; a mark stands where a cap left something out of it.
    if let Some(what) = v.since_capped() {
        lead.push(row().key("change-since").child(caveat::quiet(p.icon_muted, rundr_change::since::KEY_CAPPED, what)));
    }
    // One chip for what the figure leaves out: a warning mark and a short word ("Whitespace hidden", "2 caveats"); its tooltip says each in full.
    if !bits.marks.is_empty() {
        let tip = bits.marks.iter().map(|(_, what)| what.as_str()).collect::<Vec<_>>().join("\n");
        lead.push(row().key("change-caveats").gap(4.0).center_y().child(caveat::quiet(p.icon_muted, bits.marks[0].0, tip)).child(text(caveat_word(&bits.marks)).font(FONT).color(p.muted).single_line()));
    }
    if bits.unlisted > 0 {
        // Hiding is not reading: the hidden files are in every total. The chip says so, with a way to show them again ("N test files hidden · show").
        let n = bits.unlisted;
        let words = bits.hidden_words();
        let mut chip = row()
            .key("change-hidden-tests")
            .h(CONTROL_H)
            .px(6.0)
            .gap(4.0).radius(rundr_ui::tokens::radius::CONTROL)
            .center_y()
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label(format!("{words}. Show them"))
            .help(rundr_change::caveat::hidden_tests(n))
            .child(caveat::quiet(p.icon_muted, rundr_change::caveat::KEY_HIDDEN_TESTS, rundr_change::caveat::hidden_tests(n)));
        if plan.shown(Id::Hidden) {
            chip = chip.child(text(words).font(FONT).color(p.muted).single_line());
        }
        lead.push(rundr_ui::buttons::member(rundr_ui::widgets::help_keys(chip, ["space", "h"]), p).on_press(|s: &mut H, tx: &mut Tx| s.run("change.option", json!({ "name": "tests", "value": "off" }), tx)));
    }
    if plan.shown(Id::Back) && let Some(words) = back_words(v) {
        lead.push(back::<H>(p, words));
    }
    // The counts that are to do something about sit beside the index, muted, and are buttons: "5 waiting" goes to the first thread that waits for an answer,
    // "2 notes" opens the notes of the change (also while it is open, with none).
    let link = |key: &'static str, words: String, tip: &'static str, keys: &'static [&'static str], on_press: Press<H>| {
        let b = row().key(key).h(CONTROL_H).px(6.0).radius(rundr_ui::tokens::radius::CONTROL).center_y().hover(p.hover).hover_motion(INSTANT, INSTANT).role("button").label(words.clone()).help(tip.to_owned()).child(text(words).font(FONT).color(p.muted).single_line());
        rundr_ui::buttons::member(rundr_ui::widgets::help_keys(b, keys.iter().copied()), p).on_press(move |s: &mut H, tx: &mut Tx| on_press(s, tx))
    };
    if plan.shown(Id::Counts) {
        if bits.open > 0 {
            lead.push(link("change-open-threads", format!("{} waiting", bits.open), "Go to the first thread that waits for an answer", &["]", "d"], Box::new(|s, tx| s.run("change.discussion", json!({ "to": "unresolved" }), tx))));
        }
        if let Some(words) = bits.notes.clone() {
            lead.push(link("change-notes-trigger", words, "Notes of the change", &["space", "n"], Box::new(|s, tx| s.run("change.notes", serde_json::Value::Null, tx))));
        }
    }
    let mut trail = Vec::new();
    // The groups are 12 apart (OpenCode's), the 8 of the row and 4 more.
    if plan.level(Id::Fold) < 2 {
        trail.push(fold_group::<H>(p, plan.level(Id::Fold) == 0).mr(4.0));
    }
    if plan.level(Id::Layout) < 2 {
        trail.push(layout_group(s, v, p, plan.level(Id::Layout) == 0).mr(4.0));
    }
    // The viewed toggle of the file being read.
    if let Some(f) = bits.at.filter(|_| plan.level(Id::Viewed) < 2) {
        let on = v.tick(f) == Some(Tick::Viewed);
        let allowed = v.tick_allowed(f);
        // Where there is room the toggle says what it does, beside its check; without it, the words and the key are the tooltip.
        let words = plan.shown(Id::Viewed).then(|| viewed_words(on));
        let words_on = words.is_some();
        let b = row()
            .key("change-viewed")
            .h(CONTROL_H).radius(rundr_ui::tokens::radius::CONTROL)
            .center()
            .gap(4.0)
            .px(if words.is_some() { 8.0 } else { 10.0 })
            .hover(p.hover)
            .press(p.pressed)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label(if on { "Viewed" } else { "Mark as viewed" })
            .child(icon(&ic::CHECK, 16.0).color(if on { p.accent } else { p.icon }))
            .children(words.map(|w| text(w).font(FONT).color(if on { p.text } else { p.muted }).single_line().key("viewed-words")));
        // Where the words are on it the tooltip is the key alone; without them, the words and the key.
        let b = if !allowed {
            b.help("This file is not counted")
        } else if words_on {
            rundr_ui::widgets::tip_keys_only(b, ["M"], false)
        } else {
            rundr_ui::widgets::help_keys(b.help(viewed_words(on)), ["M"])
        };
        let b = rundr_ui::buttons::member(b, p);
        trail.push(if allowed { b.on_press(move |s: &mut H, tx: &mut Tx| s.change_tick(f, tx)) } else { b.opacity(0.5).inert() });
    }
    // The bar's controls after the switch are one roving group: one Tab stop, ← and → between them.
    let lead = vec![rundr_ui::roving::toolbar(row().key("chg-lead").gap(GAP).center_y().shrink().min_w(0.0).children(lead), "Changes bar")];
    Controls { lead, trail }
}
