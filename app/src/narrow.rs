//! The narrow window, the whole app's (OpenCode's `features/narrow`, `opencode-ui/src/sheet.rs`): under [`BREAKPOINT`] points of window width (the window's
//! width over the zoom, as OpenCode measures CSS pixels) the sidebar is not beside the panes but a drawer over them; Settings' rail is a selector at the top
//! (`settings_page::narrow`); the palette and the dialogs are sheets (`palette`, `change::dialog`); a tab whose panes would each be under
//! [`rundr_core::narrow::PANE_MIN_W`] shows its focused pane alone under a switcher; and the Changes and Files panes fold their trees into sheets and lists at the same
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
use rundr_core::model::Tab;
use rune::{Cx, El, SpringPair, Transition, Tx, col, el, row, text};
use rune_kit::Kit;
use std::cell::{Cell, RefCell};

pub use rundr_core::narrow::{Effect, Event, State, step};

#[cfg(test)]
mod window_tests;

/// Under this many points of window width the layout is narrow (OpenCode's 768, `features/narrow/src/machine.rs`).
pub const BREAKPOINT: f32 = rundr_ui::dialog::BREAKPOINT;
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
    height: Cell<f32>,
    state: Cell<State>,
    pending: RefCell<Vec<Effect>>,
    /// What the window's regions remember of the keyboard (`nav`, `focus.next_region`).
    pub regions: rundr_core::regions::State,
}

impl Narrow {
    /// The window is `width` points wide (over the zoom; 0 before the first layout, which counts as wide) and `height` layout points high.
    pub fn measure(&self, width: f32, height: f32) {
        self.width.set(width);
        self.height.set(height);
        self.send(Event::Measured { narrow: width > 0.0 && width < BREAKPOINT });
    }

    pub fn is_narrow(&self) -> bool {
        self.state.get() != State::Wide
    }

    pub fn width(&self) -> f32 {
        self.width.get()
    }

    /// The window's height in layout points (what the zoom leaves of it) as the view last measured it, 0 before the first layout: what a handler fits a menu to, which cannot read a layout itself.
    pub fn height(&self) -> f32 {
        self.height.get()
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

/// The pane of `tab` that is shown alone: its focused one, when the panes' floors ([`rundr_core::narrow::PANE_MIN_W`] each) and the seams between them do not fit the room the terminals have (the window less the sidebar, or what the side
/// region leaves them), whatever the window's width. Panes whose floors fit side by side stay side by side. The floating pane is not one of them: when it has the tab's focus, the first pane the
/// tree draws is shown.
pub fn one_pane(s: &Rundr, tab: &Tab) -> Option<String> {
    if s.narrow.width() <= 0.0 || (tab.zoomed.is_some() && s.tree_root(tab).id != tab.root.id) {
        return None;
    }
    let room = if s.side_state().is_open() && !s.narrow.is_narrow() { s.side_widths().terminal } else { s.narrow.width() - s.sidebar_taken() - MARGIN };
    let widths = rundr_core::narrow::pane_widths(&tab.root, room, s.float_pane(), GAP);
    if widths.len() < 2 {
        return None;
    }
    // Every pane is held at its floor while the floors and the seams fit the room (`slot_size` gives each slot its `min_w`); only when they do not is one pane shown alone.
    if rundr_core::narrow::min_width(&tab.root, s.float_pane(), GAP) <= room {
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
