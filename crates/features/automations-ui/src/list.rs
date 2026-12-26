//! The list beside the inspector, as OpenCode's: what needs the person first, then Active, Paused, Completed (folded) and the Examples rundr ships that were never turned on. A row is two lines: what it is
//! made of (an icon: a message, a script, a command) with its status dot, its name and its switch; then when it starts and when it last did. What waits (a held message, a question, a delivery) says so
//! under them. The rest is in the inspector and in the `⋯` menu. In a workspace's own view the switch of a global automation is that workspace's.

use opencode_ui::focus::FocusExt as _;
use opencode_ui::palette::Pal;
use opencode_ui::popup::{Align, Item, Menu, MenuButton as _};
use rune::{Anim, Color, Direction, El, Tx, col, el, icon, row, text};
use rundr_ui::tokens::{Ground, Surface, border::Borders as _};
use rune_kit::Switch;
use rune_theme_opencode::icons as ic;
use rundr_automations::gate::Cause;
use rundr_automations::model::{Action, Target};
use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;

use super::mode;
use super::model::{Dot, Fold, Group, Held, Row, Waiting};
use rundr_automations::engine::HeldPhase;
use super::parts::{GROUP, GROUP_NAME, ROW_SUB, ROW_SUB_NAME, ROW_TITLE, Reach as _, more_button, row_dot, row_dot_words};
use super::words;

use crate::*;

/// One line of the list: a group's heading (which may fold it), one of its rows (by position in the group), or the workspace's "Forget" block.
#[derive(Clone, Copy)]
enum Line {
    Heading(usize),
    Row(usize, usize),
    Forget,
}

/// The list, as a scrolling column of groups. Only the lines in and near the view are built and laid out (`virtual_rows`): 300 automations cost what a screenful does, not 300 rows each time something on the page changes.
pub fn pane<H: AutosView>(s: &H, p: &'static Pal, groups: &Rc<Vec<Group>>, selected: Option<&str>, workspace_view: bool) -> El {
    let query = !s.autos().query.text.trim().is_empty();
    let now = autos_now(s);
    let mut lines: Vec<Line> = Vec::new();
    for (g, group) in groups.iter().enumerate() {
        lines.push(Line::Heading(g));
        if query || unfolded(s, group.fold) {
            lines.extend((0..group.rows.len()).map(|r| Line::Row(g, r)));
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
            Line::Forget => "auto-line-forget".to_owned(),
        };
        let key_for_build = key_of.clone();
        let (groups, selected, count) = (groups.clone(), selected.map(str::to_owned), lines.len());
        let version = lines.iter().map(|l| match l { Line::Heading(g) => (0, *g, 0), Line::Row(g, r) => (1, *g, *r), Line::Forget => (3, 0, 0) }).fold(0u64, |h, (a, b, c)| h.wrapping_mul(1_000_003).wrapping_add((a * 7919 + b * 104_729 + c) as u64));
        rundr_ui::roving::list(col()
            .key("auto-list")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                count,
                44.0,
                move |_: &H, i| std::borrow::Cow::Owned(key_of(i)),
                move |s: &H, i| {
                    // The gaps of the column of sections it was: 16 above a group, 4 between the lines of one.
                    let top = if i == 0 { 0.0 } else if matches!(lines[i], Line::Heading(_)) { 16.0 } else { 2.0 };
                    let line = match lines[i] {
                        Line::Heading(g) => match groups[g].fold {
                            Some(fold) => fold_heading::<H>(p, &groups[g], fold, query || unfolded(s, Some(fold))),
                            None => heading(p, &groups[g].key, &groups[g].title, groups[g].rows.len()),
                        },
                        Line::Row(g, r) => {
                            let row = &groups[g].rows[r];
                            list_row(s, p, row, selected.as_deref() == Some(row.id.as_str()), workspace_view, now)
                        }
                        Line::Forget => forget_block::<H>(p, forget_key.clone().unwrap_or_default()),
                    };
                    col().key(key_for_build(i)).w_full().pt(top).child(line)
                },
            )
            .virtual_rows_version(version), "Automations")
    };
    rundr_ui::scrolls::area(p, "auto-list-scroll", rundr_ui::scrolls::Cue::Body, col().w_full().grow(1.0).shrink().min_h(0.0), content)
}

/// Whether the rows of a group with this fold are shown: Completed rests folded, Examples open.
fn unfolded(s: &dyn AutosHost, fold: Option<Fold>) -> bool {
    match fold {
        None => true,
        Some(Fold::Completed) => s.autos().show_done,
        Some(Fold::Examples) => !s.autos().hide_examples,
    }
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
        .on_press(move |s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::AskForget { workspace: key.clone() }, tx))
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

/// The heading of a group that folds: "Completed 1 ▸", "Examples 9 ▾".
fn fold_heading<H: AutosView>(p: &Pal, group: &Group, fold: Fold, open: bool) -> El {
    row()
        .key(format!("auto-fold-{}", group.key))
        .role("button")
        .reach()
        .label(group.title.clone())
        .expanded(open)
        .w_full()
        .h(rundr_ui::tokens::space::H_CONTROL)
        .px(6.0)
        .gap(6.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .hover(p.hover)
        .on_press(move |s: &mut H, tx: &mut Tx| {
            tx.instant();
            match fold {
                Fold::Completed => s.autos_mut().show_done = !s.autos().show_done,
                Fold::Examples => s.autos_mut().hide_examples = !s.autos().hide_examples,
            }
        })
        .focus_inset(p)
        .child(text(group.title.clone()).font(GROUP).color(p.muted))
        .child(text(group.rows.len().to_string()).font(GROUP).color(p.faint))
        .child(icon(&ic::CHEVRON_DOWN, 14.0).color(p.icon_muted).rotate(if open { 0.0 } else { -FRAC_PI_2 }).rotate_motion(Anim::INSTANT))
}

/// What an automation is made of, as its row's icon: a command, a script, a notification, or a message to an agent.
fn glyph_of(r: &Row) -> &'static rune::Icon {
    match &r.def.action {
        Action::Shell { .. } => &ic::TERMINAL,
        Action::Code { .. } => &ic::CODE,
        Action::Prompt { to: Some(Target::Notify { .. }), .. } => &rundr_ui::icons::SPEAKER,
        Action::Prompt { .. } => &ic::COMMENT,
    }
}

/// The row's icon, with a status dot at the corner where the row's group and its switch do not say it all: one that waits, stopped by itself, or is on and does not listen.
fn mark(p: &Pal, r: &Row) -> El {
    let mut e = el().key("auto-dot").size(16.0, 16.0).help(row_dot_words(r.dot, &r.listens)).child(icon(glyph_of(r), 16.0).color(if r.dot == Dot::Active { p.icon } else { p.icon_muted }).a11y_hidden());
    if !(r.dot == Dot::Paused || r.dot == Dot::Active && r.listens.is_yes()) {
        e = e.child(row_dot(p, r.dot, &r.listens).size(6.0, 6.0).pin(None, Some(-3.0), Some(-3.0), None));
    }
    e
}

/// A row's second line: when it starts, and the one time worth knowing (a timer's next run, else when it last fired), which stays whole while the words before it fade. One that stopped by itself says why
/// in the danger ink, and one that waits for the person's review says that.
fn second_line(p: &Pal, r: &Row, now: i64) -> El {
    let words = |t: String, ink| text(t).key("auto-status").font(ROW_SUB_NAME).color(ink).shrink().min_w(0.0).truncate_fade().dir(Direction::Auto);
    let line = row().w_full().gap(0.0).center_y();
    match r.dot {
        Dot::Failed => return line.child(words(words::capital(r.reason.as_deref().unwrap_or(&r.status)), parts::danger(p))),
        Dot::Waiting => return line.child(words(r.status.clone(), p.muted)),
        _ => {}
    }
    let line = line.child(words(r.starts(), p.muted));
    let dot = || text(" \u{b7} ").font(ROW_SUB).color(p.muted);
    if let Some(at) = r.next.filter(|_| r.dot == Dot::Active && r.listens.is_yes()) {
        line.child(dot()).child(text("next ").font(ROW_SUB).color(p.muted)).child(rundr_ui::when::stamp_until(ROW_SUB, p.muted, at, now).key("auto-next"))
    } else if let Some(at) = r.last {
        line.child(dot()).child(rundr_ui::when::stamp(ROW_SUB, p.muted, at, now).key("auto-last"))
    } else {
        line
    }
}

/// The `⋯` menu of an automation. A row's has everything; the inspector's (`bar`) leaves out Pause or Resume and Edit, which sit beside its trigger as buttons.
pub fn menu_of(r: &Row, bar: bool) -> Menu {
    let mut menu = Menu::new("Automation").align(Align::End).min_width(220.0);
    if !bar || !(r.paused() || r.finished()) {
        menu = menu.item(if r.paused() { Item::new("resume", detail::turn_on(r)) } else { Item::new("pause", "Pause").enabled(!r.finished()) });
    }
    menu = menu.item(if r.finished() {
        rundr_ui::menu::off("run", "Run now\u{2026}", "It has finished")
    } else if r.paused() {
        rundr_ui::menu::off("run", "Run now\u{2026}", "Turn it on first")
    } else {
        Item::new("run", "Run now\u{2026}")
    });
    if !bar && trial::offered(r) {
        menu = menu.item(Item::new("try", "Try it\u{2026}"));
    }
    menu = menu.item(Item::new("duplicate", "Duplicate"));
    if !bar {
        menu = menu.item(Item::new("edit", "Edit\u{2026}"));
    }
    if r.dot == Dot::Failed || r.last_outcome == Some(rundr_automations::model::Outcome::Failed) {
        menu = menu.item(Item::new("fix", "Fix with agent"));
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
        "try" => autos_event(s, mode::Event::AskTry { id: id.to_owned() }, tx),
        "fix" => describe::fix_with_agent(s, r, tx),
        "duplicate" => autos_duplicate(s, id, tx),
        "edit" => autos_event(s, mode::Event::Edit { id: id.to_owned() }, tx),
        "output" => autos_event(s, mode::Event::ShowOutput { id: id.to_owned() }, tx),
        "delete" => autos_event(s, mode::Event::AskDelete { id: id.to_owned() }, tx),
        _ => {}
    }
}

pub fn list_row<H: AutosView>(s: &H, p: &Pal, r: &Row, selected: bool, workspace_view: bool, now: i64) -> El {
    let id = r.id.clone();
    let (name_ink, c) = (if selected { p.text } else { p.muted }, rundr_ui::tokens::colors(p.dark));
    let anchor = format!("auto-menu-{}", r.id);
    let menu_row = r.clone();
    let open = s.menu_open_at(&anchor);
    // A row's own `⋯` and switch are a pointer's way: the inspector beside it has the same two for the selected row, and Enter on the row selects it. What sends or destroys is reached from the keyboard.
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
    let here = workspace_view && r.is_global() && !r.example;
    let mut head = row().w_full().h(20.0).gap(6.0).center_y().child(mark(p, r)).child(text(r.name.clone()).font(ROW_TITLE).color(name_ink).group_color(p.text).ml(2.0).grow(1.0).shrink().min_w(0.0).truncate_fade().dir(Direction::Auto));
    if here {
        head = head.child(switch(s, r));
    } else {
        // Over the end of the name, not beside it: at rest it takes no room.
        let switched = !r.finished() && r.dot != Dot::Waiting;
        let beside = if switched { rundr_ui::tokens::space::H_CONTROL + 16.0 } else { 0.0 };
        head = head.child(rundr_ui::tokens::motion::reveal(more.fill(c.surface(if selected { Surface::Pressed } else { Surface::Hover }, Ground::Base))).pin(None, Some(-2.0), Some(beside), None));
        // One that waits for the person's review is read first (the inspector shows what it does, with its own button), and a finished one has nothing to turn on.
        if switched {
            head = head.child(on_switch(s, r));
        }
    }
    // The name, then when it starts; under them only what waits for something.
    let under = |t: String, key: &'static str| text(t).key(key).font(ROW_SUB).color(p.muted).w_full().wrap().dir(Direction::Auto);
    let mut words = col().w_full().pl(24.0).gap(2.0).child(second_line(p, r, now));
    if let Some(title) = &r.asking {
        // A script of it asked a question and the run waits for the answer: the palette has it, and shows it to whichever window is open.
        words = words.child(needs_you(p, text(format!("Waiting for your answer: {title}")).key(format!("auto-asking-{}", r.id)).font(ROW_SUB).color(p.muted).w_full().wrap().dir(Direction::Auto)));
    } else if let Some(h) = &r.held {
        words = words.child(held_line::<H>(s, p, r, h));
    } else if let Some(w) = &r.waiting {
        words = words.child(waiting_line::<H>(p, r, w));
    } else if let Some(why) = r.unavailable.as_deref().filter(|w| w.starts_with("not available")) {
        words = words.child(under(words::capital(why), "auto-unavailable"));
    }
    if here && !r.off && r.paused() {
        // The switch here is this space's: on, and still nothing runs while the automation is paused as a whole.
        words = words.child(under("Paused in every space".to_owned(), "auto-paused-everywhere"));
    }
    if here && selected {
        words = words.child(workspace_actions::<H>(p, r));
    }
    let status = format!("{}, {}", r.name, r.status);
    col()
        .key(format!("auto-row-{}", r.id))
        .role("button")
        .reach()
        .focus_inset(p)
        .label(status)
        .focus_selected(selected)
        .w_full()
        .px(6.0)
        .py(6.0)
        .gap(1.0).radius(rundr_ui::tokens::radius::CONTROL)
        // Only the pointer reveals the menu: the keyboard cannot reach it (the inspector's is the same one), so a row it is on shows nothing it cannot give.
        .hover_group_pointer()
        .fill(if selected { p.pressed } else { Color::TRANSPARENT })
        .hover(if selected { Color::TRANSPARENT } else { p.hover })
        .on_press(move |s: &mut H, tx: &mut Tx| {
            tx.instant();
            s.autos_mut().selected = Some(id.clone());
            s.autos_mut().show_detail = true;
        })
        .child(head)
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
        buttons = buttons.child(pill(format!("auto-deliver-{}", r.id), "Deliver now", format!("Brings {} to the front and delivers it now", w.workspace)).on_press(move |s: &mut H, tx: &mut Tx| autos_deliver_now(s, &deliver_key, tx)));
    } else if offers.show_terminal {
        let show_key = key.clone();
        buttons = buttons.child(pill(format!("auto-show-{}", r.id), "Show terminal", format!("Brings {}\u{2019}s terminal to the front, to answer what is in the way", w.workspace)).on_press(move |s: &mut H, tx: &mut Tx| autos_show_terminal(s, &show_key, tx)));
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
    buttons = buttons.child(pill(format!("auto-held-edit-{}", r.id), "Edit", "Opens the message in a small dialog first".to_owned()).on_press(move |s: &mut H, tx: &mut Tx| autos_held_edit(s, &edit.0, &edit.1, Some(&edit.2), tx)));
    buttons = buttons.child(pill(format!("auto-held-discard-{}", r.id), "Discard", "Drops it: the history says it was discarded".to_owned()).on_press(move |s: &mut H, tx: &mut Tx| autos_held_discard_ask(s, &discard.0, &discard.1, &discard.2, tx)));
    words.child(buttons)
}

/// The switch of a row: on while the automation is active. Off pauses it; on is "Turn on" as the inspector's button is (one that sends asks first). Both wait for the engine's answer, so it is inert while one is out.
fn on_switch<H: AutosView>(s: &H, r: &Row) -> El {
    let (id, paused) = (r.id.clone(), r.paused());
    let calls = &s.autos().calls;
    let waits = calls.pending_with(&format!("pause:{id}:")) || calls.pending_with(&format!("resume:{id}:"));
    let press = move |s: &mut H, tx: &mut Tx| if paused { autos_resume_ask(s, &id, tx) } else { autos_pause(s, &id) };
    rundr_ui::switch::quiet(rundr_ui::theme::kit(s.dark()), Switch::new(!paused).label(format!("{} is on", r.name)).hide_label().disabled(waits).on_toggle_tx(press)).focusable(false).key("auto-on")
}

/// The switch of a global automation in a workspace's own view: on while it works here.
fn switch<H: AutosView>(s: &H, r: &Row) -> El {
    let key = s.autos().workspace.clone().unwrap_or_default();
    let id = r.id.clone();
    let on = !r.off;
    rundr_ui::switch::quiet(rundr_ui::theme::kit(s.dark()), Switch::new(on).label(format!("{} in this space", r.name)).hide_label().on_toggle(move |s: &mut H| autos_switch(s, &id, &key, on)))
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
            .on_press(move |s: &mut H, tx: &mut Tx| {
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
