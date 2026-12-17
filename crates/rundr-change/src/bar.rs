//! The one bar above the Changes view's content, and what gives way in it. Under the side panel's strip there is **one** 48 pt bar for all three modes: the mode switch at its
//! left, the mode's own controls after it, the notices' chips, a spinner while something is read and the `⋯` menu at the right end. It must work from 320 points of panel to a
//! maximised window, so each thing in it has a ladder of forms, the richest first, and the bar gives them up in a fixed order, per mode, until it fits ([`fit`]). Nothing is
//! drawn at a width it does not fit in, nothing is cut mid-glyph, and what has gone is an item of the `⋯` menu or has its key (every command and key is as it was).
//!
//! This module is pure: it knows no widths of its own but two breakpoints. The window measures what each piece takes in each of its forms ([`Part`]) and asks what to draw ([`Plan`]).
//!
//! **The mode switch does not depend on the mode**: its form is a function of the panel's width alone ([`switch_form`]: the three tabs in words with their counts from
//! [`COUNTS_FROM`] points, in words from [`WORDS_FROM`], three icons below), so switching modes never changes it or moves what is at its left. Everything else gives way around it.
//!
//! **The order the rest goes in** (first to give way first; a step is a piece going to a level, see [`Id`] for what each level is):
//!
//! | Mode | Order |
//! |---|---|
//! | Review | the words of expand/collapse all and of the unified/split pair (they become their icons); the viewed toggle's words; what fails in the request; the faint counts ("5 waiting", "2 notes"); the hidden-tests chip's words; the way back to a step; the index's position ("1/4  2 of 4 viewed" becomes "2 of 4 viewed"); the totals `+N −M`; expand/collapse all; the unified/split pair; the source's name (it is its icon); the viewed toggle; previous/next file; the word of the viewed count ("2 of 4 viewed" becomes "2 of 4") |
//! | Walkthrough | the request's number; "Open in Review" becomes its icon; the speaker; "Step 2 of 4" becomes "2/4"; previous/next step; "Open in Review" goes; Read | Play becomes one button |
//! | Overview | none: the bar says nothing of the request (the page's Request and Checks do) |
//!
//! What never gives way: the tree toggle (Review), the steps button (Walkthrough: it shortens), the source (Review: it shortens to its icon) and `⋯`.

/// A bar's inset at each end, and the gap between two things in it.
pub const PAD: f32 = 12.0;
pub const GAP: f32 = 8.0;

/// What a bar holds that can give way, and what each level of it is (0 is the richest; a piece with no level of that number is not asked to go there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    /// The mode switch: 0 the three tabs in words with their counts (`Review 4 · Walkthrough 2/4 · Overview`), 1 the tabs in words alone, 2 three icons with tooltips. Its level is
    /// [`switch_form`]'s, not a step of an order.
    Switch,
    /// Review: the faint counts that are buttons ("5 waiting", "2 notes"): 0 shown, 1 gone (items of the menu).
    Counts,
    /// Review: where the cursor is among the files that count and how many are viewed, "1/4  2 of 4 viewed": 0 so, 1 the viewed count alone, "2 of 4 viewed", 2 its figure alone, "2 of 4" (the word is its tooltip: the figure is the one thing the bar never gives up).
    Index,
    /// Review: the change's totals, `+N −M`: 0 shown, 1 gone.
    Totals,
    /// Review: the chip that says test files are hidden ("3 test files hidden"): 0 its words, 1 its mark alone (the words are its tooltip).
    Hidden,
    /// Review: the way back to the step that Review was opened from ("Back to step 2", `w`): 0 shown, 1 gone (the key).
    Back,
    /// Review: the source of the change ("Git changes ▾"): 0 its name, 1 its icon alone.
    Source,
    /// Review: previous and next file: 0 shown, 1 gone (keys `[` and `]`, and the menu).
    Nav,
    /// Review: expand all and collapse all: 0 each with its words ("Expand all", "Collapse all"), 1 the two icons, 2 gone (the menu).
    Fold,
    /// Review: unified and split: 0 each with its words ("Unified", "Split"), 1 the two icons, 2 gone (the menu's Diff options).
    Layout,
    /// Review: the viewed toggle of the file being read: 0 its words ("Mark as viewed") and its check, 1 the check alone (the words and the key are its tooltip), 2 gone (`M`, the menu).
    Viewed,
    /// Walkthrough: the steps button, "Step 2 of 4 ▾": 0 so, 1 "2/4 ▾".
    Steps,
    /// Walkthrough: previous and next step: 0 shown, 1 gone (their keys, the menu).
    Arrows,
    /// Walkthrough: speak this step: 0 shown, 1 gone (its key).
    Speak,
    /// Walkthrough (the player): "Open in Review": 0 its words, 1 its icon alone, 2 gone (its key `Enter`, the menu).
    Open,
    /// Walkthrough: the Read | Play pair: 0 the pair, 1 one button that switches to the other layout.
    Read,
    /// What of the request the bar says (Review: `1 failing`; Walkthrough: `!565 · 1 failing`; the Overview: nothing): 0 shown, 1 gone (they are on the Overview, and in the menu).
    Request,
}

const IDS: usize = 17;

impl Id {
    fn at(self) -> usize {
        self as usize
    }
}

/// One thing in the bar and how wide it is at each of its levels, with the gap before it (the width of a level the piece does not draw is 0).
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub id: Id,
    pub widths: Vec<f32>,
}

impl Part {
    pub fn new(id: Id, widths: &[f32]) -> Part {
        Part { id, widths: widths.to_vec() }
    }

    fn width(&self, level: u8) -> f32 {
        self.widths.get(usize::from(level)).or(self.widths.last()).copied().unwrap_or(0.0)
    }
}

/// What to draw: the level of every piece. A piece the bar does not have is at 0 and never asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    levels: [u8; IDS],
}

impl Default for Plan {
    /// Everything as rich as it goes: what is drawn before the card has been laid out and its width is known.
    fn default() -> Plan {
        Plan { levels: [0; IDS] }
    }
}

impl Plan {
    pub fn level(&self, id: Id) -> u8 {
        self.levels[id.at()]
    }

    /// The plan with `id` at `level`.
    pub fn with(mut self, id: Id, level: u8) -> Plan {
        self.levels[id.at()] = level;
        self
    }

    /// Whether a piece that is shown or gone (every one but the switch, the source, the steps and "Open in Review", which only shrink) is shown.
    pub fn shown(&self, id: Id) -> bool {
        self.level(id) == 0
    }
}

/// The steps in which a mode's bar gives things up, first to last.
pub fn order(mode: crate::Mode) -> &'static [(Id, u8)] {
    match mode {
        crate::Mode::Review => &[
            (Id::Fold, 1),
            (Id::Layout, 1),
            (Id::Viewed, 1),
            (Id::Request, 1),
            (Id::Counts, 1),
            (Id::Hidden, 1),
            (Id::Back, 1),
            (Id::Index, 1),
            (Id::Totals, 1),
            (Id::Fold, 2),
            (Id::Layout, 2),
            (Id::Source, 1),
            (Id::Viewed, 2),
            (Id::Nav, 1),
            (Id::Index, 2),
        ],
        crate::Mode::Walkthrough => &[(Id::Request, 1), (Id::Open, 1), (Id::Speak, 1), (Id::Steps, 1), (Id::Arrows, 1), (Id::Open, 2), (Id::Read, 1)],
        crate::Mode::Overview => &[(Id::Request, 1)],
    }
}

/// The panel width from which the switch has its tabs' counts, and from which it has words.
pub const COUNTS_FROM: f32 = 840.0;
pub const WORDS_FROM: f32 = 640.0;

/// The form of the mode switch (`Id::Switch`'s levels) in a panel `width` points wide (0: not laid out yet, the richest).
pub fn switch_form(width: f32) -> u8 {
    if width <= 0.0 || width >= COUNTS_FROM {
        0
    } else if width >= WORDS_FROM {
        1
    } else {
        2
    }
}

/// What a bar `avail` points wide draws, when `fixed` of it is taken by what does not give way (the insets, the menu, the spinner, the notices' least): every piece as rich as
/// it goes, then the steps of `order` one by one until what is left fits. `avail` of 0 (not laid out yet) gives the richest of all. At the least width the steps run out and the
/// bar is as lean as it gets; it never draws a piece in a form it did not measure.
pub fn fit(avail: f32, fixed: f32, parts: &[Part], order: &[(Id, u8)]) -> Plan {
    let mut plan = Plan::default();
    if avail <= 0.0 {
        return plan;
    }
    let need = |plan: &Plan| fixed + parts.iter().map(|p| p.width(plan.level(p.id))).sum::<f32>();
    for &(id, level) in order {
        if need(&plan) <= avail {
            break;
        }
        if parts.iter().any(|p| p.id == id) {
            plan.levels[id.at()] = level;
        }
    }
    plan
}

#[cfg(test)]
#[path = "bar_tests.rs"]
mod tests;
