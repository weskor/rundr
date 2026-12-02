//! The row a search or the palette opened lights up, after OpenCode's Settings (`features/settings/src/search/mod.rs`, `reveal_of`; `pages::revealed`): the page
//! scrolls to the row, an accent wash is laid behind it at once, and after 50 ms it fades out over 1.8 s. Nothing of it is kept: the state is gone by the time the
//! fade has ended, and leaving the page ends it. It asks for frames only while it changes: a wake at the end of each phase, none after the last.
//!
//! What opens a row: `app.settings:<row key>` (the palette's "Settings: <row>" entries, the rest of the app's pointers at a row), Enter in the page's search (the
//! first row it found), and a press on a section in the rail while the search shows counts (the first row of that section the search found).

use super::{Entry, Section, lit, matches, registry, scroll};
use crate::state::Rundr;
use rune::{Anim, El, Tx, col, el};
use rune_kit::Kit;

/// The wash behind `row`, which is on the card at its full width: an accent fill over the row's whole rect, at once whole while lit and then fading out over [`lit::FADE`].
pub fn wash(k: &Kit, lit: Option<f32>, key: &str, row_el: El) -> El {
    let Some(alpha) = lit else { return row_el };
    let mark = el()
        .key("search-reveal")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(k.alpha(k.c.bg_accent, if k.dark { 0.24 } else { 0.16 }))
        .opacity(alpha)
        .opacity_motion(Anim::INSTANT)
        .a11y_hidden()
        .inert();
    col().key(format!("{key}-reveal")).w_full().child(mark).child(row_el)
}
/// The rows of the page the search finds, in the page's order.
pub fn hits(query: &str) -> Vec<&'static Entry> {
    registry().into_iter().filter(|e| (e.shown)() && matches(e, query)).collect()
}

/// The palette's "Settings: <row>" entries: the title and the action of each row on this platform. Two rows of one name (Wrap long lines, in Changes and in Files)
/// say their section after it, so each entry is one row.
pub fn palette_entries() -> Vec<(String, String)> {
    let all: Vec<&'static Entry> = registry().into_iter().filter(|e| (e.shown)()).collect();
    all.iter()
        .map(|e| {
            let twin = all.iter().any(|o| o.key != e.key && o.title == e.title);
            let title = if twin { format!("Settings: {} ({})", e.title, e.section.title()) } else { format!("Settings: {}", e.title) };
            (title, format!("app.settings:{}", e.key))
        })
        .collect()
}

impl Rundr {
    /// Lights the row `key` once the page shows it: its section is chosen by whoever opened it.
    pub fn reveal_setting(&mut self, key: &str) {
        lit::step(&mut self.page.lit, lit::Event::Ask(key.to_owned()));
        scroll::step(&mut self.page.scroll, scroll::Event::To(key.to_owned()));
    }

    /// Opens the first row of `section` that `query` finds (or the first it finds at all): its page, scrolled to it, lit, with the search cleared. False where the
    /// search finds nothing there.
    pub fn reveal_hit(&mut self, query: &str, section: Option<Section>) -> bool {
        let Some(hit) = hits(query).into_iter().find(|e| section.is_none_or(|s| e.section == s)) else { return false };
        self.page.section = hit.section;
        self.page.search = rune::TextEdit::new("");
        self.page.shortcuts.leave();
        self.reveal_setting(hit.key);
        true
    }

    /// Runs before every frame: the phases of a reveal (`lit`). The fade is stepped here, on the app's clock (a frame every 16 ms while it runs, none after): a change the
    /// clock makes lands where it ends, so it could not be left to the row's own motion. True when what the page draws changed.
    pub fn poll_reveal(&mut self, tx: &mut Tx) -> bool {
        let tick = lit::Event::Tick { now: tx.clock(), open: self.page.open };
        let mut changed = false;
        for effect in lit::step(&mut self.page.lit, tick) {
            match effect {
                lit::Effect::WakeAfter(after) => tx.wake_after(after),
                lit::Effect::Redraw => changed = true,
            }
        }
        changed
    }
}

/// A card's row wrapped in its wash while it is the revealed one.
pub fn rows_of(s: &Rundr, k: &Kit, e: &Entry, built: Vec<El>) -> Vec<El> {
    let lit = s.page.lit.of(e.key);
    built.into_iter().map(|r| wash(k, lit, e.key, r)).collect()
}

