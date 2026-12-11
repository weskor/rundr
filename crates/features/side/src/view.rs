//! The region as the window draws it: the strip (48 pt: a tab for each open panel, `+` while one is closed, the maximise and close buttons at the end), the card (the same raised card as
//! every pane's, OpenCode's `card_frame`), the divider between the terminals and the panel and the row that holds them. The content of the panel and the terminals' area are the window's:
//! they come in as elements, and what the controls do goes out through [`SideHost`].

use crate::machine::{By, Owner, Tabs};
use crate::resize;
use crate::width::Widths;
use crate::SideHost;
use opencode_ui::palette::Pal;
use opencode_ui::focus::FocusExt as _;
use opencode_ui::style::INSTANT;
use rundr_settings::keys::{Keymap, tip_keys};
use rundr_ui::tokens::{border, motion, radius, space, ty};
use rundr_ui::window::Panel;
use rundr_ui::{card, pane};
use rune::{Color, Drag, El, Icon, Phase, Transition, Tx, col, el, icon, row, text};

/// The card's key: the keyboard is put on it (`Tx::focus`) when the panel is asked to take it.
pub const CARD: &str = "side-card";

/// What a panel's tab and its titlebar button say of it.
pub struct TabDesc {
    pub panel: Panel,
    pub label: String,
    /// A count after the label (the changed files).
    pub count: Option<String>,
    /// The tab's tooltip.
    pub tip: String,
    /// The command whose keys the tooltip shows.
    pub command: &'static str,
    pub glyph: &'static Icon,
    /// A note or a question sent to an agent from this window was answered and the person has not looked: a 7 pt dot after the label.
    pub dot: bool,
}

/// Everything the strip is drawn from.
pub struct Strip<'a> {
    pub tabs: &'a [TabDesc],
    pub open: Tabs,
    /// Who has the keyboard: the front tab's label is in the base ink while the panel has it, muted while it does not (OpenCode's resting label).
    pub owner: Owner,
    /// The panel to offer behind `+`, while one is closed.
    pub add: Option<&'a TabDesc>,
    /// An agent of the space shows something: the Agent tab is in the strip even before the region holds it (pressing it brings it in).
    pub agent: bool,
    /// Maximised, and by whom: a window too narrow to restore has no restore button.
    pub maximised: Option<By>,
    pub keymap: &'a Keymap,
}

fn ghost(p: &'static Pal, key: &str, glyph: &'static Icon, label: &str) -> El {
    let b = el()
        .key(key.to_owned())
        .size(space::H_CONTROL, space::H_CONTROL)
        .radius(radius::CONTROL)
        .center()
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label(label.to_owned())
        .child(icon(glyph, space::ICON).color(p.icon_muted));
    rundr_ui::buttons::leaves_keys(b)
}

fn tab<H: SideHost>(p: &'static Pal, s: &Strip, d: &TabDesc) -> El {
    let front = s.open.front == d.panel;
    let lit = front && s.owner == Owner::Panel;
    let panel = d.panel;
    // 20 pt drawn, 24 pt to hit (`slot_button`).
    let close = rundr_ui::widgets::slot_button(rundr_ui::theme::kit(p.dark), &rune_theme_opencode::icons::XMARK_SMALL)
        .key(format!("side-tab-close-{}", d.panel.word()))
        .label(format!("Close {}", d.label))
        .on_press(move |h: &mut H, tx: &mut Tx| h.side_close_tab(panel, tx));
    let close = rundr_ui::buttons::leaves_keys(close);
    // The front tab always carries its cross; another's shows on hover.
    let close = if front { close } else { motion::reveal(close) };
    let mut label = row().key(format!("side-tab-label-{}", d.panel.word())).gap(space::S3).center_y().min_w(0.0).shrink().child(icon(d.glyph, space::ICON).color(if front { p.icon } else { p.icon_muted }).a11y_hidden()).child(
        text(d.label.clone()).font(ty::UI_MED).color(if lit { p.text } else { p.muted }).single_line().truncate_fade().shrink().min_w(0.0),
    );
    if let Some(count) = &d.count {
        label = label.child(text(count.clone()).font(ty::COUNT).color(p.muted).single_line());
    }
    if d.dot {
        label = label.child(el().key(format!("side-tab-dot-{}", d.panel.word())).size(7.0, 7.0).radius(radius::round(7.0)).fill(p.accent).a11y_hidden());
    }
    let tab = row()
        .key(format!("side-tab-{}", d.panel.word()))
        .h(space::H_CONTROL)
        .pl(space::S4)
        .pr(space::S2)
        .gap(space::S3)
        .center_y()
        .shrink()
        .radius(radius::CONTROL)
        .hover_group()
        .fill(if front { p.layer2 } else { Color::TRANSPARENT })
        .hover(if front { p.layer2 } else { p.hover })
        .hover_motion(INSTANT, INSTANT)
        .role("tab")
        .focus_selected(front)
        .focus_inset(p)
        .on_press(move |h: &mut H, tx: &mut Tx| h.side_select(panel, tx))
        .child(label)
        .child(close);
    tip_keys(s.keymap, tab, &d.tip, Some(d.command))
}

/// The strip: 48 pt, 12 in from each side, the tabs, `+`, and at the end the maximise or restore button and the close button.
pub fn strip<H: SideHost>(p: &'static Pal, s: &Strip) -> El {
    let mut tabs = row().key("side-tabs").gap(space::S2).center_y().min_w(0.0).shrink();
    for d in s.tabs.iter().filter(|d| s.open.has(d.panel) || (s.agent && d.panel == Panel::Agent)) {
        tabs = tabs.child(tab::<H>(p, s, d));
    }
    let mut bar = row().key("side-strip").w_full().h(space::H_BAR).pl(space::S5).pr(space::S5).gap(space::S4).center_y().child(tabs);
    if let Some(add) = s.add {
        let panel = add.panel;
        let plus = ghost(p, "side-add", &rune_theme_opencode::icons::PLUS, &format!("Open {}", add.label)).on_press(move |h: &mut H, tx: &mut Tx| h.side_show(panel, tx));
        bar = bar.child(tip_keys(s.keymap, plus, &format!("Open {}", add.label), Some(add.command)));
    }
    // A double press on the strip's empty part maximises or restores, as a double press on a header does in other apps; the tabs and buttons take their own presses.
    bar = bar.child(el().key("side-strip-space").grow(1.0).h_full().on_background_press(|h: &mut H, tx: &mut Tx| h.side_pressed(tx)).on_double_press(|h: &mut H, tx: &mut Tx| h.side_maximise(tx)));
    if s.maximised != Some(By::Narrow) {
        let (glyph, label) = if s.maximised.is_some() { (&rune_theme_opencode::icons::COLLAPSE, "Restore the terminals beside the panel") } else { (&rune_theme_opencode::icons::EXPAND, "Maximize the panel") };
        let button = ghost(p, "side-maximise", glyph, label).on_press(|h: &mut H, tx: &mut Tx| h.side_maximise(tx));
        bar = bar.child(tip_keys(s.keymap, button, label, Some("side.maximize")));
    }
    let close = ghost(p, "side-close", &rundr_ui::icons::PANEL_RIGHT, "Close the side panel").on_press(|h: &mut H, tx: &mut Tx| h.side_close(tx));
    bar.child(tip_keys(s.keymap, close, "Close the side panel", Some("side.close")))
}

/// The card: the strip over a hairline over the panel's content. It draws no ring of its own, as OpenCode's `#review-panel` does not: its content takes the focus itself (the diff's cursor row, a
/// tree), a ring on the card would be painted under that content's own ground, and a partial ring is worse than none. That the keyboard is here is told by the strip's front tab (its label is in
/// the base ink, and muted while a terminal has the keyboard) and by the terminals' headers, which go faint (`views::main_area`).
pub fn card_of<H: SideHost>(p: &'static Pal, strip: El, content: El) -> El {
    card::raised(p)
        .key(CARD)
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .focusable(true)
        .tab_index(-1)
        .no_focus_ring()
        .on_background_press(|h: &mut H, tx: &mut Tx| h.side_pressed(tx))
        .on_focus_within_change(|h: &mut H, within: bool, tx: &mut Tx| {
            if within {
                h.side_pressed(tx);
            }
        })
        .on_layout_tx(|h: &mut H, r: [f32; 4], _tx: &mut Tx| h.side_laid(r[2]))
        .child(rundr_ui::motion::instant(card::clipped(col()).child(strip).child(border::rule_h(p.border).key("side-strip-rule")).child(content)))
}

/// The panel with nothing beside it: the whole main area, `INSET` from the sidebar, the right edge and the bottom.
pub fn maximised(p: &'static Pal, card: El) -> El {
    card::area("side", p).child(card)
}

/// The divider: `SEAM` wide, a resize cursor, a line along it while it is dragged. A press, a move and a release are the gesture's events; the stored width and the terminals' width at the press are what the
/// drag starts from.
fn divider<H: SideHost>(p: &'static Pal, widths: &Widths, stored: Option<f32>, dragging: bool) -> El {
    let from = widths.terminal;
    pane::seam(p, "side-divider".to_owned(), true, dragging, true).on_drag(move |h: &mut H, d: &mut Drag, tx: &mut Tx| {
        // The terminals follow the pointer at once, not on a spring.
        tx.instant();
        h.side_drag(
            match d.phase {
                Phase::Down => resize::Event::Down { size: from, stored, clicks: d.clicks },
                Phase::Move => resize::Event::Move { by: d.dx },
                Phase::Up => resize::Event::Up { cancelled: d.cancelled() },
            },
            tx,
        );
    })
}

/// The main area with the region open: the terminals' area `terminal` (already `INSET` from the sidebar and not from the divider), the divider, and the panel's card in what is left.
pub fn row_of<H: SideHost>(p: &'static Pal, motion_in: Transition, terminal: El, card: El, widths: &Widths, stored: Option<f32>, dragging: bool) -> El {
    let terminals = col().key("side-terminals").w(widths.terminal + space::INSET).h_full().min_w(0.0).child(terminal);
    let panel = col().key("side-slot").grow(1.0).min_w(0.0).h_full().pr(space::INSET).pb(space::INSET).child(rundr_ui::motion::animated(card.transition(motion_in), rundr_ui::motion::Reason::SidePanel));
    row().key("side-row").w_full().grow(1.0).h_full().min_w(0.0).min_h(0.0).child(terminals).child(divider::<H>(p, widths, stored, dragging)).child(panel)
}
