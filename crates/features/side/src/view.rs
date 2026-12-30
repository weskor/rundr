//! The region as the window draws it: the strip (48 pt: a tab for each open panel, `+` while one is closed, the maximise and close buttons at the end), the card (the same raised card as
//! every pane's, OpenCode's `card_frame`), the divider between the terminals and the panel and the row that holds them. The content of the panel and the terminals' area are the window's:
//! they come in as elements, and what the controls do goes out through [`SideHost`].

use crate::machine::{By, Owner, Tabs};
use crate::resize;
use crate::width::Widths;
use crate::SideHost;
use opencode_ui::palette::Pal;
use opencode_ui::style::INSTANT;
use rundr_settings::keys::{Keymap, tip_keys};
use rundr_ui::tokens::{border, radius, space, ty};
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

/// One view of the change: Review, Walkthrough or Overview. Each is a tab of the strip while the region holds Changes, whichever tab is in front.
pub struct ViewTab {
    /// What a press names, and the element's key (`tab-<name>`).
    pub mode: &'static str,
    pub name: String,
    /// What follows the name when the strip has the room: `2/4`, `7`, `!565`.
    pub count: Option<String>,
    pub glyph: &'static Icon,
    /// The tooltip, with the key: `Review (1)`.
    pub tip: String,
    /// Something here was not looked at yet.
    pub dot: bool,
    /// It is the view Changes shows (and the tab in front, while Changes is).
    pub active: bool,
    pub enabled: bool,
}

/// The views of Changes and what a press on one does.
pub struct Views<H> {
    pub items: Vec<ViewTab>,
    pub press: fn(&mut H, &'static str, &mut Tx),
}

/// Everything the strip is drawn from.
pub struct Strip<'a, H> {
    /// How wide the card is (0: not laid out yet).
    pub width: f32,
    /// What stands for Changes in the strip.
    pub views: Views<H>,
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
    /// What the panel in front puts at the strip's end, before the maximise button (the change's `⋯` menu), and how wide it is.
    pub trail: Option<(El, f32)>,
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

/// How the strip gives way as the card narrows, the richest first: whether the counts are shown, whether the views are icons, whether the other tabs are. The views' names go last: they are
/// what the panel shows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Form {
    counts: bool,
    views: bool,
    others: bool,
}

const FORMS: [Form; 4] = [
    Form { counts: true, views: false, others: false },
    Form { counts: false, views: false, others: false },
    Form { counts: false, views: false, others: true },
    Form { counts: false, views: true, others: true },
];

/// The first of [`FORMS`] whose tabs, as wide as `need` says, fit `room`; the leanest where none does.
fn form(room: f32, need: impl Fn(Form) -> f32) -> Form {
    FORMS.into_iter().find(|f| need(*f) <= room).unwrap_or(FORMS[FORMS.len() - 1])
}

/// What a tab says, and whether it is on: the anatomy every tab of the strip shares.
struct Face<'a> {
    name: &'a str,
    count: Option<&'a str>,
    glyph: &'static Icon,
    dot: bool,
    front: bool,
    /// Its name is not drawn: the icon stands for it.
    icon: bool,
    enabled: bool,
}

const TAB_PAD: f32 = 10.0;
const DOT: f32 = 7.0;

/// How wide a tab is: `cross` of its own or not. Every name is in the one weight, so a tab is as wide on as off.
fn face_w(f: &Face, cross: bool) -> f32 {
    let words = |style, w: &str| rune::text::measure(w, &[], style, None).0;
    let mut w = 2.0 * TAB_PAD + if f.icon { space::ICON } else { words(ty::UI_MED, f.name) };
    w += f.count.map_or(0.0, |c| space::S3 + words(ty::COUNT, c));
    w += if f.dot { space::S3 + DOT } else { 0.0 };
    // The cross brings its own inset to the tab's end.
    w + if cross { space::S3 + space::HIT + space::S2 - TAB_PAD } else { 0.0 }
}

fn face(p: &'static Pal, f: &Face, lit: bool, cross: Option<El>) -> El {
    let ink = if !f.enabled && !f.front { p.faint } else if f.front && lit { p.text } else { p.muted };
    let mut tab = row()
        .h(space::H_CONTROL)
        .pl(TAB_PAD)
        .pr(if cross.is_some() { space::S2 } else { TAB_PAD })
        .gap(space::S3)
        .center_y()
        .radius(radius::CONTROL)
        .fill(if f.front { p.layer2 } else { Color::TRANSPARENT })
        .hover(if f.front { p.layer2 } else { p.hover })
        .hover_motion(INSTANT, INSTANT)
        .role("tab")
        .label(f.name.to_owned())
        .focus_selected(f.front);
    tab = if f.icon {
        tab.child(icon(f.glyph, space::ICON).color(if f.front { p.icon } else if f.enabled { p.icon_muted } else { p.faint }).a11y_hidden())
    } else {
        tab.child(text(f.name.to_owned()).font(ty::UI_MED).color(ink).single_line().key("name"))
    };
    if let Some(count) = f.count {
        tab = tab.child(text(count.to_owned()).font(ty::COUNT).color(p.muted).single_line().key("count"));
    }
    if f.dot {
        tab = tab.child(el().key("dot").size(DOT, DOT).radius(radius::round(DOT)).fill(p.accent).a11y_hidden());
    }
    tab.children(cross)
}

/// Files or Agent in the strip. Only the tab in front has a cross: the views of Changes have none, being three tabs of one panel.
fn tab<H: SideHost>(p: &'static Pal, s: &Strip<H>, d: &TabDesc, f: &Face) -> El {
    let panel = d.panel;
    // 20 pt drawn, 24 pt to hit (`slot_button`).
    let cross = f.front.then(|| {
        let close = rundr_ui::widgets::slot_button(rundr_ui::theme::kit(p.dark), &rune_theme_opencode::icons::XMARK_SMALL)
            .key(format!("side-tab-close-{}", panel.word()))
            .label(format!("Close {}", d.label))
            .on_press(move |h: &mut H, tx: &mut Tx| h.side_close_tab(panel, tx));
        rundr_ui::buttons::leaves_keys(close)
    });
    let tab = face(p, f, s.owner == Owner::Panel, cross).key(format!("side-tab-{}", panel.word())).on_press(move |h: &mut H, tx: &mut Tx| h.side_select(panel, tx));
    let tab = rundr_ui::buttons::member(tab, p);
    tip_keys(s.keymap, tab, &d.tip, Some(d.command))
}

/// A view of Changes in the strip. One that cannot be used says why in its tooltip.
fn view<H: SideHost>(p: &'static Pal, s: &Strip<H>, v: &ViewTab, f: &Face) -> El {
    let (mode, press) = (v.mode, s.views.press);
    let tab = face(p, f, s.owner == Owner::Panel, None).key(format!("tab-{mode}")).help(v.tip.clone());
    if v.enabled { rundr_ui::buttons::member(tab.on_press(move |h: &mut H, tx: &mut Tx| press(h, mode, tx)), p) } else { tab.inert() }
}

/// The strip: `H_STRIP` high, 12 in from each side, the tabs (for Changes its three views), `+`, and at the end what the front panel has there and the maximise or restore button.
pub fn strip<H: SideHost>(p: &'static Pal, mut s: Strip<H>) -> El {
    let trail = s.trail.take();
    let s = &s;
    let open: Vec<&TabDesc> = s.tabs.iter().filter(|d| d.panel != Panel::Changes && (s.open.has(d.panel) || (s.agent && d.panel == Panel::Agent))).collect();
    let views: &[ViewTab] = if s.open.has(Panel::Changes) { &s.views.items } else { &[] };
    let in_front = s.open.front == Panel::Changes;
    let of_view = |v, f: Form| {
        let v: &ViewTab = v;
        Face { name: &v.name, count: v.count.as_deref().filter(|_| f.counts), glyph: v.glyph, dot: v.dot, front: in_front && v.active, icon: f.views, enabled: v.enabled }
    };
    let of_tab = |d, f: Form| {
        let d: &TabDesc = d;
        Face { name: &d.label, count: d.count.as_deref().filter(|_| f.counts), glyph: d.glyph, dot: d.dot, front: s.open.front == d.panel, icon: f.others, enabled: true }
    };
    // The insets, and the buttons after the tabs with the gap before each (the empty part between them has one too).
    let buttons = usize::from(s.add.is_some()) + usize::from(s.maximised != Some(By::Narrow));
    let fixed = 2.0 * space::S5 + buttons as f32 * (space::H_CONTROL + space::S4) + space::S4 + trail.as_ref().map_or(0.0, |(_, w)| w + space::S4);
    let form = if s.width <= 0.0 {
        FORMS[0]
    } else {
        form(s.width - fixed, |f| {
            let tabs = views.iter().map(|v| face_w(&of_view(v, f), false)).chain(open.iter().map(|d| of_tab(d, f)).map(|t| face_w(&t, t.front)));
            tabs.map(|w| w + space::S2).sum::<f32>()
        })
    };
    let tabs = row().key("side-tabs").gap(space::S2).center_y();
    let tabs = tabs.children(views.iter().map(|v| view(p, s, v, &of_view(v, form)))).children(open.iter().map(|d| tab(p, s, d, &of_tab(d, form))));
    let tabs = rundr_ui::roving::tabs(tabs, "Side panel");
    let mut bar = row().key("side-strip").w_full().h(space::H_STRIP).pl(space::S5).pr(space::S5).gap(space::S4).center_y().child(tabs);
    if let Some(add) = s.add {
        let panel = add.panel;
        let plus = ghost(p, "side-add", &rune_theme_opencode::icons::PLUS, &format!("Open {}", add.label)).on_press(move |h: &mut H, tx: &mut Tx| h.side_show(panel, tx));
        bar = bar.child(tip_keys(s.keymap, plus, &format!("Open {}", add.label), Some(add.command)));
    }
    // A double press on the strip's empty part maximises or restores, as a double press on a header does in other apps; the tabs and buttons take their own presses.
    bar = bar.child(el().key("side-strip-space").grow(1.0).h_full().on_background_press(|h: &mut H, tx: &mut Tx| h.side_pressed(tx)).on_double_press(|h: &mut H, tx: &mut Tx| h.side_maximise(tx)));
    bar = bar.children(trail.map(|(e, _)| e));
    if s.maximised != Some(By::Narrow) {
        let (glyph, label) = if s.maximised.is_some() { (&rundr_ui::icons::RESTORE, "Restore the terminals beside the panel") } else { (&rundr_ui::icons::MAXIMISE, "Maximize the panel") };
        let button = ghost(p, "side-maximise", glyph, label).on_press(|h: &mut H, tx: &mut Tx| h.side_maximise(tx));
        bar = bar.child(tip_keys(s.keymap, button, label, Some("side.maximize")));
    }
    // Closing the region is the titlebar's: the one button that opens it, in the same corner.
    bar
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

#[cfg(test)]
mod tests {
    use super::form;

    #[test]
    fn the_strip_gives_up_counts_then_the_other_tabs_words_then_the_views_words() {
        let at = |room| {
            let f = form(room, |f| if f.views { 96.0 } else { 240.0 } + if f.counts { 60.0 } else { 0.0 } + if f.others { 40.0 } else { 100.0 });
            (f.counts, f.others, f.views)
        };
        assert_eq!([400.0, 399.0, 340.0, 339.0, 280.0, 279.0, 0.0].map(at), [(true, false, false), (false, false, false), (false, false, false), (false, true, false), (false, true, false), (false, true, true), (false, true, true)]);
    }
}
