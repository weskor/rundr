//! Drawing the Change view: a header (the change, its commit count, the mode switch, the coverage figure), the diff
//! rows (or, in Walkthrough mode, [`super::player`]'s lesson) or a plain state (loading, empty, failed, another machine), the search input and a footer
//! with the keys typed so far. Kit tokens and components only; the rows are this view's own (see the module docs of
//! `change`), drawn the way the kit's diff view draws its own: a virtual list, a gutter of two line numbers and a bar,
//! syntax colours under word changes, one line per row with the code scrolling sideways under a held gutter.

use super::layout::{self, COUNT_GAP, COUNTS_END, GAP, ICON, NUMBER_PAD, SLOT, TEXT_PAD, TICK_MARGIN, TRAIL, band, control, space, ty};
use super::rows::{self, Row};
use super::splitrow;
use super::steps::Check;
use super::{ChangeView, Load, Mode, Open};
use crate::state::Rundr;
use crate::views;
use crate::icons;
use crate::settings::{ChangeStyle, WalkLayout};
use rune::{Anim, Color, Cursor, Cx, El, GrowthSpec, Key, KeyEvent, ScrollSpec, Span, TextStyle, Transition, Tx, col, el, icon, rich, row, text};
use rune_kit::diff::{EXPAND_STEP, FileDiff, FileStatus, LineKind, Side};
use rune_kit::syntax::SyntaxTheme;
use rune_kit::shell::SidebarHeader;
use rune_kit::{Button, ButtonVariant, Checkbox, ControlSize, IconButton, IconButtonVariant, Kit, TextInput};
use rundr_explain::coverage::Tick;
use rundr_explain::whitespace::Ws;
use rune_theme_opencode::icons as ic;
use std::borrow::Cow;
use std::ops::Range;

pub(super) const LINE_H: f32 = layout::row::CODE;
pub(super) const FILE_H: f32 = layout::row::FILE;
pub(super) const BAR_H: f32 = layout::row::LIST;
/// The width of one character of the code's font (the font is monospaced): what columns are counted in.
pub(super) const ADV: f32 = 0.6 * ty::CODE_SIZE;
pub(super) const NOTE_H: f32 = layout::row::TALL;
/// The steps rail.
pub(super) const RAIL_W: f32 = layout::PANEL_W;
/// Where the content of a row of a side panel (the rail's step, the tree's file) starts inside its fill: the fill is inset `space::SM` from the panel's edge
/// and the content is on the card's glyph line, `space::INSET`.
pub(super) const PANEL_ROW_PAD: f32 = space::LINE;
/// The height of a badge, as the kit's `Badge` draws it.
pub(super) const BADGE_H: f32 = layout::icon::REGULAR;

/// The key of a step's row in the rail: what the rail scrolls to, and what a script finds it by.
pub fn step_key(n: usize) -> String {
    format!("step-{n}")
}

/// The key of a row's element: what the list scrolls to, and what a script finds a row by.
pub fn row_key(row: Row) -> String {
    match row {
        Row::File(f) => format!("f{f}"),
        Row::Note(f) => format!("f{f}.note"),
        Row::Bar { f, gap } => format!("f{f}.g{gap}"),
        Row::Ctx { f, old, .. } => format!("f{f}.c{old}"),
        Row::Hunk { f, h } => format!("f{f}.h{h}"),
        Row::Ws { f, h } => format!("f{f}.h{h}.ws"),
        Row::Line { f, h, i } => format!("f{f}.h{h}.l{i}"),
        Row::Saved { f, h, n } => format!("f{f}.h{h}.n{n}"),
        Row::Thread { f, h, t } => format!("f{f}.h{h}.t{t}"),
        Row::Compose { f, h } => format!("f{f}.h{h}.compose"),
        Row::Code { no } => format!("code{no}"),
        Row::HiddenTests { .. } => "hidden-tests".to_owned(),
    }
}

/// The key of the composer's text field: what focus goes to when `c` opens it.
pub const COMPOSE_INPUT: &str = "change-note-input";
/// The key of the repository search's text field.
pub const GREP_INPUT: &str = "change-grep-input";

/// The key of a result row of the repository search (an index into its grouped rows).
pub fn grep_row_key(n: usize) -> String {
    format!("grep-row-{n}")
}

/// Colours and type, from the kit's palette so themes restyle them.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub(super) font: TextStyle,
    /// The weight a file's name is in; its directory is `dir`.
    pub(super) label: TextStyle,
    pub(super) dir: TextStyle,
    pub(super) small: TextStyle,
    /// The status words of a file's row ("Added", "Renamed", "collapsed", "not counted"): the kit's small proportional face, all in `faint`.
    pub(super) word: TextStyle,
    pub(super) adv: f32,
    pub(super) bg: Color,
    pub(super) text: Color,
    pub(super) muted: Color,
    pub(super) faint: Color,
    /// Every icon of column A, in every state: the kit's base icon colour (`icon_muted` is too dim on a file's tinted header).
    pub(super) icon: Color,
    pub(super) border: Color,
    pub(super) header_bg: Color,
    pub(super) hover: Color,
    pub(super) add: Tints,
    pub(super) del: Tints,
    pub(super) gap_bg: Color,
    pub(super) cursor: Color,
    pub(super) cursor_gutter: Color,
    pub(super) cursor_bar: Color,
    pub(super) hit: Color,
    pub(super) hit_here: Color,
    /// The thin mark of a line that has been seen, and the colour of what is viewed: a check.
    pub(super) seen: Color,
    pub(super) read: Color,
    pub(super) check: &'static rune::Icon,
    pub(super) syntax: SyntaxTheme,
    /// How added and removed lines are marked (`settings.json`'s `change_style`) and the width of the first column it gives the grid.
    pub(super) style: ChangeStyle,
    pub(super) bar: f32,
    /// Long lines wrap inside the text column (the Diff options' "Wrap lines"): the rows are as tall as their text, and nothing scrolls sideways.
    pub(super) wrap: bool,
    /// How far a split row's text is shifted sideways (`z l`, `z h`), in points: the same for both halves of every row.
    pub(super) xscroll: f32,
    /// The width of the old half's text cell of a split row, with its padding, in whole points; 0 until the first layout, when both halves share
    /// what the row has.
    pub(super) half: f32,
    /// The rows of the diff are in the split layout: column B holds one line-number cell (the old side's) and a line of code is two halves.
    pub(super) split: bool,
    /// The hue of the selection and of a line's note mark; the selection washes a line and its gutter by the two shares.
    pub(super) accent: Color,
    pub(super) select: (f32, f32),
    /// What a saved note and the composer sit on.
    pub(super) card: Color,
    /// The edge of a thread's card: the kit's strong border, so a thread that waits for an answer is marked without a hue.
    pub(super) edge: Color,
    /// The text of the "Updated" mark (the kit's warning step) and its fill and outline: the only warning hue besides the caveat marks.
    pub(super) warn: Color,
    /// The kit's warning fill and outline, and the face of its `Badge`: what the "Changed" badge is drawn with.
    pub(super) warn_fill: Color,
    pub(super) warn_border: Color,
    pub(super) badge: TextStyle,
    pub(super) info: Color,
    /// The kit's radii, for the rows (a `Look` is built from the kit and has no other way to its tokens).
    pub(super) radius: rune_kit::Radius,
}

#[derive(Clone, Copy)]
pub(super) struct Tints {
    pub(super) line: Color,
    pub(super) gutter: Color,
    pub(super) word: Color,
    pub(super) number: Color,
    pub(super) bar: Color,
    pub(super) count: Color,
}

impl Look {
    pub(super) fn new(k: &Kit, style: ChangeStyle) -> Look {
        let c = &k.c;
        let bg = c.bg_base;
        let dark = k.dark;
        let tints = |hue: Color, fg: Color| Tints {
            line: tint(bg, hue, if dark { 0.13 } else { 0.1 }),
            gutter: tint(bg, hue, if dark { 0.2 } else { 0.17 }),
            word: tint(bg, hue, if dark { 0.32 } else { 0.27 }),
            number: tint(c.text_muted, hue, 0.7),
            bar: hue,
            count: fg,
        };
        let font = ty::code(k);
        Look {
            font,
            label: ty::row_title(k, true),
            dir: ty::row_title(k, false),
            small: ty::list_code(k),
            word: ty::caption(k),
            adv: ADV,
            bg,
            text: c.text_base,
            muted: c.text_muted,
            faint: c.text_faint,
            icon: c.icon_base,
            border: c.border_weak,
            header_bg: c.layer_01,
            hover: k.alpha(c.text_base, if dark { 0.06 } else { 0.035 }),
            add: tints(c.success.icon, c.success.fg),
            del: tints(c.danger.icon, c.danger.fg),
            gap_bg: tint(bg, c.info.icon, if dark { 0.1 } else { 0.06 }),
            cursor: tint(bg, c.info.icon, if dark { 0.2 } else { 0.14 }),
            cursor_gutter: tint(bg, c.info.icon, if dark { 0.32 } else { 0.26 }),
            cursor_bar: c.border_focus,
            hit: tint(bg, c.warning.icon, if dark { 0.4 } else { 0.35 }),
            hit_here: tint(bg, c.warning.icon, if dark { 0.75 } else { 0.7 }),
            seen: k.alpha(c.text_base, 0.55),
            read: c.success.icon,
            check: k.glyph.check_small,
            // Plain identifiers take the text's own ink: the kit's variable colour is a step toward `text_contrast`, which is lighter than the keywords in the light theme.
            syntax: SyntaxTheme::from_kit(k).with(rune_kit::syntax::Syntax::Variable, c.text_base),
            style,
            bar: layout::bar_w(style),
            wrap: false,
            xscroll: 0.0,
            half: 0.0,
            split: false,
            accent: c.icon_accent,
            select: if dark { (0.24, 0.38) } else { (0.2, 0.32) },
            card: c.layer_01,
            edge: c.border_strong,
            // The text of the "Updated" mark is the kit's darker warning step (`icon`): `fg` is too pale for text on the warning fill in the light theme.
            // Warning yellow is for caveat marks and "Updated" only (design rule 3); a thread's bubble, a file's status letter and "Look closely" are neutral.
            warn: c.warning.icon,
            warn_fill: c.warning.bg,
            warn_border: c.warning.border,
            badge: TextStyle { line_height: 11.0, ..k.ty.small_medium },
            info: c.info.fg,
            radius: k.radius,
        }
    }

    /// How many line-number cells column B holds on the rows that span both sides, and so where column C starts.
    pub(super) fn cells(&self) -> u32 {
        if self.split { layout::CELLS_SPLIT } else { layout::CELLS_UNIFIED }
    }

    pub(super) fn tints(&self, kind: LineKind) -> Option<&Tints> {
        match kind {
            LineKind::Added => Some(&self.add),
            LineKind::Removed => Some(&self.del),
            LineKind::Context => None,
        }
    }
}

/// `t` of the way from `base` toward `hue` in OKLab, as the kit's own diff view washes its tints: a quiet change that keeps
/// `base`'s lightness close in both themes.
fn tint(base: Color, hue: Color, t: f32) -> Color {
    let [a, b] = [base.to_oklab(), hue.to_oklab()];
    Color::from_oklab([0, 1, 2, 3].map(|i| if i == 3 { a[3] } else { a[i] + (b[i] - a[i]) * t }))
}

/// The view for the selected space, in place of the panes. `layer` takes what floats over it: the panels and the file picker.
pub fn build(s: &Rundr, _cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let space = s.change_front().unwrap_or_default().to_owned();
    let v = s.changes.get(&space);
    let body = match v {
        None if s.change_is_remote(&space) => state(k, "change-remote", "Changes are read on this computer only", "This space lives on another machine, where rundr cannot read its repository.", false, Some(close_action(k))),
        None => state(k, "change-loading", "Loading the change\u{2026}", LOADING, true, Some(close_action(k))),
        // The request and the commits on one page: it needs no diff, so it shows whatever state the change is in.
        Some(v) if v.mode == Mode::Overview => super::overview_view::build(s, v, k, &space, layer),
        Some(v) => match &v.load {
            Load::Loading => state(k, "change-loading", "Loading the change\u{2026}", LOADING, true, Some(close_action(k))),
            Load::Failed(message) => {
                // What can be done about it: read again (the one accent of the screen), or leave.
                let again = Button::new("Try again").control_size(ControlSize::Regular).variant(ButtonVariant::Contrast).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.open", serde_json::Value::Null, tx)).build(k).key("change-try-again");
                let actions = row().key("change-failed-actions").gap(space::SM).child(leaves_keys(again)).child(close_action(k));
                state(k, "change-failed", "Can\u{2019}t read this change", message, false, Some(actions))
            }
            Load::Empty => {
                let (title, detail) = if v.is_commit() {
                    ("No changes in this commit".to_owned(), "It changes no file against its first parent.".to_owned())
                } else if v.is_worktree() {
                    (super::uncommitted::CLEAN.to_owned(), "Nothing on disk differs from the last commit. Edits show here as they are made.".to_owned())
                } else {
                    empty_copy(v.change.as_ref().and_then(|ch| ch.against.as_deref()))
                };
                // Nothing committed, but edits on disk: they are one press away.
                let actions = (v.on_range() && v.all_ref().worktree.dirty().is_some()).then(|| {
                    let show = Button::new("Show uncommitted changes").control_size(ControlSize::Regular).variant(ButtonVariant::Neutral).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.commit", serde_json::json!({ "to": "worktree" }), tx)).build(k).key("change-empty-uncommitted");
                    row().key("change-empty-actions").child(leaves_keys(show))
                });
                state(k, "change-empty", &title, &detail, false, actions)
            }
            Load::Ready if v.mode == Mode::Walkthrough && !v.on_range() => super::commitpick::walkthrough_card(v, k),
            Load::Ready if v.mode == Mode::Walkthrough => super::player::build(s, v, k, &space),
            Load::Ready => review(s, v, k, &space),
        },
    };
    let mut card = col().key("change-card").w_full().grow(1.0).min_h(0.0).radius(k.radius.lg).clip_rounded(k.radius.lg).fill(c.bg_base).border(1.0, c.border_weak);
    let card_space = space.clone();
    card = card.on_layout_tx(move |s: &mut Rundr, r: [f32; 4], tx: &mut Tx| s.change_card_laid_out(&card_space, r[2], tx));
    let [head, subbar] = super::header::build(s, v, k, layer);
    // The sub-bar is drawn from the first frame, in every mode and state (loading, failed and generating too: empty there, or with the mode's figure), so the
    // body's top is the same y whatever the view is showing and nothing drops when the change arrives.
    card = card.child(head).child(subbar).child(el().key("change-rule").w_full().h(space::HAIR).fill(c.border_weak));
    // A run going on, while the player or Review is in front (the empty states' card shows it itself).
    if let Some(strip) = v.filter(|v| v.ready_to_read() && !v.all_ref().gen_in_card()).and_then(|v| super::genview::running_strip(v.all_ref(), k)) {
        card = card.child(strip);
    }
    // What a run that failed its checks left, in Walkthrough mode, over the card of the walkthrough it did not replace.
    if let Some(notice) = v.filter(|v| v.ready_to_read() && v.mode == Mode::Walkthrough && v.on_range() && !v.generation.running()).and_then(|v| super::genview::notice(v, k)) {
        card = card.child(notice).child(el().key("generate-notice-rule").w_full().h(space::HAIR).fill(c.border_weak));
    }
    card = card.child(body);
    // Where the card is too narrow for the rail, the steps are a dropdown of the strip's "Step n of m" (see `readview::rail_popover`).
    if let Some(v) = v.filter(|v| v.ready_to_read() && v.rail.focus && s.change_rail_folded(v, &space) && !v.steps().is_empty() && matches!(v.mode, Mode::Review | Mode::Walkthrough) && v.on_range()) {
        super::readview::rail_popover(s, v, k, layer);
    }
    if let Some(v) = v.filter(|v| v.ready_to_read() && v.mode == Mode::Review) {
        if v.search.open {
            card = card.child(search_bar(s, v, k));
        }
        card = card.children(super::askview::bar(s, v, k));
        card = card.child(footer(s, v, k));
        super::panels::build(s, v, layer);
    }
    // The player has its own footer: where it is, and the keys to press.
    if let Some(v) = v.filter(|v| v.walk_ready()) {
        card = card.children(super::askview::bar(s, v, k)).child(super::player::footer(s, v, k));
    }
    // Every other screen (the Overview, loading, failed, empty, the walkthrough's own states) draws the same footer band, with its own hints or blank, so the
    // card's bottom edge is the same in every mode.
    if !v.is_some_and(|v| v.walk_ready() || (v.ready_to_read() && v.mode == Mode::Review)) {
        let line = if s.change_floating() { String::new() } else { v.map(|v| hint_line(s, &v.band_hints())).unwrap_or_default() };
        card = card.child(plain_footer(k, line));
    }
    if let Some(v) = v {
        // "Which agent?" where a question has several to go to: the one dialog both views draw (`next::dialogs::agents`).
        layer.extend(super::next::dialogs::agents(s, v, super::next::pal(s)));
    }
    col().key("change").grow(1.0).w_full().min_w(0.0).min_h(0.0).pr(space::SM).pb(space::SM).fill(c.bg_deep).child(card)
}

const LOADING: &str = "Reading the commits ahead of the branch it merges into.";

/// What the empty state says, where `against` is what the change was compared with. Nothing in it suggests something is wrong: a
/// branch that equals its own remote copy, or the default branch fully pushed, has simply nothing to review.
pub(super) fn empty_copy(against: Option<&str>) -> (String, String) {
    match against {
        Some(target) => (format!("Nothing ahead of {target}"), format!("This branch has no changes beyond {target}. Commit some work and it shows here.")),
        None => ("Nothing ahead yet".to_owned(), "There is nothing to compare this branch with yet. Commit some work and it shows here.".to_owned()),
    }
}

/// The header's count: `3 commits · vs origin/main`, or just the count where the change was not compared with a branch.
pub(super) fn commits_text(n: usize, against: Option<&str>) -> String {
    let count = if n == 1 { "1 commit".to_owned() } else { format!("{n} commits") };
    match against {
        Some(target) => format!("{count} \u{b7} vs {target}"),
        None => count,
    }
}

/// "Close": the way out of a state that has nothing to read (the Changes tab goes, the real tab is back).
fn close_action(k: &Kit) -> El {
    let close = Button::new("Close").control_size(ControlSize::Regular).variant(ButtonVariant::Neutral).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.close", serde_json::Value::Null, tx)).build(k).key("change-state-close");
    row().key("change-state-actions").child(leaves_keys(close))
}

/// A state with nothing to read: a title and a line under it, and what can be done about it (a state never ends with nothing to press). The form every
/// state card has, see [`state_card`].
fn state(k: &Kit, key: &'static str, title: &str, detail: &str, busy: bool, actions: Option<El>) -> El {
    let mut under = col().key("state-under").gap(space::SM);
    if busy {
        under = under.child(row().key("state-busy").child(views::spinner(k, 16.0)));
    }
    if let Some(actions) = actions {
        under = under.child(actions);
    }
    state_card(k, key, title, vec![("detail", detail.to_owned(), k.c.text_muted)], Some(under))
}

/// The one form of every state card (loading, empty, "can't read this change", "nothing ahead", the walkthrough's own states): a block [`layout::STATE_W`]
/// wide, centred in the body, its title and paragraphs left-aligned on one edge and `extra` (a spinner, the buttons: the primary first, at most one
/// primary) under them from that same edge.
pub(super) fn state_card(k: &Kit, key: &'static str, title: &str, paragraphs: Vec<(&'static str, String, Color)>, extra: Option<El>) -> El {
    let c = &k.c;
    let mut card = col().key(key).w(layout::STATE_W).gap(space::SM).child(text(title.to_owned()).font(ty::card_title(k)).color(c.text_base).key("title").wrap());
    for (key, words, color) in paragraphs {
        card = card.child(text(words).font(k.ty.ui).color(color).key(key).wrap());
    }
    if let Some(extra) = extra {
        card = card.child(extra);
    }
    col().key("change-body").w_full().grow(1.0).min_h(0.0).center().child(card)
}

/// The footer band of a screen that has no footer of its own: the same 28 pt, the same inset and the same hint line as every mode's, so the bottom edge of the
/// card is one place everywhere. `line` is its hints, or blank.
pub(super) fn plain_footer(k: &Kit, line: String) -> El {
    let c = &k.c;
    row().key("change-footer").w_full().h(band::FOOTER).px(space::INSET).center_y().fill(c.layer_01).child(text(line).font(k.ty.small).color(c.text_faint).truncate().key("change-hint").grow(1.0).min_w(0.0))
}

/// "? all keys": the keys help's key in the view's own `change` section (`?`, which opens it from every mode; the global chord opens it too), the
/// last of the footer's hints, in every mode. A key the person gave it instead is drawn as the keymap has it.
pub(super) fn all_keys(s: &Rundr) -> String {
    let own = s.keymap.bindings.iter().find(|b| b.section == crate::keys::Section::Change && b.text == "app.help").map(|b| b.chord.label());
    let question = crate::keys::chord_of("?").map(|c| c.label()).ok();
    if own.is_some() && own == question {
        return "? all keys".to_owned();
    }
    let caps = own.or_else(|| s.keymap.label_for("app.help")).map(|label| views::keycaps(&label)).unwrap_or_default();
    // The Mac's chord is glyphs set together (`⌘/`); another platform's is words, which are spaced (`Ctrl Shift /`).
    let chord = if caps.iter().all(|cap| cap.chars().count() == 1) { caps.concat() } else { caps.join(" ") };
    format!("{chord} all keys")
}

/// The footer's left side: the hints, joined, with "all keys" last. Blank while a dialog, popover or panel is open (their own keys are not these).
pub(super) fn hint_line<S: AsRef<str>>(s: &Rundr, hints: &[S]) -> String {
    if hints.is_empty() {
        return String::new();
    }
    let mut line = hints.iter().map(AsRef::as_ref).collect::<Vec<&str>>().join(" \u{b7} ");
    line.push_str(" \u{b7} ");
    line.push_str(&all_keys(s));
    line
}

fn footer(s: &Rundr, v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let pending = v.seq.pending();
    let covered = s.change_floating() || v.panel != super::layers::Panel::None;
    // One left inset, the card's 14 pt, in every mode: the typed keys take room only while there are some.
    let mut bar = row().key("change-footer").w_full().h(band::FOOTER).px(space::INSET).center_y().fill(c.layer_01);
    let typed = if covered { String::new() } else { pending };
    // The typed keys take room only while there are some: with none the text is no width at all, so the hint is on the card's glyph line in every mode.
    let empty = typed.is_empty();
    let typed = text(typed).font(k.ty.small_medium).color(c.text_base).single_line().key("change-pending");
    bar = bar.child(if empty { typed.w(0.0) } else { typed.pr(space::MD) });
    if v.offer && !covered {
        // Every file is viewed: the summary is offered here, in the footer, until it is opened or the figure drops.
        bar = bar.child(text("Every file is viewed.").font(k.ty.small_medium).color(c.text_base).single_line().key("change-offer-text").pr(space::MD));
        let open = Button::new("Summary")
            .control_size(ControlSize::Small)
            .variant(ButtonVariant::Neutral)
            .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.summary", serde_json::Value::Null, tx))
            .build(k)
            .key("change-offer");
        bar = bar.child(open).child(el().key("change-hint").grow(1.0).min_w(0.0));
    } else {
        let line = if covered { String::new() } else { hint_line(s, &v.hints()) };
        bar = bar.child(text(line).font(k.ty.small).color(c.text_faint).truncate().key("change-hint").grow(1.0).min_w(0.0).pr(space::MD));
    }
    let place = if v.buffer.is_some() { v.buffer_position() } else { v.position() };
    // Where the cursor is: the file, hunk and line; the row's own number is the tooltip's.
    bar.child(text(place).font(k.ty.small).color(c.text_muted).single_line().key("change-position").help(format!("row {} of {}", v.cursor + 1, v.rows.len())))
}

fn search_bar(s: &Rundr, v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let count = {
        let n = rows::search_rows(v.rows.len(), |i| v.text_of(v.rows[i]), &v.search.query).len();
        match (v.search.query.is_empty(), n) {
            (true, _) => String::new(),
            (false, 0) => "no match".to_owned(),
            (false, n) => format!("{n} matches"),
        }
    };
    let input = TextInput::new(&s.change_edit)
        .placeholder("Search the change\u{2026}")
        .label("Search the change")
        .leading_icon(&ic::MAGNIFYING_GLASS)
        .on_edit(|s: &mut Rundr| &mut s.change_edit)
        .on_change(|s: &mut Rundr, tx: &mut Tx| s.change_search_edited(tx))
        .on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape => {
                s.change_search_cancel(tx);
                true
            }
            Key::Enter => {
                s.change_search_commit(tx);
                true
            }
            _ => false,
        })
        .trailing(text(count).font(k.ty.small).color(c.text_faint).key("change-search-count"))
        .build(k)
        .key("change-search-input");
    row().key("change-search").w_full().px(space::SM).py(space::SM).items_center().fill(c.layer_01).child(input.w_full())
}

// ---- the diff ---------------------------------------------------------------------------------

fn review(s: &Rundr, v: &ChangeView, k: &Kit, space: &str) -> El {
    let mut look = Look::new(k, s.settings.change_style);
    look.wrap = v.wrap;
    look.split = v.drawn_split();
    look.xscroll = v.xscroll;
    // The old half's text cell, in whole points (the new half takes what is left), so the divider and everything after it is on whole pixels.
    let view_w = rune::memo::layout("chg-diff/scroll").map_or(0.0, |r| r[2]);
    let grids = layout::grid_w(look.adv, v.gutter_digits(), look.bar, layout::CELLS_SPLIT) + layout::DIVIDER + layout::new_gutter_w(look.adv, v.gutter_digits(), look.bar);
    look.half = if look.split && view_w > grids { ((view_w - grids) / 2.0).floor() } else { 0.0 };
    let count = v.rows.len();
    let content_w = layout::text_x(look.adv, v.gutter_digits(), look.bar, layout::CELLS_UNIFIED) + v.content_columns() as f32 * look.adv + TRAIL;
    let scroll_box = rune::memo::layout("chg-diff/scroll");
    let view_w = scroll_box.map_or(0.0, |r| r[2]);
    // Where the scroll margin is measured (see `ChangeView::show`).
    v.scroll_box.set(scroll_box.map_or([0.0; 2], |r| [r[2], r[3]]));
    let (key_space, build_space, visible_space) = (space.to_owned(), space.to_owned(), space.to_owned());
    let kit = k.clone();
    let list = col()
        .key("rows")
        .w_full()
        .growth(GrowthSpec::default())
        .role("list")
        .label("Change")
        .min_w(if look.wrap || look.split { 0.0 } else { content_w.max(view_w) })
        .virtual_rows(
            count,
            LINE_H,
            move |s: &Rundr, i| Cow::Owned(s.changes.get(&key_space).and_then(|v| v.row(i)).map(row_key).unwrap_or_default()),
            move |s: &Rundr, i| match s.changes.get(&build_space).and_then(|v| v.row(i).map(|r| (v, r))) {
                Some((v, r)) => row_el(s, v, &look, &kit, i, r, view_w),
                None => col(),
            },
        )
        .virtual_rows_version(v.rows_rev)
        .on_visible_rows(move |s: &mut Rundr, rows: Range<usize>| s.change_visible(&visible_space, rows));
    // Wrapped, or split, the rows are as wide as the view and scroll up and down only (the viewport holds the width the text wraps to, or a split
    // half's clip shows; see `layout`); in the unified layout not wrapped, the code is as wide as its longest line and scrolls sideways too.
    let offset = v.scroll_y.clone();
    let scroll = col().key("scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).on_scroll_offset(move |p: rune::ScrollPos| offset.set(p.offset[1]));
    let scroll = if look.wrap || look.split { scroll } else { scroll.scroll_xy() }.child(list);
    let mut diff = col().key("chg-diff").w_full().grow(1.0).min_h(0.0).fill(look.bg);
    if let Some(head) = super::panels::buffer_head(v, &look, k) {
        diff = diff.child(head);
    }
    diff = diff.child(scroll);
    if let Some(sticky) = sticky_file(v, &look, k) {
        diff = diff.child(sticky);
    }
    let tree = s.change_tree_width(v, space).map(|w| super::treeview::panel(s, v, k, &look, w));
    if !v.has_rail() && tree.is_none() {
        return diff;
    }
    // Between the rail and the tree the diff takes what is left, and is never narrower than the tree's width rule leaves it.
    let main = if v.has_rail() { col().key("chg-main").grow(1.0).min_w(0.0).min_h(0.0).child(step_strip(s, v, k, s.change_rail_folded(v, space))).child(diff) } else { col().key("chg-main").grow(1.0).min_w(0.0).min_h(0.0).child(diff) };
    let mut review = row().key("chg-review").w_full().grow(1.0).min_h(0.0);
    if s.change_rail_shown(v, space) {
        review = review.child(rail(v, k));
    }
    review = review.child(main);
    match tree {
        Some(tree) => review.child(tree),
        None => review,
    }
}

/// The file row of the file being read, held at the top of the diff while its rows scroll under it: the file of the first
/// row in view, unless that row is the file's own header. It sits on an element of the view's own background, so the
/// translucent fill of a header (the kit's `layer_01`) is laid over something opaque, and what scrolls under it does not
/// show through; the wrapper clips the row to its box.
fn sticky_file(v: &ChangeView, l: &Look, k: &Kit) -> Option<El> {
    let first = v.rows.get(v.visible.start)?;
    if matches!(first, Row::File(_) | Row::Code { .. } | Row::HiddenTests { .. }) {
        return None;
    }
    let f = first.file();
    let at = rows::file_row(&v.rows, f)?;
    let head = file_row(v, l, k, f, false, 0.0).transition(Transition::none());
    Some(el().key("sticky-file").absolute(0.0, 0.0).w_full().h(FILE_H).fill(l.bg).clip_rounded(0.0).transition(Transition::none()).instant_changes().a11y_hidden().child(head).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_press(at, tx)))
}

// ---- the steps ----------------------------------------------------------------------------------

/// Above the diff: the step the hunk under the cursor belongs to, or, with the cursor outside every step, the nearest one in muted words (a press goes to
/// it): the strip is never a blank band, and the diff does not jump as the cursor crosses hunks.
fn step_strip(s: &Rundr, v: &ChangeView, k: &Kit, folded: bool) -> El {
    let (step, nearest) = v.strip_step().unwrap_or((0, false));
    strip(s, v, k, step, nearest, None, folded)
}

/// The most of the strip a step's look (its badge, its kind and its reason) takes: 480 pt, and never more than half of what the strip has
/// beside "Step n of m" and the layout control, so that the step's title keeps the other half and is not cut to an ellipsis by a long reason.
/// The reason is what gives way first (it is in the badge's tooltip and in the narration), then the kind word; the title is never cut below its
/// first word ([`TITLE_LEAST`]).
const STRIP_LOOK_W: f32 = 480.0;

/// What a title is given at least in the strip, in points: its first word.
const TITLE_LEAST: f32 = 96.0;

/// What the look's reason is given at least before it is dropped from the strip (the badge's tooltip has it whole).
const REASON_LEAST: f32 = 64.0;

/// What the strip's row has for the title and the look together: the card's width less the rail, the 14 pt sides, "Step n of m", the step arrows and the
/// layout control (Walkthrough mode) and the gaps between them.
fn strip_room(v: &ChangeView, layout: bool, folded: bool) -> f32 {
    let rail = if v.has_rail() && !folded { RAIL_W } else { 0.0 };
    let controls = if layout { 150.0 + 2.0 * control::LARGE + 2.0 * space::SM } else { 0.0 };
    (v.tree.card_w - rail - 2.0 * space::INSET - 78.0 - controls - 3.0 * space::SM).max(0.0)
}

/// The height of the strip's row (its rule not counted): it holds the Read | Play control, which is 28 pt tall, in a band of 36. The same in Review and in
/// Walkthrough mode, with a step or without one.
pub(super) const STRIP_LINE_H: f32 = band::SECOND;

/// The strip above Review's diff and the player's stage: "Step n of m" and the step's title (the same row, the same paddings). In Walkthrough mode
/// (`layout`: the layout the player is in) the previous and next step arrows follow the count, where Read has them too (see [`step_arrows`]), and the strip
/// ends with the Read | Play control. Where the Change card is too narrow for the rail, "Step n of m" is the button that opens the steps as a dropdown.
/// `nearest`: the cursor is outside every step and `step` is the nearest one, said in muted words that a press goes to.
pub(super) fn strip(s: &Rundr, v: &ChangeView, k: &Kit, step: usize, nearest: bool, layout: Option<WalkLayout>, rail_folded: bool) -> El {
    let c = &k.c;
    let mut line = row().key("step-line").w_full().h(STRIP_LINE_H).px(space::INSET).gap(space::SM).center_y();
    let folded = rail_folded && !v.steps().is_empty();
    if let Some(st) = v.steps().get(step) {
        let n = step;
        let title = st.title.clone();
        line = line.child(step_count(v, k, format!("Step {} of {}", n + 1, v.steps().len()), folded));
        if layout.is_some() {
            let closing = v.walk.closing;
            let first = v.walk.previous_live().is_none() && !closing;
            let last = closing || (v.walk.next_live().is_none() && v.rest().is_empty());
            line = line.children(step_arrows(s, k, ["walk-prev", "walk-next"], first, last));
        }
        if nearest {
            line = line.child(nearest_title(k, n, &title, st.is_outdated()));
        } else if st.is_outdated() {
            // Picked directly: shown, and said to be outdated beside its struck-through title.
            line = line.child(text(title.clone()).font(k.ty.ui_medium).color(c.text_faint).truncate().key("step-title").min_w(0.0).shrink().strike(0, title.len(), None));
            line = line.child(text("outdated").font(k.ty.text_xsmall).color(c.text_faint).single_line().key("step-outdated"));
            line = line.child(el().key("step-title-space").grow(1.0).min_w(0.0).a11y_hidden());
        } else {
            line = line.child(text(title).font(k.ty.ui_medium).color(c.text_base).truncate().key("step-title").min_w(TITLE_LEAST).grow(1.0));
        }
        // A step that asks for a close look says so next to its title, with why. The look has at most half of the strip, and gives way in order: the
        // reason first (the badge's tooltip has it whole), then the kind word, so the title keeps its half and never less than its first word.
        if let Some(reason) = v.look_of(n).filter(|_| !nearest) {
            let cap = if v.tree.card_w > 0.0 { STRIP_LOOK_W.min(strip_room(v, layout.is_some(), rail_folded) / 2.0) } else { STRIP_LOOK_W };
            let width = |words: &str, font: TextStyle| rune::text::measure(words, &[], font, None).0.ceil();
            let badge_w = width("Look closely", TextStyle { line_height: 11.0, ..k.ty.small_medium }) + 2.0 * space::XS + layout::icon::MARK + space::XS + space::HAIR;
            let kind = v.look_kind_of(n).filter(|kind| badge_w + space::SM + width(kind.label(), k.ty.text_xsmall_medium) <= cap);
            let used = badge_w + kind.map_or(0.0, |kind| space::SM + width(kind.label(), k.ty.text_xsmall_medium));
            let mut look = row().key("step-look").items_center().gap(space::SM).min_w(0.0).max_w(cap.max(badge_w)).shrink().help(reason.to_owned()).child(look_badge(k, reason));
            if let Some(kind) = kind {
                look = look.child(text(kind.label()).font(k.ty.text_xsmall_medium).color(c.text_base).single_line().key("step-look-kind"));
            }
            if cap - used - space::SM >= REASON_LEAST {
                look = look.child(text(reason.to_owned()).font(k.ty.text_xsmall).color(c.text_muted).truncate().min_w(0.0).shrink().key("step-look-reason"));
            }
            line = line.child(look);
        }
    }
    if let Some(layout) = layout {
        line = line.child(super::readview::layout_control(k, layout));
    }
    // Review, opened from the player: the way back is in the strip, at its end (`w` does the same, and the footer says so).
    if layout.is_none()
        && v.mode == Mode::Review
        && let Some(back) = v.back
    {
        let label = match back {
            super::Back::Step(n) => format!("Back to step {}", n + 1),
            super::Back::Rest => "Back to the rest".to_owned(),
        };
        let button = Button::new(label.clone()).variant(ButtonVariant::GhostMuted).control_size(ControlSize::Regular).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.mode", serde_json::json!({ "mode": "walkthrough" }), tx)).build(k).key("step-back");
        line = line.child(views::tip(leaves_keys(button), &label).help_keys(["w"]));
    }
    col().key("step-strip").w_full().child(line).child(el().key("rule").w_full().h(space::HAIR).fill(c.border_weak).a11y_hidden())
}

/// The title of the nearest step, in the strip of a cursor that is outside every step: `· title` in muted words after "Step n of m", and a press goes to that
/// step (the Walkthrough mode's own jump is not it: this is Review's, the cursor to the step's first line).
fn nearest_title(k: &Kit, n: usize, title: &str, outdated: bool) -> El {
    let c = &k.c;
    let words = text(format!("\u{b7} {title}")).font(k.ty.ui).color(c.text_muted).truncate().min_w(0.0).shrink().key("step-title");
    let words = if outdated { words.strike(2, title.len() + 2, None) } else { words };
    let said = format!("Go to step {}: {title}", n + 1);
    let press = row().key("step-nearest").grow(1.0).min_w(TITLE_LEAST).h(control::REGULAR).items_center().px(space::XS).radius(k.radius.md).cursor(Cursor::Pointer).role("button").label(said.clone()).help(said).child(words);
    k.interactive(leaves_keys(press)).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_step(n, tx))
}

/// The previous and next step arrows of Read and Play: the strip's two icon buttons right after "Step n of m", 28 pt, the same at the same place in both layouts
/// (`keys` are their element keys, which a script presses by). Their tooltips carry the live keys. A press does not take the keyboard.
pub(super) fn step_arrows(s: &Rundr, k: &Kit, keys: [&'static str; 2], first: bool, last: bool) -> [El; 2] {
    let arrow = |glyph: &'static rune::Icon, key: &'static str, label: &'static str, to: &'static str, off: bool| {
        let b = IconButton::new(glyph)
            .control_size(ControlSize::Large)
            .variant(IconButtonVariant::GhostMuted)
            .label(label)
            .disabled(off)
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("change.walk", serde_json::json!({ "to": to }), tx))
            .build(k)
            .key(key);
        views::tip_keys(&s.keymap, leaves_keys(b), label, Some(if to == "next" { "change.walk:next" } else { "change.walk:previous" }))
    };
    [arrow(&icons::STEP_BACK, keys[0], "Previous step", "previous", first), arrow(&icons::STEP_FORWARD, keys[1], "Next step", "next", last)]
}

/// "Step n of m" in the strip: plain words where the rail is beside the diff; where it is folded, the button that opens the steps as a dropdown
/// (`space s` in Review, `s` in Walkthrough mode, where `space` plays), which does not take the keyboard.
pub(super) fn step_count(v: &ChangeView, k: &Kit, label: String, folded: bool) -> El {
    let c = &k.c;
    let steps = v.steps().len();
    if !folded {
        // As wide as the widest count the walkthrough can have, so the step arrows after it stand at one x whatever step it is on (the digits are not all as wide).
        let room = count_room(steps, |words| rune::text::measure(words, &[], k.ty.text_xsmall_medium, None).0.ceil());
        return text(label).font(k.ty.text_xsmall_medium).color(c.text_muted).single_line().min_w(room).key("step-count");
    }
    let (muted, words, said) = (c.icon_muted, label.clone(), label.clone());
    let button = Button::new(label)
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Large)
        .expanded(v.rail.focus)
        .label_with(move |font, ink| {
            let font = TextStyle { weight: 560.0, ..font };
            let room = count_room(steps, |words| rune::text::measure(words, &[], font, None).0.ceil());
            row().key("source").gap(space::XS).center_y().child(text(words).font(font).color(ink).single_line().min_w(room).key("step-count")).child(icon(&ic::CHEVRON_DOWN, layout::icon::REGULAR).color(muted).key("step-chevron"))
        })
        .on_press_tx(|s: &mut Rundr, _tx: &mut Tx| s.change_steps_dropdown())
        .build(k)
        .key("step-rail-button");
    let keys = ["space", "s"];
    let tip = views::tip(leaves_keys(button), &format!("Steps: {said}")).help_keys(keys);
    row().key("step-rail-trigger").shrink().child(tip)
}

/// The width of the widest "Step n of m" a walkthrough of `steps` steps can say (`width` measures words): the widest digit, as many times as the count has digits.
fn count_room(steps: usize, width: impl Fn(&str) -> f32) -> f32 {
    let digits = steps.max(1).to_string().len();
    (0..10).map(|d| d.to_string().repeat(digits)).map(|n| width(&format!("Step {n} of {n}"))).fold(0.0, f32::max)
}

/// The walkthrough's steps as a checklist, left of the diff.
fn rail(v: &ChangeView, k: &Kit) -> El {
    rail_with(v, k, v.step_at_cursor())
}

/// The rail of steps with `current` selected. The same rows, the same checks, in Review and in the player.
pub(super) fn rail_with(v: &ChangeView, k: &Kit, current: Option<usize>) -> El {
    let c = &k.c;
    let rows: Vec<El> = (0..v.steps().len()).map(|n| step_row(v, k, n, current)).collect();
    // The kit's section (a header over its rows) as `SidebarSection` draws it, with two differences: the heading is on the card's glyph line (the kit's header
    // insets itself `space::SM`, and the list `space::SM` more, so it gives back what `space::INSET` leaves) and the rows have no gap between them: a step's row is its pitch.
    let heading = SidebarHeader::new("Steps").count(rows.len()).build(k).pl(PANEL_ROW_PAD);
    let list = col().key("steps").role("group").label("Steps").w_full().motion(k.motion.disclosure).child(heading).children(rows);
    let mut scroll = col().key("step-scroll").w_full().min_h(0.0).px(space::SM).py(space::SM).scroll(ScrollSpec { stick_bottom: false }).grow(1.0).child(list);
    // Under the steps, the files that need no close reading, in the groups the walkthrough made of them.
    if let Some(rest) = super::restview::rail_section(v, k) {
        scroll = scroll.child(rest);
    }
    let body = col().key("step-rail").w(RAIL_W - space::HAIR).h_full().fill(c.layer_01).child(scroll);
    row().key("rail").w(RAIL_W).h_full().child(body).child(el().key("rule").w(space::HAIR).h_full().fill(c.border_weak).a11y_hidden())
}

/// A step's row at least as tall as the kit's two-line row, taller where its title wraps (to two lines at most, then cut): the kit's `SidebarRow`
/// cuts a title to one line, which hides most of what a step is called. Its look is the kit's: the number in the leading slot, the file as
/// the caption, the box in the 20 pt status slot, the pressed fill when selected.
const STEP_ROW_H: f32 = layout::row::TWO_LINE;

/// One step: its number, title and file, and its box. Selected is the step that owns the cursor's hunk, or, while the
/// rail has the keys, the one its own cursor is on.
fn step_row(v: &ChangeView, k: &Kit, n: usize, current: Option<usize>) -> El {
    let c = &k.c;
    let step = &v.steps()[n];
    let notes: usize = step.live_excerpts().map(|e| v.notes.count_in_lines(e.hunk_id, e.line_start, e.line_end)).sum();
    let counted = match notes {
        0 => String::new(),
        1 => "1 note".to_owned(),
        n => format!("{n} notes"),
    };
    let check = v.check_of(n);
    let focused = v.rail.focus && v.rail.cursor == n;
    let selected = if v.rail.focus { focused } else { current == Some(n) };
    let file = {
        let mut files: Vec<&str> = Vec::new();
        for e in step.excerpts() {
            if !files.contains(&e.path) {
                files.push(e.path);
            }
        }
        let first = files.first().map_or(step.path.as_str(), |p| p.rsplit('/').next().unwrap_or(p)).to_owned();
        if files.len() > 1 { format!("{first} +{}", files.len() - 1) } else { first }
    };
    let number = text((n + 1).to_string()).font(k.ty.small_medium).color(c.text_faint).key("number");
    let outdated = check == Check::Outdated;
    let state = match check {
        Check::Done => "done",
        Check::Open => "not done yet",
        Check::Context => "context only",
        Check::Outdated => "outdated",
    };
    // An outdated step says so where the file would go and has its title struck through: nothing of it is in this change.
    let subtitle = if outdated { format!("{file} \u{b7} outdated") } else if notes == 0 { file.clone() } else { format!("{file} \u{b7} {counted}") };
    let ink = if outdated { c.text_faint } else if selected { c.text_base } else { c.text_muted };
    let mut title = text(step.title.clone()).key("label").font(TextStyle { weight: 500.0, ..k.ty.ui_compact }).color(ink).max_lines(2).w_full().a11y_hidden();
    if outdated {
        title = title.strike(0, step.title.len(), None);
    }
    let subtitle = text(subtitle).key("subtitle").font(k.ty.caption()).color(c.text_faint).truncate().min_w(0.0).shrink().a11y_hidden();
    // The file (and the notes) first, then, for a step that asks for a close look, its badge (the tooltip is the reason).
    let mut under = row().key("under").w_full().items_center().gap(space::SM).child(subtitle);
    if let Some(reason) = v.look_of(n) {
        under = under.child(look_badge(k, reason));
    }
    let lines = col().key("lines").grow(1.0).shrink().min_w(0.0).child(title).child(under);
    let lead = row().key("avatar").size(control::BOX, control::BOX).center().child(number).a11y_hidden();
    let status = row().key("status").size(control::SMALL, control::SMALL).center().child(row().key("status-mark").size(control::SMALL, control::SMALL).center().child(step_mark(k, check, v.unread_of(n))));
    let mut r = row()
        .label(format!(
            "Step {}: {}, {file}, {state}{}{}",
            n + 1,
            step.title,
            if notes == 0 { String::new() } else { format!(", {counted}") },
            v.look_of(n).map_or_else(String::new, |reason| format!(", look closely: {reason}"))
        ))
        .w_full()
        .min_h(STEP_ROW_H)
        .px(PANEL_ROW_PAD)
        .py(space::XS)
        .gap(space::SM)
        .center_y()
        .radius(k.radius.md)
        .motion(k.motion.control)
        .hover_group()
        .focusable(false)
        .focus_selected(selected)
        .preserve_focus_on_press(true);
    r = k.interactive(r);
    if selected {
        r = r.fill(c.pressed);
    }
    let r = r
        .child(lead)
        .child(lines)
        .child(status)
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_step(n, tx))
        .role("listitem")
        .key(step_key(n))
        .help(step.path.clone());
    if focused { r.child(el().key("rail-cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(c.border_focus).a11y_hidden()) } else { r }
}

/// A step's box: a check when it is read, a dash (with its tooltip) when its excerpt has nothing to see, else empty with a tooltip that says what
/// is left (`unread` changed lines of its excerpt, where its hunk is in the diff).
pub(super) fn step_mark(k: &Kit, check: Check, unread: Option<usize>) -> El {
    let c = &k.c;
    let base = el().size(control::BOX, control::BOX).radius(k.radius.sm).center();
    match check {
        Check::Done => base.key("done").fill(c.success.bg).border(1.0, c.success.border).child(icon(k.glyph.check_small, layout::icon::SMALL).color(c.success.icon)),
        Check::Open => {
            let why = match unread {
                Some(1) => "1 line not seen yet".to_owned(),
                Some(n) if n > 1 => format!("{n} lines not seen yet"),
                _ => "Not done yet".to_owned(),
            };
            base.key("open").border(1.0, c.border_base).help(why)
        }
        Check::Context => base.key("context").border(1.0, c.border_weak).help("context only").child(icon(k.glyph.dash, layout::icon::SMALL).color(c.icon_faint)),
        Check::Outdated => base.key("outdated").border(1.0, c.border_weak).help("Outdated: no excerpt of this step is in this change").child(icon(k.glyph.dash, layout::icon::SMALL).color(c.icon_faint)),
    }
}

/// A step's title in the steps' dropdown: one line cut with an ellipsis, struck through when the step is outdated.
pub(super) fn step_title(k: &Kit, title: &str, ink: Color, weight: f32, outdated: bool) -> El {
    let t = text(title.to_owned()).font(TextStyle { weight, ..k.ty.ui }).color(ink).truncate().min_w(0.0).shrink().grow(1.0);
    if outdated { t.strike(0, title.len(), None) } else { t }
}

/// "Look closely": the badge of a step that needs a reviewer's judgement (a behaviour change, a trade-off, a risk, a contract others rely on). The
/// kit's `Badge` geometry (16 pt high, 4 pt padding, radius 2, `small_medium` at 11 pt line height, 0.5 pt outline) in neutral tokens (the second
/// layer, the base border, the base text and icon: warning yellow is for caveat marks and "Updated" only), with the eye glyph (`ic::EYE`, 12 pt)
/// before the words. Its tooltip is the reason.
pub(super) fn look_badge(k: &Kit, reason: &str) -> El {
    let c = &k.c;
    row()
        .key("look")
        .role("status")
        .label(format!("Look closely: {reason}"))
        .help(reason.to_owned())
        .h(BADGE_H)
        .px(space::XS)
        .gap(space::XS)
        .center()
        .radius(k.radius.xs)
        .fill(c.layer_02)
        .border(0.5, c.border_base)
        .child(icon(&ic::EYE, layout::icon::MARK).color(c.icon_base).key("look-icon").a11y_hidden())
        .child(text("Look closely").font(TextStyle { line_height: 11.0, ..k.ty.small_medium }).color(c.text_base).single_line().key("look-words").a11y_hidden())
}

/// `e` as wide as the viewport and held to its left edge while the code scrolls sideways under it.
pub(super) fn pinned(e: El, view_w: f32) -> El {
    if view_w > 0.0 { e.max_w(view_w).sticky_left(0.0) } else { e }
}

fn row_el(s: &Rundr, v: &ChangeView, l: &Look, k: &Kit, i: usize, r: Row, view_w: f32) -> El {
    let body = row_body(s, v, l, k, i, r, view_w, i == v.cursor);
    // The composer's own presses are its field's and buttons'.
    if matches!(r, Row::Compose { .. }) {
        return body;
    }
    // A right-click opens "Open in" for the file and line of the row (a line of the whole-file buffer is its own line).
    body.on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_press(i, tx)).on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| crate::open_in::menu::changes(s, crate::open_in::menu::Spot::Row(i), [press.x, press.y], tx))
}

/// A row as [`row_el`] draws it, with no press of its own (the composer has none either): what the Read layout shows of an also-file it unfolds in
/// place, read-only, with no cursor. Its bar's own buttons are still its own.
pub(super) fn row_plain(s: &Rundr, v: &ChangeView, l: &Look, k: &Kit, i: usize, r: Row, view_w: f32) -> El {
    row_body(s, v, l, k, i, r, view_w, false)
}

#[allow(clippy::too_many_arguments)]
fn row_body(s: &Rundr, v: &ChangeView, l: &Look, k: &Kit, i: usize, r: Row, view_w: f32, here: bool) -> El {
    match r {
        Row::File(f) => file_row(v, l, k, f as usize, here, view_w),
        Row::Note(f) => note_row(v, l, f as usize, view_w),
        Row::Bar { f, gap } => bar_row(v, l, f as usize, gap as usize, here, view_w),
        Row::Hunk { f, h } => hunk_row(v, l, f as usize, h as usize, here, view_w),
        Row::Ws { f, h } => ws_row(v, l, f as usize, h as usize, here, view_w),
        Row::Ctx { f, old, new, .. } if l.split && v.split_file(f as usize) => splitrow::ctx_row(v, l, i, f as usize, old, new, here),
        Row::Ctx { f, old, new, .. } => ctx_row(v, l, i, f as usize, old, new, here),
        Row::Line { f, h, i: line } if l.split && v.split_file(f as usize) => splitrow::line_row(v, l, i, f as usize, h as usize, line as usize, here),
        Row::Line { f, h, i: line } => line_row(v, l, i, f as usize, h as usize, line as usize, here),
        Row::Saved { n, .. } => super::panels::saved_row(v, l, n as usize, here, view_w),
        Row::Thread { t, .. } => super::discussview::thread_row(v, l, k, t as usize, here, view_w),
        // The composer's own presses are its field's and buttons'.
        Row::Compose { .. } => super::panels::compose_row(s, v, l, k, view_w),
        Row::Code { no } => buffer_row(v, l, i, no, here),
        Row::HiddenTests { n } => hidden_row(v, l, n, here, view_w),
    }
}

/// The marker of the cursor row: a bar on its left edge in the focus colour.
pub(super) fn cursor_mark(l: &Look) -> El {
    el().key("cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(l.cursor_bar).a11y_hidden()
}

fn file_row(v: &ChangeView, l: &Look, k: &Kit, f: usize, here: bool, view_w: f32) -> El {
    let file = &v.diff.files()[f];
    let collapsed = v.diff.collapsed(f);
    let tick = v.tick(f);
    let toggle = row()
        .key("toggle")
        .size(SLOT, SLOT)
        .center()
        .radius(l.radius.md)
        .hover(l.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(if collapsed { "Expand file" } else { "Collapse file" })
        .help(if collapsed { "Expand file" } else { "Collapse file" })
        .expanded(!collapsed)
        .child(leading_icon(l, if collapsed { &ic::CHEVRON_RIGHT } else { &ic::CHEVRON_DOWN }))
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_fold(f, tx));
    let kind = crate::icons::badge(file.path(), ICON, l.icon).key("file-icon").a11y_hidden();
    // The path, then for a rename an arrow back to the old one: the new path is what starts column C. A file that is ticked and folded is
    // out of the way: its words are dimmed, its box is not.
    let mut path = row().key("path").items_center().gap(GAP).min_w(0.0).shrink().child(path_el(l, file.path()));
    if let (FileStatus::Renamed | FileStatus::Copied, Some(old)) = (file.status, file.old_path.as_deref()) {
        path = path.child(text("\u{2190}").font(l.dir).color(l.faint).key("arrow")).child(old_path_el(l, old));
    }
    if collapsed && tick == Some(Tick::Viewed) {
        path = path.opacity(DIMMED);
    }
    // Every status word of the row is one style: the kit's small face in `faint`. Colour lives in the tree's status letter, not here.
    let status = match file.status {
        FileStatus::Added => Some("Added"),
        FileStatus::Deleted => Some("Deleted"),
        FileStatus::Renamed => Some("Renamed"),
        FileStatus::Copied => Some("Copied"),
        FileStatus::Modified => None,
    };
    let mut cell = row().key("cell").grow(1.0).min_w(0.0).items_center().gap(GAP).pl(TEXT_PAD).pr(TICK_MARGIN).child(path);
    if let Some(word) = status {
        cell = cell.child(text(word).font(l.word).color(l.faint).single_line().key("status"));
    }
    if collapsed && !file.hunks.is_empty() {
        cell = cell.child(text("collapsed").font(l.word).color(l.faint).single_line().key("folded"));
    }
    // Pushed to since the person viewed it: the badge is how a file that unfolded itself is told from the rest.
    if tick == Some(Tick::Changed) {
        cell = cell.child(changed_badge(l));
    }
    cell = cell.child(row().key("space").grow(1.0).a11y_hidden());
    let notes = v.notes_in_file(f);
    if notes > 0 {
        let said = format!("{notes} {}", if notes == 1 { "note" } else { "notes" });
        cell = cell.child(row().key("notes").items_center().gap(COUNT_GAP).label(said.clone()).help(said).child(icon(&ic::COMMENT, layout::icon::SMALL).color(l.accent).key("notes-icon")).child(text(notes.to_string()).font(l.small).color(l.muted).key("notes-count")));
    }
    // A file that counts has its box (below) and no figure of its own: viewed is the one measure of a file. One that does not count says so.
    if v.file_figures(f).is_none() {
        let word = if v.file_quiet(f) { "whitespace only" } else { "not counted" };
        cell = cell.child(text(word).font(l.word).color(l.faint).single_line().key("not-counted"));
    }
    // `+N −M` in a block as wide as the widest of the change's files has, so the boxes of the files stand in one column whatever their figures are
    // (the figures' right edge is column D's, as on every row).
    let (adds, dels) = (file.additions(), file.deletions());
    let mut counts = row().key("counts").w(v.delta_chars as f32 * 0.6 * l.small.size + COUNT_GAP).items_center().justify_end();
    if let Some(d) = delta(l, adds, dels) {
        // The figures are the change as git has it: whitespace-only lines are in them even while those are hidden, and the tooltip says so.
        let d = if v.hide_ws { d.help(format!("{adds} added, {dels} removed (whitespace hidden)")) } else { d };
        counts = counts.child(d);
    }
    cell = cell.child(counts);
    // The box is the row's last item and its right edge is on the card's inset line (`TICK_MARGIN` after its 24-pt hit area, the box 4 pt inside that): `+N −M` ends
    // on column D (`COUNTS_END`), 4 pt before the box, where the hunk rows' figures end. Only for a file that counts; ticking marks every hunk of it and collapses it,
    // unticking takes the marks off and expands it. A file with no box keeps the room.
    if v.file_figures(f).is_some() {
        let viewed = tick == Some(Tick::Viewed);
        let said = if viewed { "Viewed. Press to take the mark off" } else { "Mark file as viewed" };
        let inset = (control::HIT - control::BOX) / 2.0;
        let mut tick_box = Checkbox::new(viewed).label(said).hide_label().on_toggle_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_tick(f, tx)).build(k).key("tick").size(control::HIT, control::HIT).gap(0.0).center().ml(-GAP).help(said).help_keys(["shift", "m"]).cursor(Cursor::Pointer);
        if !viewed {
            // The kit's empty box is outlined in `border_weak`, which is all but gone on a header's `layer_01` in the dark theme and on the current file's tinted row in
            // both (the kit's `Checkbox` has no colour of its own to set): a 1-pt outline in `text_muted` is drawn over it, on the same 16 points, so a file that is
            // not ticked has a box to find on any row (at least 3:1 against the row's fill, which `app/tests/change.rs` measures).
            tick_box = tick_box.child(el().key("tick-edge").absolute(inset, inset).size(control::BOX, control::BOX).radius(k.radius.sm).border(1.0, k.c.text_muted).a11y_hidden());
        }
        cell = cell.child(tick_box);
    } else {
        cell = cell.child(row().key("tick-space").w(control::HIT).ml(-GAP).a11y_hidden());
    }
    let inner = row().key("inner").w_full().items_center().child(lead(l, v.digits, FILE_H - 2.0 * space::HAIR, toggle, Some(kind))).child(cell);
    let mut label = file.path().to_owned();
    label.push_str(&format!(", {adds} added, {dels} removed"));
    // Both edges take a point, a rule or not, so the row's content is centred in the same 38 as on every file row.
    let edge = |key: &'static str, rule: bool| {
        let e = col().key(key).w_full().h(space::HAIR).a11y_hidden();
        if rule { e.fill(l.border) } else { e }
    };
    let head = col().w_full().h(FILE_H).fill(if here { l.cursor } else { l.header_bg }).role("heading").label(label).child(edge("top", f > 0));
    let head = head.child(pinned(row().key("pin").w_full().grow(1.0).items_center().child(inner), view_w)).child(edge("bottom", true));
    if here { head.child(cursor_mark(l)) } else { head }
}

/// How much of a ticked, folded file's path shows.
pub(super) const DIMMED: f32 = 0.55;

/// "Changed": the badge a file that was viewed carries after the range moved under it and its hunks are not the ones that were viewed. The
/// kit's `Badge` (16 pt high, 4 pt padding, radius 2, `small_medium`) in the kit's warning tokens, which its variants do not have.
fn changed_badge(l: &Look) -> El {
    row()
        .key("changed")
        .role("status")
        .label("Updated")
        .help("Pushed to since you viewed it")
        .h(BADGE_H)
        .px(space::XS)
        .center()
        .radius(l.radius.xs)
        .fill(l.warn_fill)
        .border(0.5, l.warn_border)
        .child(text("Updated").font(l.badge).color(l.warn).a11y_hidden())
}

/// A button that opens something floating over the view (the file jump, the Diff options menu, the replace-walkthrough dialog) or that the
/// view has a key for (the player's transport, its Recentre, "Generate walkthrough", "Try again", "Choose model…"): a press does not take the
/// keyboard, as a press on the rail does not. The kit hands focus back to a popover's trigger as it closes, and a focused button takes `Space`
/// (the start of every `space …` sequence, the player's play and pause) and `Enter` before the window's keys, which are the view's; so the
/// button stays out of focus, a press leaves focus where it was, and closing leaves the keys with the view. Every action has its key or a
/// palette command, and the element keeps its role, label and press action for assistive technology (only the Tab stop and the focus action go).
pub(crate) fn leaves_keys(button: El) -> El {
    button.focusable(false).preserve_focus_on_press(true)
}

fn note_row(v: &ChangeView, l: &Look, f: usize, view_w: f32) -> El {
    let file = &v.diff.files()[f];
    // A file of the uncommitted changes that is not shown says why (a nested repository, one over 2 MB, one that could not be read).
    let msg = if let Some(why) = v.notices.get(file.path()) {
        why.as_str()
    } else if file.binary {
        "Binary file not shown"
    } else if matches!(file.status, FileStatus::Renamed | FileStatus::Copied) {
        "File moved without changes"
    } else if file.old_mode != file.new_mode {
        "File mode changed"
    } else {
        "No changes"
    };
    let inner = row().key("inner").h(NOTE_H).items_center().pl(layout::text_x(l.adv, v.digits, l.bar, l.cells())).child(text(msg).font(l.small).color(l.muted).key("note"));
    row().w_full().h(NOTE_H).fill(l.bg).role("note").label(msg).child(pinned(inner, view_w))
}

/// Columns bar, A and B of a row that is not a line of code, `h` high: the bar's room, `a` (the leading icon's slot, see
/// [`slot`]) and, in B, `kind` (a file's type icon, at the right edge of the new line numbers' column) or nothing.
pub(super) fn lead(l: &Look, digits: u32, h: f32, a: El, kind: Option<El>) -> El {
    let b = row().key("kind").size(layout::gutter_w(l.adv, digits, l.cells()), h).items_center().justify_end().pr(NUMBER_PAD).a11y_hidden();
    let b = match kind {
        Some(k) => b.child(k),
        None => b,
    };
    row().key("lead").h(h).items_center().child(row().key("edge").size(l.bar, h).a11y_hidden()).child(a).child(b)
}

/// Column A: a [`layout::SLOT`] square with `glyph` centred in it at [`ICON`] and the colour every leading icon has.
pub(super) fn slot(l: &Look, glyph: &'static rune::Icon) -> El {
    row().key("slot").size(SLOT, SLOT).center().a11y_hidden().child(leading_icon(l, glyph))
}

/// The leading icon itself: the element the tree reports as `lead-icon` on every kind of row.
fn leading_icon(l: &Look, glyph: &'static rune::Icon) -> El {
    icon(glyph, ICON).color(l.icon).key("lead-icon")
}

/// Column D's `+N −M`: the counts are right-aligned by the row's trailing padding, the same on every row that has them.
pub(super) fn delta(l: &Look, adds: usize, dels: usize) -> Option<El> {
    if adds == 0 && dels == 0 {
        return None;
    }
    let mut d = row().key("delta").items_center().gap(COUNT_GAP);
    if adds > 0 {
        d = d.child(text(format!("+{adds}")).font(l.small).color(l.add.count).key("adds"));
    }
    if dels > 0 {
        d = d.child(text(format!("\u{2212}{dels}")).font(l.small).color(l.del.count).key("dels"));
    }
    Some(d)
}

/// A path with its directory dim and its file name in the stronger weight; the directory is what is cut short: it is laid out whole and the row clips
/// its start, so the name is never cut and there is no slack between a cut directory and the name (an ellipsis fits whole letters and leaves a gap).
/// The tooltip has the whole path.
pub(super) fn path_el(l: &Look, path: &str) -> El {
    let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (&path[..d.len() + 1], n));
    let mut p = row().key("new").items_center().min_w(0.0).shrink().justify_end().clip_rounded(0.0).help(path.to_owned());
    if !dir.is_empty() {
        p = p.child(text(dir.to_owned()).font(l.dir).color(l.muted).single_line().key("dir"));
    }
    p.child(text(name.to_owned()).font(l.label).color(l.text).single_line().key("name"))
}

/// The old path of a renamed or copied file, after the arrow: the same way round as [`path_el`], so that what is cut is the directory (from its
/// start, the tooltip has the whole path) and the file name stays whole: `fold.rs ← collapse.rs`, never `…llapse.rs`.
fn old_path_el(l: &Look, path: &str) -> El {
    let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (&path[..d.len() + 1], n));
    let mut p = row().key("old-path").items_center().min_w(0.0).shrink().justify_end().clip_rounded(0.0).help(path.to_owned());
    if !dir.is_empty() {
        p = p.child(text(dir.to_owned()).font(l.dir).color(l.faint).single_line().key("old-dir"));
    }
    p.child(text(name.to_owned()).font(l.dir).color(l.muted).single_line().key("old"))
}

/// A press target of the grid: a [`SLOT`] square with `glyph` centred in it, a tooltip and the same hover as a file's chevron.
fn slot_button(l: &Look, key: &'static str, glyph_key: &'static str, glyph: &'static rune::Icon, label: String, on_press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
    row()
        .key(key)
        .size(SLOT, SLOT)
        .center()
        .radius(l.radius.md)
        .hover(l.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label.clone())
        .help(label)
        .child(icon(glyph, ICON).color(l.icon).key(glyph_key))
        .on_press_tx(on_press)
}

/// `n lines`, or `1 line`.
fn lines(n: u32) -> String {
    if n == 1 { "1 line".to_owned() } else { format!("{n} lines") }
}

/// The bar of unchanged lines the diff leaves out: "N unmodified lines" and their line numbers in the muted words after it.
/// Column A's button opens all of them (so does pressing the row, `Enter` and `z o`); two buttons after the words open a chunk
/// of [`EXPAND_STEP`] lines up or down (`z k`, `z j`). After a file's last hunk there is no hunk below to open upward from, so
/// only the down button is there.
fn bar_row(v: &ChangeView, l: &Look, f: usize, gap: usize, here: bool, view_w: f32) -> El {
    let (words, range) = (v.bar_text(f, gap), v.bar_range(f, gap));
    let hidden = v.diff.hidden(f, gap).unwrap_or(0);
    let chunk = hidden.min(EXPAND_STEP);
    let last = v.diff.files().get(f).is_some_and(|file| gap == file.hunks.len());
    let all = slot_button(l, "slot", "lead-icon", &ic::EXPAND, format!("Show all {}", lines(hidden)), move |s: &mut Rundr, tx: &mut Tx| s.change_open_bar(f, gap, Open::All, tx));
    let lead = lead(l, v.digits, BAR_H, all, None);
    let mut cell = row().key("cell").h(BAR_H).items_center().gap(GAP).pl(TEXT_PAD);
    cell = cell.child(text(words.clone()).font(l.small).color(l.text).single_line().key("bar-text"));
    cell = cell.child(text(range.clone()).font(l.small).color(l.muted).single_line().key("bar-range"));
    if !last {
        cell = cell.child(slot_button(l, "up", "chunk-icon", &icons::CHEVRON_UP, format!("Show {} above", lines(chunk)), move |s: &mut Rundr, tx: &mut Tx| s.change_open_bar(f, gap, Open::Up, tx)));
    }
    cell = cell.child(slot_button(l, "down", "chunk-icon", &ic::CHEVRON_DOWN, format!("Show {} below", lines(chunk)), move |s: &mut Rundr, tx: &mut Tx| s.change_open_bar(f, gap, Open::Down, tx)));
    let inner = row().key("inner").h(BAR_H).items_center().child(lead).child(cell);
    let r = row().w_full().h(BAR_H).items_center().fill(if here { l.cursor } else { l.gap_bg }).hover(l.hover).cursor(Cursor::Pointer).role("button").label(format!("{words}, lines {range}")).child(pinned(inner, view_w));
    if here { r.child(cursor_mark(l)) } else { r }
}

/// A hunk's header: the signature of what it is in, or `path:line`; pressing it opens the code around the hunk.
fn hunk_row(v: &ChangeView, l: &Look, f: usize, h: usize, here: bool, view_w: f32) -> El {
    let title = v.hunk_title(f, h);
    let hunk = &v.diff.files()[f].hunks[h];
    let (adds, dels) = hunk.lines.iter().fold((0, 0), |(a, d), line| match line.kind {
        LineKind::Added => (a + 1, d),
        LineKind::Removed => (a, d + 1),
        LineKind::Context => (a, d),
    });
    let lead = lead(l, v.digits, BAR_H, slot(l, &ic::CHEVRON_DOWN), None);
    let mut cell = row().key("cell").grow(1.0).min_w(0.0).h(BAR_H).items_center().gap(GAP).pl(TEXT_PAD).pr(COUNTS_END).child(text(title.clone()).font(l.small).color(l.text).truncate().min_w(0.0).shrink().key("title"));
    cell = cell.child(row().key("space").grow(1.0).a11y_hidden());
    // Whether it is viewed (marked): a check once it is, and nothing else on the row; the lines seen are the row's tooltip.
    let figures = v.hunk_figures(f, h);
    if figures.is_some_and(|t| t.viewed) {
        cell = cell.child(icon(l.check, ICON).color(l.read).key("read").a11y_hidden());
    }
    if let Some(d) = delta(l, adds, dels) {
        cell = cell.child(d);
    }
    let inner = row().key("inner").w_full().h(BAR_H).items_center().child(lead).child(cell);
    let mut r = row().w_full().h(BAR_H).items_center().fill(if here { l.cursor } else { l.gap_bg }).hover(l.hover).cursor(Cursor::Pointer).role("button").label(format!("Hunk {title}")).child(pinned(inner, view_w));
    if let Some(t) = figures {
        let seen = format!("{} of {} lines seen", t.tally.lines_seen, t.tally.lines_total);
        r = r.help(if t.viewed { format!("Viewed \u{b7} {seen}") } else { seen });
    }
    if here { r.child(cursor_mark(l)) } else { r }
}

/// The bar a hunk of whitespace-only changes is folded to while those are hidden: "whitespace only · N lines", opening like the bar of
/// unmodified lines (column A's button, a press on the row, `Enter`, `z o`) to the hunk as it is.
fn ws_row(v: &ChangeView, l: &Look, f: usize, h: usize, here: bool, view_w: f32) -> El {
    let words = v.ws_text(f, h);
    let n = v.quiet_count(f, h) as u32;
    let all = slot_button(l, "slot", "lead-icon", &ic::EXPAND, format!("Show {}", lines(n)), move |s: &mut Rundr, tx: &mut Tx| s.change_open_ws(f, h, tx));
    let lead = lead(l, v.digits, BAR_H, all, None);
    let cell = row().key("cell").h(BAR_H).items_center().gap(GAP).pl(TEXT_PAD).child(text(words.clone()).font(l.small).color(l.text).single_line().key("bar-text"));
    let inner = row().key("inner").h(BAR_H).items_center().child(lead).child(cell);
    let r = row().w_full().h(BAR_H).items_center().fill(if here { l.cursor } else { l.gap_bg }).hover(l.hover).cursor(Cursor::Pointer).role("button").label(words).child(pinned(inner, view_w));
    if here { r.child(cursor_mark(l)) } else { r }
}

/// The bar at the end of the diff while test files are hidden: "12 test files hidden · show". Column A's button, a press on the row and `Enter` turn
/// "Hide test files" off (the setting, so every view and the next launch have them listed); it is the bar of whitespace-only changes' shape on the grid.
fn hidden_row(v: &ChangeView, l: &Look, n: u32, here: bool, view_w: f32) -> El {
    let words = super::kinds::bar_text(n);
    let show = slot_button(l, "slot", "lead-icon", &ic::EXPAND, "Show the test files".to_owned(), |s: &mut Rundr, tx: &mut Tx| s.change_show_tests(tx));
    let lead = lead(l, v.digits, BAR_H, show, None);
    let cell = row().key("cell").h(BAR_H).items_center().gap(GAP).pl(TEXT_PAD).child(text(words.clone()).font(l.small).color(l.text).single_line().key("bar-text"));
    let inner = row().key("inner").h(BAR_H).items_center().child(lead).child(cell);
    let r = row().w_full().h(BAR_H).items_center().fill(if here { l.cursor } else { l.gap_bg }).hover(l.hover).cursor(Cursor::Pointer).role("button").label(words).child(pinned(inner, view_w));
    if here { r.child(cursor_mark(l)) } else { r }
}

/// One cell of the gutter: a line number right-aligned in its column (an empty cell where the line has none on that side). When
/// `select` is the row it is in and the half the number belongs to, a press on the cell selects the line (Shift extends the selection).
pub(super) fn number(l: &Look, n: Option<u32>, digits: u32, color: Color, select: Option<(usize, Side)>) -> El {
    let mut c = row().w(layout::number_w(l.adv, digits)).min_h(LINE_H).self_stretch().px(NUMBER_PAD).justify_end().items_start().a11y_hidden();
    if let Some(n) = n {
        c = c.child(text(n.to_string()).font(l.font).color(color));
    }
    match select {
        Some((at, side)) => c.cursor(Cursor::Pointer).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_select_press(at, side, tx)),
        None => c,
    }
}

fn ctx_row(v: &ChangeView, l: &Look, i: usize, f: usize, old: u32, new: u32, here: bool) -> El {
    let text = v.ctx_text(f, new);
    let colours = v.ctx_colours(f, new);
    let line = CodeLine { kind: LineKind::Context, old: Some(old), new: Some(new), code: text, colours: &colours, words: &[], no_newline: false, seen: false, note: false, selected: false, emphasised: false, selectable: false, buffer: false, quiet: false };
    code_row(v, l, i, &line, here)
}

fn line_row(v: &ChangeView, l: &Look, i: usize, f: usize, h: usize, line: usize, here: bool) -> El {
    let file: &FileDiff = &v.diff.files()[f];
    let lines = &file.hunks[h].lines;
    let ln = &lines[line];
    let colours = v.line_colours(f, h, line);
    // A change that is only whitespace, while those are hidden, is drawn as an unchanged line: no tint, no bar, no marked words, the new
    // text; a pair of lines is this one row, with the old number of the removed line it was paired with next to the new one.
    let class = v.quiet_class(f, h, line);
    let (kind, old, words): (LineKind, Option<u32>, &[Range<usize>]) = match class {
        Ws::No => (ln.kind, ln.old, &ln.changes),
        Ws::Pair(p) => (LineKind::Context, lines.get(p as usize).and_then(|partner| partner.old).or(ln.old), &[]),
        Ws::Blank => (LineKind::Context, ln.old, &[]),
    };
    let spec = CodeLine {
        kind,
        old,
        new: ln.new,
        code: &ln.text,
        colours: &colours,
        words,
        no_newline: ln.no_newline,
        seen: v.line_seen(f, h, line),
        note: v.has_note(f, h, line as u32),
        selected: v.selected(f as u32, h as u32, line as u32),
        emphasised: v.emphasised_row(f as u32, h as u32, line as u32),
        selectable: true,
        buffer: false,
        quiet: class != Ws::No,
    };
    code_row(v, l, i, &spec, here)
}

/// A line of the whole-file buffer: the new numbers only, in the same grid; a line this change added is marked in the gutter.
fn buffer_row(v: &ChangeView, l: &Look, i: usize, no: u32, here: bool) -> El {
    let colours = v.buffer_colours(no);
    let kind = if v.buffer_changed(no) { LineKind::Added } else { LineKind::Context };
    let line = CodeLine { kind, old: None, new: Some(no), code: v.buffer_text(no), colours: &colours, words: &[], no_newline: false, seen: false, note: false, selected: false, emphasised: false, selectable: false, buffer: true, quiet: false };
    code_row(v, l, i, &line, here)
}

/// What a row of code is, for [`code_row`].
pub(super) struct CodeLine<'a> {
    pub(super) kind: LineKind,
    pub(super) old: Option<u32>,
    pub(super) new: Option<u32>,
    pub(super) code: &'a str,
    pub(super) colours: &'a [rune_kit::syntax::Highlight],
    /// The words that changed inside the line: tinted in every change style.
    pub(super) words: &'a [Range<usize>],
    pub(super) no_newline: bool,
    pub(super) seen: bool,
    /// A note covers the line: its mark is in column A.
    pub(super) note: bool,
    pub(super) selected: bool,
    /// Washed for a moment: the line is in the excerpt of the step Review was just opened on from the player.
    pub(super) emphasised: bool,
    /// Pressing its numbers selects it.
    pub(super) selectable: bool,
    /// A line of the file buffer: never a wash across the row, and its gutter marks an added line.
    pub(super) buffer: bool,
    /// A change of whitespace only, hidden while the option says so: drawn as an unchanged line, with a faint mark in column A.
    pub(super) quiet: bool,
}

/// How a line of code is washed, as (the text's fill, the gutter's): the change style's tint of its kind, a selection's hue over the plain
/// background (so the whole range reads as one thing whichever lines it holds; the cursor on one of them is a shade stronger), a step's
/// excerpt just opened from the player, or the cursor's own colour.
pub(super) fn wash(l: &Look, line: &CodeLine, here: bool) -> (Color, Color) {
    let tints = l.tints(line.kind);
    let fill_style = l.style == ChangeStyle::Fill;
    let base_fill = if fill_style && !line.buffer { tints.map_or(l.bg, |t| t.line) } else { l.bg };
    let base_gutter = if fill_style { tints.map_or(l.bg, |t| t.gutter) } else { l.bg };
    if line.selected {
        let more = if here { 0.08 } else { 0.0 };
        (tint(l.bg, l.accent, l.select.0 + more), tint(l.bg, l.accent, l.select.1 + more))
    } else if line.emphasised {
        // The lines of a step just opened from the player: the selection's hue, a shade lighter, for a moment.
        (tint(l.bg, l.accent, l.select.0 * 0.75), tint(l.bg, l.accent, l.select.1 * 0.75))
    } else if here {
        (l.cursor, l.cursor_gutter)
    } else {
        (base_fill, base_gutter)
    }
}

/// The first column of a line of code: a thin bar in the colour of its kind, the `+` or `-` of the classic style, or a spacer.
pub(super) fn first_col(l: &Look, kind: LineKind) -> El {
    match (l.tints(kind), l.style) {
        (Some(t), ChangeStyle::Classic) => row().key("bar").w(l.bar).self_stretch().justify_center().items_start().a11y_hidden().child(text(if kind == LineKind::Added { "+" } else { "-" }).font(l.font).color(t.count).key("sign")),
        (Some(t), _) => col().key("bar").w(l.bar).self_stretch().fill(t.bar).a11y_hidden(),
        (None, _) => col().key("bar").w(l.bar).self_stretch().a11y_hidden(),
    }
}

/// The colour of a line number: the kind's in `fill` and `bars` (in `classic` the sign carries it).
pub(super) fn number_color(l: &Look, kind: LineKind) -> Color {
    match (l.tints(kind), l.style) {
        (Some(t), ChangeStyle::Fill | ChangeStyle::Bars) => t.number,
        _ => l.faint,
    }
}

/// The text of a line of code in a cell of column C: wrapped, it takes the column's width and as many lines as it needs, breaking inside a word
/// only where the word alone is longer than a line; not wrapped, it is one line as wide as itself, and in the unified layout the list scrolls
/// sideways to it. In the split layout not wrapped, the text is clipped to its half and shifted by the view's sideways offset (`xscroll`),
/// the same in every row, so both halves move together. `hits` are the search hits to tint (byte ranges of the line, and the colour of each).
/// `width` is the cell's own width (the old half of a split row, whole points so the divider is on a pixel); without it the cell takes what
/// the row has left.
pub(super) fn text_cell(l: &Look, line: &CodeLine, hits: Vec<(Range<usize>, Color)>, text_key: &'static str, width: Option<f32>) -> El {
    let spans = line_spans(l, line, hits);
    let (shown, spans) = tabbed(line.code, spans);
    // A text takes the width it is given and wraps there (`rich` wraps), so one that is not to wrap, in a half that clips it, is given its own width
    // (the font is monospaced): a character to spare, and room for a tab, whose own advance the layout does not tell.
    let own = (shown.chars().count() as f32 + 1.0 + 8.0 * shown.matches('\t').count() as f32) * l.adv;
    let t = rich(shown, spans).font(l.font).color(l.text).key(text_key);
    let t = if l.wrap { t.wrap_anywhere() } else { t.single_line() };
    let body = if l.split && !l.wrap { col().key("clip").w_full().min_w(0.0).clip_rounded(0.0).child(t.w(own).offset(-l.xscroll, 0.0).offset_motion(Anim::INSTANT)) } else { t };
    let mut cell = match width {
        Some(w) => col().w(w).min_w(0.0).pl(TEXT_PAD).pr(TRAIL),
        None => col().grow(1.0).min_w(0.0).pl(TEXT_PAD).pr(TRAIL),
    }
    .child(body);
    if l.wrap {
        cell = cell.shrink();
    }
    if line.no_newline {
        cell = cell.child(text("No newline at end of file").font(l.small).color(l.muted).opacity(0.6).key("eof").pb(space::NUDGE));
    }
    cell
}

/// A line of code on the grid: the first column (a bar, or the sign in `classic`), A (a seen line's mark, or the note's), the two
/// numbers, and the text. What is washed in colour is the change style's; the cursor and the selection tint over it.
pub(super) fn code_row(v: &ChangeView, l: &Look, i: usize, line: &CodeLine, here: bool) -> El {
    code_row_with(v, l, i, line, here, None)
}

/// [`code_row`] with the letter of a walkthrough note on the line, in column A (the player's code panel).
pub(super) fn code_row_with(v: &ChangeView, l: &Look, i: usize, line: &CodeLine, here: bool, letter: Option<char>) -> El {
    let (fill, gutter_fill) = wash(l, line, here);
    let color = number_color(l, line.kind);
    let select = line.selectable.then_some(i);
    // In the split layout a file with one side only is drawn in one column across the whole width: one number cell (the side it has), so its
    // text starts where every other row's does.
    let numbers = |gutter: El| {
        if l.split {
            let (no, side) = if line.new.is_some() { (line.new, "nn") } else { (line.old, "no") };
            gutter.child(number(l, no, v.gutter_digits(), color, select.map(|at| (at, Side::New))).key(side))
        } else {
            gutter
                .child(number(l, line.old, v.gutter_digits(), color, select.map(|at| (at, Side::New))).key("no"))
                .child(number(l, line.new, v.gutter_digits(), color, select.map(|at| (at, Side::New))).key("nn"))
        }
    };
    let credit = (line.seen && i != usize::MAX).then(|| v.row_credit(i)).flatten();
    // A line of the diff that a thread of the request's discussion is under carries its mark (the Read layout draws no row of the diff).
    let thread = match v.rows.get(i) {
        Some(&Row::Line { f, h, i: at }) if i != usize::MAX => v.thread_mark(f as usize, h as usize, at),
        _ => None,
    };
    let gutter = numbers(row().key("gutter").self_stretch().items_stretch().fill(gutter_fill).child(first_col(l, line.kind)).child(mark_slot(l, line.seen, line.note, thread, line.quiet, letter, credit.as_deref()))).sticky_left(0.0);
    let (hits, here_col) = v.hits(i);
    let hit_marks: Vec<(Range<usize>, Color)> = hits.iter().map(|h| (h.col..h.col + h.len, if here_col == Some(h.col) { l.hit_here } else { l.hit })).collect();
    let cell = text_cell(l, line, hit_marks, "text", None);
    let (kind, no) = (if line.quiet { "whitespace-only change" } else { kind_word(line.kind) }, line.new.or(line.old).unwrap_or(0));
    let mut r = row().w_full().min_h(LINE_H).items_start().fill(fill).hover(l.hover).role("listitem").label(format!("{kind} line {no}: {}", line.code));
    if line.seen {
        r = r.description("Seen");
    }
    if line.selected {
        r = r.description("Selected");
    }
    let mut r = r.child(gutter).child(cell.key("code"));
    if line.selected {
        // The tint is the look; this is the mark a script finds the selected rows by.
        r = r.child(el().key("selected").absolute(0.0, 0.0).size(1.0, 1.0).a11y_hidden());
    }
    if here { r.child(cursor_mark(l)) } else { r }
}

/// The spans of a line's code: its syntax colours, and as backgrounds the search hits and then the words that changed inside the line.
/// The words are marked in every change style (the style decides only what is washed across the row).
fn line_spans(l: &Look, line: &CodeLine, mut backgrounds: Vec<(Range<usize>, Color)>) -> Vec<Span> {
    let syntax: Vec<(Range<usize>, Color)> = line.colours.iter().map(|(r, p)| (r.clone(), l.syntax.paint(*p))).collect();
    if let Some(t) = l.tints(line.kind) {
        backgrounds.extend(line.words.iter().map(|r| (r.clone(), t.word)));
    }
    layer(line.code.len(), &syntax, &backgrounds)
}

/// Column A of a line of code: the letter of a walkthrough note when the player's excerpt has one on the line, else the note's mark when a note
/// covers the line, else the faint mark of a whitespace-only change that is hidden, else a thin mark when the line has been seen. A line that wraps
/// is one row with one mark, on its first visual line: the slot is as tall as the row and the mark sits in its first [`LINE_H`].
pub(super) fn mark_slot(l: &Look, seen: bool, note: bool, thread: Option<bool>, quiet: bool, letter: Option<char>, credit: Option<&str>) -> El {
    let slot = row().key("mark").w(SLOT).self_stretch().justify_center().items_start().a11y_hidden();
    if let Some(letter) = letter {
        slot.pt((LINE_H - ICON) / 2.0).child(letter_chip(l, letter))
    } else if note {
        slot.pt((LINE_H - ICON) / 2.0).child(icon(&ic::COMMENT, ICON).color(l.accent).key("note-mark"))
    } else if let Some(resolved) = thread {
        // The request's discussion has a thread under this line: a bubble, in the icon ink while it waits for an answer (no hue) and faint once resolved.
        slot.pt((LINE_H - ICON) / 2.0).help("Discussion thread").child(icon(&ic::SPEECH_BUBBLE, ICON).color(if resolved { l.faint } else { l.icon }).key("thread-mark"))
    } else if quiet {
        slot.help("whitespace only").child(text("\u{b7}").font(l.font).color(l.faint).key("quiet-mark"))
    } else if seen {
        let mark = slot.pt((LINE_H - layout::icon::MARK) / 2.0).child(el().key("seen").w(2.0).h(layout::icon::MARK).radius(layout::radius::MARK).fill(l.seen));
        // A line counted because the commit that wrote it was read: the same mark, and which commit says so (on the whole slot, so a pointer finds it).
        match credit {
            Some(sha) => mark.help(format!("Seen in commit {sha}")),
            None => mark,
        }
    } else {
        slot
    }
}

/// The letter of a walkthrough note (A, B, C...): an [`ICON`] square outlined in the accent with the letter in it, in column A both on the
/// excerpt's line and before the note's words under the excerpt.
pub(super) fn letter_chip(l: &Look, letter: char) -> El {
    row()
        .key("note-letter")
        .size(ICON, ICON)
        .center()
        .radius(l.radius.sm)
        .border(1.0, l.accent)
        .child(text(letter.to_string()).font(l.badge).color(l.accent).single_line().key("letter"))
}

pub(super) fn kind_word(kind: LineKind) -> &'static str {
    match kind {
        LineKind::Added => "added",
        LineKind::Removed => "removed",
        LineKind::Context => "unchanged",
    }
}

/// Spans for a line from its syntax colours and the byte ranges given a background (search hits, then word changes;
/// the first that covers a place wins): cut where any starts or ends, so each piece has one colour and one background.
fn layer(len: usize, syntax: &[(Range<usize>, Color)], backgrounds: &[(Range<usize>, Color)]) -> Vec<Span> {
    let mut cuts: Vec<usize> = syntax.iter().flat_map(|(r, _)| [r.start, r.end]).chain(backgrounds.iter().flat_map(|(r, _)| [r.start, r.end])).collect();
    cuts.retain(|&c| c <= len);
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<Span> = Vec::new();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let color = syntax.get(syntax.partition_point(|(r, _)| r.end <= a)).filter(|(r, _)| r.start <= a).map(|(_, c)| *c);
        let bg = backgrounds.iter().find(|(r, _)| r.start <= a && a < r.end).map(|(_, c)| *c);
        if color.is_none() && bg.is_none() {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.end as usize == a && last.color == color && last.bg == bg => last.end = b as u32,
            _ => {
                let mut sp = Span::new(a, b);
                sp.color = color;
                sp.bg = bg;
                out.push(sp);
            }
        }
    }
    out
}

/// `code` as drawn: text layout draws a tab as one space, so each tab is followed by spaces up to the next four-column
/// stop. The text, and `spans` moved to match.
fn tabbed(code: &str, mut spans: Vec<Span>) -> (String, Vec<Span>) {
    if !code.contains('\t') {
        return (code.to_owned(), spans);
    }
    let mut shown = String::with_capacity(code.len() + 8);
    // (byte in `code` after the tab, bytes added up to and including it)
    let mut shifts: Vec<(usize, usize)> = Vec::new();
    let mut col = 0;
    for (i, ch) in code.char_indices() {
        shown.push(ch);
        col += 1;
        if ch == '\t' {
            let pad = 3 - (col - 1) % 4;
            shown.extend(std::iter::repeat_n(' ', pad));
            col += pad;
            shifts.push((i + ch.len_utf8(), shifts.last().map_or(0, |s| s.1) + pad));
        }
    }
    let shift = |b: u32| match shifts.partition_point(|s| s.0 <= b as usize) {
        0 => b,
        n => b + shifts[n - 1].1 as u32,
    };
    for sp in &mut spans {
        (sp.start, sp.end) = (shift(sp.start), shift(sp.end));
    }
    (shown, spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_pad_to_four_columns() {
        let (shown, spans) = tabbed("a\tb\t\tc", vec![Span::new(2, 3)]);
        assert_eq!(shown, "a\t  b\t  \t   c");
        assert_eq!(&shown[spans[0].start as usize..spans[0].end as usize], "b");
        assert_eq!(tabbed("none", vec![]).0, "none");
    }

    #[test]
    fn a_background_cuts_a_colour_and_the_first_background_wins() {
        let (red, green, blue) = (Color::WHITE, Color::BLACK, Color::TRANSPARENT);
        let spans = layer(10, &[(0..6, red)], &[(3..8, green), (5..9, blue)]);
        let got: Vec<(u32, u32, Option<Color>, Option<Color>)> = spans.iter().map(|s| (s.start, s.end, s.color, s.bg)).collect();
        assert_eq!(got, vec![(0, 3, Some(red), None), (3, 6, Some(red), Some(green)), (6, 8, None, Some(green)), (8, 9, None, Some(blue))]);
    }

    #[test]
    fn row_keys_name_file_hunk_and_line() {
        assert_eq!(row_key(Row::Line { f: 1, h: 0, i: 2 }), "f1.h0.l2");
        assert_eq!(row_key(Row::Hunk { f: 1, h: 3 }), "f1.h3");
        assert_eq!(row_key(Row::Bar { f: 0, gap: 1 }), "f0.g1");
        assert_eq!(row_key(Row::File(4)), "f4");
    }

    #[test]
    fn the_words_that_changed_are_marked_in_every_change_style_and_only_on_added_and_removed_lines() {
        let range = 4..11usize;
        let words = std::slice::from_ref(&range);
        for dark in [true, false] {
            let kit = crate::theme::kit(dark);
            for style in ChangeStyle::ALL {
                let l = Look::new(kit, style);
                let spec = |kind| CodeLine { kind, old: None, new: Some(1), code: "let new_name = 1;", colours: &[], words, no_newline: false, seen: false, note: false, selected: false, emphasised: false, selectable: false, buffer: false, quiet: false };
                let marked = |kind| line_spans(&l, &spec(kind), Vec::new()).iter().map(|s| (s.start, s.end, s.bg.is_some())).collect::<Vec<_>>();
                assert_eq!(marked(LineKind::Added), [(4, 11, true)], "{style:?} dark={dark}: the word's own background");
                assert_eq!(marked(LineKind::Removed), [(4, 11, true)], "{style:?} dark={dark}");
                assert!(marked(LineKind::Context).is_empty(), "{style:?}: an unchanged line has no marks");
                assert_eq!(l.bar, layout::bar_w(style));
            }
        }
    }

    #[test]
    fn the_first_column_is_a_thin_bar_in_fill_and_bars_and_a_sign_column_in_classic_and_the_grid_follows_it() {
        assert_eq!((layout::bar_w(ChangeStyle::Fill), layout::bar_w(ChangeStyle::Bars)), (layout::BAR, layout::BAR));
        assert!(layout::bar_w(ChangeStyle::Classic) > layout::BAR, "room for a sign");
        let (fill, classic) = (layout::text_x(7.8, 3, layout::bar_w(ChangeStyle::Fill), layout::CELLS_UNIFIED), layout::text_x(7.8, 3, layout::bar_w(ChangeStyle::Classic), layout::CELLS_UNIFIED));
        assert_eq!(classic - fill, layout::bar_w(ChangeStyle::Classic) - layout::BAR, "column C moves by what column one gained, on every row alike");
    }
}
