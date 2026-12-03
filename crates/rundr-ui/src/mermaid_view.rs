//! Drawing the diagrams of a text (see [`crate::mermaid`] for which fences are, and the caps), and moving around them.
//!
//! A diagram is a card (the kit's diagram surface and hairline, `k.radius.md`) in the prose column: a head with the diagram's first line, muted, and four
//! quiet icon buttons (zoom out, zoom in, fit, copy source), and under it a viewport over the drawing. The viewport is as wide as the column, or as the
//! drawing if that is less, and as tall as the drawing up to [`HEIGHT_MAX`]; a drawing that is larger at the zoom it is at scrolls in it, both ways, as the
//! Read map does (the wheel and a trackpad; the background drags it; the edges fade where there is more behind them). Ctrl and the wheel, or a pinch,
//! zoom about the pointer; the buttons zoom about the middle. Fit is the size the drawing was laid out at for the column, scrolled back to its start. There
//! are no keys: the grammar's are the diff's and the page's (`grammar`), and a pointer is what a diagram is looked at with.
//!
//! What a diagram is not drawn as (the caps, an unknown type, a source that does not read) is the ordinary code block with a muted line over it,
//! "Could not draw this diagram", and the reason in the line's tooltip (over it, not under: a source over the cap is hundreds of lines).
//!
//! The zoom of each diagram is [`Panes`], kept by the view (a page is built again on every change; the zoom and the scroll must stay). Elements are keyed
//! `diagram-{scope}-{n}` (`read-3-0`: the first diagram of step 4's page; `overview-0`) with `-pan`, `-drawing`, `-caption`, `-zoom-out`, `-zoom-in`,
//! `-fit`, `-copy` for the parts of a card and `-source`, `-note` for the parts of one that is not drawn.

use crate::buttons::leaves_keys;
use crate::layout::{control, space, ty};
use crate::mermaid::{self, Built, Fence, Run, Why};
use rundr_kernel::host::ShellHost;
use rune::{Cursor, Drag, El, MagnifyEvent, Phase, ScrollPos, Tx, col, el, row, text};
use crate::tokens::border::Borders as _;
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, Markdown, MarkdownStyle};
use rune_theme_opencode::icons as ic;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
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
/// The line under a code block that is not drawn.
pub const COULD_NOT: &str = "Could not draw this diagram";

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
}

impl Panes {
    /// How much larger than the layout the diagram `id` is drawn.
    pub fn zoom(&self, id: &str) -> f32 {
        self.zoom.get(id).copied().unwrap_or(1.0)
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

/// Whose diagrams: a Change view's (kept in the view), or a tab of the Files pane's (kept in the tab, by its number).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Home {
    Change,
    Files(u64),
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
        for run in runs {
            match run {
                Run::Prose(range) => {
                    out.push(prose(range, n));
                    n += 1;
                }
                Run::Fence(fence) if fence.ui => out.push(self.block(&fence)),
                Run::Fence(fence) => out.push(self.diagram::<H>(&fence)),
            }
        }
        Some(out)
    }

    /// A generated `ui` block: drawn as its parts, or, where the checker or a cap refuses it, the code block with one muted line over it.
    fn block(&self, f: &Fence) -> El {
        let id = format!("{}-ui-{}", self.scope, f.index);
        let Some(ui) = self.ui else { return self.not_drawn(&id, f, &Why::Unsupported) };
        match (ui.plan)(&f.source, f.index, self.k, self.width) {
            Ok(drawn) => col().key(format!("ui-block-{id}")).w_full().max_w(self.width).role("group").label("Generated block").child(drawn),
            Err(why) => {
                let c = &self.k.c;
                let code = Markdown::new(mermaid::fenced(&f.source)).style(self.style.clone()).scroll_wide(true).selectable(true).build(self.k).key(format!("ui-block-{id}-source"));
                let note = text(ui.could_not).font(ty::caption(self.k)).color(c.text_muted).wrap().key(format!("ui-block-{id}-note")).help(why);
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
            Err(why) => self.not_drawn(&id, f, &why),
        }
    }

    /// The code block of a diagram that is not drawn, with the line that says so above it (a source over the cap is long: the line is not under it).
    fn not_drawn(&self, id: &str, f: &Fence, why: &Why) -> El {
        let c = &self.k.c;
        let code = Markdown::new(mermaid::fenced(&f.source)).style(self.style.clone()).scroll_wide(true).selectable(true).build(self.k).key(format!("diagram-{id}-source"));
        let note = text(COULD_NOT).font(ty::caption(self.k)).color(c.text_muted).wrap().key(format!("diagram-{id}-note")).help(why.words());
        col().key(format!("diagram-{id}")).w_full().max_w(self.width).gap(space::XS).child(note).child(code)
    }

    fn card<H: DiagramHost + 'static>(&self, id: &str, f: &Fence, built: &Built) -> El {
        let (k, panes, home) = (self.k, self.panes, self.home);
        let c = &k.c;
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
            .scroll_edge_fade(space::LG)
            .on_scroll_offset(move |p: ScrollPos| seen.set(Seen { offset: p.offset, viewport: p.viewport }))
            .on_magnify(move |s: &mut H, e: MagnifyEvent, tx: &mut Tx| {
                zoom_diagram(s, &pinch_space, home, &pinch_id, Zoom::By(1.0 + e.delta), Some([e.x, e.y]), tx);
                true
            })
            .child(sheet);

        let button = |icon, label: &'static str, name: &str, disabled: bool, press: Press<H>| {
            let b = IconButton::new(icon).control_size(ControlSize::Small).variant(IconButtonVariant::GhostMuted).label(label).disabled(disabled).on_press_tx(move |s: &mut H, tx: &mut Tx| press(s, tx)).build(k).key(format!("diagram-{id}-{name}"));
            crate::widgets::tip(leaves_keys(b), label)
        };
        let act = |how: Zoom| {
            let (space, id) = (self.space.to_owned(), id.to_owned());
            Box::new(move |s: &mut H, tx: &mut Tx| zoom_diagram(s, &space, home, &id, how, None, tx)) as Press<H>
        };
        let source = f.source.clone();
        let copy_caption = caption.clone();
        let head = row()
            .key(format!("diagram-{id}-head"))
            .w_full()
            .h(control::LARGE)
            .px(space::SM)
            .gap(space::XS)
            .center_y()
            .child(text(caption.clone()).font(ty::caption(k)).color(c.text_muted).single_line().truncate().key(format!("diagram-{id}-caption")).grow(1.0).min_w(0.0))
            .child(button(&ic::OUTLINE_MAGNIFIER_MINUS, "Zoom out", "zoom-out", zoom <= ZOOM_MIN, act(Zoom::By(1.0 / STEP))))
            .child(button(&ic::OUTLINE_MAGNIFIER_PLUS, "Zoom in", "zoom-in", zoom >= ZOOM_MAX, act(Zoom::By(STEP))))
            .child(button(&crate::icons::RECENTRE, "Fit to the column", "fit", false, act(Zoom::Fit)))
            .child(button(
                &ic::OUTLINE_COPY,
                "Copy source",
                "copy",
                false,
                Box::new(move |s: &mut H, tx: &mut Tx| {
                    tx.copy(source.clone());
                    s.toast("Diagram source copied", &copy_caption, false);
                }),
            ));

        col()
            .key(format!("diagram-{id}"))
            .w_full()
            .max_w(self.width)
            .fill(built.surface).line(built.border)
            .radius(k.radius.md)
            .clip_rounded(k.radius.md)
            .child(head)
            .child(viewport)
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
