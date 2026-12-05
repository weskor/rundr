//! What came of the notes and questions sent to an agent, in the Changes view: the line each note card, the notes list and the question's result carry in place of "Sent to Claude Code 2h ago", and the two
//! things it offers: **Show changes** (the Review source "Since your note 14:02": the snapshot taken just before the send against the working tree now, at the first changed hunk nearest the note) and
//! **Show** (the agent's terminal beside the panel). The records and their words are `rundr_automations::sendrec` and `rundr_change::sends`; the window keeps them up to date and copies them into each view.
//!
//! What this says is only what rundr knows: that the agent's turn ended, and what changed in the working tree since the send. Not what the agent said (its terminal has that), and not who changed a file.

use crate::prelude::*;
use opencode_ui::palette::kit;
use rundr_automations::sendrec::{Place, Record, Side};
use rundr_change::commits::{Pick, Source};
use rundr_change::sends::{Act, Tone};
use rundr_explain::snapshot::{Brief, Capped, Kind};
use rundr_ui::send_line::{self, Tone as Lead};
use rune::{El, Tx};

/// What Review asks of the window about the sends of a space: the agent's terminal beside the panel, and that the person looked at an answer.
pub trait ReviewSends {
    /// Shows the terminal at `address`: its tab is selected and the keyboard goes to it.
    fn send_show_terminal(&mut self, address: &str, tx: &mut Tx);
    /// The person looked at the answer of record `id` of `space`: it is no news any more (the Changes tab's dot, the Overview's list).
    fn send_seen(&mut self, space: &str, id: &str);
    /// The queue of the agent at `terminal`, as a dialog: its messages in the order they go.
    fn send_queue_open(&mut self, space: &str, terminal: &str, tx: &mut Tx);
}

/// The strip of an agent's queue in the notes list: "2 queued for Claude Code", and Show (the dialog of the queue).
pub fn queue_strip<H: ReviewHost>(s: &H, p: &opencode_ui::palette::Pal, queue: &rundr_change::sends::Queued, n: usize) -> El {
    let k = kit(p);
    let (space, terminal) = (s.change_front().unwrap_or_default().to_owned(), queue.terminal.clone());
    let show = send_line::act(k, &format!("notes-queue-show-{n}"), "Show queue").help("The messages queued for this agent, in the order they go").on_press_tx(move |s: &mut H, tx: &mut Tx| s.send_queue_open(&space, &terminal, tx));
    send_line::line(k, &format!("notes-queue-{n}"), Lead::Waiting, &queue.words(), Some("They are sent one at a time, each when the agent is idle. Nothing is sent until then."), vec![show], false)
}

/// The window's clock in milliseconds, as the line's words read it (a scene pins it).
fn now_ms() -> i64 {
    rundr_core::model::now_ms() as i64
}

fn ago(now: i64, then: i64) -> String {
    rundr_change::safe::ago(now.max(0) as u64, then / 1000)
}

/// The line of `record` for the view `v` (keyed `key`): its words, and the actions the state offers, each a press that acts on the front space.
pub fn line<H: ReviewHost>(v: &CV<H>, p: &opencode_ui::palette::Pal, key: &str, record: &Record) -> El {
    full::<H>(v, p, key, record, true)
}

/// The line without its actions, for a row of the notes list (the row presses to the note; the card has the actions).
pub fn line_short<H: ReviewHost>(v: &CV<H>, p: &opencode_ui::palette::Pal, key: &str, record: &Record) -> El {
    full::<H>(v, p, key, record, false)
}

fn full<H: ReviewHost>(v: &CV<H>, p: &opencode_ui::palette::Pal, key: &str, record: &Record, with_acts: bool) -> El {
    let k = kit(p);
    let l = v.sends.line(record, now_ms(), &ago);
    let lead = match l.tone {
        Tone::Waiting => Lead::Waiting,
        Tone::Busy => Lead::Busy,
        Tone::Done => Lead::Done,
        Tone::Needs => Lead::Needs,
        Tone::Muted => Lead::Muted,
    };
    let acts: Vec<El> = l
        .acts
        .iter()
        .filter(|_| with_acts)
        .map(|a| {
            let id = record.id.clone();
            match a {
                Act::ShowChanges => send_line::act(k, &format!("{key}-changes"), "Show changes").help("Read what changed in the working tree since your note, against the snapshot taken just before it was sent").on_press_tx(move |s: &mut H, tx: &mut Tx| s.change_show_send(&id, tx)),
                Act::ShowTerminal => send_line::act(k, &format!("{key}-show"), "Open terminal").help("The agent's terminal: what it said is there").on_press_tx(move |s: &mut H, tx: &mut Tx| s.change_show_send_terminal(&id, tx)),
            }
        })
        .collect();
    send_line::line(k, key, lead, if with_acts { &l.text } else { &l.short }, l.why.as_deref(), acts, !with_acts)
}

pub trait SendsActs: ReviewHost {
    /// "Show changes" on the status of record `id`: the Review source "Since your note 14:02" is read against the snapshot the send took, and the cursor goes to the first changed hunk nearest the note.
    fn change_show_send(&mut self, id: &str, tx: &mut Tx) {
        let Some(space) = self.change_front().map(str::to_owned) else { return };
        if let Err(why) = self.send_show_changes(&space, id, tx) {
            self.toast("Show changes", &why, false);
        }
    }

    /// "Show" on the status: the agent's terminal beside the panel.
    fn change_show_send_terminal(&mut self, id: &str, tx: &mut Tx) {
        let Some(space) = self.change_front().map(str::to_owned) else { return };
        let Some(r) = self.view(&space).and_then(|v| v.sends.records.iter().find(|r| r.id == id)).cloned() else { return };
        self.send_seen(&space, id);
        self.send_show_terminal(&r.terminal, tx);
    }

    fn send_show_changes(&mut self, space: &str, id: &str, tx: &mut Tx) -> Result<(), String> {
        let v = self.view(space).ok_or("the change is not loaded")?;
        let record = v.sends.records.iter().find(|r| r.id == id).cloned().ok_or("that send is not recorded any more")?;
        let snapshot = record.snapshot.clone().filter(|_| v.sends.kept.contains(id)).ok_or("The snapshot taken when it was sent is no longer kept, so what changed since cannot be read.")?;
        self.send_seen(space, id);
        // What the source is read against: this send's snapshot (not the last one shown), labelled with the time of the send.
        let brief = Brief { id: snapshot.clone(), kind: Kind::Send, taken_at: record.at.max(0) as u64, files: record.changed.unwrap_or(0) as usize, capped: Capped::default() };
        let shown_other = self.view(space).is_some_and(|v| matches!(v.subject.source, Source::Since(Kind::Send)) && v.since_manifest().is_some_and(|m| m.id != snapshot));
        if shown_other {
            self.change_pick_source(space, Pick::All, tx)?;
        }
        if let Some(all) = self.change_all_mut(space) {
            all.subject.worktree.since.send = Some(brief);
        }
        self.change_mode(rundr_change::Mode::Review, tx);
        self.review_mut().reveal = Some((space.to_owned(), record.places.first().cloned().unwrap_or(Place { path: String::new(), side: Side::New, start: 0, end: 0, note: None })));
        self.change_pick_source(space, Pick::Since(Kind::Send), tx)
    }

    /// The view that was just read against a snapshot may owe the cursor a place: the first changed hunk nearest where the note was.
    fn send_reveal(&mut self, space: &str, tx: &mut Tx) {
        if self.review_mut().reveal.as_ref().is_none_or(|(s, _)| s != space) {
            return;
        }
        let Some((_, place)) = self.review_mut().reveal.take() else { return };
        if let Some(v) = self.view_mut(space)
            && let Some((f, h)) = v.nearest_hunk(&place)
        {
            v.goto(f, h, None, tx);
        }
    }
}
impl<H: ReviewHost> SendsActs for H {}

/// The methods of the view that choose a place.
pub trait SendsExt {
    /// The hunk nearest `place` among the changed ones: in its file when it has any, else the first file's first hunk. `(file, hunk)` indices.
    fn nearest_hunk(&self, place: &Place) -> Option<(usize, usize)>;
}

impl<V: ReviewViews> SendsExt for Change<V> {
    fn nearest_hunk(&self, place: &Place) -> Option<(usize, usize)> {
        let files = &self.subject.index.as_ref()?.files;
        let distance = |h: &rundr_explain::model::Hunk| -> u32 {
            let (start, lines) = if place.side == Side::Old { (h.old_start, h.old_lines) } else { (h.new_start, h.new_lines) };
            let end = start + lines.saturating_sub(1);
            if place.start >= start && place.start <= end { 0 } else { place.start.abs_diff(start).min(place.start.abs_diff(end)) }
        };
        if let Some((f, file)) = files.iter().enumerate().find(|(_, f)| f.path == place.path)
            && let Some((h, _)) = file.hunks.iter().enumerate().min_by_key(|(_, h)| distance(h))
        {
            return Some((f, h));
        }
        files.iter().position(|f| !f.hunks.is_empty()).map(|f| (f, 0))
    }
}
