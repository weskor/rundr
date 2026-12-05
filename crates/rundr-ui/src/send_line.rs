//! The quiet line under a note, in the notes list, under the question and in the Overview that says what became of a send to an agent ("Claude Code is working on this…", "Answered 3m ago · 2 files
//! changed since your note", "Needs you in the terminal", "Not started", "Terminal closed"). One lead (`agent_mark`: the working mark at 14, a 7 pt mark, or none), muted words that wrap, and the small text
//! actions the state offers ("Show changes", "Show"). The words and what each action does are the feature's (`rundr_change::sends`): this is how every surface draws them alike.

use crate::agent_mark::{AgentState, MarkSize, agent_mark};
use crate::tokens::{On, colors, radius, space, ty};
use rune::{El, row, text};
use rune_kit::Kit;

/// What leads the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Waiting its turn, or in flight: the idle ring.
    Waiting,
    /// The agent is working on it: the working mark.
    Busy,
    /// Answered: the done mark, a check.
    Done,
    /// The person is needed: the needs-you mark.
    Needs,
    /// Not started, closed, not known: no lead.
    Muted,
}

/// How the line is laid out and what it sits on: `compact` is one line that fades (a row of a list), `on` the surface its dim words are drawn for.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub compact: bool,
    pub on: On,
}

/// The line, keyed `key`, on `on` (the surface it sits on, which its dim words are drawn for: [`On::LAYER1`] in a dialog; [`line`] is the plain card): its lead, its `words` (with `why` as the tooltip),
/// and `acts` ([`act`]). `compact`: one line that fades, for a row of a list. Every tone's lead is the same 14 pt box, so the words do not move when the state changes.
pub fn line_on(k: &Kit, key: &str, tone: Tone, words: &str, why: Option<&str>, acts: Vec<El>, shape: Shape) -> El {
    let Shape { compact, on } = shape;
    let c = colors(k.dark);
    let lead = match tone {
        Tone::Busy => Some(agent_mark(k, &format!("{key}-lead"), AgentState::Working, MarkSize::Glyph)),
        Tone::Waiting => Some(agent_mark(k, &format!("{key}-lead"), AgentState::Idle, MarkSize::Glyph)),
        Tone::Done => Some(agent_mark(k, &format!("{key}-lead"), AgentState::Done, MarkSize::Glyph)),
        Tone::Needs => Some(agent_mark(k, &format!("{key}-lead"), AgentState::NeedsYou, MarkSize::Glyph)),
        Tone::Muted => None,
    };
    let ink = if tone == Tone::Needs { c.text } else { c.dim(on) };
    // A row of a list has no room to wrap: one line that fades at the cut.
    let words = text(words.to_owned()).key(format!("{key}-words")).font(ty::UI_SMALL).color(ink);
    let mut words = if compact { words.single_line().truncate_fade().shrink().min_w(0.0) } else { words.wrap().shrink().min_w(0.0) };
    if let Some(why) = why {
        words = words.help(why);
    }
    // The lead is as high as a line of the words and stays beside the first one when they wrap; the lead and the words are one item of the line, so the actions are what moves to the next line.
    let lead = lead.map(|l| row().w(MarkSize::Glyph.boxed()).h(ty::UI_SMALL.line_height).center().child(l));
    if compact {
        return row().key(key.to_owned()).w_full().min_w(0.0).gap(space::S3).center_y().children(lead).child(words).children(acts);
    }
    let said = row().key(format!("{key}-said")).gap(space::S3).items_start().shrink().min_w(0.0).children(lead).child(words);
    row().key(key.to_owned()).w_full().min_w(0.0).gap(space::S3).center_y().flex_wrap().child(said).children(acts)
}

/// [`line_on`] on the plain card (a note's card, a list of the Changes view).
pub fn line(k: &Kit, key: &str, tone: Tone, words: &str, why: Option<&str>, acts: Vec<El>, compact: bool) -> El {
    line_on(k, key, tone, words, why, acts, Shape { compact, on: On::Card })
}

/// One of the line's actions: a small text button (16 pt drawn, 24 pt to hit: `widgets::hit_box`) keyed `<key>-<what>`; the caller gives it its press.
pub fn act(k: &Kit, key: &str, label: &str) -> El {
    let c = colors(k.dark);
    let words = text(label.to_owned()).font(ty::UI_SMALL).color(c.text).single_line();
    crate::widgets::hit_box(row().px(space::S3).h(space::ICON).center().child(words), None, space::ICON, c.hover, c.pressed, radius::CONTROL).key(key.to_owned()).role("button").focusable(false).preserve_focus_on_press(true).label(label.to_owned())
}
