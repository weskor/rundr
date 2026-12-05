//! The detail of the selected task: every fact the snapshot holds of it, as labelled rows, and the one line that reads its thread.

use opencode_ui::palette::Pal;
use opencode_ui::widgets::button;
use rundr_board::{Actor, TaskRow, TaskState};
use rundr_ui::tokens::{space, ty};
use rune::{El, Tx, col, row, text};
use rune_kit::{ButtonVariant, ControlSize, Kit};

use crate::list::{behind_words, chip, diff_counts, finished_word, hold_words, ids_words, is_fact, label_words, name, overlap_mark, place_of, proposed_words};
use rundr_board::plain::plain;
use crate::{BoardHost, go_to, has_terminal, tasks, terminal_of, watching, words};

/// The width of a row's label, and the gap after it.
const LABEL_W: f32 = 88.0;

fn fact(p: &Pal, label: &str, value: El) -> El {
    row().key(format!("board-fact-{}", label.to_lowercase().replace(' ', "-"))).w_full().gap(space::S5).items_start().child(text(label.to_owned()).font(ty::UI_SMALL).color(p.faint).w(LABEL_W).single_line()).child(col().grow(1.0).shrink().min_w(0.0).child(value))
}

fn words_of(p: &Pal, said: impl Into<String>) -> El {
    text(said.into()).font(ty::UI).color(p.text).wrap().selectable(true)
}

fn quiet(p: &Pal, said: impl Into<String>) -> El {
    text(said.into()).font(ty::UI).color(p.muted).wrap()
}

fn actor_words(a: &Actor) -> String {
    plain(&a.name).into_owned()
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

pub fn pane<H: BoardHost>(s: &H, p: &Pal, k: &Kit, task: &TaskRow) -> El {
    let (now, watching) = (s.now_ms(), watching(s));
    let mut facts = col().key("board-facts").w_full().gap(space::S4);
    facts = facts.child(fact(p, "State", words_of(p, state_words(task, watching))));
    facts = facts.child(fact(p, "Owner", words_of(p, actor_words(&task.owner))));
    facts = facts.child(fact(p, "Assigned to", match &task.assigned {
        Some(a) => words_of(p, actor_words(a)),
        None if task.proposed => quiet(p, "No agent, until you let it through"),
        None => quiet(p, "Agents told to take your tasks"),
    }));
    if let Some(holder) = &task.holder {
        let mut said = actor_words(holder);
        if let Some(address) = terminal_of(task) {
            match s.terminal_space(address) {
                Some(space) => said.push_str(&format!(" in {}", plain(&space))),
                None => said.push_str(", terminal gone"),
            }
        }
        facts = facts.child(fact(p, "Holder", words_of(p, said)));
        if let Some(until) = task.until {
            // A lease has time left only while the engine runs: nothing else extends it or ends it.
            facts = facts.child(fact(p, "Lease", if watching { words_of(p, words::lease(until, now)) } else { quiet(p, "Not known: the engine is not running") }));
        }
    }
    if let Some(go) = terminal_fact(s, p, k, task) {
        facts = facts.child(go);
    }
    facts = facts.child(fact(p, "Since", words_of(p, words::ago(task.changed_at, now))));
    facts = facts.child(fact(p, "Created", quiet(p, words::ago(task.created_at, now))));
    facts = facts.child(fact(p, "Last post", quiet(p, format!("{}, {} {}", words::ago(task.last_post_at, now), task.replies, if task.replies == 1 { "reply" } else { "replies" }))));
    if !task.needs.is_empty() {
        facts = facts.child(fact(p, "Needs", words_of(p, ids_words(&task.needs))));
        facts = facts.child(fact(p, "Waits on", if task.waiting_on.is_empty() { quiet(p, "nothing: all have completed") } else { words_of(p, behind_words(&task.waiting_on, tasks(s))) }));
    }
    if task.state == TaskState::Blocked || task.hold.is_some() {
        facts = facts.child(fact(p, "Hold", words_of(p, hold_words(task))));
    }
    if let Some(outcome) = task.outcome.as_deref().filter(|o| !o.is_empty()) {
        facts = facts.child(fact(p, "Outcome", words_of(p, plain(outcome))));
    }
    if let Some(place) = place_of(s, task) {
        let mut line = row().gap(space::S4).center_y().flex_wrap().child(diff_counts(p, place));
        if let Some(branch) = &place.branch {
            line = line.child(name(&plain(branch), ty::UI_SMALL, p.muted));
        }
        facts = facts.child(fact(p, "Worktree", line)).children(overlap_mark(p, place).map(|o| fact(p, "Overlap", o)));
    }
    let chips: Vec<El> = task.labels.iter().filter(|(k, _)| !is_fact(k)).map(|(k, v)| chip(p, &label_words(k, v))).collect();
    if !chips.is_empty() {
        let chips = row().gap(space::S3).flex_wrap().children(chips);
        facts = facts.child(fact(p, "Labels", chips));
    }
    let title = row().w_full().gap(space::S3).items_start().child(text(format!("#{}", plain(&task.id))).font(ty::UI_TNUM).color(p.faint).single_line()).child(text(plain(&task.title).into_owned()).font(ty::UI_MED).color(p.text).wrap().grow(1.0).shrink().min_w(0.0).selectable(true));
    let read = text(format!("rundr board read {}", plain(&task.id))).key("board-read").font(ty::CODE).color(p.faint).selectable(true).single_line();
    col().key("board-detail").w_full().gap(space::S5).padding(space::S5).child(title).children(task.proposed.then(|| proposal(p, task))).child(facts).child(read)
}

/// What a person does with a task an agent proposed: it reaches other agents only once they let it through, and the page changes no task, so the two commands are here to copy.
fn proposal(p: &Pal, task: &TaskRow) -> El {
    let id = plain(&task.id);
    let command = |key: &'static str, said: String| text(said).key(key).font(ty::CODE).color(p.muted).selectable(true).single_line();
    col()
        .key("board-proposal")
        .w_full()
        .gap(space::S3)
        .child(text(format!("{}: no agent is offered it until you let it through.", proposed_words(task))).font(ty::UI).color(p.text).wrap())
        .child(command("board-approve", format!("rundr board tasks approve {id}")))
        .child(command("board-decline", format!("rundr board tasks cancel {id} \"<reason>\"")))
}

/// Where the holder's terminal is, and how to get there: the button when it is in a space of this window; else why not ("its terminal is gone", or that the claim named none).
fn terminal_fact<H: BoardHost>(s: &H, p: &Pal, k: &Kit, task: &TaskRow) -> Option<El> {
    task.holder.as_ref()?;
    if has_terminal(s, task) {
        let id = task.id.clone();
        let go = button("Go to terminal", ButtonVariant::Neutral).control_size(ControlSize::Small).on_press_tx(move |s: &mut H, tx: &mut Tx| {
            go_to(s, &id, tx);
        });
        return Some(fact(p, "Terminal", rundr_ui::widgets::help_keys(go.build(k).key("board-go").help("Show the space, the tab and the pane of the agent holding this task"), ["Enter"])));
    }
    let why = match terminal_of(task) {
        Some(_) => "Its terminal is gone: it was closed, or it is not in this window",
        None => "It was not claimed from a terminal",
    };
    Some(fact(p, "Terminal", quiet(p, why).key("board-terminal-gone")))
}
