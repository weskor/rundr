//! The scenes of the generated `ui` blocks (`read-rich-*`, `overview-rich`, and their `next-` twins): the Read layout on `change::fixture_rich::walkthrough`, whose
//! narrations end in blocks, and the Overview with a description that holds one. Fixed data; nothing is generated.

use super::*;
use crate::change::{ChangeView, fixture, fixture_rich};

/// The Read layout at step `n` (0 to 3) of the rich walkthrough, saved in the scene's session before the view loads it.
fn read_rich(s: &mut Rundr, n: usize) {
    change_space(s, 3);
    s.settings.walk_layout = Settings::default().walk_layout;
    let root = explain_root();
    if let Ok(dir) = rundr_explain::paths::session_dir_in(&root, &fixture::change()) {
        let _ = rundr_explain::store::save_walkthrough(&dir, &fixture_rich::walkthrough());
    }
    let mut v = ChangeView::ready(1, fixture::loaded(&root, fixture::Seed::default()), None);
    v.walk.step = n;
    in_player(s, v);
}

/// A card of risks and a before and after in two columns.
pub fn card(s: &mut Rundr) {
    read_rich(s, 0);
}
/// Facts, a heading, chips and a rule.
pub fn facts(s: &mut Rundr) {
    read_rich(s, 1);
}
/// Two blocks the checker refuses (code under one muted line) and one it takes.
pub fn bad(s: &mut Rundr) {
    read_rich(s, 2);
}
/// Five blocks: the fifth is over the count cap.
pub fn many(s: &mut Rundr) {
    read_rich(s, 3);
}
/// The Overview with a description that holds a card.
pub fn overview(s: &mut Rundr) {
    change_overview(s);
    if let Some(details) = s.requests.details.get_mut("sp1").and_then(|d| d.details.as_mut()) {
        details.description = fixture_rich::DESCRIPTION.to_owned();
    }
}

pub fn next_card(s: &mut Rundr) {
    next_of(s, card);
}
pub fn next_facts(s: &mut Rundr) {
    next_of(s, facts);
}
pub fn next_bad(s: &mut Rundr) {
    next_of(s, bad);
}
pub fn next_many(s: &mut Rundr) {
    next_of(s, many);
}
pub fn next_overview(s: &mut Rundr) {
    next_of(s, overview);
}
