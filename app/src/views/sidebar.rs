//! The sidebar, down the window's whole left side with the window's controls over its top strip (herdr-app's
//! layout): the strip, then one tree of projects. Every level is a place and has at most one agent: a project's
//! header is the project and its lead; under it a row per worktree (the main checkout, each work item's worker and
//! request, any other worktree a space is open in) with the space's avatar, herdr-app's coloured square with the
//! name's first letter; sub-agents hang under their row. Spaces outside any repository are under Other, and a
//! remote machine keeps its own group. The same list can be flat, most urgent first (`Sort::Urgency`). It collapses
//! to a rail of numbers and status marks, and its right edge drags to resize.

use super::review;
use crate::agents::{self, Agent, Kid, Sort};
use crate::state::{RAIL_BELOW, Rundr, SIDEBAR_MAX, SIDEBAR_MIN};
use crate::space_colors;
use crate::theme;
use crate::tree::{AgentFact, Entry, Group, Row as TreeRow, Tree};
use rune::{Cursor, Cx, Drag, El, Phase, PopupItem, PopupMenu, ScrollSpec, SpringPair, Transition, Tx, col, el, row, text};
use rune_kit::shell::{ROW_HEIGHT, RowStatus, SidebarHeader, SidebarRow};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// What every row of one build is drawn from: the state, the kit, the agents and sub-agents (once).
struct Ctx<'a> {
    s: &'a Rundr,
    k: &'a Kit,
    st: &'a theme::Status,
    agents: &'a [Agent],
    kids: &'a [Kid],
    /// Each space's colour (`space_colors::assign`) and the home folder, which names the spaces that have no name.
    colors: &'a space_colors::Colors,
    home: &'a str,
}

/// How a list's row arrives and leaves (a new space, a row changing group): a fade on the control spring. Its
/// neighbours slide to make or close the room on the list's own spring, and rows that stay slide to their new
/// places the same way.
pub(super) fn present(k: &Kit, rows: Vec<El>) -> Vec<El> {
    let fade = Transition::opacity().springs(SpringPair::new(k.motion.control, k.motion.control));
    rows.into_iter().map(|r| r.transition(fade)).collect()
}

fn dot(color: rune::Color) -> El {
    el().size(7.0, 7.0).radius(3.5).fill(color)
}

fn ring(color: rune::Color) -> El {
    el().size(7.0, 7.0).radius(3.5).border(1.5, color)
}

/// The sidebar: its top strip (`band` points tall, like the tab strip beside it, with `lights` points of the
/// window's controls at its leading edge), the head of the list, and the list.
pub fn build(s: &Rundr, _cx: &mut Cx<Rundr>, k: &Kit, _layer: &mut Vec<El>, band: f32, lights: f32) -> El {
    let rail = s.rail();
    let width = s.sidebar_width();
    let st = theme::status(k.dark);
    // The tree and what its rows are drawn from, worked out once for the whole list.
    let (tree, agents, kids) = s.tree_ctx();
    let home = s.home();
    let spaces: Vec<(&str, String)> = s.model.spaces.iter().map(|sp| (sp.id.as_str(), s.model.space_name(sp, &home))).collect();
    let named: Vec<(&str, &str)> = spaces.iter().map(|(id, name)| (*id, name.as_str())).collect();
    let colors = space_colors::assign(&s.space_colors.kept, &named);
    let cx = Ctx { s, k, st: &st, agents: &agents, kids: &kids, colors: &colors, home: &home };
    let top = top(s, k, band, rail, lights);
    let head = head(s, k, &tree, rail, lights > 0.0);
    let list = if rail { rail_list(&cx, &tree) } else { tree_list(&cx, &tree) };
    let content = col().key("sidebar-content").w_full().h_full().min_h(0.0).child(top).child(head).child(list);
    col().key("sidebar").w(width).h_full().min_h(0.0).fill(k.c.bg_deep).child(content)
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
    strip.pr(8.0).child(el().grow(1.0)).child(toggle(s, k))
}

/// The button that folds the sidebar to its rail, or opens it again.
fn toggle(s: &Rundr, k: &Kit) -> El {
    let button = IconButton::new(&rune_kit::shell::SIDEBAR)
        .control_size(ControlSize::Large)
        .variant(IconButtonVariant::GhostMuted)
        .label("Toggle sidebar")
        .expanded(!s.rail())
        .on_press(|s: &mut Rundr| s.toggle_sidebar())
        .build(k)
        .key("sidebar-toggle");
    super::tip_keys(&s.keymap, button, "Toggle sidebar", Some("sidebar.toggle"))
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

// ---- the head ------------------------------------------------------------------

fn head(s: &Rundr, k: &Kit, tree: &Tree, rail: bool, lights: bool) -> El {
    let c = &k.c;
    let button = |icon: &'static rune::Icon, label: &str, key: &str, f: fn(&mut Rundr, &mut Tx)| {
        IconButton::new(icon).control_size(ControlSize::Large).variant(IconButtonVariant::GhostMuted).label(label.to_owned()).on_press_tx(f).build(k).key(key.to_owned())
    };
    let new = button(&ic::PLUS, "New space", "space-new", |s, tx| s.run("space.new", Value::Null, tx));
    let new = super::tip_keys(&s.keymap, new, "New space", Some("space.new"));
    let mut tools = row().gap(2.0);
    // Sorting and the review tools say something only when there is more than one thing to sort or work to review.
    if !rail && !tree.is_bare() {
        let urgency = s.tracker.sort == Sort::Urgency;
        let sort = IconButton::new(if urgency { &ic::OUTLINE_LIST_CHANGELOG } else { &ic::WORKSPACE })
            .control_size(ControlSize::Large)
            .variant(IconButtonVariant::GhostMuted)
            .label(if urgency { "By urgency; press to group by project" } else { "By project; press to list by urgency" })
            .on_press(|s: &mut Rundr| {
                s.tracker.sort = if s.tracker.sort == Sort::Urgency { Sort::Project } else { Sort::Urgency };
                s.save_tracker();
            })
            .build(k)
            .key("agents-sort");
        tools = tools.child(super::tip_keys(&s.keymap, sort, if urgency { "Group by project" } else { "List by urgency" }, None));
        if !s.lead.items.is_empty() {
            let refresh = button(&ic::OUTLINE_ROTATE_CLOCKWISE, "Refresh reviews", "review-refresh", |s, tx| s.run("review.refresh", Value::Null, tx));
            let board = button(&ic::WINDOW_ANALYTICS, "Review board", "review-board", |s, tx| s.run("review.board", Value::Null, tx));
            tools = tools.child(super::tip_keys(&s.keymap, refresh, "Refresh reviews", Some("review.refresh"))).child(super::tip_keys(&s.keymap, board, "Review board", Some("review.board")));
        }
    }
    // The rail under the traffic lights has no room for the toggle in its top strip: it is here, beside New space.
    if rail && lights {
        tools = tools.child(toggle(s, k));
    }
    let head = row().key("spaces-head").w_full().h(34.0).center_y();
    if rail {
        // Centred under the toggle above it.
        return head.justify_center().child(tools.child(new));
    }
    head.pl(16.0).pr(8.0).justify_between().child(text("Spaces").font(k.ty.small_medium).color(c.text_faint)).child(tools.child(new))
}

// ---- the list ------------------------------------------------------------------

fn tree_list(cx: &Ctx, tree: &Tree) -> El {
    let (s, k) = (cx.s, cx.k);
    let c = &k.c;
    let mut rows: Vec<El> = Vec::new();
    let pinned = |r: &TreeRow| r.agent.as_ref().is_some_and(|a| s.tracker.pins.contains(&a.address));
    let review_of = |id: &str| s.lead.state(id);
    if s.tracker.sort == Sort::Urgency && !tree.is_bare() {
        for entry in crate::tree::screen(tree, true, &review_of, &pinned) {
            match entry {
                Entry::Lead(g) => rows.push(lead_row(cx, g)),
                Entry::Row(r, g) => rows.extend(tree_row(cx, r, g.map(|g| g.label.as_str()), 0, None, None, g.is_none())),
            }
        }
    } else if tree.is_bare() {
        // One project with nothing but spaces: as plain as the list was before projects, each row naming its space.
        for r in crate::tree::pinned_first(&tree.groups[0].rows, &pinned) {
            rows.extend(tree_row(cx, r, None, 0, None, None, true));
        }
    } else {
        for g in &tree.groups {
            let id = format!("project:{}", g.id);
            let folded = s.folded(&id);
            rows.push(project_header(cx, g, folded, &id));
            if folded {
                continue;
            }
            rows.extend(lead_helpers(cx, g));
            let ordered = crate::tree::pinned_first(&g.rows, &pinned);
            for r in &ordered {
                let twin = ordered.iter().filter(|o| o.branch == r.branch && !r.branch.is_empty()).count() > 1;
                rows.extend(tree_row(cx, r, None, 2, None, Some(&g.name), twin));
            }
        }
        if !tree.other.is_empty() {
            let folded = s.folded("other");
            rows.push(other_header(k, folded, tree.other.len()));
            if !folded {
                for (i, r) in crate::tree::pinned_first(&tree.other, &pinned).into_iter().enumerate() {
                    rows.extend(tree_row(cx, r, None, 2, Some((i, &tree.other)), None, true));
                }
            }
        }
    }
    // Remote machines keep the groups they had: a header per machine (also one the core knows with no space yet).
    let mut names: Vec<String> = tree.machines.iter().map(|(m, _)| m.clone()).collect();
    names.extend(s.machines.iter().filter_map(|m| m["name"].as_str().map(str::to_owned)));
    names.sort();
    names.dedup();
    for name in names {
        let machine_rows = tree.machines.iter().find(|(m, _)| *m == name).map(|(_, r)| r.as_slice()).unwrap_or_default();
        let id = format!("machine:{name}");
        let folded = s.folded(&id);
        rows.push(machine_header(s, k, &name, machine_rows.len(), folded, &id));
        if folded {
            continue;
        }
        if machine_rows.is_empty() {
            rows.push(empty_machine(s, k, &name));
        }
        for (i, r) in crate::tree::pinned_first(machine_rows, &pinned).into_iter().enumerate() {
            rows.extend(tree_row(cx, r, None, 1, Some((i, machine_rows)), None, true));
        }
    }
    if rows.is_empty() {
        rows.push(col().key("no-spaces").w_full().px(12.0).py(8.0).child(text("No spaces yet. Press + to make one.").font(k.ty.small).color(c.text_faint).wrap()));
    }
    col().key("spaces").w_full().grow(1.0).min_h(0.0).child(col().key("spaces-list").w_full().grow(1.0).min_h(0.0).px(8.0).pb(8.0).motion(k.motion.disclosure).scroll(ScrollSpec { stick_bottom: false }).children(present(k, rows)))
}

// ---- project headers and lead rows --------------------------------------------

/// What a lead's status word looks like: its colour.
fn word_color(k: &Kit, st: &theme::Status, word: &str) -> rune::Color {
    match word {
        "working" => st.working,
        "blocked" => st.blocked,
        "done" => st.done,
        _ => k.c.text_faint,
    }
}

/// The header's short words: the lead's, or that there is none.
fn header_word(word: &str) -> String {
    if word.is_empty() { "no lead".to_owned() } else { format!("lead {}", lead_label(word)) }
}

fn lead_label(word: &str) -> &'static str {
    match word {
        "working" => "working",
        "blocked" => "needs you",
        "done" => "done",
        "idle" => "idle",
        _ => "not running",
    }
}

/// A project: its name, its lead's status, a way to fold it and (with no lead running) Start. Pressing it opens
/// the lead (focus, restart or start: `lead.open` for the project); its right-click menu is the lead space's.
/// Folded, the mark is the most urgent status among the lead and the rows (also the lead's sub-agents).
fn project_header(cx: &Ctx, g: &Group, folded: bool, fold_id: &str) -> El {
    let (k, st) = (cx.k, cx.st);
    let c = &k.c;
    let running = g.lead.address.is_some();
    let mark_word = if folded { g.top() } else { g.lead.status };
    let id = g.id.clone();
    let fold = {
        let fold_id = fold_id.to_owned();
        row()
            .key(format!("project-fold-{}", g.key))
            .size(18.0, 24.0)
            .center()
            .radius(4.0)
            .hover(c.hover)
            .role("button")
            .label(if folded { format!("Unfold {}", g.name) } else { format!("Fold {}", g.name) })
            .on_press(move |s: &mut Rundr| s.toggle_folded(&fold_id))
            .child(text(if folded { "\u{25b8}" } else { "\u{25be}" }).font(k.ty.small).color(c.text_faint))
    };
    let mut head = row()
        .key(format!("project-{}", g.key))
        .w_full()
        .h(ROW_HEIGHT)
        .pl(2.0)
        .pr(8.0)
        .gap(6.0)
        .center_y()
        .radius(7.0)
        .hover(c.hover)
        .role("button")
        .label(if folded && mark_word == "blocked" && g.lead.status != "blocked" { format!("{} lead {}, an agent needs you", g.label, lead_label(g.lead.status)) } else { format!("{} lead {}", g.label, lead_label(g.lead.status)) })
        .on_press_tx({
            let id = id.clone();
            move |s: &mut Rundr, tx: &mut Tx| s.run("lead.open", json!({ "project": id }), tx)
        })
        .child(fold)
        .child(text(g.label.clone()).font(k.ty.ui_medium).color(c.text_base).truncate())
        .child(text(header_word(g.lead.status)).key(format!("project-status-{}", g.key)).font(k.ty.small).color(word_color(k, st, g.lead.status)))
        .children(cx.s.effective_of(&g.id).merge_when_ready.0.then(|| review::may_merge(k, format!("project-maymerge-{}", g.key))))
        .child(el().grow(1.0));
    if !running {
        let start = id.clone();
        head = head.child(
            Button::new("Start").variant(ButtonVariant::Ghost).control_size(ControlSize::Small).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("lead.open", json!({ "project": start }), tx)).build(k).key(format!("project-start-{}", g.key)),
        );
    }
    let head = head.child(row().w(20.0).center().child(if mark_word.is_empty() { el().size(14.0, 14.0) } else { agent_status(k, st, mark_word, true) }));
    header_menu(head, id)
}

/// The header's right-click menu: what a space row's menu offers for the lead's space (go to it, rename, close, end
/// its terminal), and Restart when the lead's agent has ended. Built when it opens, from the state then.
pub(super) fn header_menu(e: El, id: String) -> El {
    e.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| {
        let id = id.clone();
        let running = s.lead_address(&id).is_some();
        let space = s.lead_space(&id);
        let terminal = s.lead_address(&id).or_else(|| s.lead_shell(&id));
        let mut menu = PopupMenu::new().item(PopupItem::new("open", if running { "Open lead" } else { "Start lead" })).item(PopupItem::new("memory", "Memory")).item(PopupItem::new("settings", "Project settings\u{2026}"));
        if !running && s.lead_shell(&id).is_some() {
            menu = menu.item(PopupItem::new("restart", "Restart lead"));
        }
        if space.is_some() {
            menu = menu.separator().item(PopupItem::new("rename", "Rename")).item(PopupItem::new("close", "Close space"));
        }
        if terminal.is_some() {
            menu = menu.item(PopupItem::new("kill", "End terminal"));
        }
        tx.popup_menu(menu, press, move |s: &mut Rundr, picked, tx| match picked {
            Some("open" | "restart") => s.run("lead.open", json!({ "project": id }), tx),
            Some("memory") => s.run("memory.open", json!({ "project": id }), tx),
            Some("settings") => s.run("project.settings", json!({ "project": id }), tx),
            Some("rename") => s.run("space.rename", json!({ "id": space }), tx),
            Some("close") => s.run("space.close", json!({ "id": space }), tx),
            Some("kill") => s.run("terminal.kill", json!({ "terminal": terminal }), tx),
            _ => {}
        });
    })
}

/// Other: the spaces outside any repository, with the same fold control and place as a project's header.
fn other_header(k: &Kit, folded: bool, count: usize) -> El {
    let c = &k.c;
    row()
        .key("group-other")
        .w_full()
        .h(ROW_HEIGHT)
        .pl(2.0)
        .pr(8.0)
        .gap(6.0)
        .center_y()
        .radius(7.0)
        .hover(c.hover)
        .role("button")
        .label(if folded { "Unfold Other" } else { "Fold Other" })
        .on_press(|s: &mut Rundr| s.toggle_folded("other"))
        .child(row().size(18.0, 24.0).center().child(text(if folded { "\u{25b8}" } else { "\u{25be}" }).font(k.ty.small).color(c.text_faint)))
        .child(text("Other").font(k.ty.ui_medium).color(c.text_base))
        .child(text(count.to_string()).font(k.ty.small).color(c.text_faint))
}

/// A running lead as an entry of the flat view.
fn lead_row(cx: &Ctx, g: &Group) -> El {
    let (k, st) = (cx.k, cx.st);
    let id = g.id.clone();
    let r = SidebarRow::new(format!("{} lead", g.label))
        .height(ROW_HEIGHT)
        .avatar(avatar_of(cx, g.lead.space.as_deref()))
        .trailing(text(lead_label(g.lead.status)).font(k.ty.small).color(word_color(k, st, g.lead.status)))
        .status(RowStatus::Other(agent_status(k, st, g.lead.status, true)));
    let r = r.on_select({
        let id = id.clone();
        move |s: &mut Rundr, tx: &mut Tx| s.run("lead.open", json!({ "project": id }), tx)
    });
    header_menu(r.build(k).key(format!("project-{}", g.key)), id)
}

/// A lead's sub-agents that are not workers of a work item, under the project's header (a worker's own
/// sub-agents hang under the worker's row).
fn lead_helpers(cx: &Ctx, g: &Group) -> Vec<El> {
    let Some(lead) = &g.lead.address else { return Vec::new() };
    let workers: HashSet<&str> = cx.s.lead.items.iter().map(|i| i.terminal.as_str()).collect();
    let own: Vec<Kid> = cx.kids.iter().filter(|kid| !workers.contains(kid.address.as_str())).cloned().collect();
    sub_rows(cx, &own, lead, 2)
}

// ---- rows ----------------------------------------------------------------------

/// What a row's tooltip says (the second line a row used to have): its title, the project, the space's own name or
/// the folder, the request's facts or the whole fetch error, the age of the agent. Returns whether a fetch failed.
fn tooltip(cx: &Ctx, row: &TreeRow, label: &str, project: Option<&str>, given: Option<&str>, age: Option<&str>) -> (String, bool) {
    let mut lines: Vec<String> = vec![label.to_owned()];
    lines.extend(project.map(str::to_owned));
    lines.extend(given.map(str::to_owned));
    let mut failed = false;
    if let Some(item) = row.item.as_deref().and_then(|id| cx.s.lead.item(id)) {
        let tracked = cx.s.lead.tracked.get(&item.id);
        if let Some(error) = tracked.and_then(|t| t.error.as_deref()) {
            failed = true;
            lines.push(format!("Could not read the request: {error}"));
        }
        // The facts of the last review that was read (shown also while a fetch fails).
        lines.push(review::request_facts(tracked.and_then(|t| t.review.as_ref()), tracked.is_some()));
    }
    lines.extend(age.map(str::to_owned));
    (lines.join("\n"), failed)
}

/// A faint trailing name no longer than `max` characters.
fn short(text: &str, max: usize) -> String {
    if text.chars().count() <= max { text.to_owned() } else { format!("{}\u{2026}", text.chars().take(max - 1).collect::<String>()) }
}

/// The review state's word on a one-line row: as short as reads ("failing" for failing checks).
fn row_word(state: rundr_lead::ReviewState) -> &'static str {
    match state {
        rundr_lead::ReviewState::ChecksFailing => "failing",
        other => other.label(),
    }
}

/// The faint name as it fits the row: what is left of the row's width after the title (at least a dozen characters
/// of it), the review word and the mark, in characters; `None` when that is too little to read (it is in the tooltip).
fn fits(name: &str, width: f32, depth: u8, title: &str, word: Option<&str>, item: bool) -> Option<String> {
    const TITLE: f32 = 6.9;
    const SMALL: f32 = 6.0;
    // The row's insets, its depth, the avatar's slot and gap (16 + 6), the status mark, and for a work item its review button.
    let inner = width - 2.0 * 8.0 - f32::from(depth) * 16.0 - 22.0 - 20.0 - 18.0 - if item { 28.0 } else { 0.0 };
    let used = TITLE * title.chars().count().min(12) as f32 + SMALL * word.map_or(0, |w| w.chars().count()) as f32;
    let chars = ((inner - used) / SMALL).floor() as i32;
    (chars >= 6).then(|| short(name, chars.min(20) as usize))
}

/// One row (and the agents under it): the branch, what its request says, the agent's mark. `project` is set in the
/// flat view, where a row says which project it belongs to; `group` is the header above it (a space name equal to it
/// says nothing more). `named`: no header names the project (the plain list, Other, a machine, two rows on one
/// branch): the row is titled by its space, as every space row once was, with the branch after it.
/// `slot`: the row's place among its group's spaces when the group can be reordered by dragging.
#[allow(clippy::too_many_arguments)]
fn tree_row(cx: &Ctx, row_: &TreeRow, project: Option<&str>, depth: u8, slot: Option<(usize, &[TreeRow])>, group: Option<&str>, named: bool) -> Vec<El> {
    let (s, k, st) = (cx.s, cx.k, cx.st);
    let space = row_.space.as_deref().and_then(|id| s.model.space(id));
    let item = row_.item.as_deref().and_then(|id| s.lead.item(id));
    let review_state = item.and_then(|i| s.lead.state(&i.id));
    let by_space = named && !row_.name.is_empty();
    let label = if by_space { row_.name.clone() } else if !row_.branch.is_empty() { row_.branch.clone() } else if !row_.name.is_empty() { row_.name.clone() } else { row_.item.clone().unwrap_or_default() };
    let age = row_.agent.as_ref().map(|a| s.tracker.since(&a.address)).filter(|since| *since > 0).map(|since| agents::duration(rundr_core::model::now_ms().saturating_sub(since)));
    // What the title does not say: the branch after a space's name; else a name the person gave; else, for a twin
    // (another row on the same branch), the folder.
    let tail = if by_space && !row_.branch.is_empty() && !row_.branch.eq_ignore_ascii_case(&label) && !matches!(row_.branch.as_str(), "main" | "master") { Some(row_.branch.clone()) } else { None };
    let twin = (named && !by_space).then(|| row_.folder.clone()).filter(|f| !f.is_empty());
    let given = tail.or_else(|| {
        let own = space.map(|sp| sp.name.clone()).filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case(&label) && group.or(project).is_none_or(|g| !n.eq_ignore_ascii_case(g)));
        own.or(if named && !by_space { twin } else { None })
    });
    // One line: the title, a faint name where none above gives it, the review word, the agent's mark. The rest is the tooltip.
    let (hint, failed) = tooltip(cx, row_, &label, project, given.as_deref(), age.as_deref());
    let mut r = SidebarRow::new(label.clone())
        .depth(depth)
        .height(ROW_HEIGHT)
        .avatar(avatar_of(cx, row_.space.as_deref()))
        .selected(space.is_some_and(|sp| s.model.active.as_deref() == Some(sp.id.as_str())));
    let word = if failed { Some("error") } else { review_state.map(row_word) };
    // The faint name takes what the title and the word leave of the row (about, in characters), else it is only in the tooltip.
    if let Some(name) = project.or(given.as_deref()).and_then(|n| fits(n, s.sidebar_width(), depth, &label, word, row_.item.is_some())) {
        r = r.detail(name);
    }
    let word_el = if failed {
        // A fetch that failed is a state of the row: the word, in the danger colour (the last review is in the tooltip).
        Some(text("error").key("fetch-error").font(k.ty.small).color(k.c.danger.fg))
    } else {
        review_state.map(|state| text(row_word(state)).font(k.ty.small).color(review::word_ink(k, state)))
    };
    // A work item's row also has the way into its review: a small button, always there.
    let review_button = row_.item.clone().map(|id| {
        let b = IconButton::new(&ic::REVIEW)
            .control_size(ControlSize::Small)
            .variant(IconButtonVariant::GhostMuted)
            .label("Review changes")
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("review.open", json!({ "id": id }), tx))
            .build(k)
            .key(format!("review-open-{}", row_.item.clone().unwrap_or_default()));
        super::tip(b, "Review the changes")
    });
    match (word_el, review_button) {
        (Some(w), Some(b)) => r = r.trailing(row().gap(4.0).center_y().child(w).child(b)),
        (None, Some(b)) => r = r.trailing(b),
        (Some(w), None) => r = r.trailing(w),
        (None, None) => {}
    }
    // Always a slot, so the trailing words and the marks line up in columns whether a row has an agent or not.
    r = r.status(RowStatus::Other(match row_.top() {
        "" => el().size(14.0, 14.0),
        word => agent_status(k, st, word, true),
    }));
    let key = match (&row_.item, &row_.space) {
        (Some(id), _) => format!("review-{id}"),
        (None, Some(sp)) => format!("space-{sp}"),
        _ => format!("row-{label}"),
    };
    // A row whose agent needs you goes to that agent's pane (it may be in another tab); else to its worktree's space.
    let blocked = row_.agents().find(|a| a.word == "blocked").map(|a| a.pane.clone());
    let (go_item, go_space) = (row_.item.clone(), row_.space.clone());
    r = r.on_select(move |s: &mut Rundr, tx: &mut Tx| match (&blocked, &go_item, &go_space) {
        (Some(pane), _, _) => s.run("pane.focus", json!({ "pane": pane }), tx),
        (None, Some(id), _) => s.run("review.go", json!({ "id": id }), tx),
        (None, None, Some(sp)) => s.run("space.select", json!({ "id": sp }), tx),
        _ => {}
    });
    if let Some(sp) = row_.space.clone() {
        r = r.on_double_click(move |s: &mut Rundr, tx: &mut Tx| s.run("space.rename", json!({ "id": sp }), tx));
    }
    if let Some((i, group)) = slot {
        let ids: Vec<String> = group.iter().filter_map(|g| g.space.clone()).collect();
        let me = row_.space.clone();
        r = r.reorder(&s.reorder, i, group.len(), |s: &mut Rundr| &mut s.reorder, move |s: &mut Rundr, _from, to| {
            // The model's positions are over every space: the row lands where the space it lands on is.
            let (Some(id), Some(target)) = (me.clone(), ids.get(to)) else { return };
            if let Some(at) = s.model.spaces.iter().position(|p| p.id == *target) {
                s.run("space.move", json!({ "id": id, "index": at + 1 }), &mut Tx::default());
            }
        });
    }
    let main_agent = row_.agent.as_ref().map(|a| a.address.clone());
    let built = super::tip(r.build(k).key(key), &hint);
    let mut out = vec![row_menu(built, row_.space.clone(), row_.item.clone(), main_agent.clone())];
    // Agents hang from the row's name, not from its avatar: two levels in, which is where the name starts.
    if let Some(a) = &main_agent {
        out.extend(sub_rows(cx, cx.kids, a, depth + 2));
    }
    // Further agents of the space (other tabs, panes): a row of their own, each going to its own pane.
    for extra in &row_.extra {
        out.extend(agent_row(cx, extra, depth + 2));
    }
    out
}

/// A space's avatar: herdr-app's rounded square in the space's colour with the first letter of its name
/// (`space_colors`), 18 points as there. A row with no space at all (a registered work item whose worktree is not open as a
/// space) shows the same square empty: an outline in `border_muted`, no fill and no letter, key `no-space`, so it reads as
/// "a place for a space" and the names line up.
fn avatar_of(cx: &Ctx, space: Option<&str>) -> El {
    let k = cx.k;
    let tile = el().size(18.0, 18.0).radius(5.0);
    let Some(sp) = space.and_then(|id| cx.s.model.space(id)) else { return tile.key("no-space").border(1.0, k.c.border_muted) };
    let name = cx.s.model.space_name(sp, cx.home);
    let colour = cx.colors.get(&sp.id).map_or(space_colors::FALLBACK, String::as_str);
    let ink = rune::TextStyle { size: 10.5, line_height: 12.0, weight: 700.0, ..k.ty.small_medium };
    tile.key(format!("avatar-{}", sp.id)).center().fill(theme::space_mark(colour, k.dark)).child(text(space_colors::letter(&name)).font(ink).color(k.c.black))
}

/// A further agent of a space: its tab's name and its mark; pressing it goes to its pane. Its sub-agents hang under it.
fn agent_row(cx: &Ctx, a: &AgentFact, depth: u8) -> Vec<El> {
    let (k, st) = (cx.k, cx.st);
    let pane = a.pane.clone();
    let r = SidebarRow::new(a.name.clone()).depth(depth).height(ROW_HEIGHT).status(RowStatus::Other(agent_status(k, st, a.word, true))).on_select(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", json!({ "pane": pane }), tx));
    let mut out = vec![row_menu(r.build(k).key(format!("ag-{}", a.address)), None, None, Some(a.address.clone()))];
    out.extend(sub_rows(cx, cx.kids, &a.address, depth + 1));
    out
}

/// The sub-agents of `addr`, each with the tree lines in front of it; pressing one peeks at it.
fn sub_rows(cx: &Ctx, kids: &[Kid], addr: &str, depth: u8) -> Vec<El> {
    let (s, k, st) = (cx.s, cx.k, cx.st);
    let subs = agents::tree(kids, addr);
    let listed: HashMap<&str, &str> = cx.agents.iter().map(|a| (a.address.as_str(), a.status.as_str())).collect();
    let mut out = Vec::new();
    for sub in &subs {
        let kid = &kids[sub.kid];
        let status = agents::kid_status(kid, &listed);
        let prefix: String = sub.lines.iter().map(|l| if l.is_empty() { "  " } else { l }).collect::<Vec<_>>().join("");
        let name = s.live.get(&kid.address).and_then(|r| r["name"].as_str().filter(|n| !n.is_empty()).or_else(|| r["program"]["name"].as_str())).unwrap_or(kid.address.as_str());
        let address = kid.address.clone();
        let shown = s.is_peeking() == Some(kid.address.as_str());
        let mut r = SidebarRow::new(format!("{prefix} {name}")).depth(depth).height(ROW_HEIGHT).selected(shown).on_select({
            let address = address.clone();
            move |s: &mut Rundr, tx: &mut Tx| s.run("terminal.peek", json!({ "terminal": address }), tx)
        });
        if !status.is_empty() {
            r = r.status(RowStatus::Other(agent_status(k, st, status, true)));
        }
        out.push(r.build(k).key(format!("sub-{}", kid.address)).on_secondary_press(move |_: &mut Rundr, press, tx: &mut Tx| s_menu(address.clone(), press, tx)));
    }
    out
}

/// A row's native right-click menu: everything the review rows, the space rows and the agent rows offered,
/// for what the row has (built when it opens, from the state then).
fn row_menu(e: El, space: Option<String>, item: Option<String>, agent: Option<String>) -> El {
    e.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| {
        let (space, item, agent) = (space.clone(), item.clone(), agent.clone());
        let mut menu = PopupMenu::new();
        let mut any = false;
        if let Some(id) = &item {
            let has_request = s.lead.review(id).is_some_and(|r| r.number.is_some());
            menu = menu.item(PopupItem::new("review", "Review changes\u{2026}")).item(PopupItem::new("go", "Go to worker")).item(PopupItem::new("open", "Open request in browser").enabled(has_request));
            if s.can_merge(id) {
                menu = menu.item(PopupItem::new("merge", "Merge\u{2026}"));
            }
            menu = menu.item(PopupItem::new("refresh", "Refresh"));
            any = true;
        }
        if space.is_some() {
            if any {
                menu = menu.separator();
            }
            menu = menu.item(PopupItem::new("tab", "New tab here")).item(PopupItem::new("rename", "Rename"));
            any = true;
        }
        if let Some(a) = &agent {
            let pinned = s.tracker.pins.contains(a);
            if any {
                menu = menu.separator();
            }
            menu = menu.item(PopupItem::new("peek", "Peek")).item(PopupItem::new("pin", if pinned { "Unpin" } else { "Pin to the top" })).item(PopupItem::new("kill", "End terminal"));
            any = true;
        }
        if any {
            menu = menu.separator();
        }
        if item.is_some() {
            menu = menu.item(PopupItem::new("done", "Mark done\u{2026}"));
        }
        if space.is_some() {
            menu = menu.item(PopupItem::new("close", "Close space"));
        }
        tx.popup_menu(menu, press, move |s: &mut Rundr, picked, tx| {
            let with = |id: &Option<String>| json!({ "id": id });
            match picked {
                Some("go") => s.run("review.go", with(&item), tx),
                Some("open") => s.run("review.request", with(&item), tx),
                Some("review") => s.run("review.open", with(&item), tx),
                Some("merge") => s.run("review.merge", with(&item), tx),
                Some("refresh") => s.run("review.refresh", with(&item), tx),
                Some("done") => s.run("review.done", with(&item), tx),
                Some("tab") => s.run("tab.new", json!({ "space": space }), tx),
                Some("rename") => s.run("space.rename", with(&space), tx),
                Some("close") => s.run("space.close", with(&space), tx),
                Some("peek") => s.run("terminal.peek", json!({ "terminal": agent }), tx),
                Some("kill") => s.run("terminal.kill", json!({ "terminal": agent }), tx),
                Some("pin") => {
                    if let Some(a) = &agent {
                        s.tracker.toggle_pin(a);
                        s.save_tracker();
                    }
                }
                _ => {}
            }
        });
    })
}

fn s_menu(address: String, press: rune::PointerPress, tx: &mut Tx) {
    // The menu is built from the state at the time it opens.
    tx.popup_menu(
        PopupMenu::new().item(PopupItem::new("peek", "Peek")).item(PopupItem::new("keep", "Keep as tab")).separator().item(PopupItem::new("kill", "End terminal")),
        press,
        move |s: &mut Rundr, picked, tx| match picked {
            Some("peek") => s.run("terminal.peek", json!({ "terminal": address }), tx),
            Some("keep") => s.run("terminal.keep", json!({ "terminal": address }), tx),
            Some("kill") => s.run("terminal.kill", json!({ "terminal": address }), tx),
            _ => {}
        },
    );
}

// ---- machines ------------------------------------------------------------------

fn machine_state<'a>(s: &'a Rundr, name: &str) -> Option<&'a str> {
    s.machines.iter().find(|m| m["name"] == name).and_then(|m| m["state"].as_str())
}

fn machine_header(s: &Rundr, k: &Kit, name: &str, count: usize, folded: bool, id: &str) -> El {
    let connected = machine_state(s, name) == Some("connected");
    let mut head = SidebarHeader::new(name.to_owned()).collapsed(folded).count(count);
    if !connected {
        let state = machine_state(s, name).unwrap_or("asleep").replace('_', " ");
        head = head.action(text(state).font(k.ty.small).color(k.c.text_faint));
    }
    let id = id.to_owned();
    head.on_toggle(move |s: &mut Rundr, _| s.toggle_folded(&id)).build(k).key(format!("machine-{name}"))
}

fn empty_machine(s: &Rundr, k: &Kit, name: &str) -> El {
    let connected = machine_state(s, name) == Some("connected");
    let label = if connected { "New space there" } else { "Not connected" };
    let machine = name.to_owned();
    let mut r = row().key(format!("machine-empty-{name}")).w_full().h(28.0).px(8.0).center_y().radius(7.0).hover(k.c.hover);
    r = r.child(text(label).font(k.ty.small).color(k.c.text_faint));
    if connected {
        r = r.on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("space.new", json!({ "machine": machine }), tx));
    }
    r
}

// ---- the rail ------------------------------------------------------------------

/// The collapsed sidebar: a number and a status mark per entry, in the order the tree shows them (a lead included,
/// a blocked one with its mark). The number is the place in that order: what Alt+number selects.
fn rail_list(cx: &Ctx, tree: &Tree) -> El {
    let (s, k, st) = (cx.s, cx.k, cx.st);
    let c = &k.c;
    let review_of = |id: &str| s.lead.state(id);
    let pinned = |r: &TreeRow| r.agent.as_ref().is_some_and(|a| s.tracker.pins.contains(&a.address));
    let entries = crate::tree::screen(tree, s.tracker.sort == Sort::Urgency && !tree.is_bare(), &review_of, &pinned);
    let order = crate::tree::space_order(&entries);
    let mut rows: Vec<El> = Vec::new();
    for entry in &entries {
        let (space, word, key, label, press, item, agent): (Option<String>, &str, String, String, Value, Option<String>, Option<String>) = match entry {
            Entry::Lead(g) => (g.lead.space.clone(), g.lead.status, format!("project-{}", g.key), format!("{} lead", g.label), json!({ "project": g.id }), None, g.lead.address.clone()),
            Entry::Row(r, _) => {
                let Some(id) = r.space.clone() else { continue };
                let name = s.model.space(&id).map(|sp| s.model.space_name(sp, &s.home())).unwrap_or_default();
                let key = match &r.item {
                    Some(item) => format!("review-{item}"),
                    None => format!("space-{id}"),
                };
                (Some(id.clone()), r.top(), key, name, json!({ "id": id }), r.item.clone(), r.agent.as_ref().map(|a| a.address.clone()))
            }
        };
        let Some(id) = space else { continue };
        let selected = s.model.active.as_deref() == Some(id.as_str());
        let n = order.iter().position(|o| *o == id).map_or(0, |i| i + 1);
        let number = text(n.to_string()).font(k.ty.small).color(if selected { c.text_base } else { c.text_muted });
        let command = if matches!(entry, Entry::Lead(_)) { "lead.open" } else { "space.select" };
        let mut e = row()
            .key(key)
            .w_full()
            .h(ROW_HEIGHT)
            .center()
            .gap(4.0)
            .radius(6.0)
            .fill(if selected { c.layer_02 } else { rune::Color::TRANSPARENT })
            .hover(c.hover)
            .role("button")
            .label(format!("{label} {word}"))
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run(command, press.clone(), tx))
            .child(number);
        if matches!(word, "blocked" | "done" | "working") {
            e = e.child(dot(st.of(word)));
        }
        rows.push(match entry {
            Entry::Lead(g) => header_menu(e, g.id.clone()),
            Entry::Row(..) => row_menu(e, Some(id), item, agent),
        });
    }
    if rows.is_empty() {
        rows.push(col().key("no-spaces").w_full().px(12.0).py(8.0).child(text("\u{2026}").font(k.ty.small).color(c.text_faint)));
    }
    col().key("spaces").w_full().grow(1.0).min_h(0.0).child(col().key("spaces-list").w_full().grow(1.0).min_h(0.0).px(4.0).pb(8.0).motion(k.motion.disclosure).scroll(ScrollSpec { stick_bottom: false }).children(present(k, rows)))
}

// ---- marks ---------------------------------------------------------------------

pub(super) fn agent_status(k: &Kit, st: &theme::Status, status: &str, compact: bool) -> El {
    match status {
        "working" => rune_kit::Spinner::new().size(12.0).color(st.working).build(k),
        "blocked" if compact => el().size(14.0, 14.0).radius(4.0).center().fill(st.blocked.alpha(0.15)).child(text("!").font(k.ty.small_medium).color(st.blocked)),
        "blocked" => row().px(6.0).h(18.0).radius(5.0).center_y().fill(st.blocked.alpha(0.15)).child(text("Needs you").font(rune::TextStyle { size: 10.5, line_height: 12.0, ..k.ty.small_medium }).color(st.blocked)),
        "idle" => ring(st.idle),
        "done" => dot(st.done),
        _ => dot(st.idle.alpha(0.0)),
    }
}
