//! The floating card and its capsule: a pane's raised card above the main area (`floating` elevation, the same card and header as a pane in a split, the program's mark, title and the
//! three controls: minimise, dock back, close), and the pill it minimises to. The window (`app/src/float`) owns the state; this draws it and says what a press or a drag means as host calls.
//! The card's terminal is the pane's own (`body`), attached once: the view only gives it another place.

use crate::grip::{Grip, Side};
use crate::machine::{MARGIN, Rect};
use opencode_ui::palette::Pal;
use rundr_ui::tokens::{radius, space, ty};
use rundr_ui::tokens::elevation::{Elevated as _, ring_out};
use rundr_ui::{card, icons, pane, theme};
use rune::{Cursor, Drag, El, Phase, Tx, col, el, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;

/// The width of the strip along each edge that sizes the card, and of a corner's square.
const EDGE: f32 = 6.0;
const CORNER: f32 = 14.0;
/// The capsule: as wide as its words need up to this, one control tall.
pub const CAPSULE_W: f32 = 240.0;
pub const CAPSULE_H: f32 = 32.0;

/// What the card and the capsule say of the pane: its mark, its title and the agent's state (`working`, `blocked`, `idle`).
pub struct Face {
    pub title: String,
    pub icon: El,
    pub word: Option<&'static str>,
}

/// What the card's controls and gestures ask of the window.
pub trait FloatHost: 'static {
    /// A press inside the card: the keyboard is the pane's.
    fn float_pressed(&mut self, tx: &mut Tx);
    fn float_minimise(&mut self, tx: &mut Tx);
    fn float_dock(&mut self, tx: &mut Tx);
    fn float_restore(&mut self, tx: &mut Tx);
    /// The pane's normal close path.
    fn float_close(&mut self, tx: &mut Tx);
    /// The gesture: the phase, the pointer in the window's points, whether a release was a cancel.
    fn float_grip(&mut self, grip: Grip, phase: Phase, at: [f32; 2], cancelled: bool, tx: &mut Tx);
    /// The area the layer sits over was laid out: `[x, y, width, height]` in the window's points.
    fn float_laid(&mut self, area: [f32; 4], tx: &mut Tx);
}

/// The main area `main` with the floating layer over it (the card or the capsule): a column that fills what `main` filled, and reports its rect.
pub fn host<H: FloatHost>(main: El, layer: Option<El>) -> El {
    col()
        .key("float-host")
        .w_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .on_layout_tx(|h: &mut H, r: [f32; 4], tx: &mut Tx| h.float_laid(r, tx))
        .child(main)
        .children(layer)
}

fn dot_of(k: &Kit, word: Option<&'static str>) -> Option<El> {
    let word = word?;
    Some(rundr_ui::agent_mark::agent_mark(k, "float-state", rundr_ui::agent_mark::AgentState::from_word(word)?, rundr_ui::agent_mark::MarkSize::Dot).a11y_hidden())
}

fn words(word: &str) -> &'static str {
    match word {
        "working" => "working",
        "blocked" => "needs you",
        _ => "idle",
    }
}

fn button<H: FloatHost>(k: &Kit, glyph: &'static rune::Icon, label: &'static str, key: &str, press: impl Fn(&mut H, &mut Tx) + 'static) -> El {
    rundr_ui::widgets::tip(IconButton::new(glyph).variant(IconButtonVariant::GhostMuted).label(label).on_press_tx(press).build(k).key(key.to_owned()).preserve_focus_on_press(true), label)
}

fn grip<H: FloatHost>(e: El, grip: Grip, cursor: Cursor) -> El {
    e.cursor(cursor).on_drag(move |h: &mut H, d: &mut Drag, tx: &mut Tx| {
        // The card follows the pointer at once, not on a spring.
        tx.instant();
        h.float_grip(grip, d.phase, d.window_point(), d.phase == Phase::Up && d.cancelled(), tx);
    })
}

/// The card at `rect` (the area's points): the pane's header, `body` (its terminal) and the grips on its edges. `keys`: the pane has the keyboard (its title's ink and the ring). `dragging`: it is
/// lifted, as a dragged tab is (`lift` elevation), while the gesture runs.
pub fn card_at<H: FloatHost>(k: &Kit, rect: Rect, id: &str, face: Face, body: El, keys: bool, dragging: bool) -> El {
    let p: &'static Pal = theme::pal(k.dark);
    let c = &k.c;
    let [x, y, w, h] = rect;
    let actions = row()
        .gap(0.0)
        .center_y()
        .child(button::<H>(k, &icons::MINIMISE, "Minimise to a capsule", "float-minimise", |h, tx| h.float_minimise(tx)))
        .child(button::<H>(k, &icons::DOCK, "Dock back into the tabs", "float-dock", |h, tx| h.float_dock(tx)))
        .child(button::<H>(k, &ic::XMARK_SMALL, "Close pane", "float-close", |h, tx| h.float_close(tx)));
    let word = face.word;
    let lead = face.icon;
    let state = dot_of(k, word).map(|dot| row().gap(space::S3).center_y().child(dot).child(text(words(word.unwrap_or("idle")).to_owned()).font(ty::UI).color(c.text_faint)));
    let header = pane::header(k, "float", lead, &face.title, keys, state.into_iter().collect(), pane::Actions { mic: None, revealed: None, always: actions, fill: rune::Color::TRANSPARENT }).on_press_tx(|h: &mut H, tx: &mut Tx| h.float_pressed(tx));
    let header = grip::<H>(header, Grip::Move, Cursor::Grab);
    let card = col().radius(radius::CARD).fill(p.bg_base).key("float-card").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    // It sits on the cards of the window, and on the same dark ground as they: `floating`'s own ring is too faint to part it from them, so the 20 % rim (`border_strong`) goes round it; held in the hand it rises to `overlay`.
    let inner = if dragging { card.overlay(p) } else { card.floating(p) }.box_shadow(ring_out(p.q.border_strong)).child(card::clipped(col()).child(header).child(body));
    let ring = keys.then(|| el().key(format!("float-ring-{id}")).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert().a11y_hidden().focus_ring(opencode_ui::focus::WIDTH, opencode_ui::focus::INSET, opencode_ui::focus::color(p)).focus_ring_radius(radius::CARD));
    let edge = |key: &str, ex: f32, ey: f32, ew: f32, eh: f32, g: Grip, cursor| grip::<H>(el().key(key.to_owned()).absolute(ex, ey).w(ew).h(eh), g, cursor);
    let (n, f) = (Some(Side::Near), Some(Side::Far));
    col()
        .key("float")
        .absolute(x, y)
        .w(w)
        .h(h)
        .role("group")
        .label("Floating pane")
        .child(inner)
        .children(ring)
        .child(edge("float-edge-l", 0.0, CORNER, EDGE, h - 2.0 * CORNER, Grip::Size { x: n, y: None }, Cursor::ResizeColumn))
        .child(edge("float-edge-r", w - EDGE, CORNER, EDGE, h - 2.0 * CORNER, Grip::Size { x: f, y: None }, Cursor::ResizeColumn))
        // The top edge stops short of the header's buttons (the padding and three 24 pt buttons): it would lie over their top 6 pt.
        .child(edge("float-edge-t", CORNER, 0.0, w - 2.0 * CORNER - space::S4 - 3.0 * space::HIT, EDGE, Grip::Size { x: None, y: n }, Cursor::ResizeRow))
        .child(edge("float-edge-b", CORNER, h - EDGE, w - 2.0 * CORNER, EDGE, Grip::Size { x: None, y: f }, Cursor::ResizeRow))
        .child(edge("float-corner-tl", 0.0, 0.0, CORNER, CORNER, Grip::Size { x: n, y: n }, Cursor::ResizeNwse))
        // The top right corner is the header's right padding: a full corner would lie over the top right 6 pt of the Close button.
        .child(edge("float-corner-tr", w - space::S4, 0.0, space::S4, CORNER, Grip::Size { x: f, y: n }, Cursor::ResizeNesw))
        .child(edge("float-corner-bl", 0.0, h - CORNER, CORNER, CORNER, Grip::Size { x: n, y: f }, Cursor::ResizeNesw))
        .child(edge("float-corner-br", w - CORNER, h - CORNER, CORNER, CORNER, Grip::Size { x: f, y: f }, Cursor::ResizeNwse))
}

/// The capsule at the bottom right of an area `area` points across: the program's mark, the title and the state's dot; a press brings the card back.
pub fn capsule_at<H: FloatHost>(k: &Kit, area: [f32; 2], face: Face) -> El {
    let p: &'static Pal = theme::pal(k.dark);
    let c = &k.c;
    let label = format!("Restore floating pane {}", face.title);
    row()
        .key("float-capsule")
        .absolute((area[0] - CAPSULE_W - MARGIN).max(0.0), (area[1] - CAPSULE_H - MARGIN).max(0.0))
        .w(CAPSULE_W)
        .h(CAPSULE_H)
        .px(space::S5)
        .gap(space::S4)
        .center_y()
        .radius(radius::round(CAPSULE_H))
        .fill(p.bg_base)
        .floating(p)
        .box_shadow(ring_out(p.q.border_strong))
        .role("button")
        .focusable(true)
        .label(label)
        .cursor(Cursor::Pointer)
        .on_press_tx(|h: &mut H, tx: &mut Tx| h.float_restore(tx))
        .child(face.icon)
        .child(text(face.title).key("float-capsule-title").font(ty::UI_MED).color(c.text_base).truncate_fade().grow(1.0).shrink().min_w(0.0))
        .children(dot_of(k, face.word))
}
