//! The agents under a rule, with a scroll of their own: a head with the sort (shown on hover), a head per status group (neutral: a count, no colour on the words, and for a folded group
//! the dot of its most urgent member) and a row each.
//!
//! An agent's row is the space's anatomy: the program's icon, the name (the space's, with the program and what it is doing faint after it in the same run, or, under a space's head, what it
//! is doing), and at the end its state: a danger dot for needs you, the ring spinner for working, an accent dot for done, a faint ring for idle. The age is the row's action on hover (and
//! in the tooltip), the chevron shows on hover and while the activity is open, and the `Needs you` pill is the danger dot and the group's place.

use super::{Ctx, small_action};
use crate::agents::{self, Agent, Sort};
use crate::state::Rundr;
use rune::{El, Tx, col, el, text};
use rundr_ui::rows::{Head, Mark, Row, epoch};
use rundr_ui::tokens::{self, space, ty};
use serde_json::json;
use std::collections::HashMap;

/// The agents under a rule: the head with the sort, then a group head and its rows each.
pub(super) fn section(cx: &Ctx) -> El {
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
    let labels: Vec<String> = arranged.list.iter().map(|a| label_of(cx, a)).collect();
    let spaces_and_labels: Vec<(&str, &str)> = arranged.list.iter().zip(&labels).map(|(a, l)| (a.space_name.as_str(), l.as_str())).collect();
    let details = agents::details(&spaces_and_labels);
    // What the list is made of, for the wash: a changed set of rows (a group folded, an activity opened, an agent come or gone) lands it with its row.
    let mut parts: Vec<String> = Vec::new();
    for g in &arranged.groups {
        let folded = s.folded_agents.contains(&g.id);
        parts.push(format!("{}{folded}", g.id));
        if !folded {
            parts.extend(g.members.iter().map(|i| format!("{}{}", arranged.list[*i].address, s.activity_open(&arranged.list[*i].address))));
        }
    }
    let epoch = epoch(parts.iter().map(String::as_str));
    let mut rows: Vec<El> = Vec::new();
    for g in &arranged.groups {
        let folded = s.folded_agents.contains(&g.id);
        let members = g.members.iter().map(|i| &arranged.list[*i]);
        let words: Vec<&'static str> = members.map(|a| agents::family_status(&s.tracker, a, cx.kids, &listed)).collect();
        rows.push(group_header(cx, g, folded, by_priority, &words));
        if folded {
            continue;
        }
        let pinned = g.id == "pinned";
        for i in &g.members {
            let a = &arranged.list[*i];
            rows.extend(agent_row(cx, a, &labels[*i], details[*i].as_deref(), by_priority || pinned, &listed, epoch));
        }
    }
    let rule = col().key("agents-rule").w_full().px(space::INSET).py(space::S3).child(tokens::border::rule_h(c.border_muted).key("agents-divider"));
    col().key("agents").w_full().h(cx.agents_height).min_h(0.0).child(rule).child(head).child(super::scroll_list(k, "agents-list", space::INSET, false, rows))
}

/// What the agent is doing, as its tab says: the tab's name, or (when that is only the program's) the terminal's own title.
fn label_of(cx: &Ctx, a: &Agent) -> String {
    let s = cx.s;
    let tab_name = s.model.space(&a.space).and_then(|sp| sp.tabs.iter().find(|t| t.id == a.tab).map(|t| rundr_core::model::Model::tab_name(sp, t))).unwrap_or_default();
    let rec = s.live.get(&a.address);
    let program = rec.map(|r| &r["program"]);
    let title = rec.and_then(|r| r["title"].as_str()).map(crate::titles::shown_title).unwrap_or_default();
    crate::titles::tab_title(&tab_name, program.and_then(|p| p["name"].as_str()), program.and_then(|p| p["key"].as_str()), title)
}

/// A group's head: its name in the one muted ink, how many (always in the priority list, else only folded), folding it; folded, the dot of its most urgent member.
fn group_header(cx: &Ctx, g: &agents::Group, folded: bool, by_priority: bool, words: &[&'static str]) -> El {
    let (k, st) = (cx.k, cx.st);
    let mut head = Head::new(format!("agents-group-{}", g.id), g.label.clone()).folded(folded).pressable().inset(space::S4);
    if by_priority || folded {
        head = head.count(g.members.len());
    }
    if folded && !by_priority {
        match agents::top_status(words.iter().copied()) {
            Some("blocked") => head = head.dot(st.blocked),
            Some("done") => head = head.dot(st.done),
            _ => {}
        }
    }
    let id = g.id.clone();
    head.build(k).label(format!("{} {}", g.label, g.members.len())).on_press(move |s: &mut Rundr| {
        if !s.folded_agents.remove(&id) {
            s.folded_agents.insert(id.clone());
        }
    })
}

/// One agent: its program's icon, its name, and its state; its sub-agents hang under it in a card. Pressing it shows its terminal. Without a space head above it (`full`: by priority,
/// pinned) the name is its space's and the faint words after it say which program and what it is doing; under a space's head the space goes without saying, and the name is what it is doing.
fn agent_row(cx: &Ctx, a: &Agent, label: &str, detail: Option<&str>, full: bool, listed: &HashMap<&str, &str>, epoch: u64) -> Vec<El> {
    let (s, k, st) = (cx.s, cx.k, cx.st);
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
    // The row is the name and the faint program, nothing else; what the tab says it is doing is in the tooltip.
    let (name, said_words, row_words) = if full {
        (a.space_name.clone(), agents::detail_line(program_name, detail), program_name.filter(|p| !p.is_empty()).map(str::to_owned))
    } else {
        (detail.map(str::to_owned).or_else(|| program_name.filter(|p| !p.is_empty()).map(str::to_owned)).unwrap_or_else(|| label.to_owned()), None, None)
    };
    let since = s.tracker.since(&a.address);
    let age = (since > 0).then(|| rundr_core::model::duration(rundr_core::model::now_ms().saturating_sub(since)));
    let marked = rundr_feature_automations_ui::autos_mark_words(s, &a.address);
    let mark = match status {
        "working" => Mark::Busy,
        "blocked" => Mark::Dot(st.blocked),
        "done" => Mark::Dot(st.done),
        // A message an automation holds for this agent (wait mode): the mark, in the ring's place.
        "idle" if marked.is_some() => Mark::Glyph(&rundr_ui::icons::CLOCK, c.warning),
        "idle" => Mark::Ring(c.icon_faint),
        _ => Mark::None,
    };
    let unfold = crate::views::activity::unfold(s, k, cx.kids, &a.address, &a.pane);
    let mut r = Row::new(format!("ag-{}", a.address), name.clone()).lead(lead).selected(a.focused).quiet(idle).mark(mark).glide("agents", epoch);
    if let Some(words) = &row_words {
        r = r.detail(words.clone());
    }
    if let Some(age) = &age {
        r = r.action(text(age.clone()).key("age").font(ty::COUNT).color(c.faint).single_line());
    }
    let mut card = None;
    if let Some(u) = unfold {
        r = r.chevron(u.chevron, u.card.is_some());
        card = u.card;
    }
    let pane = a.pane.clone();
    let machine = a.address.split_once('/').map(|(m, _)| m.to_owned());

    let said = format!("{}{}", status, if status == "blocked" { ": needs you" } else { "" });
    let tip = [Some(name.clone()), said_words, Some(said), age.map(|t| format!("{t} in this state")), machine.map(|m| format!("on {m}")), marked].into_iter().flatten().collect::<Vec<_>>().join("\n");
    let e = r.build(k).label(format!("{name} {status}")).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", json!({ "pane": pane }), tx));
    let mut out = vec![agent_menu(rundr_ui::widgets::tip(e, &tip), a.address.clone())];
    out.extend(card);
    out
}

/// An agent's right-click menu (`menus::agent`).
fn agent_menu(e: El, address: String) -> El {
    e.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| crate::menus::agent(s, &address, [press.x, press.y], tx))
}

