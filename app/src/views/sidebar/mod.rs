//! The sidebar, down the window's whole left side with the window's controls over its top strip (herdr-app's layout), in OpenCode's row: the strip, the spaces (a row each, worktrees
//! nested under their main checkout's, a head per machine once there is more than one), the agents under a rule with a scroll of their own (Needs you, Done, Working, Idle) and the
//! footer (Automations, Settings, Add machine). It collapses to a rail of avatars with their status dots, and its right edge drags to resize.
//!
//! Every list is one anatomy, `rundr_ui::rows::Row`: 28 pt, a 16 pt lead, a name that fades at the cut, one trailing mark (a 7x7 dot, the ring spinner or one count), and the selected
//! row's wash is under the row. Whatever else a row said is revealed on hover in the mark's place, or is in its tooltip and menu.

mod agents;
pub(super) use agents::label_of;
mod footer;
mod spaces;

use crate::agents::{Agent, Kid};
use rundr_forge::space_requests::Request;
use crate::state::{RAIL_BELOW, Rundr, SIDEBAR_MIN};
use rundr_settings::space_colors;
use rune::{Cursor, Cx, Drag, El, Phase, Tx, col, el, row};
use rundr_ui::tokens::{self, space};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit};
use serde_json::Value;
use std::collections::HashMap;

/// What every row of one build is drawn from: the state, the kit, the agents and sub-agents (once).
pub(super) struct Ctx<'a> {
    s: &'a Rundr,
    k: &'a Kit,
    agents: &'a [Agent],
    kids: &'a [Kid],
    /// Each space's colour (`space_colors::assign`) and the home folder, which names the spaces that have no name.
    colors: &'a space_colors::Colors,
    home: &'a str,
    /// What each space's merge request watcher says, by space id.
    requests: &'a HashMap<String, Request>,
    /// The most urgent state of each space's agents, by space id.
    space_status: &'a HashMap<String, &'static str>,
    /// The column: what is under the top strip and over the footer. The spaces take as much as their rows need up to 45 % of it (`spaces_cap`); the agents stand right under them and
    /// have the rest.
    column: f32,
    spaces_cap: f32,
    /// What tells two spaces of one name apart (`rundr_shell::spaces::twin_notes`), by space id.
    twins: &'a HashMap<String, String>,
}

/// What the footer takes: four 28 pt rows with 6 pt over and under them, and the rule (6 pt over its hairline) over that.
const FOOTER_H: f32 = 4.0 * space::H_CONTROL + 3.0 * space::S3 + tokens::border::HAIR;

/// The sidebar: its top strip (`band` points tall, like the tab strip beside it, with `lights` points of the
/// window's controls at its leading edge), then the spaces, the agents and the footer, or the rail.
pub fn build(s: &Rundr, cx_: &mut Cx<Rundr>, k: &Kit, _layer: &mut Vec<El>, band: f32, lights: f32) -> El {
    let rail = s.rail();
    s.drag.rows_begin();
    let width = s.sidebar_width();
    let home = s.home();
    let names: Vec<String> = s.model.spaces.iter().map(|sp| s.model.space_name(sp, &home)).collect();
    let named: Vec<(&str, &str)> = s.model.spaces.iter().zip(&names).map(|(sp, name)| (sp.id.as_str(), name.as_str())).collect();
    let colors = space_colors::assign(&s.lists.colors.kept, &named);
    let branch = |sp| s.model.space_info(sp).and_then(|i| i.branch.as_deref());
    let folders: Vec<_> = s.model.spaces.iter().zip(&names).map(|(sp, name)| rundr_shell::spaces::Named { id: &sp.id, name, folder: &sp.folder, branch: branch(sp) }).collect();
    let twins = rundr_shell::spaces::twin_notes(&folders);
    let agents = s.agent_rows();
    let kids = s.kids();
    let requests = rundr_forge::space_requests::requests(s.known.live.values().filter(|r| r.live).map(|r| rundr_forge::space_requests::Running { address: &r.address, program: r.foreground.argv.first().map_or("", String::as_str), labels: &r.labels }), &s.requests.found, &s.request_events());
    let space_status = crate::agents::space_words(&agents, &crate::agents::family_words(&agents, &kids, &s.tracker));
    let window_height = cx_.layout_size("window").map_or(700.0, |[_, h]| h) / s.settings.zoom.max(0.01);
    let column = (window_height - band - FOOTER_H - if s.toolbox.updates.offered().is_some() { space::H_CONTROL } else { 0.0 }).max(0.0);
    let cx = Ctx { s, k, agents: &agents, kids: &kids, colors: &colors, home: &home, requests: &requests, space_status: &space_status, column, spaces_cap: (column * 0.45).max(2.0 * space::H_CONTROL), twins: &twins };
    let top = top(s, k, band, rail, lights);
    let body: Vec<El> = if rail {
        vec![spaces::rail_head(&cx, lights > 0.0), spaces::rail_list(&cx), footer::footer(&cx, true)]
    } else {
        let (list, h) = spaces::list(&cx);
        vec![spaces::head(&cx), list, agents::section(&cx, space::H_CONTROL + h), footer::footer(&cx, false)]
    };
    let content = col().key("sidebar-content").w_full().h_full().min_h(0.0).child(top).children(body);
    col().key("sidebar").w(width).h_full().min_h(0.0).fill(tokens::colors(k.dark).deep).child(content)
}

/// The top strip: it moves the window (a double press zooms it) and, where the window's controls are over it
/// (macOS: the traffic lights), leaves them room. It holds the toggle that folds the sidebar to its rail and
/// opens it again, at its trailing edge as in herdr-app; on a rail wide enough only for the traffic lights the
/// toggle is in the head row below (herdr-app unfolds from a button of the list there).
fn top(s: &Rundr, k: &Kit, band: f32, rail: bool, lights: f32) -> El {
    let strip = row().key("sidebar-top").w_full().h(band).center_y().window_drag();
    if rail && lights > 0.0 {
        return strip;
    }
    if rail {
        return strip.center().child(toggle(s, k));
    }
    strip.pr(space::INSET).child(el().grow(1.0)).child(toggle(s, k))
}

/// The button that folds the sidebar to its rail, or opens it again; in a narrow window it opens and closes the drawer.
pub(super) fn toggle(s: &Rundr, k: &Kit) -> El {
    let button = IconButton::new(&rune_kit::shell::SIDEBAR)
        .control_size(ControlSize::Large)
        .variant(IconButtonVariant::GhostMuted)
        .label("Toggle sidebar")
        .on_press(|s: &mut Rundr| s.toggle_sidebar())
        .build(k)
        // Said on the element, not to the kit: the kit lights a button that is expanded, and the open sidebar says it.
        .expanded(if crate::narrow::is(s) { s.narrow.drawer_open() } else { !s.rail() })
        .preserve_focus_on_press(true)
        .key("sidebar-toggle");
    rundr_settings::keys::tip_keys(&s.keys.map, button, "Toggle sidebar", Some("sidebar.toggle"))
}

/// The sidebar's right edge, 2 points inside it and 4 outside: drag to resize; below the rail's
/// threshold it settles on the rail. The 2 inside leave the 24 pt box of an action 4 pt from the edge (`widgets::hit_box`) its whole width. It sits over the main area's edge too, so it's the body's
/// last child, not the sidebar's.
pub fn resize_handle(s: &Rundr) -> El {
    el()
        .key("sidebar-resize")
        .absolute(s.sidebar_width() - 2.0, 0.0)
        .w(6.0)
        .h_full()
        .cursor(Cursor::ResizeColumn)
        .on_drag(|s: &mut Rundr, d: &mut Drag, _tx: &mut Tx| match d.phase {
            Phase::Down => s.drag.sidebar_from = Some(s.sidebar_width()),
            Phase::Move => {
                if let Some(from) = s.drag.sidebar_from {
                    let w = (from + d.dx).clamp(SIDEBAR_MIN, space::W_SIDEBAR_MAX);
                    // Narrower than the threshold it's the rail, whatever the pointer says.
                    s.set_sidebar_width(if w < RAIL_BELOW { w.min(RAIL_BELOW - 1.0) } else { w });
                }
            }
            Phase::Up => {
                s.drag.sidebar_from = None;
                s.finish_sidebar_drag();
            }
        })
}

/// A list with a scroll of its own, `inset` in from the sidebar's edges, named `label` as a group; its rows centred when it is the rail's cells.
fn scroll_list(k: &Kit, key: &'static str, label: &str, inset: f32, center: bool, rows: Vec<El>) -> El {
    // At least 8 pt tall, as the list was with its own 8 pt of bottom padding: a window squeezed short leaves the first row a sliver to press.
    // One Tab stop (`rundr_ui::roving`): ↑ and ↓ move between the rows, Home and End go to the ends, the stop is the selected row.
    let content = rundr_ui::roving::list(col().w_full().px(inset).pb(space::S4).children(rows), label);
    let content = if center { content.items_center() } else { content };
    rundr_ui::scrolls::area(rundr_ui::theme::pal(k.dark), key, rundr_ui::scrolls::Cue::Side, col().w_full().grow(1.0).min_h(space::S4), content)
}

/// A sidebar section's `+`-style action: 20 pt drawn, 24 pt to hit (`slot_button`), shown on hover and focus (`Row::action`, `Head::action`).
fn small_action(k: &Kit, glyph: &'static rune::Icon, label: &str, key: &str, on_press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
    rundr_ui::widgets::slot_button(k, glyph).key(key.to_owned()).focusable(true).press_on_return().preserve_focus_on_press(true).label(label.to_owned()).on_press(on_press)
}

/// The command `name` with no arguments.
fn run(name: &'static str) -> impl Fn(&mut Rundr, &mut Tx) + 'static {
    move |s: &mut Rundr, tx: &mut Tx| s.run(name, Value::Null, tx)
}
