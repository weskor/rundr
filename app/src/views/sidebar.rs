//! The sidebar: spaces (herdr-app's spaces mod: avatar, branch, drag to reorder, a header
//! per machine) over the agents list (its agents mod: Needs you, Done, Working and Idle, or
//! grouped by space; pins; sub-agents under their parent). It collapses to a rail of numbers
//! and status marks, and its right edge drags to resize.

use super::data::{self, MachineGroup};
use crate::agents::{self, Agent, Arranged, Kid, Sort};
use crate::state::{RAIL_BELOW, Rundr, SIDEBAR_MAX, SIDEBAR_MIN};
use crate::theme;
use rune::{Cursor, Cx, Drag, El, Phase, PopupItem, PopupMenu, ScrollSpec, SpringPair, Transition, Tx, col, el, row, text};
use rune_kit::shell::{RowStatus, SidebarHeader, SidebarRow};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;
use serde_json::json;

/// How a list's row arrives and leaves (a new space, an agent changing group): a fade on the
/// control spring. Its neighbours slide to make or close the room on the list's own spring
/// (`list`), and rows that stay slide to their new places the same way.
fn present(k: &Kit, rows: Vec<El>) -> Vec<El> {
    let fade = Transition::opacity().springs(SpringPair::new(k.motion.control, k.motion.control));
    rows.into_iter().map(|r| r.transition(fade)).collect()
}

fn dot(color: rune::Color) -> El {
    el().size(7.0, 7.0).radius(3.5).fill(color)
}

fn ring(color: rune::Color) -> El {
    el().size(7.0, 7.0).radius(3.5).border(1.5, color)
}

pub fn build(s: &Rundr, _cx: &mut Cx<Rundr>, k: &Kit, _layer: &mut Vec<El>) -> El {
    let rail = s.rail();
    let width = s.sidebar_width();
    let status = theme::status(k.dark);
    let spaces = spaces_section(s, k, rail, &status);
    let agents = agents_section(s, k, rail, &status);
    let divider = el().w_full().h(1.0).fill(k.c.border_weak);
    let content = col().key("sidebar-content").w_full().h_full().min_h(0.0).child(spaces).child(divider).child(agents);
    col()
        .key("sidebar")
        .w(width)
        .h_full()
        .min_h(0.0)
        .fill(k.c.bg_deep)
        .child(content)
}

/// The sidebar's right edge, a few points either side of it: drag to resize; below the rail's
/// threshold it settles on the rail. It sits over the main area's edge too, so it's the body's
/// last child, not the sidebar's.
pub fn resize_handle(s: &Rundr) -> El {
    el()
        .key("sidebar-resize")
        .absolute(s.sidebar_width() - 4.0, 0.0)
        .w(8.0)
        .h_full()
        .cursor(Cursor::ResizeColumn)
        .on_drag(|s: &mut Rundr, d: &mut Drag, _tx: &mut Tx| match d.phase {
            Phase::Down => s.sidebar_drag_from = Some(s.sidebar_width()),
            Phase::Move => {
                if let Some(from) = s.sidebar_drag_from {
                    let w = (from + d.dx).clamp(SIDEBAR_MIN, SIDEBAR_MAX);
                    // Narrower than the threshold it's the rail, whatever the pointer says.
                    s.set_sidebar_width(if w < RAIL_BELOW { w.min(RAIL_BELOW - 1.0) } else { w });
                }
            }
            Phase::Up => {
                s.sidebar_drag_from = None;
                s.finish_sidebar_drag();
            }
        })
}

// ---- spaces -------------------------------------------------------------------

fn spaces_section(s: &Rundr, k: &Kit, rail: bool, st: &theme::Status) -> El {
    let c = &k.c;
    let new = IconButton::new(&ic::PLUS)
        .control_size(ControlSize::Large)
        .variant(IconButtonVariant::GhostMuted)
        .label("New space")
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("space.new", serde_json::Value::Null, tx))
        .build(k)
        .key("space-new");
    let new = super::tip_keys(&s.keymap, new, "New space", Some("space.new"));
    let head = row()
        .key("spaces-head")
        .w_full()
        .h(34.0)
        .pl(if rail { 0.0 } else { 16.0 })
        .pr(if rail { 0.0 } else { 8.0 })
        .center_y()
        .justify_between()
        .window_drag()
        .child(if rail { el() } else { text("Spaces").font(k.ty.small_medium).color(c.text_faint) })
        .child(new);
    let groups = data::machine_groups(&s.model, &s.machines);
    let several = groups.len() > 1 && groups.iter().skip(1).any(|g| !g.spaces.is_empty() || s.machines.iter().any(|m| m["name"].as_str() == g.machine.as_deref()));
    let mut rows: Vec<El> = Vec::new();
    for g in &groups {
        if several {
            rows.push(machine_header(s, k, g, rail));
            if s.folded(&machine_fold_id(g)) {
                continue;
            }
            if g.spaces.is_empty() {
                rows.push(empty_machine(s, k, g, rail));
                continue;
            }
        }
        for (i, &idx) in g.spaces.iter().enumerate() {
            rows.push(space_row(s, k, st, idx, i, g, rail));
        }
    }
    if s.model.spaces.is_empty() {
        rows.push(
            col().key("no-spaces").w_full().px(12.0).py(8.0).child(
                text(if rail { "\u{2026}".into() } else { "No spaces yet. Press + to make one.".to_owned() }).font(k.ty.small).color(c.text_faint).wrap(),
            ),
        );
    }
    col()
        .key("spaces")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(head)
        .child(col().key("spaces-list").w_full().grow(1.0).min_h(0.0).px(if rail { 4.0 } else { 8.0 }).pb(8.0).gap(2.0).motion(k.motion.disclosure).scroll(ScrollSpec { stick_bottom: false }).children(present(k, rows)))
}

fn machine_fold_id(g: &MachineGroup) -> String {
    format!("machine:{}", g.machine.as_deref().unwrap_or(""))
}

fn machine_state<'a>(s: &'a Rundr, name: &str) -> Option<&'a str> {
    s.machines.iter().find(|m| m["name"] == name).and_then(|m| m["state"].as_str())
}

fn machine_header(s: &Rundr, k: &Kit, g: &MachineGroup, rail: bool) -> El {
    let name = g.machine.clone();
    let connected = name.as_deref().is_none_or(|m| machine_state(s, m) == Some("connected"));
    let id = machine_fold_id(g);
    let folded = s.folded(&id);
    let label = name.clone().unwrap_or_else(|| "This computer".into());
    let mut head = SidebarHeader::new(if rail { String::new() } else { label.clone() }).collapsed(folded).count(g.spaces.len());
    if !connected && !rail {
        let state = name.as_deref().and_then(|m| machine_state(s, m)).unwrap_or("asleep").replace('_', " ");
        head = head.action(text(state).font(k.ty.small).color(k.c.text_faint));
    }
    head.on_toggle(move |s: &mut Rundr, _| s.toggle_folded(&id)).build(k).key(format!("machine-{}", name.unwrap_or_default()))
}

fn empty_machine(s: &Rundr, k: &Kit, g: &MachineGroup, rail: bool) -> El {
    let name = g.machine.clone();
    let connected = name.as_deref().is_none_or(|m| machine_state(s, m) == Some("connected"));
    let label = if !connected { "Not connected".to_owned() } else if rail { "+".into() } else { "New space there".into() };
    let mut r = row().key(format!("machine-empty-{}", name.clone().unwrap_or_default())).w_full().h(28.0).px(8.0).center_y().radius(7.0).hover(k.c.hover);
    r = r.child(text(label).font(k.ty.small).color(k.c.text_faint));
    if connected {
        r = r.on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
            let args = name.as_ref().map(|m| json!({ "machine": m })).unwrap_or(serde_json::Value::Null);
            s.run("space.new", args, tx);
        });
    }
    r
}

fn space_row(s: &Rundr, k: &Kit, st: &theme::Status, idx: usize, i: usize, g: &MachineGroup, rail: bool) -> El {
    let space = &s.model.spaces[idx];
    let home = s.home();
    let name = s.model.space_name(space, &home);
    let selected = s.model.active.as_deref() == Some(space.id.as_str());
    let state = data::space_status(&s.model, space);
    let id = space.id.clone();
    if rail {
        let glyph = match state {
            Some(w @ ("blocked" | "done")) => Some(st.of(w)),
            _ => None,
        };
        let number = text((idx + 1).to_string()).font(k.ty.small).color(if selected { k.c.text_base } else { k.c.text_muted });
        let mut r = row()
            .key(format!("space-{}", space.id))
            .w_full()
            .h(26.0)
            .center()
            .gap(4.0)
            .radius(6.0)
            .fill(if selected { k.c.layer_02 } else { rune::Color::TRANSPARENT })
            .hover(k.c.hover)
            .role("button")
            .label(name.clone())
            .on_press_tx({
                let id = id.clone();
                move |s: &mut Rundr, tx: &mut Tx| s.run("space.select", json!({ "id": id }), tx)
            })
            .child(number);
        if let Some(c) = glyph {
            r = r.child(dot(c));
        }
        return space_menu(r, id);
    }
    let first = space.active_tab().and_then(|c| c.focused_pane()).and_then(|p| s.model.address_of(&p));
    let info = first.as_deref().and_then(|a| s.model.folder_info.get(a));
    // A folder that isn't a repo has nothing to say after the name.
    let tail = info
        .filter(|f| f.branch.is_some())
        .map(|f| {
            let repo = std::path::Path::new(&f.top).file_name().and_then(|n| n.to_str()).unwrap_or("").to_owned();
            data::git_tail(&name, &repo, f.branch.as_deref())
        })
        .unwrap_or_default();
    let initial = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
    let avatar = row()
        .size(18.0, 18.0)
        .radius(5.0)
        .center()
        .fill(theme::avatar(&space.id))
        .child(text(initial).font(rune::TextStyle { size: 10.5, line_height: 12.0, weight: 700.0, ..k.ty.small_medium }).color(theme::AVATAR_INK));
    let mut r = SidebarRow::new(name.clone()).height(30.0).avatar(avatar).selected(selected);
    if !tail.is_empty() {
        r = r.detail(tail);
    }
    match state {
        Some("blocked") => r = r.status(RowStatus::Attention),
        Some("done") => r = r.status(RowStatus::Unread),
        Some("working") => r = r.status(RowStatus::Busy),
        _ => {}
    }
    let first_global = g.spaces.first().copied().unwrap_or(0);
    let row = r
        .on_select({
            let id = id.clone();
            move |s: &mut Rundr, tx: &mut Tx| s.run("space.select", json!({ "id": id }), tx)
        })
        .on_double_click({
            let id = id.clone();
            move |s: &mut Rundr, tx: &mut Tx| s.run("space.rename", json!({ "id": id }), tx)
        })
        .reorder(&s.reorder, i, g.spaces.len(), |s: &mut Rundr| &mut s.reorder, {
            let id = id.clone();
            move |s: &mut Rundr, _from, to| {
                // The model's positions are over every space; moves stay inside the machine's block.
                let mut tx = Tx::default();
                s.run("space.move", json!({ "id": id, "index": first_global + to + 1 }), &mut tx);
            }
        })
        .build(k)
        .key(format!("space-{}", space.id));
    space_menu(row, id)
}

fn space_menu(row: El, id: String) -> El {
    row.on_secondary_press(move |_: &mut Rundr, press, tx: &mut Tx| {
        let id = id.clone();
        let menu = PopupMenu::new()
            .item(PopupItem::new("tab", "New tab here"))
            .item(PopupItem::new("rename", "Rename"))
            .separator()
            .item(PopupItem::new("close", "Close space"));
        tx.popup_menu(menu, press, move |s: &mut Rundr, picked, tx| {
            let (name, args) = match picked.as_deref() {
                Some("tab") => ("tab.new", json!({ "space": id })),
                Some("rename") => ("space.rename", json!({ "id": id })),
                Some("close") => ("space.close", json!({ "id": id })),
                _ => return,
            };
            s.run(name, args, tx);
        });
    })
}

// ---- agents -------------------------------------------------------------------

fn agent_status(k: &Kit, st: &theme::Status, status: &str, compact: bool) -> El {
    match status {
        "working" => rune_kit::Spinner::new().size(12.0).color(st.working).build(k),
        "blocked" if compact => el()
            .size(14.0, 14.0)
            .radius(4.0)
            .center()
            .fill(st.blocked.alpha(0.15))
            .child(text("!").font(k.ty.small_medium).color(st.blocked)),
        "blocked" => row().px(6.0).h(18.0).radius(5.0).center_y().fill(st.blocked.alpha(0.15)).child(text("Needs you").font(rune::TextStyle { size: 10.5, line_height: 12.0, ..k.ty.small_medium }).color(st.blocked)),
        "idle" => ring(st.idle),
        "done" => dot(st.done),
        _ => dot(st.idle.alpha(0.0)),
    }
}

fn agents_section(s: &Rundr, k: &Kit, rail: bool, st: &theme::Status) -> El {
    let c = &k.c;
    let rows = s.agent_rows();
    let kids = s.kids();
    let arranged = agents::arrange(&s.tracker, &rows, &kids);
    let by_priority = s.tracker.sort == Sort::Priority;
    let sort = IconButton::new(if by_priority { &ic::OUTLINE_LIST_CHANGELOG } else { &ic::WORKSPACE })
        .control_size(ControlSize::Large)
        .variant(IconButtonVariant::GhostMuted)
        .label(if by_priority { "Sorted by priority; press to group by space" } else { "Grouped by space; press to sort by priority" })
        .on_press(|s: &mut Rundr| {
            s.tracker.sort = if s.tracker.sort == Sort::Priority { Sort::Grouped } else { Sort::Priority };
            s.save_tracker();
        })
        .build(k)
        .key("agents-sort");
    let sort = super::tip_keys(&s.keymap, sort, if by_priority { "Group by space" } else { "Sort by priority" }, None);
    let head = row()
        .key("agents-head")
        .w_full()
        .h(34.0)
        .pl(if rail { 0.0 } else { 16.0 })
        .pr(if rail { 0.0 } else { 8.0 })
        .center_y()
        .justify_between()
        .child(if rail { el() } else { text("Agents").font(k.ty.small_medium).color(c.text_faint) })
        .child(if rail { el() } else { sort });
    let mut body: Vec<El> = Vec::new();
    if arranged.list.is_empty() {
        body.push(
            col().key("no-agents").w_full().px(if rail { 2.0 } else { 8.0 }).py(4.0).child(
                text(if rail { "\u{2013}".to_owned() } else { "No agent status yet. Agents show up here when they report their status.".to_owned() })
                    .font(k.ty.small)
                    .color(c.text_faint)
                    .wrap(),
            ),
        );
    }
    let listed = &arranged;
    if rail {
        for (i, a) in listed.list.iter().enumerate() {
            body.push(rail_agent(k, st, a, i));
        }
    } else {
        for g in &listed.groups {
            let open = !s.folded(&format!("agents:{}", g.id));
            let top = agents::top_status(g.members.iter().map(|&m| listed.list[m].status.as_str()));
            let id = format!("agents:{}", g.id);
            let mut head = SidebarHeader::new(g.label.clone()).collapsed(!open).count(g.members.len());
            if !open && !by_priority && let Some(t) = top.filter(|t| *t != "idle") {
                head = head.action(agent_status(k, st, t, true));
            }
            body.push(head.on_toggle(move |s: &mut Rundr, _| s.toggle_folded(&id)).build(k).key(format!("group-{}", g.id)));
            if open {
                for &m in &g.members {
                    body.extend(agent_rows(s, k, st, listed, &kids, m, by_priority, g.id == "pinned"));
                }
            }
        }
    }
    col()
        .key("agents")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(head)
        .child(col().key("agents-list").w_full().grow(1.0).min_h(0.0).px(if rail { 4.0 } else { 8.0 }).pb(8.0).gap(2.0).motion(k.motion.disclosure).scroll(ScrollSpec { stick_bottom: false }).children(present(k, body)))
}

fn rail_agent(k: &Kit, st: &theme::Status, a: &Agent, i: usize) -> El {
    let pane = a.pane.clone();
    row()
        .key(format!("ag-{}", a.address))
        .w_full()
        .h(26.0)
        .center()
        .gap(4.0)
        .radius(6.0)
        .fill(if a.focused { k.c.layer_02 } else { rune::Color::TRANSPARENT })
        .hover(k.c.hover)
        .role("button")
        .label(format!("{} {}", a.space_name, a.status))
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", json!({ "pane": pane }), tx))
        .child(text((i + 1).to_string()).font(k.ty.small).color(k.c.text_muted))
        .child(agent_status(k, st, &a.status, true))
}

/// An agent's row and its sub-agents (unless folded).
#[allow(clippy::too_many_arguments)]
fn agent_rows(s: &Rundr, k: &Kit, st: &theme::Status, arranged: &Arranged, kids: &[Kid], m: usize, by_priority: bool, pinned: bool) -> Vec<El> {
    let a = &arranged.list[m];
    let subs = agents::tree(kids, &a.address);
    let folded = s.folded_subs.contains(&a.address);
    let mut out = vec![agent_row(s, k, st, a, &subs, folded, by_priority, pinned)];
    if !folded {
        let listed: std::collections::HashMap<&str, &str> = arranged.list.iter().map(|a| (a.address.as_str(), a.status.as_str())).collect();
        for sub in &subs {
            let kid = &kids[sub.kid];
            let status = agents::kid_status(kid, &listed);
            let prefix: String = sub.lines.iter().map(|l| if l.is_empty() { "  " } else { l }).collect::<Vec<_>>().join("");
            let name = s
                .live
                .get(&kid.address)
                .and_then(|r| r["name"].as_str().filter(|n| !n.is_empty()).or_else(|| r["program"]["name"].as_str()))
                .unwrap_or(kid.address.as_str());
            let address = kid.address.clone();
            let shown = s.is_peeking() == Some(kid.address.as_str());
            let mut r = SidebarRow::new(format!("{prefix} {name}")).depth(1).height(26.0).selected(shown).on_select({
                let address = address.clone();
                move |s: &mut Rundr, tx: &mut Tx| s.run("terminal.peek", json!({ "terminal": address }), tx)
            });
            if !status.is_empty() {
                r = r.status(RowStatus::Other(agent_status(k, st, status, true)));
            }
            let address2 = address.clone();
            out.push(r.build(k).key(format!("sub-{}", kid.address)).on_secondary_press(move |_: &mut Rundr, press, tx: &mut Tx| s_menu(address2.clone(), press, tx)));
        }
    }
    out
}

fn s_menu(address: String, press: rune::PointerPress, tx: &mut Tx) {
    // The menu is built from the state at the time it opens.
    tx.popup_menu(
        PopupMenu::new().item(PopupItem::new("peek", "Peek")).item(PopupItem::new("keep", "Keep as tab")).separator().item(PopupItem::new("kill", "End terminal")),
        press,
        move |s: &mut Rundr, picked, tx| match picked.as_deref() {
            Some("peek") => s.run("terminal.peek", json!({ "terminal": address }), tx),
            Some("keep") => s.run("terminal.keep", json!({ "terminal": address }), tx),
            Some("kill") => s.run("terminal.kill", json!({ "terminal": address }), tx),
            _ => {}
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn agent_row(s: &Rundr, k: &Kit, st: &theme::Status, a: &Agent, subs: &[agents::SubRow], folded: bool, by_priority: bool, pinned: bool) -> El {
    let rec = s.live.get(&a.address);
    let prog = rec.map(|r| &r["program"]);
    let pname = prog.and_then(|p| p["name"].as_str()).unwrap_or("agent");
    let tile_el = match prog.and_then(|p| p["icon"].as_str()) {
        Some(icon) => super::program_icon(s, k, icon, prog.is_none_or(|p| p["tint"] != false), 16.0, k.c.text_muted),
        None => el().size(16.0, 16.0),
    };
    // Without a space header above (priority, pinned) the row names its space.
    let tab_name = s.model.space(&a.space).and_then(|sp| sp.tab(&a.tab).map(|t| rundr_core::model::Model::tab_name(sp, t)));
    let name = if by_priority || pinned { a.space_name.clone() } else { tab_name.clone().filter(|n| !n.chars().all(|c| c.is_ascii_digit())).unwrap_or_else(|| pname.to_owned()) };
    let machine = a.address.split_once('/').map(|(m, _)| m.to_owned());
    let since = s.tracker.since(&a.address);
    let age = (since > 0).then(|| agents::duration(rundr_core::model::now_ms().saturating_sub(since)));
    let mut r = SidebarRow::new(name).height(30.0).avatar(tile_el).selected(a.focused);
    let mut detail = Vec::new();
    if (by_priority || pinned) && let Some(t) = tab_name.as_ref().filter(|t| !t.chars().all(|c| c.is_ascii_digit())) {
        detail.push(t.clone());
    }
    if let Some(m) = &machine {
        detail.push(m.clone());
    }
    if let Some(age) = age {
        detail.push(age);
    }
    if !detail.is_empty() {
        r = r.detail(detail.join(" \u{b7} "));
    }
    r = r.status(RowStatus::Other(agent_status(k, st, &a.status, by_priority && !pinned)));
    if !subs.is_empty() {
        let address = a.address.clone();
        r = r.trailing(
            row()
                .key(format!("fold-{}", a.address))
                .px(3.0)
                .h(18.0)
                .center_y()
                .radius(4.0)
                .hover(k.c.hover)
                .on_press(move |s: &mut Rundr| {
                    if !s.folded_subs.remove(&address) {
                        s.folded_subs.insert(address.clone());
                    }
                })
                .child(text(if folded { format!("\u{25b8} {}", subs.len()) } else { "\u{25be}".to_owned() }).font(k.ty.small).color(k.c.text_faint)),
        );
    }
    let (pane, address) = (a.pane.clone(), a.address.clone());
    r.on_select(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", json!({ "pane": pane }), tx))
        .build(k)
        .key(format!("ag-{}", a.address))
        .on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| s.agent_menu(address.clone(), (press.x, press.y), tx))
}
