//! The agents under a rule, with a scroll of their own: a head with the sort (shown on hover), a head per status group (neutral: a count, no colour on the words, and for a folded group
//! the dot of its most urgent member) and a row each.
//!
//! An agent's row is the space's anatomy: the program's icon, the name (what the agent is doing: its own title, a tab's name only when a person named it, else its program; the space is the faint span after it
//! unless the row is under that space's head), and at the end its state, always `agent_mark`. The age is the row's action on hover (and in the tooltip), the chevron shows on hover and
//! while the activity is open.

use super::{Ctx, small_action};
use crate::agents::{self, Agent, Sort};
use crate::state::Rundr;
use rune::{El, Tx, col, el, text};
use rundr_ui::agent_mark::AgentState;
use rundr_ui::rows::{Head, Mark, Row};
use rundr_ui::tokens::{self, Ground, Surface, space, ty};
use serde_json::json;
use std::collections::HashMap;

/// What the section is besides its rows: the rule (6 pt over and under its 1 pt line) and the 28 pt head.
const CHROME: f32 = 2.0 * space::S3 + tokens::border::LINE + space::H_CONTROL;

/// The agents under a rule, a block at the bottom of the column: the head with the sort, then a group head and its rows each. `above` is what the spaces (head and list) take of the column.
/// The block is 46 % of the column (180 to 560 pt) so its head stands still while agents come and go; its rows are counted (`used`, as the spaces' are) and when they need more it is as tall as they
/// do, up to what the spaces leave. The room the spaces do not use is above it.
pub(super) fn section(cx: &Ctx, above: f32) -> El {
    let (s, k) = (cx.s, cx.k);
    let c = tokens::colors(k.dark);
    let by_priority = s.tracker.sort == Sort::Priority;
    let label = if by_priority { "Sorted by priority; press to group by space" } else { "Grouped by space; press to sort by priority" };
    let sort = small_action(k, if by_priority { &rundr_ui::icons::CLOCK } else { &rundr_ui::icons::LAYERS }, label, "agents-sort", |s: &mut Rundr, _tx: &mut Tx| {
        s.tracker.sort = if s.tracker.sort == Sort::Priority { Sort::Grouped } else { Sort::Priority };
        s.save_tracker();
    });
    let sort = rundr_ui::widgets::tip(sort, if by_priority { "Sorted by priority" } else { "Grouped by space" });
    let head = Head::new("agents-head", "Agents").action(sort).build(k);
    let arranged = agents::arrange(&s.tracker, cx.agents, cx.kids);
    let listed: HashMap<&str, &str> = cx.agents.iter().map(|a| (a.address.as_str(), a.status.as_str())).collect();
    let labels: Vec<String> = arranged.list.iter().map(|a| label_of(cx.s, a)).collect();
    let spaces_and_labels: Vec<(&str, &str)> = arranged.list.iter().zip(&labels).map(|(a, l)| (a.space_name.as_str(), l.as_str())).collect();
    let details = agents::details(&spaces_and_labels);
    let mut rows: Vec<El> = Vec::new();
    let mut used = 0.0;
    for g in &arranged.groups {
        let folded = s.folded_agents.contains(&g.id);
        let members = g.members.iter().map(|i| &arranged.list[*i]);
        let words: Vec<&'static str> = members.map(|a| agents::family_status(&s.tracker, a, cx.kids, &listed)).collect();
        rows.push(group_header(cx, g, folded, by_priority, &words));
        used += space::H_SMALL;
        if folded {
            continue;
        }
        let pinned = g.id == "pinned";
        for i in &g.members {
            let a = &arranged.list[*i];
            let (mut group, height) = agent_row(cx, a, &labels[*i], details[*i].as_deref(), by_priority || pinned, &listed);
            rows.append(&mut group);
            used += height;
        }
    }
    let rule = col().key("agents-rule").w_full().px(space::INSET).py(space::S3).child(tokens::border::line_h(c.border_muted).key("agents-divider"));
    let block = (cx.column * 0.46).clamp(180.0, 560.0);
    let section = col().key("agents").w_full().min_h(0.0).child(rule).child(head);
    // Nothing running: the head and one faint line in the block. Otherwise the list scrolls in it.
    if rows.is_empty() {
        return section.h(block.min(cx.column - above).max(CHROME + space::S4)).child(rundr_ui::rows::empty_line(k, "agents-none", "No agents running"));
    }
    let height = block.max(CHROME + used + space::S4).min(cx.column - above).max(CHROME + space::S4);
    section.h(height).child(super::scroll_list(k, "agents-list", "Agents", space::INSET, false, rows))
}

/// What the agent is doing: the terminal's own title first, a tab's name only when a person named the tab, the program last (`titles::agent_label`).
pub(in crate::views) fn label_of(s: &Rundr, a: &Agent) -> String {
    let tab = s.model.space(&a.space).and_then(|sp| sp.tabs.iter().find(|t| t.id == a.tab).map(|t| (t.name(), rundr_core::model::Model::tab_name(sp, t))));
    let (stored, shown) = tab.unwrap_or_default();
    let rec = s.live.get(&a.address);
    let program = rec.map(|r| &r["program"]);
    let title = rec.and_then(|r| r["title"].as_str()).map(crate::titles::shown_title).unwrap_or_default();
    crate::titles::agent_label(&stored, &shown, program.and_then(|p| p["name"].as_str()), program.and_then(|p| p["key"].as_str()), title, crate::titles::ROW)
}

/// A group's head: its name in the one muted ink, how many (always in the priority list, else only folded), folding it; folded, the dot of its most urgent member.
fn group_header(cx: &Ctx, g: &agents::Group, folded: bool, by_priority: bool, words: &[&'static str]) -> El {
    let k = cx.k;
    let mut head = Head::new(format!("agents-group-{}", g.id), g.label.clone()).folded(folded).sub().pressable().inset(space::S4);
    if by_priority || folded {
        head = head.count(g.members.len());
    }
    if let (true, Some(word @ ("blocked" | "done"))) = (folded && !by_priority, agents::top_status(words.iter().copied())) {
        head = head.state(AgentState::from_word(word).unwrap_or(AgentState::Idle));
    }
    let id = g.id.clone();
    head.build(k).label(format!("{} {}", g.label, g.members.len())).on_press(move |s: &mut Rundr| {
        if !s.folded_agents.remove(&id) {
            s.folded_agents.insert(id.clone());
        }
    })
}

/// One agent: its program's icon, its name, and its state; its sub-agents hang under it in a card. Pressing it shows its terminal. The name is what the agent is doing (its own title, a tab a person named, else its program), so two agents of one space read differently; without a space head above it (`full`: by priority, pinned) the space is the faint span after it.
fn agent_row(cx: &Ctx, a: &Agent, label: &str, detail: Option<&str>, full: bool, listed: &HashMap<&str, &str>) -> (Vec<El>, f32) {
    let (s, k) = (cx.s, cx.k);
    let c = tokens::colors(k.dark);
    let rec = s.live.get(&a.address);
    let program = rec.map(|r| &r["program"]);
    let lead = match program.and_then(|p| p["icon"].as_str()) {
        Some(icon) => crate::views::program_icon(s, k, icon, program.is_none_or(|p| p["tint"] != false), space::ICON, c.text),
        None => el().size(space::ICON, space::ICON),
    };
    let status = agents::family_status(&s.tracker, a, cx.kids, listed);
    let idle = a.status == "idle" && !a.focused;
    let program_name = program.and_then(|p| p["name"].as_str());
    // The row is the task and, outside a space's head, the faint space; the program is in the tooltip.
    let name = detail.map(str::to_owned).or_else(|| program_name.filter(|p| !p.is_empty()).map(str::to_owned)).unwrap_or_else(|| label.to_owned());
    let row_words = full.then(|| a.space_name.clone());
    let said_words = [Some(a.space_name.as_str()), program_name.filter(|p| !p.is_empty())].into_iter().flatten().collect::<Vec<_>>().join(" \u{b7} ");
    let since = s.tracker.since(&a.address);
    let age = (since > 0).then(|| rundr_core::model::now_ms().saturating_sub(since));
    let marked = rundr_feature_automations_ui::autos_mark_words(s, &a.address);
    let mark = match status {
        "working" | "blocked" | "done" => Mark::State(AgentState::from_word(status).unwrap_or(AgentState::Idle)),
        // A message an automation holds for this agent (Hold for me): the mark, in the ring's place.
        "idle" if marked.is_some() => Mark::Glyph(&rundr_ui::icons::CLOCK, c.warning),
        "idle" => Mark::State(AgentState::Idle),
        _ => Mark::None,
    };
    let unfold = crate::views::activity::unfold(s, k, cx.kids, &a.address, &a.pane);
    let unfolds = unfold.is_some();
    let mut r = Row::new(format!("ag-{}", a.address), name.clone()).lead(lead).selected(a.focused).quiet(idle).mark(mark);
    if let Some(words) = &row_words {
        r = r.detail(words.clone());
    }
    if let Some(ms) = age {
        r = r.action_time(text(rundr_ui::when::short(ms)).key("age").font(ty::UI_SMALL_TNUM).color(c.muted_on(Surface::Hover, Ground::Deep)).single_line());
    }
    let mut card = None;
    if let Some(u) = unfold {
        r = r.chevron(u.chevron, u.card.is_some());
        card = u.card;
    }
    let pane = a.pane.clone();
    let machine = a.address.split_once('/').map(|(m, _)| m.to_owned());

    let said = format!("{}{}", status, if status == "blocked" { ": needs you" } else { "" });
    let tip = [Some(name.clone()), Some(said_words), Some(said), age.map(|ms| format!("{} in this state", rundr_ui::when::duration(ms))), machine.map(|m| format!("on {m}")), rundr_feature_ports::tip_line(s, &a.address), marked].into_iter().flatten().collect::<Vec<_>>().join("\n");
    let e = r.build(k).label(format!("{name} {status}")).on_press(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", json!({ "pane": pane }), tx));
    // → opens the row's activity and ← closes it (the chevron is the pointer's way: it is not a Tab stop).
    let e = if unfolds {
        {
            let address = a.address.clone();
            e.on_key(move |s: &mut Rundr, ev: &rune::KeyEvent, _tx: &mut Tx| {
                let wanted = match ev.key {
                    rune::Key::Right => true,
                    rune::Key::Left => false,
                    _ => return false,
                };
                if s.activity_open(&address) != wanted {
                    s.toggle_activity(&address);
                }
                true
            })
        }
    } else {
        e
    };
    let mut out = vec![agent_menu(rundr_ui::widgets::tip_row(e, &tip), a.address.clone())];
    let height = space::H_CONTROL + card.as_ref().map_or(0.0, |c| c.1);
    out.extend(card.map(|c| c.0));
    (out, height)
}

/// An agent's right-click menu (`menus::agent`).
fn agent_menu(e: El, address: String) -> El {
    e.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| crate::menus::agent(s, &address, [press.x, press.y], tx))
}

