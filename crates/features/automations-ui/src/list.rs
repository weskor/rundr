//! The list beside the inspector (`packages/app/src/automations/{route,view}.tsx`): Global first, then each workspace's own, each group with a quiet heading; Completed ones fold behind a
//! disclosure. A row is a status dot, the name, what it does in one sentence ("When a pipeline fails, sends to the agent in each workspace") and the one state it is in ("Active · fired 26m ago", "Waiting: …", "Held for you: 1 message"); on hover the row offers
//! Pause or Resume, and its `⋯` menu has pause or resume, run now, duplicate, edit and delete. In a workspace's own view each global automation has its switch.

use opencode_ui::focus::FocusExt as _;
use opencode_ui::palette::Pal;
use opencode_ui::popup::{Align, Item, Menu, MenuButton as _};
use rune::{Anim, Color, Direction, El, Tx, col, icon, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::Switch;
use rune_theme_opencode::icons as ic;
use rundr_automations::gate::Cause;
use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;

use super::mode;
use super::model::{Dot, Group, Held, Row, Waiting};
use rundr_automations::engine::HeldPhase;
use super::parts::{GROUP, GROUP_NAME, ROW_SUB, ROW_SUB_NAME, ROW_TITLE, Reach as _, more_button, row_dot, row_dot_words};
use super::words;

use crate::*;

/// One line of the list: a group's heading, one of its rows (by position in the group), the fold of its finished ones, or the workspace's "Forget" block.
#[derive(Clone, Copy)]
enum Line {
    Heading(usize),
    Row(usize, usize),
    Done(usize, usize, bool),
    Forget,
}

/// The list, as a scrolling column of groups. Only the lines in and near the view are built and laid out (`virtual_rows`): 300 automations cost what a screenful does, not 300 rows each time something on the page changes.
pub fn pane<H: AutosView>(s: &H, p: &'static Pal, groups: &Rc<Vec<Group>>, selected: Option<&str>, workspace_view: bool) -> El {
    let query = !s.autos().query.text.trim().is_empty();
    let now = autos_now(s);
    let mut lines: Vec<Line> = Vec::new();
    for (g, group) in groups.iter().enumerate() {
        let (open, hidden): (Vec<usize>, Vec<usize>) = (0..group.rows.len()).partition(|&r| !group.rows[r].finished());
        lines.push(Line::Heading(g));
        lines.extend(open.into_iter().map(|r| Line::Row(g, r)));
        if !hidden.is_empty() {
            let shown = s.autos().show_done || query;
            lines.push(Line::Done(g, hidden.len(), shown));
            if shown {
                lines.extend(hidden.into_iter().map(|r| Line::Row(g, r)));
            }
        }
    }
    let forget_key = s.autos().workspace.clone().filter(|_| workspace_view);
    if forget_key.is_some() {
        lines.push(Line::Forget);
    }
    let content = if groups.is_empty() {
        col().key("auto-list").w_full().child(row().w_full().px(6.0).py(24.0).justify_center().child(text("No automations match your search.").font(opencode_ui::widgets::BODY).color(p.faint).wrap()))
    } else {
        let lines = Rc::new(lines);
        let (key_groups, key_lines) = (groups.clone(), lines.clone());
        let key_of = move |i: usize| match key_lines[i] {
            Line::Heading(g) => format!("auto-line-heading-{}", key_groups[g].key),
            Line::Row(g, r) => format!("auto-line-{}", key_groups[g].rows[r].id),
            Line::Done(g, ..) => format!("auto-line-done-{}", key_groups[g].key),
            Line::Forget => "auto-line-forget".to_owned(),
        };
        let key_for_build = key_of.clone();
        let (groups, selected, count) = (groups.clone(), selected.map(str::to_owned), lines.len());
        let version = lines.iter().map(|l| match l { Line::Heading(g) => (0, *g, 0), Line::Row(g, r) => (1, *g, *r), Line::Done(g, n, _) => (2, *g, *n), Line::Forget => (3, 0, 0) }).fold(0u64, |h, (a, b, c)| h.wrapping_mul(1_000_003).wrapping_add((a * 7919 + b * 104_729 + c) as u64));
        rundr_ui::roving::list(col()
            .key("auto-list")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                count,
                76.0,
                move |_: &H, i| std::borrow::Cow::Owned(key_of(i)),
                move |s: &H, i| {
                    // The gaps of the column of sections it was: 16 above a group, 4 between the lines of one.
                    let top = if i == 0 { 0.0 } else if matches!(lines[i], Line::Heading(_)) { 16.0 } else { 4.0 };
                    let line = match lines[i] {
                        Line::Heading(g) => heading(p, &groups[g].key, &groups[g].title, groups[g].rows.len()),
                        Line::Row(g, r) => {
                            let row = &groups[g].rows[r];
                            list_row(s, p, row, selected.as_deref() == Some(row.id.as_str()), workspace_view, now)
                        }
                        Line::Done(g, n, shown) => done_toggle::<H>(p, &groups[g].key, n, shown),
                        Line::Forget => forget_block::<H>(p, forget_key.clone().unwrap_or_default()),
                    };
                    col().key(key_for_build(i)).w_full().pt(top).child(line)
                },
            )
            .virtual_rows_version(version), "Automations")
    };
    rundr_ui::scrolls::area(p, "auto-list-scroll", rundr_ui::scrolls::Cue::Body, col().w_full().grow(1.0).shrink().min_h(0.0), content)
}

/// "Forget this workspace's automations…": what a workspace's own view ends with.
fn forget_block<H: AutosView>(p: &Pal, key: String) -> El {
    let forget = row()
        .key("auto-forget")
        .role("button")
        .reach()
        .label("Forget this space\u{2019}s automations")
        .h(rundr_ui::tokens::space::H_CONTROL)
        .px(6.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .hover(p.hover)
        .on_press_tx(move |s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::AskForget { workspace: key.clone() }, tx))
        .child(text("Forget this space\u{2019}s automations\u{2026}").font(ROW_SUB).color(p.muted));
    col().key("auto-forget-block").w_full().gap(2.0).child(text("They are deleted with the space. Here you can do it now.").font(ROW_SUB).color(p.faint).wrap().px(6.0)).child(forget)
}

/// A group's heading: its title in the muted ink and how many it holds.
fn heading(p: &Pal, key: &str, title: &str, count: usize) -> El {
    row()
        .key(format!("auto-heading-{key}"))
        .w_full()
        .h(24.0)
        .px(6.0)
        .gap(6.0)
        .center_y()
        .role("heading")
        .label(title.to_owned())
        .child(text(title.to_owned()).font(GROUP_NAME).color(p.muted).truncate_fade())
        .child(text(count.to_string()).font(GROUP).color(p.faint))
}

/// "Completed 1 ▸": the finished ones, folded.
fn done_toggle<H: AutosView>(p: &Pal, group: &str, count: usize, open: bool) -> El {
    let group = group.to_owned();
    row()
        .key(format!("auto-done-{group}"))
        .role("button")
        .reach()
        .label("Completed")
        .expanded(open)
        .w_full()
        .h(rundr_ui::tokens::space::H_CONTROL)
        .px(6.0)
        .gap(6.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .hover(p.hover)
        .on_press_tx(move |s: &mut H, tx: &mut Tx| {
            tx.instant();
            s.autos_mut().show_done = !s.autos().show_done;
        })
        .child(text("Completed").font(GROUP).color(p.muted))
        .child(text(count.to_string()).font(GROUP).color(p.faint))
        .child(icon(&ic::FILL_TRIANGLE_DOWN, 14.0).color(p.icon_muted).rotate(if open { 0.0 } else { -FRAC_PI_2 }).rotate_motion(Anim::INSTANT))
}

/// The status line of a row, the one state it is in: "Active · fired 4 min ago", "Paused · never fired", and for a timer "· next in 2 h" (`rundr_ui::when`). A message that is held or waits says that
/// instead ([`held_line`], [`waiting_line`]). It is information, so it is `muted`, never `faint`.
fn status_line(p: &Pal, r: &Row, now: i64) -> El {
    let font = ROW_SUB;
    let ink = match r.dot {
        Dot::Active => p.muted,
        Dot::Failed => parts::danger(p),
        _ => p.muted,
    };
    let mut line = row().key("auto-status").gap(0.0).center_y().min_w(0.0).child(text(r.status.clone()).font(font).color(ink)).child(text(" \u{b7} ").font(font).color(p.muted));
    line = match r.last {
        Some(at) => line.child(text("fired ").font(font).color(p.muted)).child(rundr_ui::when::stamp(font, p.muted, at, now).key("auto-last")),
        None => line.child(text("never fired").font(font).color(p.muted)),
    };
    if let Some(at) = r.next.filter(|_| r.dot == Dot::Active && r.listens.is_yes()) {
        line = line.child(text(" \u{b7} next ").font(font).color(p.muted)).child(rundr_ui::when::stamp_until(font, p.muted, at, now).key("auto-next"));
    }
    line
}

/// The `⋯` menu of an automation. A row's has everything; the inspector's (`bar`) leaves out Pause or Resume and Edit, which sit beside its trigger as buttons.
pub fn menu_of(r: &Row, bar: bool) -> Menu {
    let mut menu = Menu::new("Automation").align(Align::End).min_width(220.0);
    if !bar {
        menu = menu.item(if r.paused() { Item::new("resume", "Resume") } else { Item::new("pause", "Pause").enabled(!r.finished()) });
    }
    menu = menu.item(if r.finished() {
        rundr_ui::menu::off("run", "Run now\u{2026}", "It has finished")
    } else if r.paused() {
        rundr_ui::menu::off("run", "Run now\u{2026}", "Resume it first")
    } else {
        Item::new("run", "Run now\u{2026}")
    });
    menu = menu.item(Item::new("duplicate", "Duplicate"));
    if !bar {
        menu = menu.item(Item::new("edit", "Edit\u{2026}"));
    }
    if r.paused() && r.last_output.is_some() {
        menu = menu.item(Item::new("output", "Show last output"));
    }
    if r.waiting.is_some() {
        menu = menu.separator().item(Item::new("skip", "Skip this event")).item(Item::new("why", "Why isn\u{2019}t it sending?"));
    }
    menu.separator().item(Item::new("delete", "Delete\u{2026}").danger(true))
}

/// What a row of the `⋯` menu does.
pub fn act(s: &mut dyn AutosHost, r: &Row, picked: &str, tx: &mut Tx) {
    let id = r.id.as_str();
    match picked {
        "skip" | "why" if r.waiting.is_none() => {}
        "skip" => autos_skip_waiting(s, id, r.waiting.as_ref().map_or("", |w| w.key.as_str())),
        "why" => autos_why(s, r.waiting.as_ref().map_or("", |w| w.key.as_str()), tx),
        "pause" => autos_pause(s, id),
        "resume" => autos_resume_ask(s, id, tx),
        "run" => autos_ask_run(s, id, tx),
        "duplicate" => autos_duplicate(s, id, tx),
        "edit" => autos_event(s, mode::Event::Edit { id: id.to_owned() }, tx),
        "output" => autos_event(s, mode::Event::ShowOutput { id: id.to_owned() }, tx),
        "delete" => autos_event(s, mode::Event::AskDelete { id: id.to_owned() }, tx),
        _ => {}
    }
}

pub fn list_row<H: AutosView>(s: &H, p: &Pal, r: &Row, selected: bool, workspace_view: bool, now: i64) -> El {
    let id = r.id.clone();
    let name_ink = if selected { p.text } else { p.muted };
    let sub_ink = if selected { p.muted } else { p.faint };
    let tip = row_dot_words(r.dot, &r.listens);
    let glyph = row().key("auto-dot").size(16.0, 16.0).center().help(tip).child(row_dot(p, r.dot, &r.listens));
    let anchor = format!("auto-menu-{}", r.id);
    let menu_row = r.clone();
    let open = s.menu_open_at(&anchor);
    // A row's own `⋯` and Pause are a pointer's way: the inspector beside it has the same two for the selected row, and Enter on the row selects it. What sends or destroys is reached from the keyboard.
    let more = more_button(p, &anchor, open).focusable(false).menu_button(anchor.clone(), {
        move |s: &mut H, tx: &mut Tx| {
            let (menu, row) = (menu_of(&menu_row, false), menu_row.clone());
            s.show_menu(menu, &anchor, tx, Box::new(move |s: &mut dyn AutosHost, picked: Option<&str>, tx: &mut Tx| {
                if let Some(picked) = picked {
                    act(s, &row, picked, tx);
                }
            }));
        }
    });
    let quick = {
        let (id, resume) = (id.clone(), r.paused());
        let calls = &s.autos().calls;
        let label = if calls.pending_with(&format!("pause:{id}:")) {
            "Pausing\u{2026}"
        } else if calls.pending_with(&format!("resume:{id}:")) {
            "Resuming\u{2026}"
        } else if resume {
            "Resume"
        } else {
            "Pause"
        };
        rundr_ui::tokens::motion::reveal(row()
            .key("auto-quick")
            .role("button")
            .label(label)
            .h(rundr_ui::tokens::space::H_CONTROL)
            .px(8.0).radius(rundr_ui::tokens::radius::CONTROL)
            .center()
            // A revealed action is a control: `text` ink, the ghost's edge on the row's card, the hover wash under the pointer.
            .fill(if selected { p.layer3 } else { p.layer1 })
            .edge(p.border)
            .hover(p.hover)
            .press(p.pressed))
            // Over the end of the name, not beside it: at rest it takes no room, so the name runs up to the ⋯ (`more_button`'s width and the head's gap are what it keeps clear).
            .pin(None, Some(0.0), Some(rundr_ui::tokens::space::H_CONTROL + 8.0), None)
            .on_press_tx(move |s: &mut H, tx: &mut Tx| if resume { autos_resume_ask(s, &id, tx) } else { autos_pause(s, &id) })
            .child(text(label).font(ROW_SUB).color(p.text))
    };
    let mut head = row().w_full().gap(8.0).center_y().child(text(r.name.clone()).font(ROW_TITLE).color(name_ink).group_color(p.text).grow(1.0).shrink().min_w(0.0).truncate_fade().dir(Direction::Auto));
    if workspace_view && r.is_global() {
        head = head.child(switch(s, r));
    } else {
        head = head.child(quick).child(more);
    }
    // The name, then what it does in one sentence, then the one state it is in.
    let line = |t: String, key: &'static str| text(t).key(key).font(ROW_SUB).color(sub_ink).w_full().wrap().dir(Direction::Auto);
    let mut words = col().grow(1.0).shrink().min_w(0.0).gap(2.0).child(head).child(line(r.summary.clone(), "auto-summary"));
    if let Some(title) = &r.asking {
        // A script of it asked a question and the run waits for the answer: the palette has it, and shows it to whichever window is open.
        words = words.child(needs_you(p, text(format!("Waiting for your answer: {title}")).key(format!("auto-asking-{}", r.id)).font(ROW_SUB).color(p.muted).w_full().wrap().dir(Direction::Auto)));
    } else if let Some(h) = &r.held {
        words = words.child(held_line::<H>(s, p, r, h));
    } else if let Some(w) = &r.waiting {
        words = words.child(waiting_line::<H>(p, r, w));
    } else if let Some(why) = r.unavailable.as_deref().filter(|w| w.starts_with("not available")) {
        words = words.child(line(words::capital(why), "auto-unavailable"));
    } else {
        words = words.child(status_line(p, r, now));
    }
    if workspace_view && r.is_global() {
        words = words.child(workspace_actions::<H>(p, r));
    }
    let status = format!("{}, {}", r.name, r.status);
    row()
        .key(format!("auto-row-{}", r.id))
        .role("button")
        .reach()
        .focus_inset(p)
        .label(status)
        .focus_selected(selected)
        .w_full()
        .px(6.0)
        .py(6.0)
        .gap(8.0)
        .items_start().radius(rundr_ui::tokens::radius::CONTROL)
        // Only the pointer reveals Pause over the name: the keyboard cannot reach it (the inspector's does the same), so a row it is on shows nothing it cannot give.
        .hover_group_pointer()
        .fill(if selected { p.layer3 } else { Color::TRANSPARENT })
        .hover(if selected { Color::TRANSPARENT } else { p.layer1 })
        .on_press_tx(move |s: &mut H, tx: &mut Tx| {
            tx.instant();
            s.autos_mut().selected = Some(id.clone());
            s.autos_mut().show_detail = true;
        })
        .child(glyph)
        .child(words)
}

/// What waits for the person says so as the inspector does: the Needs-you triangle, then the words in the muted ink. No warning ink anywhere in a row.
fn needs_you(p: &Pal, words: El) -> El {
    row().w_full().gap(6.0).center_y().child(rundr_ui::agent_mark::agent_mark(rundr_ui::theme::kit(p.dark), "auto-needs-you", rundr_ui::agent_mark::AgentState::NeedsYou, rundr_ui::agent_mark::MarkSize::Glyph)).child(words.shrink().min_w(0.0))
}

/// A message that waits to be delivered: why, in the muted ink beside the Needs-you triangle, and what the person can do about it, by the cause ([`rundr_automations::gate::Cause::offers`]). "Deliver now" only where delivery could
/// succeed if it were retried right now (the terminal is merely busy): it brings the workspace to the front and asks for the message at once. Where something on the terminal is in the way (it asks
/// a question, it is blocked, rundr does not know the terminal) the row offers "Show terminal" instead, and says that the message goes by itself once the agent is idle. "Skip this event" passes it over
/// (recorded as skipped, never delivered); "Why isn't it sending?" says what rundr sees.
fn waiting_line<H: AutosView>(p: &Pal, r: &Row, w: &Waiting) -> El {
    let pill = |key: String, label: &'static str, tip: String| {
        row().key(key).role("button").reach().label(label).help(tip).h(rundr_ui::tokens::space::H_CONTROL).px(8.0).radius(rundr_ui::tokens::radius::CONTROL).center().edge(p.border).hover(p.hover).press(p.pressed).child(text(label).font(ROW_SUB).color(p.muted))
    };
    let offers = w.why.cause.offers();
    let key = w.key.clone();
    // The reason is one line that fades; what else there is to know of it (rundr's hint, that the message goes by itself once the agent is idle) is its tooltip.
    let mut full = format!("Waiting in {}: {}", w.workspace, w.why.words);
    if let Some(hint) = &w.why.hint {
        full = format!("{}. {hint}", full.trim_end_matches('.'));
    }
    // Only where the terminal can come back by itself: an agent that never reports will not.
    if matches!(w.why.cause, Cause::Asks(_) | Cause::Working) {
        full = format!("{}. It is sent by itself once the agent is idle.", full.trim_end_matches('.'));
    }
    let reason = text(format!("Waiting in {}: {}", w.workspace, w.why.words)).key("auto-waiting-words").font(ROW_SUB_NAME).color(p.muted).w_full().truncate_fade().help(full).dir(Direction::Auto);
    // The one thing to do is a button; skipping the event and asking why are in the menu beside it.
    let mut buttons = row().w_full().gap(6.0).center_y();
    if offers.deliver_now {
        let deliver_key = key.clone();
        buttons = buttons.child(pill(format!("auto-deliver-{}", r.id), "Deliver now", format!("Brings {} to the front and delivers it now", w.workspace)).on_press_tx(move |s: &mut H, tx: &mut Tx| autos_deliver_now(s, &deliver_key, tx)));
    } else if offers.show_terminal {
        let show_key = key.clone();
        buttons = buttons.child(pill(format!("auto-show-{}", r.id), "Show terminal", format!("Brings {}\u{2019}s terminal to the front, to answer what is in the way", w.workspace)).on_press_tx(move |s: &mut H, tx: &mut Tx| autos_show_terminal(s, &show_key, tx)));
    }
    col().key(format!("auto-waiting-{}", r.id)).w_full().gap(4.0).pt(2.0).child(needs_you(p, reason)).child(buttons)
}

/// A message held for the person (Hold for me; nothing was sent): what it says, and what the person can do with it: Send (everything held for that terminal goes together, as one message), Edit (a small
/// dialog with the text first) and Discard (recorded). While it is being sent there are no buttons; when the send failed the reason is shown and the message is kept.
fn held_line<H: AutosView>(s: &H, p: &Pal, r: &Row, h: &Held) -> El {
    let pill = |key: String, label: &'static str, tip: String| {
        row().key(key).role("button").reach().label(label).help(tip).h(rundr_ui::tokens::space::H_CONTROL).px(8.0).radius(rundr_ui::tokens::radius::CONTROL).center().edge(p.border).hover(p.hover).press(p.pressed).child(text(label).font(ROW_SUB).color(p.muted))
    };
    let line = |t: String, key: &'static str, color| text(t).key(key).font(ROW_SUB_NAME).color(color).w_full().wrap().dir(Direction::Auto);
    // The instruction as it reads (its `[field]` references put as the values of the data block that follows them); the block itself is not repeated here: the Edit dialog has the whole text.
    let (instruction, has_data) = rundr_automations::prompt::reading(&h.text);
    let shown: String = if instruction.chars().count() > 240 { format!("{}\u{2026}", instruction.chars().take(240).collect::<String>()) } else { instruction };

    let count = if h.count > 1 { format!("{} messages, sent together as one", h.count) } else { "1 message".to_owned() };
    let mut words = col().key(format!("auto-held-{}", r.id)).w_full().gap(4.0).pt(2.0).child(needs_you(p, line(format!("Held for you in {}: {count}", h.workspace_name), "auto-held-words", p.muted))).child(line(if has_data { format!("\u{201c}{shown}\u{201d} and the event\u{2019}s data") } else { format!("\u{201c}{shown}\u{201d}") }, "auto-held-text", p.muted));
    if let Some(why) = &h.failure {
        words = words.child(line(format!("Not sent: {why}"), "auto-held-failed", p.danger));
    }
    // What this window asked for a moment ago and the engine has not answered: no buttons, and what it said when it would not.
    if let Some(why) = s.autos().calls.failure(&calls::keys::held(&h.terminal)) {
        words = words.child(line(format!("Not sent: {why}"), "auto-held-call-failed", p.danger));
    }
    if h.phase == HeldPhase::Sending || s.autos().calls.is_pending(&calls::keys::held(&h.terminal)) {
        return words.child(line("Sending\u{2026}".to_owned(), "auto-held-sending", p.muted));
    }
    // What the buttons act on is what is drawn: each carries the stamp this line was made with.
    let (send, edit, discard) = ((h.workspace.clone(), h.terminal.clone(), h.stamp.clone()), (h.workspace.clone(), h.terminal.clone(), h.stamp.clone()), (h.workspace.clone(), h.terminal.clone(), h.stamp.clone()));
    let mut buttons = row().w_full().flex_wrap().gap(6.0);
    buttons = buttons.child(pill(format!("auto-held-send-{}", r.id), "Send", "Sends it to the agent now (nothing is forced: a blocked agent refuses it)".to_owned()).on_press(move |s: &mut H| autos_held_send(s, &send.0, &send.1, Some(&send.2))));
    // Also while it is being edited: a dialog that died with its window leaves the hold so, and Edit opens it again (the engine's words say so; a dialog that is open covers this button).
    buttons = buttons.child(pill(format!("auto-held-edit-{}", r.id), "Edit", "Opens the message in a small dialog first".to_owned()).on_press_tx(move |s: &mut H, tx: &mut Tx| autos_held_edit(s, &edit.0, &edit.1, Some(&edit.2), tx)));
    buttons = buttons.child(pill(format!("auto-held-discard-{}", r.id), "Discard", "Drops it: the history says it was discarded".to_owned()).on_press_tx(move |s: &mut H, tx: &mut Tx| autos_held_discard_ask(s, &discard.0, &discard.1, &discard.2, tx)));
    words.child(buttons)
}

/// The switch of a global automation in a workspace's own view: on while it works here.
fn switch<H: AutosView>(s: &H, r: &Row) -> El {
    let key = s.autos().workspace.clone().unwrap_or_default();
    let id = r.id.clone();
    let on = !r.off;
    rundr_ui::switch::build(rundr_ui::theme::kit(s.dark()), Switch::new(on).label(format!("{} in this space", r.name)).hide_label().on_toggle(move |s: &mut H| autos_switch(s, &id, &key, on)))
        .key("auto-switch")
}

/// "Customise for this workspace" and "Reset to global", under a global automation in a workspace's own view.
fn workspace_actions<H: AutosView>(p: &Pal, r: &Row) -> El {
    let (id, id2) = (r.id.clone(), r.id.clone());
    let mut line = row().w_full().flex_wrap().gap(8.0).center_y().mt(2.0);
    line = line.child(
        row()
            .key("auto-customise")
            .role("button")
            .reach()
            .label("Customise for this space")
            .h(rundr_ui::tokens::space::H_CONTROL)
            .px(8.0).radius(rundr_ui::tokens::radius::CONTROL)
            .center()
            .fill(p.layer2)
            .hover(p.layer3)
            .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                if let Some(ws) = s.autos().workspace.clone() {
                    autos_customise(s, &id, &ws, tx);
                }
            })
            .child(text("Customise for this space").font(ROW_SUB).color(p.text)),
    );
    if r.customised {
        line = line.child(
            row()
                .key("auto-reset")
                .role("button")
                .reach()
                .label("Reset to global")
                .h(rundr_ui::tokens::space::H_CONTROL)
                .px(8.0).radius(rundr_ui::tokens::radius::CONTROL)
                .center()
                .hover(p.hover)
                .on_press(move |s: &mut H| {
                    if let Some(ws) = s.autos().workspace.clone() {
                        autos_reset(s, &id2, &ws);
                    }
                })
                .child(text("Reset to global").font(ROW_SUB).color(p.muted)),
        );
    }
    line
}
