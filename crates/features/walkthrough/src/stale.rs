//! A walkthrough that outlives its range, as the window shows it. The work is the library's (`rundr_explain::lineage`: a walkthrough is carried into
//! a range that has none, with each excerpt looked for in the new diff and marked stale where its lines are not there); this is what that looks like:
//!
//! - **The notice** ([`notice`]): one of the sub-bar's chips in Review and Walkthrough mode (see [`super::notices`]), in the caveat style (the warning
//!   mark): "Walkthrough out of date", and in its popover "Written for abc1234 · 14 of 17 excerpts still match · 3 new files" with the one button
//!   "Regenerate walkthrough", which is the ordinary generate path (`change.generate`: with a file there the replace dialog asks first, and only its
//!   Danger button sets `force`). No key starts it.
//! - **A stale excerpt** (drawn by `excerpt`): folded, with one row, "This excerpt no longer matches the change", and a disclosure
//!   that shows the old text dimmed. It is not a place in the diff: not jumpable, no seen marks, no letters on its notes, nothing counted.
//! - The rules for steps (skipped by next and previous, struck through in the rail, left out of "x of y read") are `steps::Check::Outdated` and
//!   `walk::Walk::next_live`.

use crate::prelude::*;
use rundr_change::Mode;
use rundr_explain::model::{Walkthrough, WalkthroughKind};

/// The popover's button, by the key a script finds it by.
pub const REWRITE: &str = "change-rewrite";

/// What the notice counts.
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

/// The notice's first paragraph: `Written for abc1234 · 14 of 17 excerpts still match · 3 new files`, then ` · instructions changed since` where the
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

/// The notice's second paragraph: what the words mean.
fn explanation(f: Option<&Figures>) -> &'static str {
    match f {
        Some(_) => "This walkthrough was written for an earlier version of the change. Excerpts that no longer match are collapsed and count for nothing; files that came after it are in the rest.",
        None => "This walkthrough was written with other instructions than the ones that apply now.",
    }
}

/// What the sub-bar's notice says of the walkthrough in front: the chip's words and the paragraphs of its popover. For a walkthrough that is
/// stale, or written with instructions that are not the ones that apply now (`instructions_changed`). `None` for one that is neither, in the Overview
/// and where the walkthrough is not the range's. The button that goes with it is the header's "Regenerate walkthrough" (`change.generate`), which
/// asks first; nothing here starts a run.
pub fn notice<V: WalkViews>(v: &Change<V>, instructions_changed: bool) -> Option<(&'static str, Vec<String>)> {
    if !v.ready_to_read() || v.mode == Mode::Overview {
        return None;
    }
    let w = v.lesson.walkthrough.as_ref().filter(|w| w.kind == WalkthroughKind::Walkthrough && !w.steps.is_empty())?;
    let f = figures(w);
    let said = words(f.as_ref(), instructions_changed)?;
    let chip = if f.is_some() { "Walkthrough out of date" } else { "Instructions changed" };
    Some((chip, vec![said, explanation(f.as_ref()).to_owned()]))
}

pub trait StaleActs: WalkHost {
    /// A press on a stale excerpt's disclosure: the old text of excerpt `i` of the step the walkthrough is on is shown, or folded again.
    fn change_stale_toggle(&mut self, i: usize) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.view_mut(&id) else { return };
        let key = (v.lesson.walk.step, i);
        if !v.lesson.stale_open.remove(&key) {
            v.lesson.stale_open.insert(key);
        }
    }
}
impl<H: WalkHost> StaleActs for H {}

#[cfg(test)]
mod tests {
    

}
