//! The summary (`space e`) in OpenCode's usage dialog's language: a Normal dialog of three rows on one filled card (the settings pattern: 0.5 pt rules between the
//! rows, no tiles), each a label in the medium weight, its figure at the right and a 4 pt bar under it: files viewed, changed lines seen, hunks viewed; a fourth,
//! look-closely steps done, where the walkthrough has any. Under the card the notes as one link (it opens the notes list) and what exporting does. `Export notes`
//! is the one filled button, `Send review…` (where sending is allowed, and as ever it only opens its preview) and `Close` are ghosts. The change by kind is
//! the Overview's now, and the lists of hunks of the old summary are gone: a press on a row (or `j` `k` and Enter) goes to the first thing of it not read yet.

use super::super::layers::Panel;
use super::super::{ChangeView, sendview};
use super::dialog::{self, Spec, cancel, primary};
use super::dialogs::window;
use super::frame::ghost_button;
use crate::state::Rundr;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{UI, UI_MED};
use rundr_explain::coverage::{Standing, Tick};
use opencode_ui::dialog::DialogSize as Size;
use rune::{El, Tx, col, el, icon, row, text};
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
pub fn rows(v: &ChangeView) -> Vec<Row> {
    let Some(summary) = v.summary() else { return Vec::new() };
    let f = summary.figures;
    let first = |standing: Standing| summary.hunks.iter().find(|h| h.standing == standing).map(|h| Go::Hunk(h.f, h.h));
    let unread = summary.hunks.iter().find(|h| h.standing != Standing::Viewed).map(|h| Go::Hunk(h.f, h.h));
    let unviewed_file = (0..v.diff.files().len()).find(|&file| v.tick_allowed(file) && v.tick(file) != Some(Tick::Viewed)).map(|file| Go::Hunk(file, 0));
    let hunks_total = f.hunks_viewed + f.hunks_seen + f.hunks_unseen;
    let mut out = vec![
        Row { key: "summary-files", label: "Files viewed", figure: format!("{} of {}", f.files_viewed, f.files_total), detail: None, share: share(f.files_viewed, f.files_total), go: unviewed_file.unwrap_or(Go::Nowhere) },
        Row {
            key: "summary-lines",
            label: "Changed lines seen",
            figure: format!("{} of {}", f.lines_seen, f.lines_total),
            detail: None,
            share: share(f.lines_seen, f.lines_total),
            go: first(Standing::NotSeen).or(first(Standing::Seen)).unwrap_or(Go::Nowhere),
        },
    ];
    let mut waiting = Vec::new();
    if f.hunks_seen > 0 {
        waiting.push(format!("{} seen, not viewed", f.hunks_seen));
    }
    if f.hunks_unseen > 0 {
        waiting.push(format!("{} not seen", f.hunks_unseen));
    }
    out.push(Row { key: "summary-hunks", label: "Hunks viewed", figure: format!("{} of {hunks_total}", f.hunks_viewed), detail: (!waiting.is_empty()).then(|| waiting.join(" \u{b7} ")), share: share(f.hunks_viewed, hunks_total), go: unread.unwrap_or(Go::Nowhere) });
    if !summary.looks.is_empty() {
        let done = summary.looks.iter().filter(|l| l.done).count() as u32;
        let all = summary.looks.len() as u32;
        let next = summary.looks.iter().find(|l| !l.done).map_or(Go::Nowhere, |l| Go::Step(l.step));
        out.push(Row { key: "summary-looks", label: "Look closely", figure: format!("{done} of {all}"), detail: Some("The steps the walkthrough asks you to read closely".to_owned()), share: share(done, all), go: next });
    }
    out
}

impl Rundr {
    /// The link to the notes: the list of them opens in place of the summary.
    pub fn change_summary_notes(&mut self, id: &str, tx: &mut Tx) {
        self.change_open_notes(id, tx);
    }

    /// Enter on a row of the summary, or a press on it: the cursor goes to what of it is not read yet (the panel closes), or nowhere where all of it is.
    pub fn next_summary_go(&mut self, id: &str, n: usize, tx: &mut Tx) {
        let go = self.changes.get(id).map(rows).and_then(|r| r.get(n).map(|r| r.go));
        match go {
            Some(Go::Hunk(f, h)) => {
                if let Some(v) = self.changes.get_mut(id) {
                    v.panel = Panel::None;
                    v.goto(f, h, None, tx);
                }
                self.change_remember(tx);
            }
            Some(Go::Step(step)) => self.change_jump_step(step, tx),
            _ => {}
        }
    }
}

/// A 4 pt bar: the share that is full in the base ink on a track of `layer3`.
fn bar(p: &Pal, share: f32) -> El {
    let track = row().key("bar").w_full().h(4.0).radius(2.0).fill(p.layer3).clip_rounded(2.0);
    track.child(el().key("bar-fill").h_full().w_frac(share).fill(p.text))
}

fn one(p: &Pal, r: &Row, here: bool, n: usize) -> El {
    let mut top = row().key("summary-row-head").w_full().gap(12.0).items_start().child(
        col()
            .key("words")
            .grow(1.0)
            .min_w(0.0)
            .gap(2.0)
            .child(text(r.label.to_owned()).font(UI_MED).color(p.text).single_line().key("label"))
            .children(r.detail.clone().map(|d| text(d).font(UI.lh(20.0)).color(p.muted).wrap().key("detail"))),
    );
    top = top.child(text(r.figure.clone()).font(UI.features("'tnum' 1")).color(p.text).single_line().key("figure"));
    let body = col().key(r.key).w_full().px(16.0).py(12.0).gap(8.0).fill(if here { p.row_active } else { rune::Color::TRANSPARENT }).label(format!("{}: {}", r.label, r.figure)).child(top).child(bar(p, r.share));
    if r.go == Go::Nowhere {
        return body;
    }
    body.role("button").hover(p.row_active).help("Go to the first of it not read yet").on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
        if let Some(id) = s.change_front().map(str::to_owned) {
            s.next_summary_go(&id, n, tx);
        }
    })
}

/// The summary dialog of the front view.
pub fn dialog(s: &Rundr, v: &ChangeView, p: &'static Pal, active: usize) -> Vec<El> {
    let rows = rows(v);
    if rows.is_empty() {
        return Vec::new();
    }
    let nk = kit(p);
    let active = active.min(rows.len() - 1);
    let mut card = col().key("summary-card").w_full().radius(6.0).fill(p.bg_base).clip_rounded(6.0);
    for (n, r) in rows.iter().enumerate() {
        if n > 0 {
            card = card.child(opencode_ui::popover::divider(p, &format!("summary-rule-{n}")));
        }
        card = card.child(one(p, r, n == active, n));
    }
    let notes = v.listed_notes().len();
    let notes_row = if notes == 0 {
        text("No notes yet").font(UI).color(p.muted).key("summary-notes")
    } else {
        // The notes' list is a popover under the toolbar's "N notes": the link closes this dialog and opens it.
        ghost_button(p, "summary-notes", &format!("{notes} {}", if notes == 1 { "note" } else { "notes" }))
            .on_press_tx(|s: &mut Rundr, tx: &mut Tx| {
                if let Some(id) = s.change_front().map(str::to_owned) {
                    s.change_summary_notes(&id, tx);
                }
            })
            .help("Open the list of notes")
    };
    let mut body = col().key("summary-body").w_full().gap(12.0).child(card).child(row().key("summary-notes-row").w_full().center_y().gap(4.0).child(notes_row).child(icon(&ic::CHEVRON_RIGHT, 16.0).color(p.icon_muted)));
    // A walkthrough carried from an earlier range says so here and in the export: how many of its excerpts no longer match.
    if let Some(words) = v.all_ref().walkthrough.as_ref().and_then(rundr_explain::lineage::stale_note) {
        body = body.child(text(words).font(UI.lh(20.0)).color(p.muted).wrap().key("summary-stale"));
    }
    body = body.child(text("Exporting writes notes.md in the session\u{2019}s folder and copies it.").font(rune::TextStyle::new(12.0, 440.0).lh(18.0)).color(p.muted).wrap().key("export-says"));
    let mut spec = Spec::new("change-summary", "Summary", Size::Normal, Rundr::change_panel_close).own_keys().body(body);
    if let Some(send) = s.change_front().and_then(|id| send_button(s, nk, p, id)) {
        spec = spec.lead(send);
    }
    spec = spec.button(cancel(p, "summary-close", "Close", Rundr::change_panel_close)).button(primary(p, "export", "Export notes", |s: &mut Rundr, tx: &mut Tx| s.change_export(tx)));
    dialog::layer(s, p, window(s), spec)
}

/// "Send review…" as a ghost, where sending is allowed (Settings): it opens a preview and sends nothing itself. Off, it says why in the shared caveat mark beside
/// it; "Refresh first" where the request has moved on.
pub fn send_button(s: &Rundr, nk: &'static rune_kit::Kit, p: &Pal, space: &str) -> Option<El> {
    use super::super::send::Ready;
    let ready = s.send_ready(space)?;
    let (label, enabled) = match &ready {
        Ready::Go(_) => ("Send review\u{2026}", true),
        Ready::Refresh => ("Refresh first", true),
        Ready::No(_) => ("Send review\u{2026}", false),
    };
    let mut button = ghost_button(p, sendview::BUTTON, label);
    button = match &ready {
        Ready::Refresh => button.on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.change_send_refresh(tx)),
        _ => button.on_press(|s: &mut Rundr| {
            if let Err(why) = s.change_send_open() {
                s.toast("Send review", why, false, None);
            }
        }),
    };
    if !enabled {
        button = button.opacity(0.5).inert();
    }
    let mut group = row().key("send-review-group").center_y().gap(8.0);
    match &ready {
        Ready::Go(n) => button = button.help(format!("Preview {} to send as one review", super::super::send::comments(*n))),
        Ready::Refresh => {
            let why = "The request is not at the commit you read, so nothing can be placed on it. Refresh, then send.";
            button = button.help(why);
            group = group.child(super::super::caveat::mark(nk, sendview::CAVEAT, why));
        }
        Ready::No(why) => group = group.child(super::super::caveat::mark(nk, sendview::CAVEAT, why.clone())),
    }
    Some(group.child(button))
}
