//! The main area with the side region: the terminals' area and the panel's card side by side (`rundr_feature_side::view`), or the panel alone while it is maximised.

use crate::state::Rundr;
use rundr_feature_side::machine::{By, State};
use rundr_feature_side::view::{self as region, Strip, TabDesc, Views};
use rundr_ui::tokens::{motion, space};
use rundr_ui::window::Panel;
use rune::{Cx, El, Transition, SpringPair};
use rune_kit::Kit;

/// What a panel's tab and its titlebar button say of it: Changes carries the count of its files left to view and has the request in its tooltip; Files its name.
pub(crate) fn describe(s: &Rundr, panel: Panel, space: &str) -> TabDesc {
    match panel {
        Panel::Changes => {
            let tip = crate::change::request::said(s, space, "Changes");
            // The files left to view: the count is the review's own measure, and the tooltip says what it counts.
            let files = s.change_figure(space).map(|t| rundr_change::count::FileCount::of_tally(&t));
            let count = files.as_ref().and_then(|c| c.tab());
            let tip = files.and_then(|c| c.tab_tip()).map_or(tip.clone(), |n| format!("{tip}\n{n}"));
            // A dot while an agent answered a note or a question and nothing has looked at the answer yet.
            TabDesc { panel, label: "Changes".to_owned(), count, tip, command: "change.open", glyph: &rune_theme_opencode::icons::REVIEW, dot: s.sends.any_unseen() }
        }
        Panel::Files => TabDesc { panel, label: "Files".to_owned(), count: None, tip: "The files of this space".to_owned(), command: "files.open", glyph: &rune_theme_opencode::icons::FILETREE, dot: false },
        // The dot: something an agent showed that nobody looked at (the panel never opens by itself).
        Panel::Agent => TabDesc { panel, label: "Agent".to_owned(), count: None, tip: "What the agents of this space show and ask".to_owned(), command: "agent.open", glyph: &rune_theme_opencode::icons::COMMENT, dot: rundr_feature_agent_panel::unread(s, space) },
    }
}

/// The main area under the titlebar: the selected space's terminals, with its side region beside them or in their place.
pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) -> El {
    let state = s.side_state();
    let (Some(tabs), Some(space)) = (state.tabs(), s.model.active.as_deref()) else { return rundr_ui::region::terminals(crate::views::main_area::build(s, cx, k, space::INSET)) };
    let p = rundr_ui::theme::pal(k.dark);
    let descs: Vec<TabDesc> = Panel::ALL.into_iter().map(|panel| describe(s, panel, space)).collect();
    let content = match tabs.front {
        Panel::Changes => crate::change::frame::content(s, cx, k, layer),
        Panel::Files => rundr_feature_files::view::content(s, cx, k, layer),
        Panel::Agent => rundr_feature_agent_panel::view::content(s, k),
    };
    let maximised = match state {
        State::Maximised { by, .. } => Some(by),
        _ => None,
    };
    let remote = s.change_is_remote(space);
    let add = tabs.closed().filter(|panel| !(*panel == Panel::Files && remote)).map(|panel| &descs[Panel::ALL.iter().position(|p| *p == panel).unwrap_or(0)]);
    // A view pressed while another tab is in front brings Changes in front with it.
    let press = |s: &mut Rundr, mode: &'static str, tx: &mut rune::Tx| {
        rundr_feature_side::SideHost::side_select(s, Panel::Changes, tx);
        s.run("change.mode", serde_json::json!({ "mode": mode }), tx);
    };
    let views = Views { items: crate::change::header::items(s, space), press };
    let strip = region::strip::<Rundr>(p, Strip { width: s.side.panel_w, views, tabs: &descs, open: tabs, owner: state.owner(), add, agent: rundr_feature_agent_panel::available(s, space), maximised, trail: (tabs.front == Panel::Changes).then(|| crate::change::header::trail(s, space)), keymap: &s.keys.map });
    let card = rundr_ui::region::wrap("side", rundr_ui::region::Fill::Grow, region::card_of::<Rundr>(p, strip, content));
    if matches!(maximised, Some(By::Person | By::Narrow)) {
        return region::maximised(p, card);
    }
    // The terminals are told their new width once, where the layout lands: the card slides in on the panel spring and the terminals' column does not move with it.
    let enter = rundr_ui::motion::transition(Transition::opacity().springs(SpringPair::new(motion::PANEL, motion::PANEL)));
    let terminals = rundr_ui::region::terminals(crate::views::main_area::build(s, cx, k, 0.0));
    region::row_of::<Rundr>(p, enter, terminals, card, &s.side_widths(), s.side_stored_width(), s.side.resize.dragging())
}
