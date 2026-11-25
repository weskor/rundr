//! A walkthrough that outlives its range, as the window shows it. The work is the library's (`rundr_explain::lineage`: a walkthrough is carried into
//! a range that has none, with each excerpt looked for in the new diff and marked stale where its lines are not there); this is what that looks like:
//!
//! - **The banner** ([`banner`]): a quiet strip under the header in Review and Walkthrough mode, in the caveat style (the warning mark, `small`/`text_muted`
//!   words): "Written for abc1234 · 14 of 17 excerpts still match · 3 new files", with the one button "Rewrite walkthrough", which is the ordinary
//!   generate path (`change.generate`: with a file there the replace dialog asks first, and only its Danger button sets `force`). No key starts it.
//! - **A stale excerpt** ([`excerpt_row`], drawn by `stack::part`): folded, with one row, "This excerpt no longer matches the change", and a disclosure
//!   that shows the old text dimmed. It is not a place in the diff: not jumpable, no seen marks, no letters on its notes, nothing counted.
//! - The rules for steps (skipped by next and previous, struck through in the rail, left out of "x of y read") are `steps::Check::Outdated` and
//!   `walk::Walk::next_live`.

use super::layout::TEXT_PAD;
use super::view::{LINE_H, Look, leaves_keys};
use super::{ChangeView, Mode, caveat, stack};
use crate::state::Rundr;
use rune::{El, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};
use rundr_explain::model::{Walkthrough, WalkthroughKind};
use serde_json::Value;

/// The banner and its button, by the keys a script finds them by.
pub const BANNER: &str = "change-stale";
pub const REWRITE: &str = "change-rewrite";
/// The caveat mark in the banner.
pub const MARK: &str = "caveat-stale";

/// What the banner counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Figures {
    /// The first seven characters of the head the walkthrough was written for.
    pub written_for: String,
    /// How many excerpts it has, and how many of them are still in the change.
    pub total: usize,
    pub live: usize,
    /// How many files the diff has that it never mentions (its generated group "New since the walkthrough").
    pub new_files: usize,
}

/// The first seven characters of a commit id.
fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

/// What a stale walkthrough counts; `None` for one that is not stale, or has no steps (a summary says what it is itself).
pub fn figures(w: &Walkthrough) -> Option<Figures> {
    if w.kind != WalkthroughKind::Walkthrough || w.steps.is_empty() || !w.is_stale() {
        return None;
    }
    let total = w.excerpt_total();
    let head = w.meta.stale_from.as_ref().map_or(w.meta.head.as_str(), |s| s.head.as_str());
    Some(Figures { written_for: short(head), total, live: total - w.stale_excerpts(), new_files: w.new_files() })
}

/// The banner's words: `Written for abc1234 · 14 of 17 excerpts still match · 3 new files`, then ` · instructions changed since` where the
/// instructions that apply are not the ones it was written with. With nothing stale and only the instructions changed: `Instructions changed since
/// this walkthrough was written`. `None` when there is nothing to say.
pub fn words(f: Option<&Figures>, instructions_changed: bool) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(f) = f {
        parts.push(format!("Written for {}", f.written_for));
        if f.total > 0 {
            let (noun, verb) = if f.total == 1 { ("excerpt", "matches") } else { ("excerpts", "match") };
            parts.push(format!("{} of {} {noun} still {verb}", f.live, f.total));
        }
        match f.new_files {
            0 => {}
            1 => parts.push("1 new file".to_owned()),
            n => parts.push(format!("{n} new files")),
        }
        if instructions_changed {
            parts.push("instructions changed since".to_owned());
        }
    } else if instructions_changed {
        parts.push("Instructions changed since this walkthrough was written".to_owned());
    }
    (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
}

/// The tooltip of the banner's mark: what the words mean.
fn explanation(f: Option<&Figures>) -> &'static str {
    match f {
        Some(_) => "This walkthrough was written for an earlier version of the change. Excerpts that no longer match are folded and count for nothing; files that came after it are in the rest.",
        None => "This walkthrough was written with other instructions than the ones that apply now.",
    }
}

/// The banner under the header, for the range's view `v`: stale, or written with instructions that are not the ones that apply now
/// (`instructions_changed`). `None` for a walkthrough that is neither, and in the Overview. The button starts no run by itself: it is the
/// "Regenerate walkthrough" of the header (`change.generate`), which asks first.
pub fn banner(v: &ChangeView, instructions_changed: bool, k: &Kit) -> Option<El> {
    let c = &k.c;
    if !v.ready_to_read() || v.mode == Mode::Overview {
        return None;
    }
    let w = v.walkthrough.as_ref().filter(|w| w.kind == WalkthroughKind::Walkthrough && !w.steps.is_empty())?;
    let f = figures(w);
    let said = words(f.as_ref(), instructions_changed)?;
    let rewrite = Button::new("Rewrite walkthrough")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.generate", Value::Null, tx))
        .build(k)
        .key(REWRITE);
    let strip = row()
        .key(BANNER)
        .w_full()
        .h(32.0)
        .px(14.0)
        .gap(10.0)
        .center_y()
        .fill(c.layer_01)
        .child(caveat::mark(k, MARK, explanation(f.as_ref())))
        .child(text(said.clone()).font(k.ty.small).color(c.text_muted).truncate().min_w(0.0).shrink().key("change-stale-text").help(said))
        .child(el().key("grow").grow(1.0).min_w(0.0).a11y_hidden())
        .children((!v.generation.running()).then(|| leaves_keys(rewrite)));
    Some(col().key("change-stale-strip").w_full().child(strip).child(el().key("change-stale-rule").w_full().h(1.0).fill(c.border_weak)))
}

/// The one row a stale excerpt shows in place of its lines: its words in column C and the disclosure, `Show old text` or `Hide old text`, at the right
/// (a `GhostMuted` `Small` button that does not take the keyboard, key `stale-toggle-<i>`; its row is `stale-<i>`).
pub(super) fn excerpt_row(l: &Look, k: &Kit, digits: u32, i: usize, open: bool) -> El {
    let [edge, slot, gutter] = stack::grid(l, digits, None);
    let toggle = Button::new(if open { "Hide old text" } else { "Show old text" })
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .expanded(open)
        .on_press_tx(move |s: &mut Rundr, _tx: &mut Tx| s.change_stale_toggle(i))
        .build(k)
        .key(format!("stale-toggle-{i}"));
    let words = text("This excerpt no longer matches the change").font(l.dir).color(l.muted).truncate().min_w(0.0).shrink().key("stale-words");
    let cell = row().key("cell").grow(1.0).min_w(0.0).items_center().gap(8.0).pl(TEXT_PAD).pr(8.0).py(2.0).child(words).child(el().key("grow").grow(1.0).a11y_hidden()).child(leaves_keys(toggle));
    row()
        .key(format!("stale-{i}"))
        .w_full()
        .min_h(LINE_H + 4.0)
        .items_center()
        .label("This excerpt no longer matches the change")
        .help("Written for an earlier version of the change: its lines are not in this one")
        .child(edge)
        .child(slot)
        .child(gutter)
        .child(cell)
}

impl Rundr {
    /// A press on a stale excerpt's disclosure: the old text of excerpt `i` of the step the walkthrough is on is shown, or folded again.
    pub fn change_stale_toggle(&mut self, i: usize) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        let key = (v.walk.step, i);
        if !v.stale_open.remove(&key) {
            v.stale_open.insert(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(total: usize, live: usize, new_files: usize) -> Figures {
        Figures { written_for: "abc1234".to_owned(), total, live, new_files }
    }

    #[test]
    fn the_banner_says_what_it_was_written_for_how_much_still_matches_and_what_is_new() {
        assert_eq!(words(Some(&f(17, 14, 3)), false).as_deref(), Some("Written for abc1234 \u{b7} 14 of 17 excerpts still match \u{b7} 3 new files"));
        assert_eq!(words(Some(&f(17, 17, 0)), false).as_deref(), Some("Written for abc1234 \u{b7} 17 of 17 excerpts still match"));
        assert_eq!(words(Some(&f(1, 0, 1)), false).as_deref(), Some("Written for abc1234 \u{b7} 0 of 1 excerpt still matches \u{b7} 1 new file"));
        assert_eq!(words(Some(&f(0, 0, 0)), false).as_deref(), Some("Written for abc1234"));
    }

    #[test]
    fn changed_instructions_add_their_words_and_stand_alone_for_a_walkthrough_that_is_not_stale() {
        assert_eq!(words(Some(&f(17, 14, 3)), true).as_deref(), Some("Written for abc1234 \u{b7} 14 of 17 excerpts still match \u{b7} 3 new files \u{b7} instructions changed since"));
        assert_eq!(words(None, true).as_deref(), Some("Instructions changed since this walkthrough was written"));
        assert_eq!(words(None, false), None);
    }
}
