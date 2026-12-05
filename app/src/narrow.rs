//! The narrow window, the whole app's (OpenCode's `features/narrow`, `opencode-ui/src/sheet.rs`): under [`BREAKPOINT`] points of window width (the window's
//! width over the zoom, as OpenCode measures CSS pixels) the sidebar is not beside the panes but a drawer over them; Settings' rail is a selector at the top
//! (`settings_page::narrow`); the palette and the dialogs are sheets (`palette`, `change::dialog`); a tab whose panes would each be under
//! [`PANE_MIN_W`] shows its focused pane alone under a switcher; and the Changes and Files panes fold their trees into sheets and lists at the same
//! breakpoint (`change::review`, `files::view`), which is the same constant.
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
use std::cell::{Cell, RefCell};

pub use rundr_core::narrow::{Effect, Event, State, step};

#[cfg(test)]
mod window_tests;

/// Under this many points of window width the layout is narrow (OpenCode's 768, `features/narrow/src/machine.rs`).
pub const BREAKPOINT: f32 = rundr_ui::dialog::BREAKPOINT;
/// The least width a pane gets while panes share the window: 360 points are about 44 columns of the 13 pt terminal font, where a shell's prompt and an agent's
/// lines still fit. Panes that would get less are shown one at a time.
pub const PANE_MIN_W: f32 = 360.0;
/// The drawer's width: the sidebar's own default.
pub const DRAWER_W: f32 = rundr_ui::tokens::space::W_SIDEBAR;
/// The seam a divider leaves between panes (`views::main_area`) and the main area's margins, left and right (`card::area`).
const GAP: f32 = rundr_ui::tokens::space::SEAM;
const MARGIN: f32 = 2.0 * rundr_ui::tokens::space::INSET;

/// What the view measured of the window, and the drawer (`machine`). Cells: the view sets them (it has only `&Rundr`) and the handlers read them; what the machine
/// asks for waits in `pending` until something with a `Tx` does it ([`Rundr::narrow_effects`], at the latest the next poll).
#[derive(Default)]
pub struct Narrow {
    width: Cell<f32>,
    state: Cell<State>,
    pending: RefCell<Vec<Effect>>,
}

impl Narrow {
    /// The window is `width` points wide (over the zoom; 0 before the first layout, which counts as wide).
    pub fn measure(&self, width: f32) {
        self.width.set(width);
        self.send(Event::Measured { narrow: width > 0.0 && width < BREAKPOINT });
    }

    pub fn is_narrow(&self) -> bool {
        self.state.get() != State::Wide
    }

    pub fn width(&self) -> f32 {
        self.width.get()
    }

    pub fn drawer_open(&self) -> bool {
        self.state.get() == State::DrawerOpen
    }

    /// Hears `event`; whether the state changed.
    pub fn send(&self, event: Event) -> bool {
        let mut state = self.state.get();
        let before = state;
        let effects = step(&mut state, event);
        self.state.set(state);
        self.pending.borrow_mut().extend(effects);
        state != before
    }

    /// What was asked for and not done yet.
    fn take(&self) -> Vec<Effect> {
        std::mem::take(&mut *self.pending.borrow_mut())
    }
}

pub fn is(s: &Rundr) -> bool {
    s.narrow.is_narrow()
}

impl Rundr {
    /// What the machine asked for since it was last looked at is done: the app's springs, and the keyboard back on the terminal where the drawer closed.
    /// True when something was done.
    pub fn narrow_effects(&mut self, tx: &mut Tx) -> bool {
        let effects = self.narrow.take();
        for effect in &effects {
            match effect {
                Effect::Animate => rundr_ui::motion::animate(tx, rundr_ui::motion::Reason::Drawer),
                Effect::FocusTerminal => self.focus_element(tx),
            }
        }
        !effects.is_empty()
    }

    /// The drawer hears `event` (the scrim, Escape, the toggle, a choice) and what it asks for is done at once.
    pub fn narrow_drawer(&mut self, event: Event, tx: &mut Tx) {
        self.narrow.send(event);
        self.narrow_effects(tx);
    }
}

/// The width each pane of `root` gets in `width` points, left to right: the weights share what the fixed sizes and the dividers leave, a column gives every
/// pane its whole width. The pane `skip` is not there (the floating one: its card draws it, not the tree).
pub fn pane_widths(root: &Node, width: f32, skip: Option<&str>) -> Vec<(String, f32)> {
    let mut out = Vec::new();
    widths(root, width, skip, &mut out);
    out
}

fn widths(n: &Node, w: f32, skip: Option<&str>, out: &mut Vec<(String, f32)>) {
    if n.hidden || skip == Some(n.id.as_str()) {
        return;
    }
    match &n.kind {
        Kind::Block { .. } => out.push((n.id.clone(), w)),
        Kind::Stack { .. } => {
            if let Some(c) = n.active_child() {
                widths(c, w, skip, out);
            }
        }
        Kind::Row { .. } | Kind::Column { .. } => {
            let shown: Vec<&Node> = n.children().iter().filter(|c| !c.hidden && skip != Some(c.id.as_str())).collect();
            if n.axis() == Some(Axis::Column) {
                for c in shown {
                    widths(c, w, skip, out);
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
                widths(c, cw, skip, out);
            }
        }
    }
}

/// The pane of `tab` a narrow window shows alone: its focused one, when the window is narrow and some pane would get under [`PANE_MIN_W`] of the width.
/// Panes that fit side by side stay side by side. The floating pane is not one of them: when it has the tab's focus, the first pane the tree draws is shown.
pub fn one_pane(s: &Rundr, tab: &Tab) -> Option<String> {
    if !s.narrow.is_narrow() || (tab.zoomed.is_some() && s.tree_root(tab).id != tab.root.id) {
        return None;
    }
    let widths = pane_widths(&tab.root, s.narrow.width() - MARGIN, s.float_pane());
    if widths.len() < 2 {
        return None;
    }
    let least = widths.iter().map(|(_, w)| *w).fold(f32::INFINITY, f32::min);
    if least >= PANE_MIN_W {
        return None;
    }
    tab.focused_pane().filter(|f| widths.iter().any(|(id, _)| id == f)).or_else(|| widths.into_iter().next().map(|(id, _)| id))
}

/// The switcher over a lone pane: a chip for each pane of the tab, the shown one lit; a press shows that pane (it takes the focus, which is what is shown).
pub fn switcher(s: &Rundr, k: &Kit, tab: &Tab) -> El {
    let c = &k.c;
    let focused = one_pane(s, tab);
    let panes = s.tree_blocks(tab);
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
            .center_y().radius(rundr_ui::tokens::radius::CONTROL)
            .shrink()
            .min_w(0.0)
            .fill(if on { c.layer_02 } else { rune::Color::TRANSPARENT })
            .hover(if on { c.layer_02 } else { c.hover })
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", serde_json::json!({ "pane": id }), tx))
            .child(lead)
            .child(text(title).font(k.ty.ui).color(if on { c.text_base } else { c.text_muted }).truncate_fade().shrink().min_w(0.0))
    });
    row().key("pane-switcher").role("tablist").label("Panes").w_full().h(28.0).mb(8.0).gap(4.0).center_y().children(chips)
}

/// The sidebar as a drawer over the content, on a scrim, while it is open: it takes the keyboard (`modal`: Tab stays inside, Escape and a press outside close
/// it) and slides in from the leading edge on the overlay spring, which is also how it leaves.
pub fn drawer(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, band: f32, lights: f32, layer: &mut Vec<El>) {
    if !s.narrow.drawer_open() {
        return;
    }
    let fade = rundr_ui::motion::transition(Transition::opacity().springs(SpringPair::new(k.motion.overlay, k.motion.overlay)));
    let scrim = el().key("drawer-scrim").absolute(0.0, 0.0).w_full().h_full().fill(k.c.scrim).a11y_hidden().transition(fade).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.narrow_drawer(Event::Scrim, tx));
    let sidebar = crate::views::sidebar::build(s, cx, k, layer, band, lights);
    let slide = rundr_ui::motion::transition(Transition::move_edge(rune::Edge::Leading).springs(SpringPair::new(k.motion.overlay, k.motion.overlay)));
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
    layer.push(rundr_ui::widgets::elevate(k, panel, &k.elevation.overlay));
}

#[cfg(test)]
mod tests {
    
    

}
