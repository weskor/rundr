//! The "New worktree" dialog drawn (`dialog` is its state and what its controls do): OpenCode's Tall preset, 480 wide, for a short form that reveals a list
//! under a choice. A mode choice (New branch, Existing branch); the branch name with the rule it breaks said under it; the branch the new one starts from, or the
//! existing branch to take, from a searchable list that opens under the field; the folder the worktree will be in; whether it opens as a space; and Cancel and the one
//! filled "Create worktree", which is off, with its reason at the footer's left, until the form is valid.
//!
//! The builders are generic over the window's state (`H: WorktreeHost`): rune's handlers run on it, so a handler is written `|s: &mut H, …|`.

use crate::WorktreeHost;
use rundr_ui::tokens::ty;
use crate::dialog::{self, Phase, Run, row_key};
use crate::model::{self, Choice, Facts, HEAD, Mode, Refusal, Verdict};
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::popover::{self, LIST, List, Opt};
use opencode_ui::style::{UI, UI_MED};
use rune::{Color, El, KeyEvent, TextStyle, Tx, col, icon, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::{SegmentedControl, Switch, TextInput};
use rune_theme_opencode::icons as ic;
use rundr_ui::buttons::{CONTROL_H, ghost_button, icon_button};
use rundr_ui::dialog::{self as ui, Spec, cancel, focusable};
use rundr_ui::widgets::{spinner, tip};

/// 12 on 18, the dialogs' small words.
const SMALL: TextStyle = ty::NOTE;
/// The folder's path.
const MONO: TextStyle = ty::MONO;
/// The most height the branch list takes before it scrolls.
const LIST_MAX: f32 = 272.0;
/// The lines of git's message the dialog shows; "Copy details" has all of it.
const SHOWN_LINES: usize = 6;

/// The dialog's layer: the scrim and the card (or the drawer, in a narrow window).
pub fn view<H: WorktreeHost>(s: &H, p: &'static Pal) -> Vec<El> {
    let w = s.worktree();
    let spec = Spec::new("worktree", "New worktree", DialogSize::Tall, close::<H>).own_keys();
    // The repository that was read a moment after "Reading the repository…" showed waits out its hold (`rundr_ui::loading`).
    let held = rundr_ui::loading::held("worktree-reading", matches!(w.phase, Phase::Reading));
    let spec = match &w.phase {
        Phase::Reading => reading(p, spec),
        _ if held => reading(p, spec),
        Phase::Refused(why) => refused(s, p, spec, why),
        Phase::Ready(facts) => form(s, p, spec, facts),
    };
    ui::layer(s, p, s.window_size(), spec)
}

/// Escape, the cross, a press outside, Cancel: the dialog closes, unless git is at work.
fn close<H: WorktreeHost>(s: &mut H) {
    dialog::close(s);
}

fn close_button<H: WorktreeHost>(p: &'static Pal, label: &str) -> El {
    focusable(p, cancel(p, "worktree-cancel", label, close::<H>))
}

fn reading<H: WorktreeHost>(p: &'static Pal, spec: Spec<H>) -> Spec<H> {
    let body = rundr_ui::motion::loading(row().key("worktree-reading").w_full().gap(8.0).center_y().child(spinner(kit(p), 14.0)).child(text("Reading the repository\u{2026}").font(UI).color(p.muted)));
    spec.body(col().key("worktree-body").w_full().child(body)).button(close_button::<H>(p, "Cancel"))
}

fn refused<H: WorktreeHost>(s: &H, p: &'static Pal, spec: Spec<H>, why: &Refusal) -> Spec<H> {
    let home = rundr_core::core_bin::home().to_string_lossy().into_owned();
    let words = why.words(&s.worktree().folder, &home);
    let body = col().key("worktree-body").w_full().child(text(words).key("worktree-refusal").font(ty::BODY).color(p.text).wrap().selectable(true));
    spec.body(body).button(close_button::<H>(p, "Close"))
}

/// A group's title in the body: OpenCode's list header (12 faint), `top` below what is above it.
fn heading(p: &Pal, key: &'static str, label: &str, top: f32) -> El {
    row().key(key).w_full().pt(top).pb(6.0).child(text(label.to_owned()).font(popover::HEADER).color(p.muted))
}

/// A line of small words under a field.
fn hint(key: &'static str, words: &str, ink: Color) -> El {
    row().key(format!("{key}-row")).w_full().pt(6.0).child(text(words.to_owned()).key(key).font(SMALL).color(ink).wrap().grow(1.0).shrink().min_w(0.0))
}

fn form<H: WorktreeHost>(s: &H, p: &'static Pal, spec: Spec<H>, facts: &Facts) -> Spec<H> {
    let w = s.worktree();
    let nk = kit(p);
    let creating = w.creating();
    let verdict = w.verdict().unwrap_or_default();
    let typed = !w.name.text.trim().is_empty();

    let mode = SegmentedControl::new(&["New branch", "Existing branch"], Some(if w.mode == Mode::NewBranch { 0 } else { 1 }))
        .label("Which branch")
        .width(None)
        .on_pick(|s: &mut H, i: usize, _tx: &mut Tx| dialog::set_mode(s, if i == 0 { Mode::NewBranch } else { Mode::Existing }))
        .build(nk)
        .key("worktree-mode");
    let mut body = col().key("worktree-body").w_full().pt(4.0).child(mode);

    match w.mode {
        Mode::NewBranch => {
            let input = TextInput::new(&w.name)
                .placeholder("feature/login")
                .label("Branch name")
                .width(None)
                .invalid(typed && verdict.branch.is_some())
                .disabled(creating)
                .on_edit(|s: &mut H| &mut s.worktree_mut().name)
                .on_change(|s: &mut H, _tx: &mut Tx| dialog::edited(s))
                .on_key(|s: &mut H, ev: &KeyEvent, _tx: &mut Tx| dialog::name_key(s, ev))
                .on_submit(|s: &mut H, _tx: &mut Tx| dialog::create(s))
                .build(nk)
                .key("worktree-name")
                .autofocus();
            body = body.child(heading(p, "worktree-h-name", "Branch name", 16.0)).child(input);
            body = body.child(match (&verdict.branch, typed) {
                (Some(problem), true) => {
                    // The rule broken, and the name put right as one press: the next try does not fail on the next rule.
                    let ink = rundr_ui::tokens::colors(p.dark).words_on(rundr_ui::tokens::Hue::Danger, rundr_ui::tokens::Surface::Layer1, rundr_ui::tokens::Ground::Base);
                    let mut line = row().key("worktree-name-hint-row").w_full().pt(6.0).gap(8.0).center_y().child(text(problem.clone()).key("worktree-name-hint").font(SMALL).color(ink).wrap().grow(1.0).shrink().min_w(0.0));
                    if let Some(fix) = model::fixed_name(&w.name.text) {
                        let name = fix.clone();
                        line = line.child(focusable(p, ghost_button(p, "worktree-name-fix", &format!("Use {fix}")).on_press(move |s: &mut H| dialog::use_name(s, &name))));
                    }
                    line
                }
                _ => hint("worktree-name-hint", "Made with the worktree, from the branch below", rundr_ui::tokens::colors(p.dark).dim(rundr_ui::tokens::On::LAYER1)),
            });
            let shown = w.rows().into_iter().find(|c| c.id == w.base).or_else(|| facts.base_choices().into_iter().find(|c| c.id == w.base)).map(|c| c.label);
            body = body.child(heading(p, "worktree-h-base", "Start from", 16.0)).child(trigger(s, p, shown.as_deref(), "Choose a branch\u{2026}"));
        }
        Mode::Existing => {
            body = body.child(heading(p, "worktree-h-branch", "Branch", 16.0)).child(trigger(s, p, w.existing.as_deref(), "Choose a branch\u{2026}"));
            if let Some(problem) = &verdict.branch {
                body = body.child(hint("worktree-branch-hint", problem, rundr_ui::tokens::colors(p.dark).words_on(rundr_ui::tokens::Hue::Danger, rundr_ui::tokens::Surface::Layer1, rundr_ui::tokens::Ground::Base)));
            }
        }
    }
    // While a branch is being chosen the list has the room, and what follows it waits (OpenCode's Tall dialog: a short form that reveals a list under a choice).
    if w.picker {
        return finish(p, spec.body(body.child(picker(s, p))), None, false, verdict.plan.is_some());
    }

    let empty = if w.mode == Mode::NewBranch { "Where it goes shows once a branch is named" } else { "Where it goes shows once a branch is chosen" };
    body = body.child(heading(p, "worktree-h-folder", "Folder", 16.0)).child(folder_line::<H>(p, &verdict, empty));
    if let Some(problem) = &verdict.place {
        body = body.child(hint("worktree-place-hint", problem, rundr_ui::tokens::colors(p.dark).danger_text));
    }

    let toggle = Switch::new(w.open_space)
        .label("Open as a new space")
        .hide_label()
        .disabled(creating)
        .on_toggle(|s: &mut H| {
            let w = s.worktree_mut();
            w.open_space = !w.open_space;
        })
        .build(nk)
        .key("worktree-open-space");
    body = body.child(
        row()
            .key("worktree-space-row")
            .role("button")
            .label("Open as a new space")
            .w_full()
            .pt(16.0)
            .gap(16.0)
            .center_y()
            // The whole row is the switch's hit box (the switch itself is 36 by 16).
            .on_press(|s: &mut H| {
                let w = s.worktree_mut();
                w.open_space = !w.open_space;
            })
            .child(
                col()
                    .key("worktree-space-words")
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(text("Open as a new space").font(UI).color(p.text))
                    .child(text("A terminal in the new folder, under its repository in the sidebar").font(SMALL).color(p.muted).wrap()),
            )
            .child(toggle),
    );

    if let Some(note) = &verdict.note {
        body = body.child(hint("worktree-note", note, p.muted).pt(16.0));
    }
    if let Run::Failed(failed) = &w.run {
        body = body.child(failure::<H>(p, failed, &verdict, &facts.home));
    }

    // The button's reason is at the footer's left, unless the form has already said it under the field it is about.
    let reason = (verdict.plan.is_none() && verdict.branch.is_none() && verdict.place.is_none()).then(|| verdict.reason.clone()).flatten();
    finish(p, spec.body(body), reason, creating, verdict.plan.is_some())
}

/// The footer: the reason the button is off, Cancel, and the one filled button.
fn finish<H: WorktreeHost>(p: &'static Pal, mut spec: Spec<H>, reason: Option<String>, creating: bool, valid: bool) -> Spec<H> {
    if let Some(reason) = reason.filter(|_| !creating) {
        spec = spec.lead(text(reason).key("worktree-reason").font(SMALL).color(p.muted).truncate());
    }
    spec.button(close_button::<H>(p, "Cancel")).button(create_button::<H>(p, creating, valid))
}

/// The field that says what is chosen and opens the list under it: a 32 pt row on `layer2`, the branch icon, the choice, a chevron.
fn trigger<H: WorktreeHost>(s: &H, p: &'static Pal, chosen: Option<&str>, empty: &str) -> El {
    let open = s.worktree().picker;
    let word = match chosen {
        Some(c) => text(c.to_owned()).key("worktree-base-text").font(UI).color(p.text),
        None => text(empty.to_owned()).key("worktree-base-text").font(UI).color(p.faint),
    };
    let t = row()
        .key("worktree-base")
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .fill(p.layer2)
        .hover(p.layer3)
        .role("combobox")
        .label(format!("Branch: {}", chosen.unwrap_or("none chosen")))
        .child(icon(&ic::BRANCH, 16.0).color(p.icon_muted))
        .child(word.truncate_fade().grow(1.0).shrink().min_w(0.0))
        .child(icon(&ic::CHEVRON_DOWN, 16.0).color(p.icon_muted))
        .on_press(|s: &mut H| dialog::picker_toggle(s));
    let t = if s.worktree().creating() { t.disabled(true).opacity(0.5) } else { t };
    focusable(p, if open { t.fill(p.layer3) } else { t })
}

/// The branch list under the field: a search row over a hairline, and rows of 32 (the label, what follows it, and for a branch that cannot be taken why).
fn picker<H: WorktreeHost>(s: &H, p: &'static Pal) -> El {
    let w = s.worktree();
    let rows = w.rows();
    let lit = w.highlight.clone().filter(|h| rows.iter().any(|c| &c.id == h && c.disabled.is_none())).or_else(|| rows.iter().find(|c| c.disabled.is_none()).map(|c| c.id.clone()));
    let field = popover::search_field(p, "worktree-search", &w.search, "Find a branch\u{2026}")
        .label("Find a branch")
        .on_edit(|s: &mut H| &mut s.worktree_mut().search)
        .on_input_change(|s: &mut H, _tx: &mut Tx| s.worktree_mut().highlight = None)
        .on_input_key(|s: &mut H, ev: &KeyEvent, tx: &mut Tx| dialog::picker_key(s, ev, tx))
        .autofocus();
    let mut list = List::new("worktree-rows", LIST);
    for c in &rows {
        list.row(option::<H>(p, c, lit.as_deref() == Some(c.id.as_str()), w.mode, w));
    }
    if rows.is_empty() {
        list.other(row().key("worktree-none").h(LIST.row_h).px(LIST.pad_l).center_y().child(text("No branch matches").font(UI).color(p.muted)), LIST.row_h);
    }
    col()
        .key("worktree-picker")
        .w_full()
        .mt(6.0)
        .radius(LIST.radius())
        .fill(p.layer1).edge(p.border)
        .child(popover::search_row(p, "worktree-search-row", field, Vec::new()))
        .child(rundr_ui::scrolls::bar(p, list.build("worktree-list", LIST_MAX)))
}

/// One row of the list. The one that is the current choice has the tick.
fn option<H: WorktreeHost>(p: &'static Pal, c: &Choice, lit: bool, mode: Mode, w: &dialog::State) -> El {
    let off = c.disabled.is_some();
    let mut opt = Opt::new(row_key(&c.id), c.label.clone()).role("option").active(lit).disabled(off);
    let chosen = match mode {
        Mode::NewBranch => w.base == c.id,
        Mode::Existing => w.existing.as_deref() == Some(c.id.as_str()),
    };
    opt = opt.checked(chosen);
    opt = match &c.disabled {
        Some(why) => opt.after(text(why.clone()).key("why").font(UI).color(p.muted).truncate().shrink().min_w(0.0)),
        None if c.id == HEAD => opt.after(text(c.detail.clone()).key("detail").font(UI).color(p.muted).single_line()),
        None => opt.after(text(c.detail.clone()).key("detail").font(UI).color(p.faint).truncate_fade().shrink().min_w(0.0)),
    };
    let (hover, pick) = (c.id.clone(), c.id.clone());
    popover::option_tx::<H>(p, LIST, opt, move |s: &mut H, _tx: &mut Tx| s.worktree_mut().highlight = Some(hover.clone()), move |s: &mut H, _tx: &mut Tx| dialog::choose(s, &pick))
        .fill(if lit { p.row_active } else { Color::TRANSPARENT })
}

/// The folder line: the path in the mono face, muted, with a button that copies it.
fn folder_line<H: WorktreeHost>(p: &'static Pal, v: &Verdict, empty: &str) -> El {
    match &v.folder {
        Some(path) => row()
            .key("worktree-folder-row")
            .w_full()
            .gap(8.0)
            .center_y()
            .child(text(path.clone()).key("worktree-folder").font(MONO).color(p.muted).truncate_head().selectable(true).grow(1.0).shrink().min_w(0.0).help(path.clone()))
            .child(tip(icon_button(p, "worktree-folder-copy", &ic::COPY, "Copy folder", CONTROL_H, false).on_press_tx(|s: &mut H, tx: &mut Tx| dialog::copy_folder(s, tx)), "Copy folder")),
        None => text(empty.to_owned()).key("worktree-folder").font(SMALL).color(p.faint),
    }
}

/// What git said when it failed: the first lines, selectable, and "Copy details" for the whole of it.
fn failure<H: WorktreeHost>(p: &'static Pal, failed: &model::Failed, v: &Verdict, home: &str) -> El {
    let message = model::first_lines(&failed.message, SHOWN_LINES);
    let cut = failed.message.lines().filter(|l| !l.trim().is_empty()).count() > SHOWN_LINES;
    let mut card = col()
        .key("worktree-git-problem")
        .w_full()
        .mt(16.0)
        .padding(12.0)
        .gap(8.0).radius(rundr_ui::tokens::radius::CONTROL)
        .fill(p.danger.alpha(0.08))
        .child(
            row()
                .key("worktree-error-head")
                .w_full()
                .gap(8.0)
                .center_y()
                .child(text("Git could not make the worktree").font(UI_MED).color(p.text).key("worktree-error-title").grow(1.0).shrink().min_w(0.0))
                .child(ghost_button(p, "worktree-error-copy", "Copy details").on_press_tx(|s: &mut H, tx: &mut Tx| dialog::copy_details(s, tx))),
        )
        .child(text(message).key("worktree-error-text").font(SMALL).color(p.text).wrap().selectable(true));
    if cut {
        card = card.child(text("The rest is in Copy details").font(SMALL).color(p.muted));
    }
    if failed.left {
        let at = v.folder.as_deref().map(|f| model::tilde(f, home)).unwrap_or_default();
        card = card.child(text(format!("The folder {at} is there. Nothing was removed.")).key("worktree-error-left").font(SMALL).color(p.muted).wrap());
    }
    if let Some(branch) = &failed.branch {
        card = card.child(text(format!("Git made the branch {branch} before it stopped. It stays.")).key("worktree-error-branch").font(SMALL).color(p.muted).wrap());
    }
    card
}

/// "Create worktree": the one filled button; off until the form is valid; "Creating…" with the ring while git runs.
fn create_button<H: WorktreeHost>(p: &'static Pal, creating: bool, valid: bool) -> El {
    if creating {
        let spinner = rune_kit::Spinner::new().size(14.0).color(p.q.contrast_text).build(kit(p)).key("ring");
        return row()
            .key("worktree-create")
            .h(CONTROL_H)
            .px(11.0)
            .gap(6.0).radius(rundr_ui::tokens::radius::CONTROL)
            .center()
            .fill(p.contrast)
            .opacity(0.7)
            .role("button")
            .label("Creating\u{2026}")
            .disabled(true)
            .child(spinner)
            .child(text("Creating\u{2026}").font(UI_MED).color(p.q.contrast_text));
    }
    if !valid {
        // A disabled primary is `layer2` with `faint` words: it reads as what it is, not as a dimmed button to press.
        return focusable(p, ui::primary_off(p, "worktree-create", "Create worktree"));
    }
    focusable(p, ui::primary(p, "worktree-create", "Create worktree", |s: &mut H, _tx: &mut Tx| dialog::create(s)))
}
