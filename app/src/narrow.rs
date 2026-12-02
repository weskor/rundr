//! The narrow window, the whole app's (OpenCode's `features/narrow`, `opencode-ui/src/sheet.rs`): under [`BREAKPOINT`] points of window width (the window's
//! width over the zoom, as OpenCode measures CSS pixels) the sidebar is not beside the panes but a drawer over them; Settings' rail is a selector at the top
//! (`settings_page::narrow`); the palette and the dialogs are sheets (`palette`, `change::next::dialog`); a tab whose panes would each be under
//! [`PANE_MIN_W`] shows its focused pane alone under a switcher; and the Changes and Files panes fold their trees into sheets and lists at the same
//! breakpoint (`change::next::review`, `files::view`), which is the same constant.
//!
//! The drawer is [`Drawer`], one enum and one [`step`] (OpenCode's `TabsDrawer`, which keeps the same events: the trigger, a press outside, Escape, a choice,
//! the viewport leaving narrow). Its exit and entrance are rune's transitions of the elements (a drawer that is not in the tree is gone, and the scrim with
//! it), so a closed drawer draws nothing and an idle window draws no frames.
//!
//! **Terminals' sizes.** A pane that is not shown is not built: its [`rundr_term::Terminal`] and its program stay (nothing here closes or kills), and no layout
//! reaches it, so it is told nothing and is never resized in the core while it is out of sight. The pane that is shown is laid out at the width the window gives
//! it, which is one resize when it first fills the window and none while it stays; switching to another pane lays that one out at the same size, and its program
//! is told only if its grid differs from the one it was last told (`Terminal::resize_to_px` returns the new size or nothing). The split's own sizes (the
//! weights of `layout::Node`) are not touched, so widening the window shows the panes as they were and each is resized once, as any window resize does.

use crate::state::Rundr;
use rundr_core::layout::{Axis, Kind, Node, Size};
use rundr_core::model::Tab;
use rune::{Cx, El, SpringPair, Transition, Tx, col, el, row, text};
use rune_kit::Kit;
use std::cell::Cell;

#[cfg(test)]
mod window_tests;

/// Under this many points of window width the layout is narrow (OpenCode's 768, `features/narrow/src/machine.rs`).
pub const BREAKPOINT: f32 = 768.0;
/// The least width a pane gets while panes share the window: 360 points are about 44 columns of the 13 pt terminal font, where a shell's prompt and an agent's
/// lines still fit. Panes that would get less are shown one at a time.
pub const PANE_MIN_W: f32 = 360.0;
/// The drawer's width: the sidebar's own default.
pub const DRAWER_W: f32 = 268.0;
/// The gap a divider leaves between panes (`views::main_area`) and the main area's right margin.
const GAP: f32 = 6.0;
const MARGIN: f32 = 8.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Wide,
    Narrow,
}

/// The sidebar's drawer in a narrow window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drawer {
    #[default]
    Closed,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The toggle of the titlebar (or `sidebar.toggle`).
    Toggle,
    /// A press on the scrim.
    Scrim,
    Escape,
    /// A space, a tab, an agent or any command was picked: the drawer has done its work.
    Chose,
    /// The window crossed the breakpoint: a drawer does not outlive the layout that has it.
    Viewport { narrow: bool },
}

pub fn step(drawer: Drawer, event: Event) -> Drawer {
    match (drawer, event) {
        (Drawer::Closed, Event::Toggle) => Drawer::Open,
        (Drawer::Open, Event::Toggle | Event::Scrim | Event::Escape | Event::Chose) => Drawer::Closed,
        (_, Event::Viewport { narrow: false }) => Drawer::Closed,
        (drawer, _) => drawer,
    }
}

/// What the view measured of the window, and the drawer. Cells: the view sets them (it has only `&Rundr`) and the handlers read them.
#[derive(Default)]
pub struct Narrow {
    width: Cell<f32>,
    mode: Cell<Mode>,
    drawer: Cell<Drawer>,
}

impl Narrow {
    /// The window is `width` points wide (over the zoom; 0 before the first layout, which counts as wide).
    pub fn measure(&self, width: f32) {
        self.width.set(width);
        let mode = if width > 0.0 && width < BREAKPOINT { Mode::Narrow } else { Mode::Wide };
        if mode != self.mode.get() {
            self.mode.set(mode);
            self.drawer.set(step(self.drawer.get(), Event::Viewport { narrow: mode == Mode::Narrow }));
        }
    }

    pub fn is_narrow(&self) -> bool {
        self.mode.get() == Mode::Narrow
    }

    pub fn width(&self) -> f32 {
        self.width.get()
    }

    pub fn drawer_open(&self) -> bool {
        self.drawer.get() == Drawer::Open
    }

    /// Hears `event`; whether the drawer changed.
    pub fn send(&self, event: Event) -> bool {
        let next = step(self.drawer.get(), event);
        let changed = next != self.drawer.get();
        self.drawer.set(next);
        changed
    }
}

pub fn is(s: &Rundr) -> bool {
    s.narrow.is_narrow()
}

impl Rundr {
    /// The drawer hears `event` (the scrim, Escape, the toggle); a drawer that closes hands the keyboard back to the terminal.
    pub fn narrow_drawer(&mut self, event: Event, tx: &mut Tx) {
        if self.narrow.send(event) {
            tx.animated();
            if !self.narrow.drawer_open() {
                self.focus_element(tx);
            }
        }
    }
}

/// The width each pane of `root` gets in `width` points, left to right: the weights share what the fixed sizes and the dividers leave, a column gives every
/// pane its whole width.
pub fn pane_widths(root: &Node, width: f32) -> Vec<(String, f32)> {
    let mut out = Vec::new();
    widths(root, width, &mut out);
    out
}

fn widths(n: &Node, w: f32, out: &mut Vec<(String, f32)>) {
    if n.hidden {
        return;
    }
    match &n.kind {
        Kind::Block { .. } => out.push((n.id.clone(), w)),
        Kind::Stack { .. } => {
            if let Some(c) = n.active_child() {
                widths(c, w, out);
            }
        }
        Kind::Row { .. } | Kind::Column { .. } => {
            let shown: Vec<&Node> = n.children().iter().filter(|c| !c.hidden).collect();
            if n.axis() == Some(Axis::Column) {
                for c in shown {
                    widths(c, w, out);
                }
                return;
            }
            let fixed: f32 = shown.iter().filter_map(|c| if let Some(Size::Px { px }) = c.size { Some(px) } else { None }).sum();
            let weight = |c: &Node| match c.size {
                Some(Size::Weight { weight }) => weight,
                _ => 1.0,
            };
            let total: f32 = shown.iter().filter(|c| !matches!(c.size, Some(Size::Px { .. }))).map(|c| weight(c)).sum::<f32>().max(f32::EPSILON);
            let room = (w - shown.len().saturating_sub(1) as f32 * GAP - fixed).max(0.0);
            for c in shown {
                let cw = if let Some(Size::Px { px }) = c.size { px } else { room * weight(c) / total };
                widths(c, cw, out);
            }
        }
    }
}

/// The pane of `tab` a narrow window shows alone: its focused one, when the window is narrow and some pane would get under [`PANE_MIN_W`] of the width.
/// Panes that fit side by side stay side by side.
pub fn one_pane(s: &Rundr, tab: &Tab) -> Option<String> {
    if !s.narrow.is_narrow() || tab.zoomed.is_some() {
        return None;
    }
    let widths = pane_widths(&tab.root, s.narrow.width() - MARGIN);
    if widths.len() < 2 {
        return None;
    }
    let least = widths.iter().map(|(_, w)| *w).fold(f32::INFINITY, f32::min);
    if least >= PANE_MIN_W {
        return None;
    }
    tab.focused_pane()
}

/// The switcher over a lone pane: a chip for each pane of the tab, the shown one lit; a press shows that pane (it takes the focus, which is what is shown).
pub fn switcher(s: &Rundr, k: &Kit, tab: &Tab) -> El {
    let c = &k.c;
    let focused = tab.focused_pane();
    let panes = tab.root.visible_blocks();
    let chips = panes.iter().map(|n| {
        let on = focused.as_deref() == Some(n.id.as_str());
        let (title, icon) = crate::views::main_area::pane_face(s, &n.id);
        let id = n.id.clone();
        let lead = match icon {
            Some((icon, tint)) => crate::views::program_icon(s, k, &icon, tint, 13.0, if on { c.text_base } else { c.text_muted }),
            None => el().size(13.0, 13.0),
        };
        row()
            .key(format!("pane-chip-{}", n.id))
            .role("tab")
            .label(title.clone())
            .focus_selected(on)
            .h(28.0)
            .px(10.0)
            .gap(6.0)
            .center_y()
            .radius(6.0)
            .shrink()
            .min_w(0.0)
            .fill(if on { c.layer_02 } else { rune::Color::TRANSPARENT })
            .hover(if on { c.layer_02 } else { c.hover })
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", serde_json::json!({ "pane": id }), tx))
            .child(lead)
            .child(text(title).font(k.ty.ui).color(if on { c.text_base } else { c.text_muted }).truncate().shrink().min_w(0.0))
    });
    row().key("pane-switcher").role("tablist").label("Panes").w_full().h(28.0).mb(8.0).gap(4.0).center_y().children(chips)
}

/// The sidebar as a drawer over the content, on a scrim, while it is open: it takes the keyboard (`modal`: Tab stays inside, Escape and a press outside close
/// it) and slides in from the leading edge on the overlay spring, which is also how it leaves.
pub fn drawer(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, band: f32, lights: f32, layer: &mut Vec<El>) {
    if !s.narrow.drawer_open() {
        return;
    }
    let fade = Transition::opacity().springs(SpringPair::new(k.motion.overlay, k.motion.overlay));
    let scrim = el().key("drawer-scrim").absolute(0.0, 0.0).w_full().h_full().fill(k.c.scrim).a11y_hidden().transition(fade).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.narrow_drawer(Event::Scrim, tx));
    let sidebar = crate::views::sidebar::build(s, cx, k, layer, band, lights);
    let slide = Transition::move_edge(rune::Edge::Leading).springs(SpringPair::new(k.motion.overlay, k.motion.overlay));
    let panel = col()
        .key("drawer")
        .role("dialog") // dialog-size: ok: the sidebar's own fixed-width side sheet (`DRAWER_W`), not a dialog of OpenCode's presets
        .label("Sidebar")
        .absolute(0.0, 0.0)
        .w(DRAWER_W)
        .h_full()
        .transition(slide)
        .child(sidebar)
        .modal_tx(true, |s: &mut Rundr, tx: &mut Tx| s.narrow_drawer(Event::Escape, tx));
    layer.push(scrim);
    layer.push(crate::views::elevate(k, panel, &k.elevation.overlay));
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_core::layout::{Axis, Node};

    #[test]
    fn the_drawer_opens_on_its_toggle_and_every_way_out_closes_it() {
        for out in [Event::Toggle, Event::Scrim, Event::Escape, Event::Chose, Event::Viewport { narrow: false }] {
            assert_eq!(step(step(Drawer::Closed, Event::Toggle), out), Drawer::Closed, "{out:?}");
        }
        assert_eq!(step(Drawer::Closed, Event::Toggle), Drawer::Open);
        for idle in [Event::Scrim, Event::Escape, Event::Chose, Event::Viewport { narrow: false }, Event::Viewport { narrow: true }] {
            assert_eq!(step(Drawer::Closed, idle), Drawer::Closed, "a closed drawer is not opened by {idle:?}");
        }
        assert_eq!(step(Drawer::Open, Event::Viewport { narrow: true }), Drawer::Open, "a drawer stays through a resize that is still narrow");
    }

    #[test]
    fn measuring_crosses_the_breakpoint_and_a_drawer_does_not_outlive_the_narrow_layout() {
        let n = Narrow::default();
        n.measure(0.0);
        assert!(!n.is_narrow(), "before the first layout the window counts as wide");
        n.measure(BREAKPOINT - 0.5);
        assert!(n.is_narrow());
        assert!(n.send(Event::Toggle) && n.drawer_open());
        n.measure(BREAKPOINT - 100.0);
        assert!(n.drawer_open(), "narrower is still narrow");
        n.measure(BREAKPOINT);
        assert!(!n.is_narrow() && !n.drawer_open(), "768 is wide, and a wide window has no drawer");
        assert!(!n.send(Event::Escape), "nothing to close");
    }

    fn row3() -> Node {
        let mut root = Node::container("tab", Axis::Row, vec![rundr_core::model::pane("a", "t1"), rundr_core::model::pane("b", "t2"), rundr_core::model::pane("c", "t3")]);
        root.id = "tab".into();
        root
    }

    #[test]
    fn panes_share_the_width_by_their_weights_less_the_dividers() {
        let w = pane_widths(&row3(), 740.0);
        assert_eq!(w.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        for (_, w) in &w {
            assert!((w - 242.666).abs() < 0.1, "{w}");
        }
        let mut two = row3();
        two.children_mut().unwrap().truncate(2);
        two.children_mut().unwrap()[0].size = Some(Size::Px { px: 200.0 });
        let w = pane_widths(&two, 640.0);
        assert_eq!((w[0].1, w[1].1), (200.0, 434.0), "a fixed pane keeps its pixels and the other takes the rest");
        let col = Node::container("tab", Axis::Column, vec![rundr_core::model::pane("a", "t1"), rundr_core::model::pane("b", "t2")]);
        assert!(pane_widths(&col, 500.0).iter().all(|(_, w)| *w == 500.0), "stacked panes each have the whole width");
    }
}
