//! The detail of the selected task: its title and state, what the person does about a proposal, every fact the snapshot holds of it in a card, and the one command that reads its thread.

use opencode_ui::widgets::button;
use rundr_board::{Actor, TaskRow, TaskState};
use rundr_ui::command::command_block;
use rundr_ui::tokens::{self, On, elevation::ring_in, radius, space, ty};
use rundr_ui::{theme, when};
use rune::{El, Tx, col, row, text};
use rune_kit::{ButtonVariant, ControlSize, Kit};

use crate::list::{behind_words, chip, diff_counts, finished_word, hold_words, ids_words, is_fact, label_words, name, overlap_mark, place_of};
use rundr_board::plain::plain;
use crate::{who, BoardHost, go_to, has_terminal, tasks, terminal_of, watching, words};

/// The width of a fact's label, and the gap after it.
const LABEL_W: f32 = 88.0;

/// One fact: its label (dim, on the card's `layer1`) and its value.
fn fact(k: &Kit, label: &str, value: El) -> El {
    let dim = tokens::colors(k.dark).dim(On::LAYER1);
    row().key(format!("board-fact-{}", label.to_lowercase().replace(' ', "-"))).w_full().gap(space::S5).items_start().child(text(label.to_owned()).font(ty::UI_SMALL).color(dim).w(LABEL_W).single_line()).child(col().grow(1.0).shrink().min_w(0.0).child(value))
}

fn words_of(k: &Kit, said: impl Into<String>) -> El {
    text(said.into()).font(ty::UI).color(tokens::colors(k.dark).text).wrap().selectable(true)
}

fn quiet(k: &Kit, said: impl Into<String>) -> El {
    text(said.into()).font(ty::UI).color(tokens::colors(k.dark).dim(On::LAYER1)).wrap()
}

/// A time as a fact's value: `when`'s words with the full date as the tooltip.
fn time_of(k: &Kit, at: i64, now: i64) -> El {
    when::stamp(ty::UI, tokens::colors(k.dark).text, at, now)
}

/// An actor as a person says it: an agent by its program and what tells it apart ("Claude Code (t3) via wes"), a person as written; the whole id is the tooltip's.
fn actor_words(a: &Actor, said: String) -> String {
    match (a.kind, a.name.split_once(" via ")) {
        (rundr_board::ActorKind::Agent, Some((_, login))) => format!("{said} via {}", plain(login)),
        _ => said,
    }
}

fn state_words(task: &TaskRow, watching: bool) -> &'static str {
    if task.proposed {
        return if task.state == TaskState::Waiting { "Needs you, and waiting" } else { "Needs you" };
    }
    match task.state {
        TaskState::Waiting => "Waiting",
        TaskState::Ready => "Ready",
        TaskState::Claimed if watching => "Working",
        TaskState::Claimed => "Was working",
        TaskState::Blocked => "Needs you",
        done => finished_word(done),
    }
}

/// The detail: a header (the title as an item's title, its state as a chip), the proposal's two commands first where there is one, then the facts in a card, then the command that reads the thread.
pub fn pane<H: BoardHost>(s: &H, k: &Kit, task: &TaskRow) -> El {
    let p = theme::pal(k.dark);
    let (now, watching, c) = (s.now_ms(), watching(s), tokens::colors(k.dark));
    let mut facts = col().key("board-facts").w_full().gap(space::S4);
    facts = facts.child(fact(k, "Owner", words_of(k, actor_words(&task.owner, who::of(s, &task.owner, task.created_at))).help(task.owner.id.clone())));
    facts = facts.child(fact(k, "Assigned to", match &task.assigned {
        Some(a) => words_of(k, actor_words(a, who::of(s, a, task.changed_at))).help(a.id.clone()),
        None if task.proposed => quiet(k, "No agent, until you let it through"),
        None => quiet(k, "Agents told to take your tasks"),
    }));
    if let Some(holder) = &task.holder {
        let mut said = actor_words(holder, who::holder_of(s, task, holder));
        if let Some(address) = terminal_of(task) {
            match s.terminal_seat(address) {
                Some(seat) => said.push_str(&format!(" in {}", plain(&seat.space))),
                None => said.push_str(", terminal gone"),
            }
        }
        facts = facts.child(fact(k, "Holder", words_of(k, said).help(holder.id.clone())));
        if let Some(until) = task.until {
            // A lease has time left only while the engine runs: nothing else extends it or ends it.
            facts = facts.child(fact(k, "Lease", if watching { words_of(k, words::lease(until, now)).help(when::full(until)) } else { quiet(k, "Not known: the engine is not running") }));
        }
    }
    if let Some(go) = terminal_fact(s, k, task) {
        facts = facts.child(go);
    }
    facts = facts.child(fact(k, "Since", time_of(k, task.changed_at, now)));
    facts = facts.child(fact(k, "Created", time_of(k, task.created_at, now)));
    facts = facts.child(fact(k, "Last post", row().gap(space::S3).child(time_of(k, task.last_post_at, now)).child(quiet(k, format!("\u{b7} {} {}", task.replies, if task.replies == 1 { "reply" } else { "replies" })))));
    if !task.needs.is_empty() {
        facts = facts.child(fact(k, "Needs", words_of(k, ids_words(&task.needs))));
        facts = facts.child(fact(k, "Waits on", if task.waiting_on.is_empty() { quiet(k, "nothing: all have completed") } else { words_of(k, behind_words(&task.waiting_on, tasks(s))) }));
    }
    if task.state == TaskState::Blocked || task.hold.is_some() {
        facts = facts.child(fact(k, "Hold", words_of(k, hold_words(task))));
    }
    if let Some(outcome) = task.outcome.as_deref().filter(|o| !o.is_empty()) {
        facts = facts.child(fact(k, "Outcome", words_of(k, plain(outcome))));
    }
    if let Some(place) = place_of(s, task) {
        let mut line = row().gap(space::S4).center_y().flex_wrap().child(diff_counts(p, place, On::LAYER1));
        if let Some(branch) = &place.branch {
            line = line.child(name(&plain(branch), ty::UI_SMALL, c.dim(On::LAYER1)));
        }
        facts = facts.child(fact(k, "Worktree", line)).children(overlap_mark(p, place, On::LAYER1).map(|o| fact(k, "Overlap", o)));
    }
    let chips: Vec<El> = task.labels.iter().filter(|(k, _)| !is_fact(k)).map(|(k, v)| chip(p, &label_words(k, v))).collect();
    if !chips.is_empty() {
        let chips = row().gap(space::S3).flex_wrap().children(chips);
        facts = facts.child(fact(k, "Labels", chips));
    }
    let card = col().key("board-facts-card").w_full().padding(space::S5).radius(radius::CARD_INNER).fill(c.layer1).box_shadow(ring_in(c.border_muted)).child(facts);
    let id = plain(&task.id);
    let title = col()
        .key("board-detail-head")
        .w_full()
        .gap(space::S3)
        .child(row().w_full().gap(space::S3).items_start().child(text(format!("#{id}")).font(ty::TITLE).color(c.muted).single_line()).child(text(plain(&task.title).into_owned()).key("board-detail-title").font(ty::TITLE).color(c.text).wrap().grow(1.0).shrink().min_w(0.0).selectable(true)))
        .child(row().gap(space::S3).child(chip(p, state_words(task, watching))));
    let read = command_block::<H>(k, "board-read", &format!("rundr board read {id}"), On::Card);
    col().key("board-detail").w_full().gap(space::S6).child(title).children(task.proposed.then(|| proposal(s, k, task))).child(card).child(read)
}

/// What a person does with a task an agent proposed: it reaches other agents only once they let it through, and the page changes no task, so the two commands are here to copy, first.
fn proposal<H: BoardHost>(s: &H, k: &Kit, task: &TaskRow) -> El {
    let (id, c) = (plain(&task.id), tokens::colors(k.dark));
    let step = |key: &'static str, said: &str, command: String| col().gap(space::S2).w_full().child(text(said.to_owned()).font(ty::UI_SMALL).color(c.muted).single_line()).child(command_block::<H>(k, key, &command, On::Card));
    col()
        .key("board-proposal")
        .w_full()
        .gap(space::S4)
        .child(text(format!("{}: no agent is offered it until you let it through.", who::proposed_words(s, task))).font(ty::BODY).color(c.text).wrap().help(who::proposed_help(task)))
        .child(step("board-approve", "Let it through", format!("rundr board tasks approve {id}")))
        .child(step("board-decline", "Or cancel it", format!("rundr board tasks cancel {id} \"no longer needed\"")))
}

/// Where the holder's terminal is, and how to get there: the button when it is in a space of this window; else why not ("its terminal is gone", or that the claim named none).
fn terminal_fact<H: BoardHost>(s: &H, k: &Kit, task: &TaskRow) -> Option<El> {
    task.holder.as_ref()?;
    if has_terminal(s, task) {
        let id = task.id.clone();
        let go = button("Go to terminal", ButtonVariant::Neutral).control_size(ControlSize::Regular).on_press_tx(move |s: &mut H, tx: &mut Tx| {
            go_to(s, &id, tx);
        });
        // A button at its own width, not stretched over the card.
        return Some(fact(k, "Terminal", row().child(rundr_ui::widgets::help_keys(go.build(k).key("board-go").help("Show the space, the tab and the pane of the agent holding this task"), ["Enter"]))));
    }
    let why = match terminal_of(task) {
        Some(_) => "Its terminal is gone: it was closed, or it is not in this window",
        None => "It was not claimed from a terminal",
    };
    Some(fact(k, "Terminal", quiet(k, why).key("board-terminal-gone")))
}
