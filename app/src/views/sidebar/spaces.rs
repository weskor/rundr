//! The spaces: a head with New space, a row each (worktrees nested under their main checkout's), a head per machine once there is more than one, and the rail the list folds to.
//!
//! A space's row says its name and, at its end, the one thing it has to say: its agents' most urgent state (a danger dot for needs you, the ring spinner for working, an accent dot for
//! done), else the commits it is ahead of or behind its upstream (`↑3`), else nothing. A space with a request has a second line under its name: the request's dot and words, a button that
//! opens its Overview. The place, ahead and behind in words, the request's title and an automation's message are the row's tooltip; the change chip is its action on hover; "asleep" and
//! "Not connected" are a dot and a tooltip on the machine's head. The rail has no line: the request is its cell's tooltip.

use super::{Ctx, small_action};
use rundr_change::Entry;
use rundr_feature_automations_ui::trace::{Trace, autos_trace};
use rundr_settings::space_colors;
use rundr_explain::forge::space_requests::Request;
use rundr_core::machine_state::Reach;
use rundr_core::drag::Source;
use rundr_core::space_folders::{self, Line};
use rundr_core::spaces::{self, Placed, Tail};
use rundr_feature_spaces::view as folders;
use crate::state::Rundr;
use rundr_ui::theme;
use rune::{Cursor, El, Tx, col, el, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;
use rundr_ui::agent_mark::AgentState;
use rundr_ui::motion::Reason;
use rundr_ui::rows::{Head, Mark, Row, Standing, cell, moving};
use rundr_ui::tokens::{self, radius, space, ty};
use serde_json::{Value, json};

/// The head of the list: its name and New space, which shows on hover.
pub(super) fn head(cx: &Ctx) -> El {
    let (s, k) = (cx.s, cx.k);
    let new = small_action(k, &ic::PLUS, "New space", "space-new", super::run("space.new"));
    Head::new("spaces-head", "Spaces").action(rundr_settings::keys::tip_keys(&s.keymap, new, "New space", Some("space.new"))).build(k)
}

/// The rail's head: New space, under the toggle above it (the toggle is in the head row on a rail that the traffic lights fill).
pub(super) fn rail_head(cx: &Ctx, lights: bool) -> El {
    let (s, k) = (cx.s, cx.k);
    let new = rune_kit::IconButton::new(&ic::PLUS).control_size(rune_kit::ControlSize::Large).variant(rune_kit::IconButtonVariant::GhostMuted).label("New space").on_press(super::run("space.new")).build(k).key("space-new").preserve_focus_on_press(true);
    let mut tools = row().gap(space::S1);
    if lights {
        tools = tools.child(super::toggle(s, k));
    }
    row().key("spaces-head").w_full().h(space::H_SEARCH).center().child(tools.child(rundr_settings::keys::tip_keys(&s.keymap, new, "New space", Some("space.new"))))
}

/// A space's row (`kind` `space`) as a place a tab can be dropped, and a space can be moved beside, or a folder's head (`folder`) (`drag`): the sidebar says it built the row, and layout says where it is.
fn drop_row(s: &Rundr, e: El, kind: &str, id: &str, movable: bool) -> El {
    s.drag.rows_add(id, movable);
    let key = format!("{kind}:{id}");
    e.on_layout_tx(move |s: &mut Rundr, r: [f32; 4], tx: &mut Tx| {
        s.drag.note(&key, r);
        tx.live_only();
    })
}

/// The list and how tall it is (the head not counted): as tall as its rows up to the cap, which `agents::section` needs to know what it may take.
pub(super) fn list(cx: &Ctx) -> (El, f32) {
    let (s, k) = (cx.s, cx.k);
    let items = s.space_items();
    let placed = spaces::ordered(&items);
    let groups = spaces::machine_groups(&items, placed.clone(), &s.machine_names());
    let mut rows: Vec<El> = Vec::new();
    // How tall the rows are, which is how tall the list is (up to the cap): the spaces are not half the column when they are three rows.
    let mut used = 0.0;
    match groups {
        None => {
            used += group_rows(cx, &placed, None, &mut rows);
        }
        Some(groups) => {
            for g in groups {
                let name = g.machine.as_deref();
                let id = format!("machine:{}", name.unwrap_or_default());
                let folded = s.folded(&id);
                rows.push(moving(&id, machine_header(s, k, name, g.rows.len(), folded, &id), Reason::Fold));
                used += space::H_SMALL;
                if folded {
                    continue;
                }
                // Its spaces are on their way (held for their git facts): a skeleton row until they are there.
                let working = g.rows.is_empty() && items.iter().any(|i| i.machine == name && !i.shown);
                let loading_key = format!("machine-loading-{}", name.unwrap_or("local"));
                // A skeleton that showed stays its hold when the rows land a moment later (`rundr_ui::loading`).
                let held = rundr_ui::loading::held(&loading_key, working);
                if held || working {
                    used += space::H_CONTROL;
                    rows.push(rundr_ui::motion::loading(rundr_ui::skeleton::line(theme::pal(k.dark), loading_key, 0, space::H_CONTROL, space::S4, false)));
                }
                if !held {
                    used += group_rows(cx, &g.rows, name, &mut rows);
                }
            }
        }
    }
    // Nothing yet: one faint line, outside the list's inset as the agents' is, so the two empty lines stand at one indent.
    if rows.is_empty() {
        let h = space::H_CONTROL + space::S4;
        return (col().key("spaces").w_full().h(h).min_h(0.0).child(rundr_ui::rows::empty_line(k, "spaces-none", "No spaces yet")), h);
    }
    // As tall as the rows, up to the cap; the agents are a block at the bottom, and each list scrolls on its own.
    let h = (used + space::S4).min(cx.spaces_cap);
    (rundr_ui::motion::animated(col().key("spaces").w_full().h(h).min_h(0.0).clip_rounded(0.0).motion(tokens::motion::DISCLOSURE), Reason::Fold).child(super::scroll_list(k, "spaces-list", "Spaces", space::INSET, false, rows)), h)
}

/// The rows of one group (all the spaces, or one machine's). A row can be dragged when there is another row at its level to change places with: a checkout moves as a block with the
/// worktrees nested under it (they are lifted with it), a worktree among the worktrees of its checkout. They are added to `out`; what comes back is how tall they are (a row with a request is
/// two lines).
fn group_rows(cx: &Ctx, placed: &[Placed], machine: Option<&str>, out: &mut Vec<El>) -> f32 {
    let s = cx.s;
    let items = s.space_items();
    let ids: Vec<&str> = s.model.spaces.iter().map(|sp| sp.id.as_str()).collect();
    let lifted = s.drag.state.dragging_space().map(|id| s.space_block(id)).unwrap_or_default();
    let foldered = s.ui.folders.on(machine).next().is_some();
    let mut height = 0.0;
    for line in space_folders::lines(&items, placed, &ids, &s.ui.folders, machine, &s.ui.folded, s.model.active.as_deref()) {
        let (p, fold) = match line {
            Line::Folder { id, name, count, folded, hidden } => {
                height += space::H_SMALL;
                out.push(moving(&id, folder_row(cx, &id, &name, count, folded, &hidden), Reason::Fold));
                continue;
            }
            Line::Space { row, trees, folded, hidden } => (row, (trees > 0).then_some((folded, hidden))),
        };
        let sp = &s.model.spaces[p.item];
        let movable = spaces::can_relocate(&items, placed, p.item) || (foldered && !p.tree);
        let request = request_of(cx, sp);
        // What an automation did there and the person has not seen takes the row's one line; the request has it back after the look (and is in the tooltip meanwhile).
        let trace = autos_trace(s, &sp.id);
        height += if request.is_some() || trace.is_some() { rundr_ui::rows::H_UNDER } else { space::H_CONTROL };
        out.push(moving(&sp.id, space_row(cx, p, request, trace, movable, lifted.contains(&sp.id), fold), Reason::Fold));
    }
    height
}

/// What the space `item` has to say when a fold hides its row: its agents' most urgent word, or `failed` for a request or an automation in trouble.
fn hidden_word<'a>(cx: &'a Ctx, item: usize) -> &'a str {
    let sp = &cx.s.model.spaces[item];
    let trouble = request_of(cx, sp).is_some_and(|r| Standing::of(&r.status) == Standing::Blocked) || autos_trace(cx.s, &sp.id).is_some_and(|t| t.standing == Standing::Blocked);
    space_folders::urgent([cx.space_status.get(&sp.id).copied().unwrap_or_default(), if trouble { "failed" } else { "" }])
}

/// The tooltip's lines for the rows a fold hides.
fn hidden_lines(cx: &Ctx, hidden: &[usize]) -> Vec<String> {
    hidden.iter().filter_map(|&i| folders::hidden_line(&cx.s.model.space_name(&cx.s.model.spaces[i], cx.home), hidden_word(cx, i))).collect()
}

/// A folder's head: a press folds it, a drag moves it among the folders, and a space's row can be dropped on it.
fn folder_row(cx: &Ctx, id: &str, name: &str, count: usize, folded: bool, hidden: &[usize]) -> El {
    let word = space_folders::urgent(hidden.iter().map(|&i| hidden_word(cx, i)));
    let (key, menu) = (space_folders::folder_key(id), id.to_owned());
    let head = folders::folder_head(cx.k, id, name, count, folded, word);
    let head = crate::drag::sidebar_row(head, Source::Folder { folder: id.to_owned() }, move |s, tx| s.toggle_folded(&key, tx));
    let head = head.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| crate::menus::folder(s, &menu, [press.x, press.y], tx));
    let head = if cx.s.drag.state.dragging_folder() == Some(id) { head.opacity(0.35).cursor(Cursor::Grabbing) } else { head };
    let (head, tip) = (drop_row(cx.s, head, "folder", id, true), hidden_lines(cx, hidden));
    if tip.is_empty() { head } else { rundr_ui::widgets::tip_row(head, &tip.join("\n")) }
}

/// The request the space's branch has, if any (`spaces::requests` keys a remote machine's space by machine and id).
fn request_of<'a>(cx: &'a Ctx, sp: &rundr_core::model::Space) -> Option<&'a Request> {
    cx.requests.get(sp.request_key().as_ref())
}

/// What a row says at its end when no agent of the space has anything more urgent: the commits it is ahead of or behind its upstream, as one count.
fn counts(tail: &Tail) -> Mark {
    match (tail.ahead, tail.behind) {
        (0, 0) => Mark::None,
        (a, 0) => Mark::Count(format!("\u{2191}{a}")),
        (0, b) => Mark::Count(format!("\u{2193}{b}")),
        (a, b) => Mark::Count(format!("\u{2191}{a}\u{2193}{b}")),
    }
}

/// One space: its avatar (a worktree nested under its checkout: the branch icon), its name, and at its end its state; the words that used to follow are in its tooltip.
fn space_row(cx: &Ctx, p: Placed, request: Option<&Request>, trace: Option<Trace>, movable: bool, lifted: bool, fold: Option<(bool, Vec<usize>)>) -> El {
    let (s, k) = (cx.s, cx.k);
    let sp = &s.model.spaces[p.item];
    let name = s.model.space_name(sp, cx.home);
    let id = sp.id.clone();
    let selected = s.model.active.as_deref() == Some(id.as_str());
    let tail = s.model.space_info(sp).map(|info| spaces::tail(info, p.tree, &name)).unwrap_or_default();
    let own = cx.space_status.get(&id).copied().unwrap_or_default();
    // A checkout whose worktrees are folded away says the most urgent word of them all.
    let hidden: &[usize] = fold.as_ref().map_or(&[], |(_, hidden)| hidden);
    let top = space_folders::urgent(hidden.iter().map(|&i| hidden_word(cx, i)).chain([own]));
    // An automation typed into one of its agents' terminals and the line is not yet dealt with: a clock where nothing more urgent is (which and when are in the tooltip).
    let waiting: Vec<String> = cx.agents.iter().filter(|a| a.space == id).filter_map(|a| rundr_feature_automations_ui::autos_mark_words(s, &a.address)).collect();
    let mark = match top {
        "blocked" | "failed" | "done" | "working" => Mark::Dot(AgentState::from_word(top).unwrap_or(AgentState::Idle)),
        _ if !waiting.is_empty() => Mark::Glyph(&rundr_ui::icons::CLOCK, tokens::colors(k.dark).warning),
        _ => counts(&tail),
    };
    // The row says its name, so the tooltip starts with what it does not: the folder.
    let mut tip = tail.lines();
    tip.extend(request.map(Request::tip));
    tip.extend(match own {
        "blocked" => Some("needs you".to_owned()),
        "working" | "done" => Some(own.to_owned()),
        _ => None,
    });
    tip.extend(waiting);
    tip.extend(hidden_lines(cx, hidden));
    let lead = if p.tree { branch_mark(k, selected) } else { avatar(cx, &id, &name) };
    let mut r = Row::new(format!("space-{id}"), name.clone()).lead(lead).depth(u8::from(p.tree)).selected(selected).behind(cx.s.page_front()).quiet(true).mark(mark);
    // Two spaces of one name: the folder's parent after it, faint.
    if let Some(note) = cx.twins.get(&id) {
        r = r.detail(note.clone());
        tip.push(note.clone());
    }
    if let Some((folded, hidden)) = &fold {
        let key = space_folders::trees_key(&id);
        r = folders::fold(k, r, &id, &name, hidden.len(), *folded, move |s: &mut Rundr, tx: &mut Tx| s.toggle_folded(&key, tx));
    }
    if let Some(entry) = s.change_entry(&id) {
        r = r.action(change_chip(k, &id, entry));
    }
    if let Some(trace) = trace {
        let (space, tip) = (id.clone(), format!("Open Activity \u{b7} {}", trace.words));
        r = r.under(trace.words, trace.standing, format!("{name}: {tip}"), tip, move |s: &mut Rundr, tx: &mut Tx| s.run("automations.open", json!({ "space": space, "tab": "activity" }), tx));
    } else if let Some(request) = request {
        let space = id.clone();
        r = r.under(request.summary.clone(), Standing::of(&request.status), format!("{name}: {}. Open its Overview", request.tip()), format!("Open Overview \u{b7} {}", request.tip()), move |s: &mut Rundr, tx: &mut Tx| {
            s.run("change.open", json!({ "space": space }), tx);
            s.run("change.mode", json!({ "mode": "overview" }), tx);
        });
    }
    let mut e = r.build(k).label(name.clone());
    let select = {
        let id = id.clone();
        move |s: &mut Rundr, tx: &mut Tx| s.run("space.select", json!({ "id": id }), tx)
    };
    e = if movable { crate::drag::sidebar_row(e, Source::Space { space: id.clone() }, select) } else { e.on_press(select) };
    if let Some((folded, _)) = fold {
        // → shows the worktrees and ← folds them away, as on an agent's row.
        let key = space_folders::trees_key(&id);
        e = e.on_key(move |s: &mut Rundr, ev: &rune::KeyEvent, tx: &mut Tx| {
            let acts = ev.key == if folded { rune::Key::Right } else { rune::Key::Left };
            if acts {
                s.toggle_folded(&key, tx);
            }
            acts
        });
    }
    e = e.on_double_press({
        let id = id.clone();
        move |s: &mut Rundr, tx: &mut Tx| s.run("space.rename", json!({ "id": id }), tx)
    });
    if lifted {
        e = e.opacity(0.35).cursor(Cursor::Grabbing);
    }
    let e = drop_row(s, e, "space", &id, movable);
    let e = if tip.is_empty() { e } else { rundr_ui::widgets::tip_row(e, &tip.join("\n")) };
    space_menu(e, id, request.is_some_and(|r| r.url.is_some()))
}

/// A space's Changes button, with the titlebar's icon: pressed it opens the space's Changes view (the row's own press selects the space), and its tooltip has how much of it was viewed. It is the row's action: shown on
/// hover and focus in the place of the row's mark.
fn change_chip(k: &Kit, id: &str, e: Entry) -> El {
    let space = id.to_owned();
    let tip = match e {
        Entry::Figure(t) => format!("Open changes \u{b7} {} of {} files viewed \u{b7} {} of {} lines seen", t.files_viewed, t.files_total, t.lines_seen, t.lines_total),
        Entry::Review => "Open changes".to_owned(),
    };
    let chip = small_action(k, &ic::REVIEW, &tip.replacen(" \u{b7}", ",", 1), &format!("change-chip-{id}"), move |s: &mut Rundr, tx: &mut Tx| s.run("change.open", json!({ "space": space }), tx));
    rundr_ui::widgets::tip(chip, &tip)
}

/// The worktree icon in front of a worktree's row: herdr-app's `branch.svg` (13 points, its dim text colour), here 14 points
/// (whole points in the row's 16 point slot) in the colour of an icon at rest, active on the shown row.
fn branch_mark(k: &Kit, selected: bool) -> El {
    let c = tokens::colors(k.dark);
    rune::icon(&ic::BRANCH, ic::BRANCH.view).key("branch").color(if selected { c.icon } else { c.icon_muted })
}

/// The avatar tile, 16 points, `radius::SMALL`: the space's colour (`space_colors`) and the first letter of its name in the count type.
fn avatar(cx: &Ctx, id: &str, name: &str) -> El {
    let colour = cx.colors.get(id).map_or(space_colors::FALLBACK, String::as_str);
    el().size(space::ICON, space::ICON).radius(radius::SMALL).key(format!("avatar-{id}")).center().fill(theme::space_mark(colour, cx.k.dark)).child(text(space_colors::letter(name)).font(ty::COUNT).color(theme::space_letter(colour, cx.k.dark)))
}

/// A space's right-click menu (`menus::space`): opens at the press, drawn in the window.
fn space_menu(e: El, space: String, request: bool) -> El {
    e.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| crate::menus::space(s, &space, request, [press.x, press.y], tx))
}

// ---- machines ------------------------------------------------------------------

fn machine_state<'a>(s: &'a Rundr, name: &str) -> Option<&'a str> {
    s.machines.iter().find(|m| m["name"] == name).and_then(|m| m["state"].as_str())
}

/// A machine's head (`None`: this computer): its name and how many spaces, folding it; one that is connected has its own New space on hover, one that is not says "not connected" or
/// "asleep" after its name, and why in a tooltip.
fn machine_header(s: &Rundr, k: &Kit, name: Option<&str>, count: usize, folded: bool, id: &str) -> El {
    let reach = s.machine_reach(name);
    let connected = reach == Reach::Connected;
    let key = format!("machine-{}", name.unwrap_or("local"));
    let mut head = Head::new(key.clone(), name.unwrap_or("This computer").to_owned()).sub().count(count).folded(folded).pressable().inset(space::S4);
    let mut why = String::new();
    if connected {
        let machine = name.map(str::to_owned);
        let label = format!("New space on {}", name.unwrap_or("this computer"));
        head = head.action(small_action(k, &ic::PLUS, &label, &format!("{key}-add"), move |s: &mut Rundr, tx: &mut Tx| s.run("space.new", machine.as_ref().map_or(Value::Null, |m| json!({ "machine": m })), tx)));
    } else {
        why = name.and_then(|n| machine_state(s, n)).filter(|w| *w != "connected").map_or("its spaces are not here yet".to_owned(), |w| w.replace('_', " "));
        // The word is in the head, after the name, and no count: a 0 and a grey dot said nothing.
        head = head.note(reach.word());
    }
    let id = id.to_owned();
    let built = head.build(k).on_press(move |s: &mut Rundr, tx: &mut Tx| s.toggle_folded(&id, tx));
    if why.is_empty() { built } else { rundr_ui::widgets::tip(built, &why) }
}

// ---- the rail ------------------------------------------------------------------

/// The collapsed sidebar: a 28 pt cell per space with its avatar and a status dot at its top end, in the order the list shows them. The number a row had is the place in that
/// order, what Alt+number selects: it is in the cell's tooltip.
pub(super) fn rail_list(cx: &Ctx) -> El {
    let (s, k) = (cx.s, cx.k);
    let order = s.space_order();
    let mut rows: Vec<El> = Vec::new();
    for (i, id) in order.iter().enumerate() {
        let Some(sp) = s.model.space(id) else { continue };
        let name = s.model.space_name(sp, cx.home);
        let word = cx.space_status.get(id).copied().unwrap_or_default();
        let dot = matches!(word, "blocked" | "done" | "working").then(|| AgentState::from_word(word).unwrap_or(AgentState::Idle));
        let selected = s.model.active.as_deref() == Some(id.as_str());
        let press = json!({ "id": id });
        let e = cell(k, format!("space-{id}"), avatar(cx, id, &name), dot, selected, cx.s.page_front()).label(format!("{name} {word}")).on_press(move |s: &mut Rundr, tx: &mut Tx| s.run("space.select", press.clone(), tx));
        rows.push(rundr_ui::widgets::tip_row(space_menu(drop_row(s, e, "space", id, false), id.clone(), request_of(cx, sp).is_some_and(|r| r.url.is_some())), &format!("{name}\n{}", i + 1)));
    }
    col().key("spaces").w_full().grow(1.0).min_h(0.0).child(super::scroll_list(k, "spaces-list", "Spaces", space::S2, true, rows))
}
