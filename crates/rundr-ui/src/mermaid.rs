//! Mermaid diagrams in prose: which fences of a text are diagrams, and what each one comes to. This file is the pure part (no window); how a diagram is
//! drawn and moved around is [`crate::mermaid_view`].
//!
//! A fenced ```` ```mermaid ```` block at the top level of a text (a step's narration, the Overview's description) is drawn by `rune-mermaid`, through the
//! kit, and nothing else reads it: the source is never HTML, never a link and never fetched. The text is the generator's or the forge's, so what is
//! drawn is capped:
//!
//! - a source of more than [`MAX_SOURCE`] bytes is not drawn;
//! - the first [`MAX_DIAGRAMS`] diagrams of a text are drawn, the ones after them are not;
//! - a source `rune-mermaid` does not read (an unknown type, a header with nothing under it) or whose drawing fails is not drawn either.
//!
//! A fence that is not drawn is the ordinary code block with a muted line over it that says so, and the reason (see [`Why`]) in the line's tooltip. A
//! fence inside a list item or a quote is not cut out of its text: it is the kit's, which draws it in place; but one over the caps is made a plain code
//! block ([`guard`]), so no source of a nested fence is larger than the caps allow either. A thread of the discussion is drawn by the kit as it is, with [`cap`].
//!
//! The layout `rune-mermaid` makes is kept by the source, the width and the colours (a page builds its view on every change of state), so a diagram is
//! laid out once.

use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
use rune::{Color, El};
use rune_kit::{Kit, MarkdownStyle};
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

/// The most a source may be, in bytes. `rune-mermaid` lays out what it is given on the UI thread, and its layout grows faster than its input: the cap is what
/// keeps a pathological description from holding the window (see the test `a_source_at_the_cap_is_laid_out_in_a_blink`).
pub const MAX_SOURCE: usize = 20 * 1024;
/// The most diagrams of one text that are drawn.
pub const MAX_DIAGRAMS: usize = 6;
/// How many diagram layouts are kept (a page has at most [`MAX_DIAGRAMS`]; the rest is the step before and the step after).
const KEPT: usize = 24;

/// A diagram fence of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fence {
    /// The whole block in the text, fences included.
    pub range: Range<usize>,
    /// What is between the fences.
    pub source: String,
    /// Its place among the text's fences of its kind, from 0, nested ones counted.
    pub index: usize,
    /// It is a generated ```` ```ui ```` block (see `richview`), not a diagram.
    pub ui: bool,
}

/// A piece of a text: prose, or a diagram fence cut out of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Run {
    /// The text between fences (blank lines at its ends dropped).
    Prose(Range<usize>),
    Fence(Fence),
}

/// Why a diagram is not drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    Empty,
    TooLarge(usize),
    TooMany,
    Unsupported,
    Failed,
}

impl Why {
    /// The line's tooltip.
    pub fn words(&self) -> String {
        match self {
            Why::Empty => "There is nothing in this diagram".to_owned(),
            Why::TooLarge(n) => format!("This diagram's source is {} KB; more than {} KB is not drawn", n.div_ceil(1024), MAX_SOURCE / 1024),
            Why::TooMany => format!("Only the first {MAX_DIAGRAMS} diagrams of a text are drawn"),
            Why::Unsupported => "This is not a kind of diagram that can be drawn, or its source does not read".to_owned(),
            Why::Failed => "Drawing this diagram failed".to_owned(),
        }
    }
}

impl Why {
    /// The line over the code that is shown instead, in a person's words: what is wrong with it, not that a drawing failed.
    pub fn line(&self) -> String {
        match self {
            Why::Empty => "Nothing to draw: the diagram has no source".to_owned(),
            Why::TooLarge(_) => format!("Too large to draw (over {} KB)", MAX_SOURCE / 1024),
            Why::TooMany => format!("Not drawn: a text has at most {MAX_DIAGRAMS} diagrams drawn"),
            Why::Unsupported => "Shown as text: rundr cannot draw this kind of diagram".to_owned(),
            Why::Failed => "Shown as text: drawing it failed".to_owned(),
        }
    }
}

/// A diagram, laid out.
#[derive(Clone)]
pub struct Built {
    pub el: El,
    /// What `el` takes, in points.
    pub size: [f32; 2],
    pub surface: Color,
    pub border: Color,
}

/// The diagram fences of `text`, in order (with `ui`, the generated ```` ```ui ```` blocks too, see `richview`). Whether a fence is a diagram follows the kit's
/// reading of its first word (case does not matter, nor does what follows: ```` ```mermaid {theme=dark} ````). `nested` fences are inside a list item or a quote.
/// A fence's `index` counts the fences of its own kind.
fn scan(text: &str, ui: bool) -> Vec<(Fence, bool)> {
    let diagrams = text.as_bytes().windows(7).any(|w| w.eq_ignore_ascii_case(b"mermaid"));
    let blocks = ui && (text.contains("```") || text.contains("~~~")) && text.to_ascii_lowercase().contains("ui");
    if !diagrams && !blocks {
        return Vec::new();
    }
    let mut found: Vec<(Fence, bool)> = Vec::new();
    let mut depth = 0usize;
    let mut open: Option<(Range<usize>, bool, bool, String)> = None;
    for (event, range) in Parser::new(text).into_offset_iter() {
        match event {
            Event::Start(Tag::BlockQuote(_) | Tag::List(_) | Tag::Item | Tag::FootnoteDefinition(_)) => depth += 1,
            Event::End(TagEnd::BlockQuote(_) | TagEnd::List(_) | TagEnd::Item | TagEnd::FootnoteDefinition) => depth = depth.saturating_sub(1),
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                let word = info.split(|c: char| c.is_whitespace() || c == ',').next().unwrap_or("");
                let is_ui = ui && word.eq_ignore_ascii_case("ui");
                open = (word.eq_ignore_ascii_case("mermaid") || is_ui).then(|| (range, depth > 0, is_ui, String::new()));
            }
            Event::Text(t) => {
                if let Some((_, _, _, source)) = open.as_mut() {
                    source.push_str(&t);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some((range, nested, is_ui, source)) = open.take() {
                    let index = found.iter().filter(|(f, _)| f.ui == is_ui).count();
                    found.push((Fence { range, source, index, ui: is_ui }, nested));
                }
            }
            _ => {}
        }
    }
    found
}

/// `text` as prose and its top-level diagram fences; `None` when it has no such fence (so it is drawn as it always was).
#[cfg(test)]
pub fn split(text: &str) -> Option<Vec<Run>> {
    split_with(text, false)
}

/// [`split`], with the generated ```` ```ui ```` blocks cut out too where `ui` (a Change view's prose: see `richview`).
pub fn split_with(text: &str, ui: bool) -> Option<Vec<Run>> {
    let fences: Vec<Fence> = scan(text, ui).into_iter().filter(|(_, nested)| !nested).map(|(f, _)| f).collect();
    if fences.is_empty() {
        return None;
    }
    let mut runs = Vec::with_capacity(2 * fences.len() + 1);
    let mut at = 0;
    for fence in fences {
        prose(text, at..fence.range.start, &mut runs);
        at = fence.range.end;
        runs.push(Run::Fence(fence));
    }
    prose(text, at..text.len(), &mut runs);
    Some(runs)
}

/// The prose of `range`, without the blank lines at its ends, if any is left.
fn prose(text: &str, range: Range<usize>, runs: &mut Vec<Run>) {
    let slice = &text[range.clone()];
    let lead = slice.len() - slice.trim_start_matches(['\n', '\r']).len();
    let body = slice[lead..].trim_end();
    if !body.trim().is_empty() {
        runs.push(Run::Prose(range.start + lead..range.start + lead + body.len()));
    }
}

/// `text` with every nested diagram fence that the caps do not allow made a plain code block (its `mermaid` is `text`), or `None` where there is none
/// (the text is then used as it is). Top-level fences are [`split`]'s.
pub fn guard(text: &str) -> Option<String> {
    neutralise(text, true)
}

/// [`guard`] for every fence of `text`, top level or not: for a text the kit draws as a whole, a thread of the discussion, where a diagram is the kit's own
/// card and the caps are all this file has to say.
pub fn cap(text: &str) -> Option<String> {
    neutralise(text, false)
}

fn neutralise(text: &str, nested_only: bool) -> Option<String> {
    let mut edits: Vec<Range<usize>> = Vec::new();
    for (fence, nested) in scan(text, false) {
        if (nested || !nested_only) && (fence.index >= MAX_DIAGRAMS || fence.source.len() > MAX_SOURCE) {
            let line_end = text[fence.range.start..].find('\n').map_or(text.len(), |i| fence.range.start + i);
            let line = &text[fence.range.start..line_end];
            if let Some(at) = line.to_ascii_lowercase().find("mermaid") {
                edits.push(fence.range.start + at..fence.range.start + at + "mermaid".len());
            }
        }
    }
    if edits.is_empty() {
        return None;
    }
    let (mut out, mut at) = (String::with_capacity(text.len()), 0);
    for e in edits {
        out.push_str(&text[at..e.start]);
        out.push_str("text");
        at = e.end;
    }
    out.push_str(&text[at..]);
    Some(out)
}

/// What a diagram fence of source `source`, the `index`th of its text, comes to in a column `width` wide: the drawing, or why not.
pub fn plan(source: &str, index: usize, k: &Kit, style: &MarkdownStyle, width: f32) -> Result<Rc<Built>, Why> {
    if index >= MAX_DIAGRAMS {
        return Err(Why::TooMany);
    }
    if source.len() > MAX_SOURCE {
        return Err(Why::TooLarge(source.len()));
    }
    if source.trim().is_empty() {
        return Err(Why::Empty);
    }
    let key = {
        let mut h = DefaultHasher::new();
        (source, width.to_bits(), k.dark, k.c.text_base, k.c.text_muted, k.c.bg_base, k.c.border_muted, k.c.layer_01, k.c.layer_02, k.c.border_base).hash(&mut h);
        h.finish()
    };
    if let Some(hit) = CACHE.with(|c| c.borrow().iter().find(|(h, _)| *h == key).map(|(_, r)| r.clone())) {
        return hit;
    }
    let made = catch_unwind(AssertUnwindSafe(|| rune_kit::mermaid::drawing(source, style, width)));
    let result = match made {
        Ok(Some(d)) => Ok(Rc::new(Built { el: d.el, size: d.size, surface: d.surface, border: d.surface_border })),
        Ok(None) => Err(Why::Unsupported),
        Err(_) => Err(Why::Failed),
    };
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= KEPT {
            let _evicted = c.remove(0);
        }
        c.push((key, result.clone()));
    });
    result
}

/// A layout kept, by the hash of what it was made from.
type Kept = Vec<(u64, Result<Rc<Built>, Why>)>;

thread_local! {
    static CACHE: RefCell<Kept> = const { RefCell::new(Vec::new()) };
}

/// What a diagram is called to a screen reader and in its head: its first line that is not a comment, trimmed (`flowchart LR`, `sequenceDiagram`).
pub fn caption(source: &str) -> String {
    let line = source.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("%%") && *l != "---").unwrap_or("diagram");
    let mut caption: String = line.chars().take(40).collect();
    if line.chars().count() > 40 {
        caption.push('\u{2026}');
    }
    caption
}

/// `source` as a fenced block of its own, longer than any run of backticks inside it, with no language: the ordinary code block.
pub fn fenced(source: &str) -> String {
    let longest = source.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}\n{}\n{fence}\n", source.trim_end_matches('\n'))
}
