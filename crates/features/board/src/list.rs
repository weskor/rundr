//! The list: the groups under quiet headers and a row to a task. Only the lines in and near the view are built (`virtual_rows`): 300 tasks cost what a screenful does.

use std::borrow::Cow;
use std::collections::BTreeSet;

use opencode_ui::palette::Pal;
use rundr_board::{Place, TaskRow, TaskState};
use rundr_ui::tokens::{border::Borders as _, radius, space, ty};
use rune::{Anim, Color, El, GrowthSpec, Tx, col, el, icon, row, text};
use rune_theme_opencode::icons as ic;

use crate::groups::Group;
use crate::lines::Line;
use rundr_board::plain::plain;
use crate::words;
use crate::{BoardHost, go_to, lines, pick, places, tasks, terminal_of, version, watching};

/// The widest a chip of a label, and a profile's or a branch's name, is: a longer one fades out and says the whole of it in its help.
pub const CHIP_MAX_W: f32 = 160.0;
pub const NAME_MAX_W: f32 = 140.0;

/// What every row's key starts with.
pub const ROW_PREFIX: &str = "board-row-";

/// The key of a task's row.
pub fn row_key(id: &str) -> String {
    format!("{ROW_PREFIX}{id}")
}

/// What makes a hand-built control (a row that is a button) something the keyboard reaches.
pub fn reach(e: El) -> El {
    e.focusable(true).preserve_focus_on_press(false)
}

/// The list, as a scrolling column. Its lines are the page's (made once for the board and the fold they come from); its version is that pair.
pub fn pane<H: BoardHost>(s: &H, p: &'static Pal, selected: Option<usize>) -> El {
    let lines = lines(s);
    let selected_id = selected.and_then(|i| tasks(s).get(i)).map(|t| t.id.clone());
    let keys = lines.clone();
    let rows = lines.clone();
    let content = col()
        .key("board-list")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            lines.lines.len(),
            50.0,
            move |s: &H, i| {
                Cow::Owned(match keys.lines[i] {
                    Line::Heading(g, ..) => format!("board-heading-{}", g.key()),
                    Line::Task(t) => tasks(s).get(t).map_or_else(|| format!("board-gone-{i}"), |task| row_key(&task.id)),
                })
            },
            move |s: &H, i| {
                // 12 above a group's header, 2 between the rows of one.
                let top = if i == 0 { 0.0 } else if matches!(rows.lines[i], Line::Heading(..)) { space::S5 } else { space::S1 };
                let line = match rows.lines[i] {
                    Line::Heading(group, n, failed) => heading(s, p, group, n, failed),
                    Line::Task(t) => match tasks(s).get(t) {
                        Some(task) => task_row(s, p, task, selected_id.as_deref() == Some(task.id.as_str())),
                        None => el().key(format!("board-gone-{i}")),
                    },
                };
                col().key(format!("board-line-{i}")).w_full().pt(top).child(line)
            },
        )
        .virtual_rows_version(version(s));
    rundr_ui::scrolls::area(p, "board-list-scroll", rundr_ui::scrolls::Cue::Body, col().w_full().grow(1.0).shrink().min_h(0.0).px(space::S4).py(space::S4), content)
}

/// A group's header: its title in the muted ink and how many it holds (the warning ink for what needs the person). The Finished one folds, and says in the danger ink how many of what it folds failed.
fn heading<H: BoardHost>(s: &H, p: &Pal, group: Group, count: usize, failed: usize) -> El {
    let count_ink = if group == Group::NeedsYou { p.cancelled } else { p.faint };
    let open = s.board().finished_open;
    let folded_failures = group == Group::Finished && !open && failed > 0;
    let said = if folded_failures { format!("{}, {count}, {failed} failed", group.title()) } else { format!("{}, {count}", group.title()) };
    let head = row()
        .key(format!("board-heading-{}", group.key()))
        .w_full()
        .h(space::H_SMALL)
        .px(space::S3)
        .gap(space::S3)
        .center_y()
        .role("heading")
        .label(said)
        .child(text(group.title()).font(ty::SECTION).color(p.muted))
        .child(text(count.to_string()).font(ty::SECTION).color(count_ink))
        .children(folded_failures.then(|| text(format!("\u{b7} {failed} failed")).key("board-failed").font(ty::SECTION).color(p.danger).single_line()));
    if group != Group::Finished {
        return head;
    }
    reach(head)
        .role("button")
        .expanded(open)
        .radius(radius::CONTROL)
        .hover(p.hover)
        .on_press_tx(move |s: &mut H, tx: &mut Tx| {
            tx.instant();
            if let Some(page) = s.board_mut() {
                page.finished_open = !page.finished_open;
            }
        })
        .child(icon(&ic::FILL_TRIANGLE_DOWN, 14.0).color(p.icon_muted).rotate(if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 }).rotate_motion(Anim::INSTANT))
}

/// The dot at a row's start: what the task is, in the colours of the Automations list (green for working, the warning ink for what needs the person, rings for what has not started or is over). A
/// claim nobody looks after (the engine is not running) is not the working green.
fn mark(p: &Pal, task: &TaskRow, watching: bool) -> El {
    let dot = el().key("board-dot").size(8.0, 8.0).radius(radius::round(8.0)).a11y_hidden();
    if task.proposed {
        return dot.fill(p.warning);
    }
    match task.state {
        TaskState::Claimed if watching => dot.fill(p.success),
        TaskState::Claimed => dot.fill(p.icon_faint),
        TaskState::Blocked => dot.fill(p.warning),
        TaskState::Ready => dot.ring(p.muted),
        TaskState::Waiting => dot.ring(p.icon_faint),
        TaskState::Completed => dot.ring(p.faint),
        TaskState::Failed => dot.fill(p.danger),
        TaskState::Canceled => dot.fill(p.faint),
    }
}

/// "awaiting_approval" as a person says it: "Awaiting approval".
pub fn kind_words(kind: &str) -> String {
    let spaced = plain(kind).replace('_', " ");
    let mut chars = spaced.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// The words of a task's hold: its kind and its reason, as one line.
pub fn hold_words(task: &TaskRow) -> String {
    match &task.hold {
        Some(h) => match h.kind.as_deref().filter(|k| !k.is_empty()) {
            Some(kind) => format!("{}: {}", kind_words(kind), plain(&h.reason)),
            None => plain(&h.reason).into_owned(),
        },
        None => "Held for you".to_owned(),
    }
}

/// `#12 #13`: the tasks a task waits on.
pub fn ids_words(ids: &[String]) -> String {
    ids.iter().map(|id| format!("#{}", plain(id))).collect::<Vec<_>>().join(" ")
}

/// The word of a finished task's state.
pub fn finished_word(state: TaskState) -> &'static str {
    match state {
        TaskState::Completed => "Completed",
        TaskState::Failed => "Failed",
        _ => "Canceled",
    }
}

/// A label as a person reads it: `area=docs`, or `blocked` for a label with no value; one line of plain characters.
pub fn label_words(key: &str, value: &str) -> String {
    if value.is_empty() { plain(key).into_owned() } else { format!("{}={}", plain(key), plain(value)) }
}

/// The labels the person put on a task: the board's own (`board.`) and the engine's (`rundr.`) are the page's facts, not chips.
pub fn chips(task: &TaskRow) -> Vec<String> {
    task.labels.iter().filter(|(k, _)| !is_fact(k)).map(|(k, v)| label_words(k, v)).collect()
}

/// A label that is one of the page's own facts (`board.task`, `rundr.folder`), which the list and the detail say in their own words.
pub fn is_fact(key: &str) -> bool {
    key.starts_with("board.") || key.starts_with("rundr.")
}

/// A quiet chip of words (already one line: [`label_words`]), at most [`CHIP_MAX_W`] wide: a longer label fades out, and its help says all of it.
pub fn chip(p: &Pal, words: &str) -> El {
    row().key("board-chip").px(space::S3).h(18.0).max_w(CHIP_MAX_W).min_w(0.0).shrink().radius(radius::SMALL).center().fill(p.layer2).help(words.to_owned()).child(text(words.to_owned()).font(ty::UI_SMALL).color(p.muted).truncate_fade().shrink().min_w(0.0))
}

/// A name of the board's (a profile, a branch) in one line at most [`NAME_MAX_W`] wide, the whole of it in its help.
pub fn name(words: &str, font: rune::TextStyle, ink: Color) -> El {
    text(words.to_owned()).font(font).color(ink).truncate_fade().max_w(NAME_MAX_W).shrink().min_w(0.0).help(words.to_owned())
}

/// The place of a claimed task: what `places.json` says of its worktree.
pub fn place_of<'a>(s: &'a dyn BoardHost, task: &TaskRow) -> Option<&'a Place> {
    // `places.json` is keyed by task: a worktree two tasks have worked in is each one's own place, never the other's.
    places(s)?.places.iter().find(|p| p.task == task.id)
}

/// What a task changed in its folder: `+N −M` in the diff's colours for what is committed, and how many files are not; with the files it touched as its tooltip. An agent that has committed nothing
/// shows only the count: `+0 −0` would read as "nothing done".
pub fn diff_counts(p: &Pal, place: &Place) -> El {
    let files = if place.files == 1 { "1 file".to_owned() } else { format!("{} files", place.files) };
    let against = if place.base.is_empty() { String::new() } else { format!(" against {}", plain(&place.base)) };
    let loose = words::uncommitted(place.uncommitted, place.more_untracked);
    let lines = loose.is_none() || place.insertions + place.deletions > 0;
    let help = if loose.is_some() { format!("{files} changed{against}; the lines are of what is committed") } else { format!("{files} changed{against}") };
    row()
        .key("board-diff")
        .gap(space::S2)
        .center_y()
        .help(help)
        .children(lines.then(|| text(format!("+{}", place.insertions)).font(ty::UI_SMALL_TNUM).color(p.diff.add_text).single_line()))
        .children(lines.then(|| text(format!("\u{2212}{}", place.deletions)).font(ty::UI_SMALL_TNUM).color(p.diff.del_text).single_line()))
        .children(loose.map(|said| text(said).font(ty::UI_SMALL).color(p.muted).single_line()))
}

/// The files the overlaps of a place name, each once and in order, with how many more there are than are named: at most ten are shown.
pub fn overlap_files(place: &Place) -> (Vec<String>, usize) {
    let named: BTreeSet<String> = place.overlaps.iter().flat_map(|o| o.files.iter().map(|f| plain(f).into_owned())).collect();
    let more: usize = place.overlaps.iter().map(|o| o.more as usize).sum();
    let hidden = named.len().saturating_sub(10) + more;
    (named.into_iter().take(10).collect(), hidden)
}

/// "overlaps #14 in 3 files": a warning mark and the words; the files (at most ten) are the tooltip.
pub fn overlap_mark(p: &Pal, place: &Place) -> Option<El> {
    let first = place.overlaps.first()?;
    let files = |n: usize| if n == 1 { "1 file".to_owned() } else { format!("{n} files") };
    let mut said = format!("overlaps #{} in {}", plain(&first.task), files(first.files.len() + first.more as usize));
    if place.overlaps.len() > 1 {
        said.push_str(&format!(" and {} more", place.overlaps.len() - 1));
    }
    let (shown, hidden) = overlap_files(place);
    let mut tip = format!("Both changed:\n{}", shown.join("\n"));
    if hidden > 0 {
        tip.push_str(&format!("\nand {hidden} more"));
    }
    Some(row().key("board-overlap").gap(space::S2).center_y().help(tip).child(icon(&ic::WARNING, 12.0).color(p.cancelled).a11y_hidden()).child(text(said).font(ty::UI_SMALL).color(p.cancelled).single_line()))
}

/// The holder of a claim: the agent's mark and profile, and the space its terminal is in; "terminal gone" where it is in none.
fn holder_line<H: BoardHost>(s: &H, p: &Pal, task: &TaskRow) -> El {
    let Some(holder) = &task.holder else { return text("Claimed").font(ty::UI_SMALL).color(p.muted).single_line() };
    let profile = holder.profile().unwrap_or(&holder.name);
    let mut line = row().key("board-holder").gap(space::S2).center_y().min_w(0.0).shrink();
    if let Some(mark) = s.program_mark(profile, 14.0, p.icon_muted) {
        line = line.child(mark);
    }
    line = line.child(name(&plain(profile), ty::UI_SMALL, p.text));
    match terminal_of(task) {
        Some(address) => match s.terminal_space(address) {
            Some(space) => line.child(text(format!("\u{b7} {}", plain(&space))).font(ty::UI_SMALL).color(p.muted).truncate_fade().shrink().min_w(0.0)),
            None => line.child(text("\u{b7} terminal gone").font(ty::UI_SMALL).color(p.cancelled).single_line().help("The terminal this agent claimed the task from is in no space: it was closed")),
        },
        None => line,
    }
}

/// What the second line says first: who holds it, what holds it, what it waits for, or how it ended.
fn summary<H: BoardHost>(s: &H, p: &Pal, task: &TaskRow) -> El {
    let plain_line = |words: String, ink: Color| text(words).font(ty::UI_SMALL).color(ink).truncate_fade().shrink().min_w(0.0);
    if task.proposed {
        let mut said = proposed_words(task);
        if task.state == TaskState::Waiting {
            said.push_str(&format!(" \u{b7} {}", waits_words(&task.waiting_on, tasks(s))));
        }
        return plain_line(said, p.cancelled);
    }
    match task.state {
        TaskState::Claimed => holder_line(s, p, task),
        TaskState::Blocked => plain_line(hold_words(task), p.cancelled),
        TaskState::Waiting => plain_line(waits_words(&task.waiting_on, tasks(s)), p.muted),
        TaskState::Ready => plain_line(
            match &task.assigned {
                Some(a) => format!("For {}", plain(a.profile().unwrap_or(&a.name))),
                None => "Ready for agents told to take your tasks".to_owned(),
            },
            p.muted,
        ),
        TaskState::Completed | TaskState::Failed | TaskState::Canceled => {
            let outcome = task.outcome.as_deref().filter(|o| !o.is_empty());
            plain_line(outcome.map_or_else(|| finished_word(task.state).to_owned(), |o| format!("{} \u{b7} {}", finished_word(task.state), plain(o))), if task.state == TaskState::Failed { p.danger } else { p.muted })
        }
    }
}

/// `Proposed by claude-t1`, or `Proposed by claude-t2, text by claude-t1` when the task was made of a message another actor wrote: whose act and whose text the person lets through.
pub fn proposed_words(task: &TaskRow) -> String {
    let who = |a: &rundr_board::Actor| plain(a.profile().unwrap_or(&a.name)).into_owned();
    match &task.text_by {
        Some(author) => format!("Proposed by {}, text by {}", who(&task.owner), who(author)),
        None => format!("Proposed by {}", who(&task.owner)),
    }
}

/// `Waits on #12 #13`, as [`behind_words`] says it.
pub fn waits_words(waiting_on: &[String], all: &[TaskRow]) -> String {
    format!("Waits on {}", behind_words(waiting_on, all))
}

/// `#12 #13`; for those of them that wait for the person themselves (`proposed` in `all`) it says so: `#14, which waits for you`. A task behind a proposal does not start when the person does
/// nothing, and this is what tells them.
pub fn behind_words(waiting_on: &[String], all: &[TaskRow]) -> String {
    let said = ids_words(waiting_on);
    let theirs: Vec<String> = waiting_on.iter().filter(|id| all.iter().any(|t| t.proposed && t.id == **id)).cloned().collect();
    match (theirs.len(), theirs.len() == waiting_on.len()) {
        (0, _) => said,
        (1, true) => format!("{said}, which waits for you"),
        (_, true) => format!("{said}, which wait for you"),
        (1, false) => format!("{said}; {} waits for you", ids_words(&theirs)),
        (_, false) => format!("{said}; {} wait for you", ids_words(&theirs)),
    }
}

/// The lease of a claim in words, in the warning ink when it has run out or is about to. While nothing looks after the leases (the engine is not running) it says what it was: "was working".
fn lease_line(p: &Pal, task: &TaskRow, now: i64, watching: bool) -> Option<El> {
    if task.state != TaskState::Claimed {
        return None;
    }
    if !watching {
        return Some(text("was working").key("board-lease").font(ty::UI_SMALL_TNUM).color(p.muted).single_line().help("The engine is not running: nothing extends this lease or ends it"));
    }
    let until = task.until?;
    let ink = if words::lease_late(until, now) { p.cancelled } else { p.muted };
    Some(text(words::lease(until, now)).key("board-lease").font(ty::UI_SMALL_TNUM).color(ink).single_line())
}

pub fn task_row<H: BoardHost>(s: &H, p: &Pal, task: &TaskRow, selected: bool) -> El {
    let now = s.now_ms();
    let (id, double) = (task.id.clone(), task.id.clone());
    let title = plain(&task.title).into_owned();
    let mut first = row()
        .w_full()
        .gap(space::S3)
        .center_y()
        .child(text(format!("#{}", plain(&task.id))).key("board-id").font(ty::UI_SMALL_TNUM).color(p.faint).single_line())
        .child(text(title.clone()).key("board-title").font(ty::UI_MED).color(p.text).truncate_fade().grow(1.0).shrink().min_w(0.0).help(title.clone()))
        .children(lease_line(p, task, now, watching(s)));
    first = first.child(text(words::ago(task.last_post_at, now)).key("board-age").font(ty::UI_SMALL_TNUM).color(p.faint).single_line().help("The last post on the task"));
    let mut second = row().w_full().gap(space::S4).center_y().min_w(0.0).child(summary(s, p, task));
    for words in chips(task).into_iter().take(3) {
        second = second.child(chip(p, &words));
    }
    if task.state == TaskState::Claimed
        && let Some(place) = place_of(s, task)
    {
        second = second.child(diff_counts(p, place)).children(overlap_mark(p, place));
    }
    let state = format!("#{} {}, {}", plain(&task.id), title, if task.proposed { "proposed" } else { task.state.word() });
    // A press selects the row and shows its detail; Enter, a double press and the detail's button go to the terminal.
    reach(row().key(row_key(&task.id)))
        .role("button")
        .label(state)
        .focus_selected(selected)
        .w_full()
        .px(space::S3)
        .py(space::S3)
        .gap(space::S4)
        .items_start()
        .radius(radius::CONTROL)
        .fill(if selected { p.layer3 } else { Color::TRANSPARENT })
        .hover(if selected { Color::TRANSPARENT } else { p.layer1 })
        .on_press_tx(move |s: &mut H, tx: &mut Tx| pick(s, &id, tx))
        .on_double_press_tx(move |s: &mut H, tx: &mut Tx| {
            pick(s, &double, tx);
            go_to(s, &double, tx);
        })
        .child(row().size(16.0, 16.0).center().child(mark(p, task, watching(s))))
        .child(col().grow(1.0).shrink().min_w(0.0).gap(space::S1).child(first).child(second))
}
