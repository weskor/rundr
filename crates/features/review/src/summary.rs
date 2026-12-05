//! The summary (`space e`) in OpenCode's usage dialog's language: a Normal dialog of three rows on one filled card (the settings pattern: 0.5 pt rules between the
//! rows, no tiles), each a label in the medium weight, its figure at the right and a 4 pt bar under it: files viewed, changed lines seen; a third,
//! look-closely steps done, where the walkthrough has any. Under the card the notes as one link (it opens the notes list), with what is done with them beside it: `Send to agent…` and `Export notes`. `Continue review`
//! (the first thing not read) is the one filled button and `Close summary` a ghost beside it (where all of it is read, `Close summary` is the filled one); `Send review…` (where sending is allowed, and as ever it only opens its preview) is a ghost at the footer's left. The change by kind is
//! the Overview's now, and the lists of hunks of the old summary are gone: a press on a row (or `j` `k` and Enter) goes to the first thing of it not read yet.

use crate::prelude::*;
use rundr_ui::tokens::ty;
use rundr_change::layers::Panel;
use crate::sendview as send;
use rundr_ui::dialog::{self, Spec, cancel, primary};
use rundr_ui::buttons::ghost_button;
use rundr_ui::progress_row::{self, Progress};
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::UI;
use rundr_explain::coverage::{Standing, Tick};
use opencode_ui::dialog::DialogSize as Size;
use rune::{El, Tx, col, icon, row, text};
use rune_theme_opencode::icons as ic;

/// Where a row of the summary goes when it is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    /// A hunk (the kit's file and hunk).
    Hunk(usize, usize),
    /// A step of the walkthrough, which has a look-closely mark and is not done.
    Step(usize),
    /// Everything of it is read.
    Nowhere,
}

/// One row of the card.
pub struct Row {
    pub key: &'static str,
    pub label: &'static str,
    /// The figure at the right: "2 of 4".
    pub figure: String,
    /// A line of words under the label, where there is something to say.
    pub detail: Option<String>,
    /// How much of the bar is full.
    pub share: f32,
    pub go: Go,
}

fn share(n: u32, of: u32) -> f32 {
    if of == 0 { 0.0 } else { (n as f32 / of as f32).clamp(0.0, 1.0) }
}

/// The rows as the view stands: they are what the keys move over and what a press goes by.
pub fn rows<V: ReviewViews>(v: &Change<V>) -> Vec<Row> {
    let Some(summary) = v.summary() else { return Vec::new() };
    let f = summary.figures;
    let count = v.file_count();
    let first = |standing: Standing| summary.hunks.iter().find(|h| h.standing == standing).map(|h| Go::Hunk(h.f, h.h));
    let unviewed_file = (0..v.body.diff.files().len()).find(|&file| v.tick_allowed(file) && v.tick(file) != Some(Tick::Viewed)).map(|file| Go::Hunk(file, 0));
    let mut out = vec![
        Row { key: "summary-files", label: "Files viewed", figure: count.figure(), detail: count.not_counted_words(), share: share(count.viewed, count.counted), go: unviewed_file.unwrap_or(Go::Nowhere) },
        Row {
            key: "summary-lines",
            label: "Changed lines seen",
            figure: format!("{} of {}", f.lines_seen, f.lines_total),
            detail: None,
            share: share(f.lines_seen, f.lines_total),
            go: first(Standing::NotSeen).or(first(Standing::Seen)).unwrap_or(Go::Nowhere),
        },
    ];
    if !summary.looks.is_empty() {
        let done = summary.looks.iter().filter(|l| l.done).count() as u32;
        let all = summary.looks.len() as u32;
        let next = summary.looks.iter().find(|l| !l.done).map_or(Go::Nowhere, |l| Go::Step(l.step));
        out.push(Row { key: "summary-looks", label: "Look closely", figure: format!("{done} of {all}"), detail: Some("The steps the walkthrough asks you to read closely".to_owned()), share: share(done, all), go: next });
    }
    out
}

pub trait SummaryActs: ReviewHost {
    /// The link to the notes: the list of them opens in place of the summary.
    fn change_summary_notes(&mut self, id: &str, tx: &mut Tx) {
        self.change_open_notes(id, tx);
    }

    /// Enter on a row of the summary, or a press on it: the cursor goes to what of it is not read yet (the panel closes), or nowhere where all of it is.
    fn summary_go(&mut self, id: &str, n: usize, tx: &mut Tx) {
        let go = self.view(id).map(rows).and_then(|r| r.get(n).map(|r| r.go));
        match go {
            Some(Go::Hunk(f, h)) => {
                if let Some(v) = self.view_mut(id) {
                    v.writing.panel = Panel::None;
                    v.goto(f, h, None, tx);
                }
                self.change_remember(tx);
            }
            Some(Go::Step(step)) => self.change_jump_step(step, tx),
            _ => {}
        }
    }
}

/// Review, with the cursor on the first hunk whose changed lines are not all seen (else the first one not viewed); where all of it is read, Review as it was.
pub fn show_unseen<H: ReviewHost>(s: &mut H, tx: &mut Tx) {
    let Some(id) = s.change_front().map(str::to_owned) else { return };
    let at = s.view(&id).and_then(|v| {
        let summary = v.summary()?;
        let first = |standing: Standing| summary.hunks.iter().find(|h| h.standing == standing).map(|h| (h.f, h.h));
        first(Standing::NotSeen).or_else(|| first(Standing::Seen))
    });
    s.change_mode(rundr_change::Mode::Review, tx);
    if let (Some((f, h)), Some(v)) = (at, s.view_mut(&id)) {
        v.goto(f, h, None, tx);
    }
    s.change_remember(tx);
}

impl<H: ReviewHost> SummaryActs for H {}

fn one<H: ReviewHost>(p: &Pal, r: &Row, here: bool, n: usize) -> El {
    let progress = Progress::new(r.key, r.label, r.figure.clone(), r.share).detail(r.detail.clone());
    let body = progress_row::build(p, progress).px(16.0).py(12.0).fill(if here { p.row_active } else { rune::Color::TRANSPARENT });
    if r.go == Go::Nowhere {
        return body;
    }
    body.role("button").hover(p.row_active).help("Go to the first of it not read yet").on_press_tx(move |s: &mut H, tx: &mut Tx| {
        if let Some(id) = s.change_front().map(str::to_owned) {
            s.summary_go(&id, n, tx);
        }
    })
}

/// The summary dialog of the front view.
pub fn dialog<H: ReviewHost>(s: &H, v: &CV<H>, p: &'static Pal, active: Option<usize>) -> Vec<El> {
    let rows = rows(v);
    if rows.is_empty() {
        return Vec::new();
    }
    let nk = kit(p);
    let active = active.map(|a| a.min(rows.len() - 1));
    let mut card = col().key("summary-card").w_full().radius(rundr_ui::tokens::radius::CONTROL).fill(p.bg_base).clip_rounded(rundr_ui::tokens::radius::CONTROL);
    for (n, r) in rows.iter().enumerate() {
        if n > 0 {
            card = card.child(opencode_ui::popover::divider(p, &format!("summary-rule-{n}")));
        }
        card = card.child(one::<H>(p, r, active == Some(n), n));
    }
    let notes = v.listed_notes().len();
    let notes_row = if notes == 0 {
        text("No notes yet").font(UI).color(p.muted).key("summary-notes")
    } else {
        // The notes' list is a popover under the toolbar's "N notes": the link closes this dialog and opens it.
        ghost_button(p, "summary-notes", &format!("{notes} {}", if notes == 1 { "note" } else { "notes" }))
            .on_press_tx(|s: &mut H, tx: &mut Tx| {
                if let Some(id) = s.change_front().map(str::to_owned) {
                    s.change_summary_notes(&id, tx);
                }
            })
            .help("Open the list of notes")
    };
    // What is done with the notes stands on their row: sending them to an agent and exporting them (the footer asks one thing, to go on reading).
    let notes_acts = (notes > 0).then(|| row().key("summary-notes-acts").gap(4.0).center_y().child(crate::tell::button::<H>(p)).child(ghost_button(p, "export", "Export notes").help("Writes notes.md in the session\u{2019}s folder and copies it.").on_press_tx(|s: &mut H, tx: &mut Tx| s.change_export(tx))));
    let mut body = col().key("summary-body").w_full().gap(12.0).child(card).child(row().key("summary-notes-row").w_full().center_y().gap(4.0).child(notes_row).child(icon(&ic::CHEVRON_RIGHT, 16.0).color(p.icon_muted)).child(row().key("summary-notes-space").grow(1.0).min_w(0.0).a11y_hidden()).children(notes_acts));
    // A walkthrough carried from an earlier range says so here and in the export: how many of its excerpts no longer match.
    if let Some(words) = v.all_ref().lesson.walkthrough.as_ref().and_then(rundr_explain::lineage::stale_note) {
        body = body.child(text(words).font(ty::BODY).color(p.muted).wrap().key("summary-stale"));
    }
    let mut spec = Spec::new("change-summary", "Summary", Size::Normal, H::change_panel_close).own_keys().body(body);
    // "Send review…" at the footer's left where sending is allowed (it opens a preview and sends nothing itself).
    let send = s.change_front().and_then(|id| send_button(s, nk, p, id));
    // The one thing the summary asks is to go on reading what is not read; where all of it is read, it only closes.
    let left = rows.iter().any(|r| r.go != Go::Nowhere);
    if send.is_some() {
        spec = spec.lead(row().key("summary-lead").center_y().gap(8.0).children(send));
    }
    spec = if left {
        spec.button(cancel(p, "summary-close", "Close summary", H::change_panel_close)).button(primary(p, "summary-continue", "Continue review", |s: &mut H, tx: &mut Tx| {
            s.change_panel_close();
            s.run("change.unseen", serde_json::Value::Null, tx);
        }))
    } else {
        spec.button(primary(p, "summary-close", "Close summary", |s: &mut H, _tx: &mut Tx| s.change_panel_close()))
    };
    dialog::layer(s, p, s.window_size(), spec)
}

/// "Send review…" as a ghost, where sending is allowed (Settings): it opens a preview and sends nothing itself. Off, it says why in the shared caveat mark beside
/// it; "Refresh first" where the request has moved on.
pub fn send_button<H: ReviewHost>(s: &H, nk: &'static rune_kit::Kit, p: &Pal, space: &str) -> Option<El> {
    use rundr_change::send::Ready;
    let ready = s.send_ready(space)?;
    let (label, enabled) = match &ready {
        Ready::Go(_) => ("Send review\u{2026}", true),
        Ready::Refresh => ("Refresh first", true),
        Ready::No(_) => ("Send review\u{2026}", false),
    };
    let mut button = ghost_button(p, send::BUTTON, label);
    button = match &ready {
        Ready::Refresh => button.on_press_tx(|s: &mut H, tx: &mut Tx| s.change_send_refresh(tx)),
        _ => button.on_press(|s: &mut H| {
            if let Err(why) = s.change_send_open() {
                s.toast("Send review", &why, false);
            }
        }),
    };
    if !enabled {
        button = button.opacity(0.5).inert();
    }
    let mut group = row().key("send-review-group").center_y().gap(8.0);
    match &ready {
        Ready::Go(n) => button = button.help(format!("Preview {} to send as one review", rundr_change::send::comments(*n))),
        Ready::Refresh => {
            let why = "The request is not at the commit you read, so nothing can be placed on it. Refresh, then send.";
            button = button.help(why);
            group = group.child(rundr_ui::caveat::mark(nk, send::CAVEAT, why));
        }
        Ready::No(why) => group = group.child(rundr_ui::caveat::mark(nk, send::CAVEAT, why.clone())),
    }
    Some(group.child(button))
}
