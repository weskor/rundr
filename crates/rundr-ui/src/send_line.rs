//! The quiet line under a note, in the notes list, under the question and in the Overview that says what became of a send to an agent ("Claude Code is working on this…", "Answered 3m ago · 2 files
//! changed since your note", "Needs you in the terminal", "Not started", "Terminal closed"). One lead (the one busy ring at 14, a 7 pt dot, or none), muted words that wrap, and the small text
//! actions the state offers ("Show changes", "Show"). The words and what each action does are the feature's (`rundr_change::sends`): this is how every surface draws them alike.

use crate::tokens::{border::Borders as _, radius, space, ty};
use rune::{El, el, row, text};
use rune_kit::Kit;

/// What leads the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Waiting its turn, or in flight: a hollow 7 pt dot.
    Waiting,
    /// The agent is working on it: the one busy ring.
    Busy,
    /// Answered: the accent dot, the done mark.
    Done,
    /// The person is needed: the warning dot.
    Needs,
    /// Not started, closed, not known: no lead.
    Muted,
}

const DOT: f32 = 7.0;

/// The line, keyed `key`: its lead, its `words` (with `why` as the tooltip), and `acts` ([`act`]). `compact`: one line that fades, for a row of a list.
pub fn line(k: &Kit, key: &str, tone: Tone, words: &str, why: Option<&str>, acts: Vec<El>, compact: bool) -> El {
    let c = &k.c;
    let lead = match tone {
        Tone::Busy => Some(crate::widgets::spinner(k, 14.0)),
        Tone::Waiting => Some(el().size(DOT, DOT).radius(radius::round(DOT)).ring(c.text_faint).a11y_hidden()),
        Tone::Done => Some(el().size(DOT, DOT).radius(radius::round(DOT)).fill(c.icon_accent).a11y_hidden()),
        Tone::Needs => Some(el().size(DOT, DOT).radius(radius::round(DOT)).fill(c.warning.fg).a11y_hidden()),
        Tone::Muted => None,
    };
    let ink = if tone == Tone::Needs { c.text_base } else { c.text_muted };
    // A row of a list has no room to wrap: one line that fades at the cut.
    let words = text(words.to_owned()).key(format!("{key}-words")).font(ty::UI_SMALL).color(ink);
    let mut words = if compact { words.single_line().truncate_fade().shrink().min_w(0.0) } else { words.wrap().shrink().min_w(0.0) };
    if let Some(why) = why {
        words = words.help(why);
    }
    // The lead is as high as a line of the words and stays beside the first one when they wrap; the lead and the words are one item of the line, so the actions are what moves to the next line.
    let lead = lead.map(|l| row().w(14.0).h(ty::UI_SMALL.line_height).center().child(l));
    if compact {
        return row().key(key.to_owned()).w_full().min_w(0.0).gap(space::S3).center_y().children(lead).child(words).children(acts);
    }
    let said = row().key(format!("{key}-said")).gap(space::S3).items_start().shrink().min_w(0.0).children(lead).child(words);
    row().key(key.to_owned()).w_full().min_w(0.0).gap(space::S3).center_y().flex_wrap().child(said).children(acts)
}

/// One of the line's actions: a small text button keyed `<key>-<what>`; the caller gives it its press.
pub fn act(k: &Kit, key: &str, label: &str) -> El {
    let c = &k.c;
    row().key(key.to_owned()).role("button").focusable(false).preserve_focus_on_press(true).label(label.to_owned()).px(space::S3).h(space::ICON).radius(radius::CONTROL).center().hover(c.hover).child(text(label.to_owned()).font(ty::UI_SMALL).color(c.text_base).single_line())
}
