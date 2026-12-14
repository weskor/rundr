//! Drawing the diagrams of a text (see [`crate::mermaid`] for which fences are, and the caps), and moving around them.
//!
//! A diagram is a card (the kit's diagram surface and hairline, `k.radius.md`) in the prose column: a viewport over the drawing, and over its top right corner four
//! 24 pt tools (zoom out, zoom in, fit, copy source) that show while the pointer or the keyboard is in the card (the diagram's first line, the kind it is, is the copy
//! tool's tooltip: no title is drawn). The viewport is as wide as the column, or as the
//! drawing if that is less, and as tall as the drawing up to [`HEIGHT_MAX`]; a drawing that is larger at the zoom it is at scrolls in it, both ways, as the
//! Read map does (the wheel and a trackpad; the background drags it; the edges fade where there is more behind them). Ctrl and the wheel, or a pinch,
//! zoom about the pointer; the buttons zoom about the middle. Fit is the size the drawing was laid out at for the column, scrolled back to its start. There
//! are no keys: the grammar's are the diff's and the page's (`grammar`), and a pointer is what a diagram is looked at with.
//!
//! What a diagram is not drawn as (the caps, an unknown type, a source that does not read) is the ordinary code block with a caveat line over it that says why
//! ("Too large to draw (over 20 KB)"), folded to [`FOLD_LINES`] lines with "Show all N lines" under it (over it, not under: a source over the cap is hundreds of lines).
//! The diagrams over the count a text may have are one line, "3 more diagrams are not drawn (the limit is 6)", and their sources folded under it.
//!
//! The zoom of each diagram is [`Panes`], kept by the view (a page is built again on every change; the zoom and the scroll must stay). Elements are keyed
//! `diagram-{scope}-{n}` (`read-3-0`: the first diagram of step 4's page; `overview-0`) with `-pan`, `-drawing`, `-caption`, `-zoom-out`, `-zoom-in`,
//! `-fit`, `-copy` (in `-tools`) for the parts of a card and `-source`, `-note`, `-more` for the parts of one that is not drawn.

use crate::buttons::leaves_keys;
use crate::layout::space;
use crate::tokens::{self, radius, ty};
use crate::caveat;
use crate::mermaid::{self, Built, Fence, Run, Why};
use rundr_kernel::host::ShellHost;
use rune::{Cursor, Drag, El, MagnifyEvent, Phase, ScrollPos, Tx, col, el, icon, row, text};
use crate::tokens::border::Borders as _;
use rune_kit::{Kit, Markdown, MarkdownStyle};
use rune_theme_opencode::icons as ic;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

/// The room around a drawing inside its viewport.
const PAD: f32 = space::MD;
/// The tallest a viewport is; a drawing that is taller at its zoom scrolls (the Read map's limit).
pub const HEIGHT_MAX: f32 = 480.0;
/// What a press on a zoom button multiplies the zoom by.
pub const STEP: f32 = 1.25;
/// The least and the most a drawing is drawn at, as a multiple of the size it was laid out at.
pub const ZOOM_MIN: f32 = 0.5;
pub const ZOOM_MAX: f32 = 4.0;
/// How many lines of the source of a diagram that is not drawn are shown before "Show all".
pub const FOLD_LINES: usize = 8;

/// What a press on a button of a diagram does.
type Press<H> = Box<dyn Fn(&mut H, &mut Tx)>;

/// Where a viewport was last scrolled to, as the frame reported it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub offset: [f32; 2],
    pub viewport: [f32; 2],
}

/// The zoom of each diagram of the view, and what it needs to be moved: where its viewport is scrolled to and where a drag started.
#[derive(Default)]
pub struct Panes {
    zoom: HashMap<String, f32>,
    seen: RefCell<HashMap<String, Rc<Cell<Seen>>>>,
    grab: Option<(String, [f32; 2])>,
    /// The diagrams that are not drawn whose whole source is shown.
    unfolded: HashSet<String>,
}

impl Panes {
    /// How much larger than the layout the diagram `id` is drawn.
    pub fn zoom(&self, id: &str) -> f32 {
        self.zoom.get(id).copied().unwrap_or(1.0)
    }

    /// Whether the source of the diagram `id`, which is not drawn, is shown whole.
    pub fn unfolded(&self, id: &str) -> bool {
        self.unfolded.contains(id)
    }

    /// The source of the diagram `id`, which is not drawn, is shown whole from now on.
    pub fn unfold(&mut self, id: &str) {
        self.unfolded.insert(id.to_owned());
    }

    /// The cell the frame writes the viewport's scroll to.
    fn cell(&self, id: &str) -> Rc<Cell<Seen>> {
        self.seen.borrow_mut().entry(id.to_owned()).or_default().clone()
    }

    fn seen(&self, id: &str) -> Seen {
        self.seen.borrow().get(id).map(|c| c.get()).unwrap_or_default()
    }
}

/// What a zoom does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zoom {
    /// By this much (the buttons' [`STEP`] or its inverse, a pinch's `1 + delta`).
    By(f32),
    /// The size of the layout, scrolled back to the start.
    Fit,
}

/// The zoom after `how` from `from`, held to its limits.
pub fn zoomed(from: f32, how: Zoom) -> f32 {
    match how {
        Zoom::By(k) => (from * k).clamp(ZOOM_MIN, ZOOM_MAX),
        Zoom::Fit => 1.0,
    }
}

/// Where the viewport scrolls to so that the point of the drawing that is at `about` (in the viewport) stays there when the zoom goes from `from` to `to`.
pub fn scroll_for(offset: [f32; 2], about: [f32; 2], from: f32, to: f32) -> [f32; 2] {
    [0, 1].map(|a| ((offset[a] + about[a] - PAD) / from * to + PAD - about[a]).max(0.0))
}

/// The key of a diagram's viewport (and of its scroll).
pub fn pan_key(id: &str) -> String {
    format!("diagram-{id}-pan")
}

/// Whose diagrams: a Change view's (kept in the view), a tab of the Files pane's (kept in the tab, by its number), or the Agent panel's (kept in the form of the showing in view in the space).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Home {
    Change,
    Files(u64),
    Agent,
}

/// What draws a generated `ui` block (the Changes view's prose may hold them; a Files tab's is a document and keeps them as code): the plan of one, and the words of the line over
/// the code block of one that is refused.
pub struct UiBlocks {
    pub plan: fn(source: &str, index: usize, k: &Kit, width: f32) -> Result<El, String>,
    pub could_not: &'static str,
}

/// What the diagrams of a text move through: the window, which keeps their zoom ([`Panes`]) where the text lives (a Change view, or a tab of the Files pane) and can toast.
pub trait DiagramHost: ShellHost {
    /// The zoom state of a home's diagrams.
    fn diagram_panes(&mut self, space: &str, home: Home) -> Option<&mut Panes>;
}

/// Where a text is drawn: what its diagrams need to know.
pub struct Site<'a> {
    /// The zoom of each diagram of the text's home.
    pub panes: &'a Panes,
    pub home: Home,
    /// What draws the text's generated `ui` blocks; none: they stay code.
    pub ui: Option<&'a UiBlocks>,
    pub k: &'a Kit,
    /// The look of the code block of a diagram that is not drawn, and the colours of the ones that are.
    pub style: MarkdownStyle,
    pub space: &'a str,
    /// What the diagrams of this text are called: `read-3`, `overview`.
    pub scope: String,
    /// The width of the prose column.
    pub width: f32,
}

impl Site<'_> {
    /// The text as prose and diagrams, in order: `prose(range, n)` draws the `n`th run of prose, which is `range` of the text. `None` when the text has no
    /// diagram to cut out: it is then drawn as it always was.
    pub fn flow<H: DiagramHost + 'static>(&self, text: &str, prose: impl Fn(Range<usize>, usize) -> El) -> Option<Vec<El>> {
        // A Change view's prose may hold generated `ui` blocks too (`richview`); a Files tab's is a document and keeps them as code.
        let runs = mermaid::split_with(text, self.ui.is_some())?;
        let mut out = Vec::with_capacity(runs.len());
        let mut n = 0;
        // The diagrams past the count a text may have: told once, where the first of them stands, so the cap is visible where it bites.
        let over = runs.iter().filter(|r| matches!(r, Run::Fence(f) if !f.ui && f.index >= mermaid::MAX_DIAGRAMS)).count();
        for run in runs {
            match run {
                Run::Prose(range) => {
                    out.push(prose(range, n));
                    n += 1;
                }
                Run::Fence(fence) if fence.ui => out.push(self.block::<H>(&fence)),
                Run::Fence(fence) => {
                    if over > 0 && fence.index == mermaid::MAX_DIAGRAMS {
                        out.push(self.more(over));
                    }
                    out.push(self.diagram::<H>(&fence));
                }
            }
        }
        Some(out)
    }

    /// The caveat line a text's diagrams over the cap are told by: "2 more diagrams are not drawn (the limit is 6)".
    fn more(&self, over: usize) -> El {
        let said = format!("{over} more {} not drawn (the limit is {})", if over == 1 { "diagram is" } else { "diagrams are" }, mermaid::MAX_DIAGRAMS);
        self.caveat_line(format!("diagram-{}-more", self.scope), &said, None)
    }

    /// A line of the muted small words with the caveat mark before it; `why` is its tooltip.
    fn caveat_line(&self, key: String, said: &str, why: Option<String>) -> El {
        let c = tokens::colors(self.k.dark);
        let words = text(said.to_owned()).font(ty::NOTE).color(c.muted).wrap().min_w(0.0).shrink().key(format!("{key}-words"));
        let line = row().key(key).w_full().max_w(self.width).gap(space::XS).center_y().child(caveat::mark(self.k, "mark", said)).child(words);
        match why {
            Some(why) => line.help(why),
            None => line,
        }
    }

    /// A generated `ui` block: drawn as its parts, or, where the checker or a cap refuses it, the code block with one caveat line over it.
    fn block<H: DiagramHost + 'static>(&self, f: &Fence) -> El {
        let id = format!("{}-ui-{}", self.scope, f.index);
        let Some(ui) = self.ui else { return self.not_drawn::<H>(&id, f, &Why::Unsupported) };
        match (ui.plan)(&f.source, f.index, self.k, self.width) {
            Ok(drawn) => col().key(format!("ui-block-{id}")).w_full().max_w(self.width).role("group").label("Generated block").child(drawn),
            Err(why) => {
                let code = Markdown::new(mermaid::fenced(&f.source)).style(self.style.clone()).scroll_wide(true).selectable(true).build(self.k).key(format!("ui-block-{id}-source"));
                let note = self.caveat_line(format!("ui-block-{id}-note"), ui.could_not, Some(why));
                col().key(format!("ui-block-{id}")).w_full().max_w(self.width).gap(space::XS).child(note).child(code)
            }
        }
    }

    fn diagram<H: DiagramHost + 'static>(&self, f: &Fence) -> El {
        let id = format!("{}-{}", self.scope, f.index);
        // A note of a sequence diagram is on the layer above the node's and outlined, not yellow: warning colours are for caveat marks and "Updated" only.
        let c = &self.k.c;
        let style = self.style.clone().diagram_note(c.layer_02, c.border_base);
        match mermaid::plan(&f.source, f.index, self.k, &style, (self.width - 2.0 * PAD).max(120.0)) {
            Ok(built) => self.card::<H>(&id, f, &built),
            Err(why) => self.not_drawn::<H>(&id, f, &why),
        }
    }

    /// The code block of a diagram that is not drawn, with the line that says why above it (a source over the cap is long: the line is not under it) and the source
    /// folded to [`FOLD_LINES`] lines with "Show all N lines" under it.
    fn not_drawn<H: DiagramHost + 'static>(&self, id: &str, f: &Fence, why: &Why) -> El {
        let c = tokens::colors(self.k.dark);
        let total = f.source.lines().count();
        let whole = total <= FOLD_LINES || self.panes.unfolded(id);
        let shown = if whole { f.source.clone() } else { f.source.lines().take(FOLD_LINES).collect::<Vec<_>>().join("\n") };
        let code = Markdown::new(mermaid::fenced(&shown)).style(self.style.clone()).scroll_wide(true).selectable(true).build(self.k).key(format!("diagram-{id}-source"));
        let mut card = col().key(format!("diagram-{id}")).w_full().max_w(self.width).gap(space::XS);
        // The cap on the count is told once for all of them (`more`), not again over each source.
        if *why != Why::TooMany {
            card = card.child(self.caveat_line(format!("diagram-{id}-note"), &why.line(), Some(why.words())));
        }
        card = card.child(code);
        if !whole {
            let (at, key) = (self.space.to_owned(), id.to_owned());
            let home = self.home;
            let all = row()
                .key(format!("diagram-{id}-unfold"))
                .h(tokens::space::H_SLOT + 4.0)
                .px(space::SM)
                .self_start()
                .center_y()
                .radius(radius::SMALL)
                .hover(c.hover)
                .press(c.pressed)
                .role("button")
                .label(format!("Show all {total} lines"))
                .child(text(format!("Show all {total} lines")).font(ty::UI_SMALL).color(c.text).single_line())
                .on_press(move |s: &mut H, _tx: &mut Tx| unfold_diagram(s, &at, home, &key));
            card = card.child(leaves_keys(all));
        }
        card
    }

    fn card<H: DiagramHost + 'static>(&self, id: &str, f: &Fence, built: &Built) -> El {
        let (k, panes, home) = (self.k, self.panes, self.home);
        let zoom = panes.zoom(id);
        let key = pan_key(id);
        let (sheet_w, sheet_h) = (built.size[0] * zoom + 2.0 * PAD, built.size[1] * zoom + 2.0 * PAD);
        let caption = mermaid::caption(&f.source);

        let drawing = built
            .el
            .clone()
            .key(format!("diagram-{id}-drawing"))
            .role("img")
            .label(format!("Diagram: {caption}"))
            .absolute(PAD, PAD)
            .size(built.size[0], built.size[1])
            .scale(zoom)
            .origin(0.0, 0.0);
        let (drag_space, drag_id) = (self.space.to_owned(), id.to_owned());
        let sheet = el().key(format!("diagram-{id}-sheet")).size(sheet_w, sheet_h).cursor(Cursor::Grab).child(drawing).on_drag(move |s: &mut H, d: &mut Drag, tx: &mut Tx| drag_diagram(s, &drag_space, home, &drag_id, d, tx));

        let seen = panes.cell(id);
        let (pinch_space, pinch_id) = (self.space.to_owned(), id.to_owned());
        let viewport = col()
            .key(key)
            .w_full()
            .h(sheet_h.min(HEIGHT_MAX))
            .scroll_xy()
            // The fade is the 32 pt of a cut that says there is more on that side (16 reads as a hard cut at a card's edge).
            .scroll_edge_fade(tokens::space::S8)
            .on_scroll_offset(move |p: ScrollPos| seen.set(Seen { offset: p.offset, viewport: p.viewport }))
            .on_magnify(move |s: &mut H, e: MagnifyEvent, tx: &mut Tx| {
                zoom_diagram(s, &pinch_space, home, &pinch_id, Zoom::By(1.0 + e.delta), Some([e.x, e.y]), tx);
                true
            })
            .child(sheet);

        // The tools: 24 pt, over the card's top right corner, shown while the pointer or the keyboard is in the card.
        let cc = tokens::colors(k.dark);
        let button = |glyph: &'static rune::Icon, label: &'static str, tip: String, name: &str, disabled: bool, press: Press<H>| {
            let b = el()
                .key(format!("diagram-{id}-{name}"))
                .size(tokens::space::HIT, tokens::space::HIT)
                .radius(radius::SMALL)
                .center()
                .fill(built.surface)
                .hover(cc.hover)
                .press(cc.pressed)
                .role("button")
                .label(label)
                .help(tip)
                .child(icon(glyph, tokens::space::ICON).color(cc.icon_muted).a11y_hidden());
            let b = if disabled { b.opacity(0.4).inert() } else { b.on_press(move |s: &mut H, tx: &mut Tx| press(s, tx)) };
            crate::buttons::member(b, crate::theme::pal(k.dark))
        };
        let act = |how: Zoom| {
            let (space, id) = (self.space.to_owned(), id.to_owned());
            Box::new(move |s: &mut H, tx: &mut Tx| zoom_diagram(s, &space, home, &id, how, None, tx)) as Press<H>
        };
        let source = f.source.clone();
        let kind = caption.clone();
        let tip_kind = caption.clone();
        // The tools are one roving group (← and →): a Tab stop of the card, shown while the keyboard is on them.
        let tools = tokens::motion::reveal(crate::roving::toolbar(
            row()
                .key(format!("diagram-{id}-tools"))
                .gap(2.0)
                .center_y()
                .pin(None, Some(6.0), Some(6.0), None)
                .child(button(&ic::OUTLINE_MAGNIFIER_MINUS, "Zoom out", "Zoom out".to_owned(), "zoom-out", zoom <= ZOOM_MIN, act(Zoom::By(1.0 / STEP))))
                .child(button(&ic::OUTLINE_MAGNIFIER_PLUS, "Zoom in", "Zoom in".to_owned(), "zoom-in", zoom >= ZOOM_MAX, act(Zoom::By(STEP))))
                .child(button(&crate::icons::RECENTRE, "Fit to the column", "Fit to the column".to_owned(), "fit", false, act(Zoom::Fit)))
                .child(button(
                    &ic::OUTLINE_COPY,
                    "Copy source",
                    format!("Copy source ({tip_kind})"),
                    "copy",
                    false,
                    Box::new(move |s: &mut H, tx: &mut Tx| {
                        tx.copy(source.clone());
                        s.toast("Diagram source copied", &kind, false);
                    }),
                )),
            "Diagram tools",
        ));

        col()
            .key(format!("diagram-{id}"))
            .w_full()
            .max_w(self.width)
            .fill(built.surface).line(built.border)
            .radius(k.radius.md)
            .clip_rounded(k.radius.md)
            .hover_group_focus()
            .child(viewport)
            .child(tools)
    }
}

/// The source of the diagram `id`, which is not drawn, is shown whole.
pub fn unfold_diagram(host: &mut impl DiagramHost, space: &str, home: Home, id: &str) {
    if let Some(panes) = host.diagram_panes(space, home) {
        panes.unfold(id);
    }
}

/// The diagram `id` of the text of `space` is zoomed by `how`, about `about` in its viewport (its middle if none): what is under that point stays under it.
pub fn zoom_diagram(host: &mut impl DiagramHost, space: &str, home: Home, id: &str, how: Zoom, about: Option<[f32; 2]>, tx: &mut Tx) {
    let Some(panes) = host.diagram_panes(space, home) else { return };
    let from = panes.zoom(id);
    let to = zoomed(from, how);
    let seen = panes.seen(id);
    let at = about.unwrap_or([seen.viewport[0] / 2.0, seen.viewport[1] / 2.0]);
    let go = if how == Zoom::Fit { [0.0, 0.0] } else { scroll_for(seen.offset, at, from, to) };
    if (to - from).abs() > f32::EPSILON || how == Zoom::Fit {
        panes.zoom.insert(id.to_owned(), to);
        tx.scroll_to_instant(pan_key(id), go[0], go[1]);
    }
}

/// The background of the diagram `id` is dragged: it goes with the pointer, held to its ends by the viewport.
pub fn drag_diagram(host: &mut impl DiagramHost, space: &str, home: Home, id: &str, d: &mut Drag, tx: &mut Tx) {
    let Some(panes) = host.diagram_panes(space, home) else { return };
    match d.phase {
        Phase::Down => panes.grab = Some((id.to_owned(), panes.seen(id).offset)),
        Phase::Move => {
            if let Some((_, from)) = panes.grab.as_ref().filter(|(g, _)| g == id) {
                tx.scroll_to_instant(pan_key(id), (from[0] - d.dx).max(0.0), (from[1] - d.dy).max(0.0));
            }
        }
        Phase::Up => {
            if let Some((_, from)) = panes.grab.take().filter(|(g, _)| g == id && d.cancelled()) {
                tx.scroll_to_instant(pan_key(id), from[0], from[1]);
            }
        }
    }
}
