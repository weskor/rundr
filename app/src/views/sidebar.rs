//! The sidebar, down the window's whole left side with the window's controls over its top strip (herdr-app's
//! layout): the strip, the spaces (a row each, worktrees nested under their main checkout's, a header per machine once
//! there is more than one), the agents under a divider with a scroll of their own (Needs you, Done, Working, Idle), and
//! the footer (Settings, Add machine). It collapses to a rail of numbers and status marks, and its right edge drags to
//! resize. What a row says is worked out in `spaces` and `agents`; this draws it.

use crate::agents::{self, Agent, Kid, Sort};
use crate::icons;
use crate::space_colors;
use crate::spaces::{self, Placed, Request, Tail};
use crate::state::{RAIL_BELOW, Rundr, SIDEBAR_MAX, SIDEBAR_MIN};
use crate::theme;
use rune::{Cursor, Cx, Drag, El, Phase, PopupItem, PopupMenu, ScrollSpec, SpringPair, Transition, Tx, col, el, row, text};
use rune_kit::shell::{ROW_HEIGHT, RowStatus, SidebarHeader, SidebarRow};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit};
use crate::change::Entry;
use rune_theme_opencode::icons as ic;
use serde_json::{Value, json};
use std::collections::HashMap;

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
    /// What each space's merge request watcher says, by space id.
    requests: &'a HashMap<String, Request>,
    /// How tall the agents' part is: just under half the window (at its zoom), the spaces have the rest.
    agents_height: f32,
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
/// window's controls at its leading edge), then the spaces, the agents and the footer, or the rail.
pub fn build(s: &Rundr, cx_: &mut Cx<Rundr>, k: &Kit, _layer: &mut Vec<El>, band: f32, lights: f32) -> El {
    let rail = s.rail();
    let width = s.sidebar_width();
    let st = theme::status(k.dark);
    let home = s.home();
    let names: Vec<String> = s.model.spaces.iter().map(|sp| s.model.space_name(sp, &home)).collect();
    let named: Vec<(&str, &str)> = s.model.spaces.iter().zip(&names).map(|(sp, name)| (sp.id.as_str(), name.as_str())).collect();
    let colors = space_colors::assign(&s.space_colors.kept, &named);
    let agents = s.agent_rows();
    let kids = s.kids();
    let requests = spaces::requests(&s.live, &s.requests.found, &s.request_events());
    let window_height = cx_.layout_size("window").map_or(700.0, |[_, h]| h) / s.settings.zoom.max(0.01);
    let cx = Ctx { s, k, st: &st, agents: &agents, kids: &kids, colors: &colors, home: &home, requests: &requests, agents_height: (window_height * 0.46).clamp(180.0, 560.0) };
    let top = top(s, k, band, rail, lights);
    let head = head(s, k, rail, lights > 0.0);
    let body: Vec<El> = if rail { vec![head, rail_list(&cx), footer(&cx, true)] } else { vec![head, spaces_list(&cx), agents_section(&cx), footer(&cx, false)] };
    let content = col().key("sidebar-content").w_full().h_full().min_h(0.0).child(top).children(body);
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

/// Where a section header's button ends: the right edge of the rows' trailing column (the list's inset and the row's), so the `+` of
/// Spaces, the one of each machine, the sort of Agents and the ahead and behind counts of the rows end on one line.
const HEAD_END: f32 = 16.0;

fn head(s: &Rundr, k: &Kit, rail: bool, lights: bool) -> El {
    let c = &k.c;
    let new = IconButton::new(&ic::PLUS).control_size(if rail { ControlSize::Large } else { ControlSize::Small }).variant(IconButtonVariant::GhostMuted).label("New space").on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("space.new", Value::Null, tx))
        .build(k)
        .key("space-new");
    let new = super::tip_keys(&s.keymap, new, "New space", Some("space.new"));
    let mut tools = row().gap(2.0);
    // The rail under the traffic lights has no room for the toggle in its top strip: it is here, beside New space.
    if rail && lights {
        tools = tools.child(toggle(s, k));
    }
    let head = row().key("spaces-head").w_full().h(34.0).center_y();
    if rail {
        // Centred under the toggle above it.
        return head.justify_center().child(tools.child(new));
    }
    head.pl(16.0).pr(HEAD_END).justify_between().child(text("Spaces").font(k.ty.small_medium).color(c.text_faint)).child(tools.child(new))
}

// ---- the spaces ----------------------------------------------------------------

fn scroll_list(k: &Kit, key: &'static str, inset: f32, rows: Vec<El>) -> El {
    col().key(key).w_full().grow(1.0).min_h(0.0).px(inset).pb(8.0).motion(k.motion.disclosure).scroll(ScrollSpec { stick_bottom: false }).children(present(k, rows))
}

fn spaces_list(cx: &Ctx) -> El {
    let (s, k) = (cx.s, cx.k);
    let items = s.space_items();
    let placed = spaces::ordered(&items);
    let mut rows: Vec<El> = Vec::new();
    match spaces::machine_groups(&items, placed.clone(), &s.machine_names()) {
        None => rows.extend(group_rows(cx, &placed, &s.space_ids())),
        Some(groups) => {
            for g in groups {
                let name = g.machine.as_deref();
                let id = format!("machine:{}", name.unwrap_or_default());
                let folded = s.folded(&id);
                rows.push(machine_header(s, k, name, g.rows.len(), folded, &id));
                if folded {
                    continue;
                }
                if g.rows.is_empty() {
                    // Its spaces are on their way (held for their git facts): not yet "New space there".
                    let loading = items.iter().any(|i| i.machine == name && !i.shown);
                    rows.push(if loading { loading_row(k, name) } else { empty_machine(s, k, name) });
                }
                rows.extend(group_rows(cx, &g.rows, &s.space_ids()));
            }
        }
    }
    if rows.is_empty() {
        rows.push(col().key("no-spaces").w_full().px(12.0).py(8.0).child(text("No spaces yet. Press + to make one.").font(k.ty.small).color(k.c.text_faint).wrap()));
    }
    // The spaces take what the agents leave (a share of the window), each list with a scroll of its own.
    col().key("spaces").w_full().grow(1.0).min_h(0.0).child(scroll_list(k, "spaces-list", 8.0, rows))
}

/// The rows of one group (all the spaces, or one machine's). A group can be reordered by dragging when its rows are one
/// height and in one level: a nested row sits between the ones that move, and a row with a request line is taller.
fn group_rows(cx: &Ctx, placed: &[Placed], all: &[String]) -> Vec<El> {
    let items = cx.s.space_items();
    let draggable = placed.iter().all(|p| !p.tree && request_of(cx, &cx.s.model.spaces[p.item]).is_none());
    let ids: Vec<String> = placed.iter().map(|p| all[p.item].clone()).collect();
    placed.iter().enumerate().map(|(i, p)| space_row(cx, &items, *p, draggable.then_some((i, ids.as_slice())))).collect()
}

/// The request the space's branch has, if any (`spaces::requests` keys a remote machine's space by machine and id).
fn request_of<'a>(cx: &'a Ctx, sp: &rundr_core::model::Space) -> Option<&'a Request> {
    let key = match &sp.machine {
        Some(machine) => format!("{machine}/{}", sp.id),
        None => sp.id.clone(),
    };
    cx.requests.get(&key)
}

/// One space: its avatar (a worktree nested under its checkout: the branch icon), its name, the words after it only where
/// they say something, the commits ahead and behind; a space whose branch has a request is a taller row with its line under
/// the name.
fn space_row(cx: &Ctx, items: &[spaces::Item], p: Placed, slot: Option<(usize, &[String])>) -> El {
    let (s, k) = (cx.s, cx.k);
    let sp = &s.model.spaces[p.item];
    let name = s.model.space_name(sp, cx.home);
    let selected = s.model.active.as_deref() == Some(sp.id.as_str());
    let depth = u8::from(p.tree);
    let tail = items[p.item].info.map(|info| spaces::tail(info, p.tree, &name)).unwrap_or_default();
    let mut tip = vec![name.clone()];
    tip.extend((!tail.place.is_empty()).then(|| tail.place.clone()));
    tip.extend((tail.ahead > 0).then(|| format!("{} ahead of its upstream", tail.ahead)));
    tip.extend((tail.behind > 0).then(|| format!("{} behind its upstream", tail.behind)));
    let request = request_of(cx, sp);
    tip.extend(request.filter(|r| !r.title.is_empty()).map(|r| format!("{} \u{b7} {}", r.summary, r.title)));
    let title = rune::TextStyle { weight: 500.0, ..k.ty.ui_compact };
    let mut r = SidebarRow::new(name.clone()).depth(depth).title_style(title).selected(selected).avatar(if p.tree { branch_mark(k, selected) } else { avatar(cx, &sp.id, &name) });
    r = match request {
        Some(request) => r.height(REQUEST_ROW_HEIGHT).subtitle(request.summary.clone()).subtitle_color(request_marks(cx, request).1),
        None => r.height(ROW_HEIGHT),
    };
    let entry = s.change_entry(&sp.id);
    if !tail.is_empty() || entry.is_some() {
        // The name and the request's line under it keep their room first (the wider of the two): what their estimated width and the row's other parts leave is the words' share.
        let first = name.chars().count() as f32 * NAME_GLYPH;
        let second = request.map_or(0.0, |r| r.summary.chars().count() as f32 * WORD_GLYPH);
        let name_end = f32::from(depth) * rune_kit::shell::INDENT + 18.0 + 8.0 + first.max(second);
        let room = s.sidebar_width() - 32.0 - name_end - 8.0;
        r = r.trailing(tail_words(k, cx.s.dark(), &tail, &sp.id, room, entry));
    }
    let id = sp.id.clone();
    r = r.on_select({
        let id = id.clone();
        move |s: &mut Rundr, tx: &mut Tx| s.run("space.select", json!({ "id": id }), tx)
    });
    r = r.on_double_click({
        let id = id.clone();
        move |s: &mut Rundr, tx: &mut Tx| s.run("space.rename", json!({ "id": id }), tx)
    });
    if let Some((i, ids)) = slot {
        let ids: Vec<String> = ids.to_vec();
        let me = id.clone();
        r = r.reorder(
            &s.reorder,
            i,
            ids.len(),
            |s: &mut Rundr| &mut s.reorder,
            move |s: &mut Rundr, _from, to| {
                // The model's positions are over every space: the row lands where the space it lands on is.
                let Some(target) = ids.get(to) else { return };
                if let Some(at) = s.model.spaces.iter().position(|p| p.id == *target) {
                    s.run("space.move", json!({ "id": me, "index": at + 1 }), &mut Tx::default());
                }
            },
        );
    }
    let mut built = r.build(k).key(format!("space-{id}"));
    if let Some(request) = request {
        built = built.child(request_dot(cx, &id, request, depth));
    }
    space_menu(super::tip(built, &tip.join("\n")), id, request.is_some_and(|r| r.url.is_some()))
}

/// A row with a request line: the name's line and the line under it (the kit's two-line row height).
const REQUEST_ROW_HEIGHT: f32 = 40.0;

/// The kit's inset of a row, and the size of a request's dot.
const ROW_INSET: f32 = 8.0;
const REQUEST_DOT: f32 = 6.0;

/// The widest an agent's name is drawn before it is cut.
const NAME_MAX: f32 = 150.0;

/// How wide a glyph of the dim words after an agent's name is on average (12 point type).
const WORD_GLYPH: f32 = 6.2;

/// How wide a glyph of a space's name is on average (13 point type), to leave the name its room.
const NAME_GLYPH: f32 = 7.6;

/// The words after a name: where it is (dim, cut with an ellipsis first), then the commits ahead (green) and behind (red),
/// then, at the trailing edge, the change chip of a space that has a change to read.
fn tail_words(k: &Kit, dark: bool, tail: &Tail, id: &str, room: f32, entry: Option<Entry>) -> El {
    let small = k.ty.small;
    // The counts and the chip are never cut: the words may take what is left of the row after them.
    let counts = f32::from(u8::from(tail.ahead > 0) + u8::from(tail.behind > 0)) * 28.0 + entry.map_or(0.0, |e| chip_width(e) + 5.0);
    let mut words = row().key(format!("tail-{id}")).gap(5.0).center_y().justify_end().shrink().min_w(0.0).max_w(room.max(counts));
    if keeps_place(&tail.place, counts, room, entry.is_some()) {
        words = words.child(text(tail.place.clone()).font(small).color(k.c.text_faint).truncate().shrink());
    }
    if tail.ahead > 0 {
        words = words.child(text(format!("\u{2191}{}", tail.ahead)).key("ahead").font(small).color(theme::ansi(dark, 2)),
        );
    }
    if tail.behind > 0 {
        words = words.child(text(format!("\u{2193}{}", tail.behind)).key("behind").font(small).color(theme::ansi(dark, 1)));
    }
    if let Some(e) = entry {
        words = words.child(change_chip(k, id, e));
    }
    words
}

/// Whether the dim words after a name are drawn. Where the row has no chip they always are, and are cut with an ellipsis when
/// they do not fit. Beside a chip they are drawn whole or not at all (a bare "…" says nothing): they go first, before the
/// counts or the chip are touched. `counts` is the width of those, `room` what the row leaves after the name.
fn keeps_place(place: &str, counts: f32, room: f32, chip: bool) -> bool {
    !place.is_empty() && (!chip || counts + place.chars().count() as f32 * WORD_GLYPH + 5.0 <= room)
}

/// The ring's size: a 14 pt circle, a little under the row's 16 pt chip.
const RING: f32 = 14.0;

/// How wide the chip is: the ring and 4 points either side.
fn chip_width(_e: Entry) -> f32 {
    RING + 8.0
}

/// The chip's ring: empty for a change with no file viewed, an arc from the top for the share of the files that count that are viewed, a full green disc
/// once all are. The numbers are the tooltip's: a ring is the same thing in every row, where "12/40" and "Review" were two different numbers and a third meaning of the word.
fn progress_ring(k: &Kit, e: Entry) -> El {
    use rune::{Shape, canvas};
    let c = &k.c;
    let share = match e {
        Entry::Figure(t) if t.files_total > 0 => (t.files_viewed as f32 / t.files_total as f32).clamp(0.0, 1.0),
        _ => 0.0,
    };
    if share >= 1.0 {
        return el().key("chip-done").size(RING, RING).radius(RING / 2.0).fill(c.success.fg).a11y_hidden();
    }
    let mut ring = el().key("chip-ring").size(RING, RING).radius(RING / 2.0).border(1.5, c.border_strong).a11y_hidden();
    if share > 0.0 {
        // The arc runs clockwise from twelve o'clock on the ring's own stroke (the circle's radius less half the stroke).
        let r = RING / 2.0 - 0.75;
        let steps = ((share * 48.0).ceil() as usize).max(2);
        let points: Vec<[f32; 2]> = (0..=steps)
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + share * std::f32::consts::TAU * i as f32 / steps as f32;
                [RING / 2.0 + r * a.cos(), RING / 2.0 + r * a.sin()]
            })
            .collect();
        ring = ring.child(canvas(Shape::new().stroke(points, 1.5, c.success.fg)).key("chip-arc").absolute(-1.5, -1.5).size(RING, RING));
    }
    ring
}

/// A space's chip: a progress ring (see [`progress_ring`]) for the files viewed, or, for a worktree that is ahead with no session yet, an empty
/// one; pressed it opens the space's Changes view (the row's own press selects the space), and its tooltip has the numbers.
fn change_chip(k: &Kit, id: &str, e: Entry) -> El {
    let space = id.to_owned();
    let (label, tip) = match e {
        Entry::Figure(t) => {
            let said = format!("{} of {} files viewed \u{b7} {} of {} lines seen", t.files_viewed, t.files_total, t.lines_seen, t.lines_total);
            (format!("Open changes, {said}"), format!("Open changes \u{b7} {said}"))
        }
        Entry::Review => ("Open changes".to_owned(), "Open changes".to_owned()),
    };
    let chip = row()
        .key(format!("change-chip-{id}"))
        .h(16.0)
        .px(4.0)
        .center()
        .radius(k.radius.sm)
        .hover(k.c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .child(progress_ring(k, e))
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("change.open", json!({ "space": space }), tx));
    super::tip(chip, &tip)
}

/// A request's dot and its words' colours (herdr-app's `spaces-mr`): failing is blocked's colour, approved done's, anything else yellow, in the dot
/// only; the words are always the muted ink, so colour says one thing in one place.
fn request_marks(cx: &Ctx, r: &Request) -> (rune::Color, rune::Color) {
    let (k, st) = (cx.k, cx.st);
    let dot = match r.status.as_str() {
        "blocked" => st.blocked,
        "done" => st.done,
        _ => theme::ansi(k.dark, 3),
    };
    (dot, k.c.text_muted)
}

/// The dot of a request's line (`!565 in review`), on the second line of its space's row under the avatar or branch icon, centred
/// on the icon's slot as the row's own parts are.
fn request_dot(cx: &Ctx, id: &str, r: &Request, depth: u8) -> El {
    let x = ROW_INSET + f32::from(depth) * rune_kit::shell::INDENT;
    let y = (REQUEST_ROW_HEIGHT - 32.0) / 2.0 + 16.0;
    let dot = el().key(format!("request-dot-{id}")).size(REQUEST_DOT, REQUEST_DOT).radius(REQUEST_DOT / 2.0).fill(request_marks(cx, r).0).a11y_hidden();
    // The dot sits in the icon's own 16 point slot, and is the press that opens the request where there is an address that may be opened.
    let slot = el().key(format!("request-{id}")).absolute(x, y).size(16.0, 16.0).center().child(dot);
    if r.url.is_none() {
        return slot.a11y_hidden();
    }
    let space = id.to_owned();
    let open = slot.radius(cx.k.radius.sm).cursor(Cursor::Pointer).role("button").label("Open request in browser").on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("request.open", json!({ "space": space }), tx));
    super::tip(open, "Open request in browser")
}

/// The worktree icon in front of a worktree's row: herdr-app's `branch.svg` (13 points, its dim text colour), here 14 points
/// (whole points in the row's 16 point slot) in the colour the kit gives a row's own icon: muted, base when the row is the shown one.
fn branch_mark(k: &Kit, selected: bool) -> El {
    rune::icon(&icons::BRANCH, icons::BRANCH.view).key("branch").color(if selected { k.c.icon_base } else { k.c.icon_muted })
}

/// The avatar square, 18 points as in herdr-app: the space's colour (`space_colors`) and the first letter of its name.
fn avatar(cx: &Ctx, id: &str, name: &str) -> El {
    let k = cx.k;
    let colour = cx.colors.get(id).map_or(space_colors::FALLBACK, String::as_str);
    let ink = rune::TextStyle { size: 10.5, line_height: 12.0, weight: 700.0, ..k.ty.small_medium };
    el().size(18.0, 18.0).radius(5.0).key(format!("avatar-{id}")).center().fill(theme::space_mark(colour, k.dark)).child(text(space_colors::letter(name)).font(ink).color(k.c.black))
}

/// A space's right-click menu. A space whose request is watched also has "Tell the agent" and "and press Enter" in it, as checked items (the same two
/// items are in the Overview's "⋯" menu, which is the kit's, inside the window).
fn space_menu(e: El, space: String, request: bool) -> El {
    e.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| {
        let space = space.clone();
        let mut menu = PopupMenu::new().item(PopupItem::new("tab", "New tab here")).item(PopupItem::new("change", "Open change"));
        // Only for a space whose repository is on this computer: the instructions are kept per repository.
        if s.instructions_repo(&space).is_some() {
            menu = menu.item(PopupItem::new("instructions", crate::change::instructions::MENU_LABEL));
        }
        if request {
            let tell = s.tell_setting(&space);
            menu = menu
                .item(PopupItem::new("request", "Open request in browser"))
                .separator()
                .item(PopupItem::new("tell", "Tell the agent").checked(tell.on))
                .item(PopupItem::new("tell-enter", "Press Enter after it").checked(tell.enter).enabled(tell.on))
                .separator();
        }
        let menu = menu.item(PopupItem::new("rename", "Rename")).separator().item(PopupItem::new("close", "Close space"));
        tx.popup_menu(menu, press, move |s: &mut Rundr, picked, tx| match picked {
            Some("tab") => s.run("tab.new", json!({ "space": space }), tx),
            Some("change") => s.run("change.open", json!({ "space": space }), tx),
            Some("instructions") => s.run("change.instructions", json!({ "space": space }), tx),
            Some("request") => s.run("request.open", json!({ "space": space }), tx),
            Some("tell") => s.run("request.tell", json!({ "space": space }), tx),
            Some("tell-enter") => s.run("request.tell_enter", json!({ "space": space }), tx),
            Some("rename") => s.run("space.rename", json!({ "id": space }), tx),
            Some("close") => s.run("space.close", json!({ "id": space }), tx),
            _ => {}
        });
    })
}

// ---- machines ------------------------------------------------------------------

fn machine_state<'a>(s: &'a Rundr, name: &str) -> Option<&'a str> {
    s.machines.iter().find(|m| m["name"] == name).and_then(|m| m["state"].as_str())
}

/// A machine's header (`None`: this computer): its name, how many spaces, folding it; a machine that is not connected says
/// why in its state, one that is has its own New space.
fn machine_header(s: &Rundr, k: &Kit, name: Option<&str>, count: usize, folded: bool, id: &str) -> El {
    let connected = name.is_none_or(|n| machine_state(s, n) == Some("connected"));
    let key = format!("machine-{}", name.unwrap_or("local"));
    let mut head = SidebarHeader::new(name.unwrap_or("This computer").to_owned()).collapsed(folded).count(count);
    if connected {
        let machine = name.map(str::to_owned);
        let add = IconButton::new(&ic::PLUS)
            .control_size(ControlSize::Small)
            .variant(IconButtonVariant::GhostMuted)
            .label(format!("New space on {}", name.unwrap_or("this computer")))
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("space.new", machine.as_ref().map_or(Value::Null, |m| json!({ "machine": m })), tx))
            .build(k)
            .key(format!("{key}-add"));
        head = head.action(add);
    } else {
        let state = name.and_then(|n| machine_state(s, n)).unwrap_or("asleep").replace('_', " ");
        head = head.action(text(state).font(k.ty.small).color(k.c.text_faint));
    }
    let id = id.to_owned();
    head.on_toggle(move |s: &mut Rundr, _| s.toggle_folded(&id)).build(k).key(key)
}

fn loading_row(k: &Kit, name: Option<&str>) -> El {
    row().key(format!("machine-loading-{}", name.unwrap_or("local"))).w_full().h(28.0).px(8.0).center_y().child(text("Loading\u{2026}").font(k.ty.small).color(k.c.text_faint))
}

fn empty_machine(s: &Rundr, k: &Kit, name: Option<&str>) -> El {
    let connected = name.is_none_or(|n| machine_state(s, n) == Some("connected"));
    let label = if connected { "New space there" } else { "Not connected" };
    let machine = name.map(str::to_owned);
    let mut r = row().key(format!("machine-empty-{}", name.unwrap_or("local"))).w_full().h(28.0).px(8.0).center_y().radius(7.0).hover(k.c.hover);
    r = r.child(text(label).font(k.ty.small).color(k.c.text_faint));
    if connected {
        r = r.on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
            s.run("space.new", machine.as_ref().map_or(Value::Null, |m| json!({ "machine": m })), tx)
        });
    }
    r
}

// ---- the agents ----------------------------------------------------------------

/// The agents under a divider, with a scroll of their own: the header with the sort, then a group header and its rows each.
fn agents_section(cx: &Ctx) -> El {
    let (s, k) = (cx.s, cx.k);
    let c = &k.c;
    let by_priority = s.tracker.sort == Sort::Priority;
    let sort = IconButton::new(if by_priority { &icons::CLOCK } else { &icons::LAYERS })
        .control_size(ControlSize::Small)
        .variant(IconButtonVariant::GhostMuted)
        .label(if by_priority { "By priority; press to group by space" } else { "Grouped by space; press to sort by priority" })
        .on_press(|s: &mut Rundr| {
            s.tracker.sort = if s.tracker.sort == Sort::Priority { Sort::Grouped } else { Sort::Priority };
            s.save_tracker();
        })
        .build(k)
        .key("agents-sort");
    let sort = super::tip(sort, if by_priority { "Sorted by priority" } else { "Grouped by space" });
    let head = row().key("agents-head").w_full().h(34.0).pl(16.0).pr(HEAD_END).center_y().justify_between().child(text("Agents").font(k.ty.small_medium).color(c.text_faint)).child(sort);
    let arranged = agents::arrange(&s.tracker, cx.agents, cx.kids);
    let listed: HashMap<&str, &str> = cx.agents.iter().map(|a| (a.address.as_str(), a.status.as_str())).collect();
    let labels: Vec<String> = arranged.list.iter().map(|a| label_of(cx, a)).collect();
    let spaces_and_labels: Vec<(&str, &str)> = arranged.list.iter().zip(&labels).map(|(a, l)| (a.space_name.as_str(), l.as_str())).collect();
    let details = agents::details(&spaces_and_labels);
    let mut rows: Vec<El> = Vec::new();
    for g in &arranged.groups {
        let folded = s.folded_agents.contains(&g.id);
        let members = g.members.iter().map(|i| &arranged.list[*i]);
        rows.push(group_header(cx, g, folded, by_priority, members.clone().map(|a| agents::family_status(&s.tracker, a, cx.kids, &listed)).collect()));
        if folded {
            continue;
        }
        let pinned = g.id == "pinned";
        for i in &g.members {
            let a = &arranged.list[*i];
            rows.extend(agent_row(cx, a, &labels[*i], details[*i].as_deref(), by_priority || pinned, by_priority && !pinned, &listed));
        }
    }
    if rows.is_empty() {
        rows.push(col().key("no-agents").w_full().px(8.0).py(4.0).child(text("No agent status yet. Agents show up here when they report their status.").font(k.ty.small).color(c.text_faint).wrap()));
    }
    let divider = el().key("agents-divider").w_full().h(1.0).fill(c.border_weak);
    col().key("agents").w_full().h(cx.agents_height).min_h(0.0).child(divider).child(head).child(scroll_list(k, "agents-list", 8.0, rows))
}

/// What the agent is doing, as its tab says: the tab's name, or (when that is only the program's) the terminal's own title.
fn label_of(cx: &Ctx, a: &Agent) -> String {
    let s = cx.s;
    let tab_name = s.model.space(&a.space).and_then(|sp|  sp.tabs.iter().find(|t| t.id == a.tab).map(|t| rundr_core::model::Model::tab_name(sp, t))).unwrap_or_default();
    let rec = s.live.get(&a.address);
    let program = rec.map(|r| &r["program"]);
    let title = rec.and_then(|r| r["title"].as_str()).map(crate::titles::shown_title).unwrap_or_default();
    crate::titles::tab_title(&tab_name, program.and_then(|p| p["name"].as_str()), program.and_then(|p| p["key"].as_str()), title)
}

/// A group's header: its name (in its state's colour when it is one), how many, and folding it; folded, the most urgent mark.
fn group_header(cx: &Ctx, g: &agents::Group, folded: bool, by_priority: bool, words: Vec<&'static str>) -> El {
    let (k, st) = (cx.k, cx.st);
    let c = &k.c;
    let ink = g.status.map_or(c.text_faint, |w| st.of(w));
    let id = g.id.clone();
    let mut head = row()
        .key(format!("agents-group-{}", g.id))
        .w_full()
        .h(30.0)
        .px(8.0)
        .pt(8.0)
        .gap(6.0)
        .center_y()
        .role("button")
        .label(format!("{} {}", g.label, g.members.len()))
        .hover(c.hover)
        .radius(7.0)
        .on_press(move |s: &mut Rundr| {
            if !s.folded_agents.remove(&id) {
                s.folded_agents.insert(id.clone());
            }
        })
        .child(text(g.label.clone()).font(k.ty.small_medium).color(ink).truncate().shrink());
    if by_priority || folded {
        head = head.child(text(g.members.len().to_string()).font(k.ty.small_medium).color(c.text_faint));
    }
    head = head.child(el().grow(1.0));
    if folded {
        if let Some(top) = agents::top_status(words.iter().copied()).filter(|w| *w != "idle" && !by_priority) {
            head = head.child(agent_status(k, st, top, true));
        }
        head = head.child(rune::icon(&ic::CHEVRON_RIGHT, 11.0).color(c.icon_faint));
    }
    head
}

/// One agent: its program's icon, its name (dim while idle and not the one in front; heavier while it is done or blocked and
/// unseen), the dim words after it, how long ago it changed, and its state's mark; its sub-agents hang under it. Pressing it
/// shows its terminal. Without a space header above it (`full`: by priority, pinned) the name is its space's and the words
/// say what it is doing; under a space's header the space goes without saying, and the name is what it is doing.
fn agent_row(cx: &Ctx, a: &Agent, label: &str, detail: Option<&str>, full: bool, compact: bool, listed: &HashMap<&str, &str>) -> Vec<El> {
    let (s, k, st) = (cx.s, cx.k, cx.st);
    let c = &k.c;
    let rec = s.live.get(&a.address);
    let program = rec.map(|r| &r["program"]);
    let pic = match program.and_then(|p| p["icon"].as_str()) {
        Some(icon) => super::program_icon(s, k, icon, program.is_none_or(|p| p["tint"] != false), 16.0, c.text_base),
        None => el().size(16.0, 16.0),
    };
    let status = agents::family_status(&s.tracker, a, cx.kids, listed);
    let idle = a.status == "idle" && !a.focused;
    let unseen = matches!(a.status.as_str(), "done" | "blocked") && !a.focused;
    let name = if full {
        a.space_name.clone()
    } else {
        let program_name = program.and_then(|p| p["name"].as_str()).filter(|p| !p.is_empty());
        detail.map(str::to_owned).or_else(|| program_name.map(str::to_owned)).unwrap_or_else(|| label.to_owned())
    };
    let font = rune::TextStyle { weight: if unseen { 500.0 } else { 400.0 }, ..k.ty.text_xsmall };
    let since = s.tracker.since(&a.address);
    let age = (since > 0).then(|| agents::duration(rundr_core::model::now_ms().saturating_sub(since)));
    let program_name = program.and_then(|p| p["name"].as_str());
    let all_words = if full { agents::detail_line(program_name, detail) } else { None };
    let machine = a.address.split_once('/').map(|(m, _)| m.to_owned());
    let pane = a.pane.clone();
    // The name keeps its room first: the dim words may take what the row leaves after it, the icon, the machine, the age and the mark.
    let fixed = 16.0 + 20.0 + 8.0 * (2.0 + f32::from(u8::from(machine.is_some()) + u8::from(age.is_some()))) + if machine.is_some() { 30.0 } else { 0.0 } + if age.is_some() { 26.0 } else { 0.0 };
    let room = s.sidebar_width() - 32.0 - fixed;
    let name_width = (name.chars().count() as f32 * NAME_GLYPH).min(NAME_MAX).min(room);
    // What the name leaves is the words' share: without room for a few letters there are no words, not a dangling ellipsis.
    let words_room = room - name_width - 5.0;
    // The words are cut whole, never to a dangling `>`: all of them, else the program's name, else none.
    let fits = |w: &String| (w.chars().count() + 2) as f32 * WORD_GLYPH <= words_room;
    let words = all_words.filter(fits).or_else(||  full.then(|| agents::detail_line(program_name, None)).flatten().filter(fits));
    let mut r = row()
        .key(format!("ag-{}", a.address))
        .w_full()
        .h(ROW_HEIGHT)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(7.0)
        .fill(if a.focused { c.layer_02 } else { rune::Color::TRANSPARENT })
        .hover(c.hover)
        .role("button")
        .label(format!("{} {}", name, status))
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx|  s.run("pane.focus", json!({ "pane": pane }), tx))
        .child(el().size(16.0, 16.0).a11y_hidden().child(pic))
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(5.0)
                .center_y()
                .child(text(name.clone()).font(font).color(if idle { c.text_muted } else { c.text_base }).truncate().max_w(NAME_MAX.min(room)))
                .children(words.clone().map(|w|  text(format!("\u{b7} {w}")).font(font).color(c.text_faint).truncate().shrink().max_w(words_room))),
        );
    if let Some(m) = machine {
        r = r.child(text(m).font(k.ty.small).color(c.text_faint));
    }
    if let Some(age) = age {
        r = r.child(text(age).font(k.ty.small).color(c.text_faint));
    }
    r = r.child(row().w(20.0).center().child(agent_status(k, st, status, compact)));
    let tip = [Some(name.clone()), words, Some(format!("{}{}", status, if status == "blocked" { ": needs you" } else { "" }))].into_iter().flatten().collect::<Vec<_>>().join("\n");
    let mut out = vec![agent_menu(super::tip(r, &tip), a.address.clone())];
    out.extend(sub_rows(cx, &a.address, listed));
    out
}

/// The sub-agents of `addr`, each with the tree lines in front of it; pressing one peeks at it.
fn sub_rows(cx: &Ctx, addr: &str, listed: &HashMap<&str, &str>) -> Vec<El> {
    let (s, k, st) = (cx.s, cx.k, cx.st);
    let subs = agents::tree(cx.kids, addr);
    let mut out = Vec::new();
    for sub in &subs {
        let kid = &cx.kids[sub.kid];
        let status = agents::kid_status(kid, listed);
        let prefix: String = sub.lines.iter().map(|l| if l.is_empty() { "  " } else { l }).collect::<Vec<_>>().join("");
        let name = s.live.get(&kid.address).and_then(|r| r["name"].as_str().filter(|n| !n.is_empty()).or_else(|| r["program"]["name"].as_str())).unwrap_or(kid.address.as_str());
        let address = kid.address.clone();
        let shown = s.is_peeking() == Some(kid.address.as_str());
        let mut r = SidebarRow::new(format!("{prefix} {name}")).depth(2).height(ROW_HEIGHT).selected(shown).on_select({
            let address = address.clone();
            move |s: &mut Rundr, tx: &mut Tx| s.run("terminal.peek", json!({ "terminal": address }), tx)
        });
        if !status.is_empty() {
            r = r.status(RowStatus::Other(agent_status(k, st, status, true)));
        }
        out.push(r.build(k).key(format!("sub-{}", kid.address)).on_secondary_press(move |_: &mut Rundr, press, tx: &mut Tx|  sub_menu(address.clone(), press, tx)));
    }
    out
}

/// An agent's right-click menu: peek at it, pin it to the top of the list (or let it go), end its terminal.
fn agent_menu(e: El, address: String) -> El {
    e.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| {
        let pinned = s.tracker.pins.contains(&address);
        let menu = PopupMenu::new().item(PopupItem::new("peek", "Peek")).item(PopupItem::new("pin", if pinned { "Unpin" } else { "Pin to the top" })).separator().item(PopupItem::new("kill", "End terminal"));
        let address = address.clone();
        tx.popup_menu(menu, press, move |s: &mut Rundr, picked, tx| match picked {
            Some("peek") => s.run("terminal.peek", json!({ "terminal": address }), tx),
            Some("kill") => s.run("terminal.kill", json!({ "terminal": address }), tx),
            Some("pin") => {
                s.tracker.toggle_pin(&address);
                s.save_tracker();
            }
            _ => {}
        });
    })
}

fn sub_menu(address: String, press: rune::PointerPress, tx: &mut Tx) {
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

// ---- the footer ----------------------------------------------------------------

/// Settings and Add machine under a divider; on the rail, as icons.
fn footer(cx: &Ctx, rail: bool) -> El {
    let k = cx.k;
    let divider = el().key("footer-divider").w_full().h(1.0).fill(k.c.border_weak);
    let entry = |icon: &'static rune::Icon, label: &'static str, key: &'static str, command: &'static str| -> El {
        if rail {
            let b =
                IconButton::new(icon).control_size(ControlSize::Large).variant(IconButtonVariant::GhostMuted).label(label).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run(command, Value::Null, tx)).build(k).key(key);
            return super::tip_keys(&cx.s.keymap, b, label, Some(command));
        }
        let r = SidebarRow::new(label).icon(icon).height(ROW_HEIGHT).on_select(move |s: &mut Rundr, tx: &mut Tx| s.run(command, Value::Null, tx));
        super::tip_keys(&cx.s.keymap, r.build(k).key(key), label, Some(command))
    };
    let items = [entry(&ic::SETTINGS_GEAR, "Settings", "footer-settings", "app.settings"), entry(&ic::PLUS, "Add machine", "footer-add-machine", "machine.add")];
    let list = col().key("footer-list").w_full().px(if rail { 0.0 } else { 8.0 }).py(6.0);
    let list = if rail { list.items_center() } else { list }.children(items);
    col().key("footer").w_full().child(divider).child(list)
}

// ---- the rail ------------------------------------------------------------------

/// The collapsed sidebar: a number and a status mark per space, in the order the list shows them. The number is the place in
/// that order: what Alt+number selects.
fn rail_list(cx: &Ctx) -> El {
    let (s, k, st) = (cx.s, cx.k, cx.st);
    let c = &k.c;
    let listed: HashMap<&str, &str> = cx.agents.iter().map(|a| (a.address.as_str(), a.status.as_str())).collect();
    let mut rows: Vec<El> = Vec::new();
    for (i, id) in s.space_order().iter().enumerate() {
        let Some(sp) = s.model.space(id) else { continue;
        };
        let name = s.model.space_name(sp, cx.home);
        let words: Vec<&str> = cx.agents.iter().filter(|a| a.space == *id).map(|a| agents::family_status(&s.tracker, a, cx.kids, &listed)).collect();
        let word = agents::top_status(words).unwrap_or("");
        let selected = s.model.active.as_deref() == Some(id.as_str());
        let number = text((i + 1).to_string()).font(k.ty.small).color(if selected { c.text_base } else { c.text_muted });
        let press = json!({ "id": id });
        let mut e = row()
            .key(format!("space-{id}"))
            .w_full()
            .h(ROW_HEIGHT)
            .center()
            .gap(4.0)
            .radius(6.0)
            .fill(if selected { c.layer_02 } else { rune::Color::TRANSPARENT })
            .hover(c.hover)
            .role("button")
            .label(format!("{name} {word}"))
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("space.select", press.clone(), tx))
            .child(number);
        if matches!(word, "blocked" | "done" | "working") {
            e = e.child(dot(st.of(word)));
        }
        rows.push(super::tip(space_menu(e, id.clone(), cx.requests.get(id).is_some_and(|r| r.url.is_some())), &name));
    }
    if rows.is_empty() {
        rows.push(col().key("no-spaces").w_full().px(12.0).py(8.0).child(text("\u{2026}").font(k.ty.small).color(c.text_faint)));
    }
    col().key("spaces").w_full().grow(1.0).min_h(0.0).child(scroll_list(k, "spaces-list", 4.0, rows))
}

// ---- marks ---------------------------------------------------------------------

/// What shows an agent is working: a ring of eight dots with a lit head sweeping clockwise round it, a trail fading behind (herdr-app's
/// spinner, drawn from opacity cycles). Cycles wake the window at their own rate instead of asking for every frame, so a window with a
/// working agent still goes back to drawing nothing between them, and under Reduced Motion the ring holds still.
fn working_mark(color: rune::Color) -> El {
    const DOTS: usize = 8;
    const BOX: f32 = 12.0;
    const RING: f32 = 4.5;
    const SIDE: f32 = 2.2;
    const SWEEP: &[(f32, f32)] = &[(0.0, 1.0), (0.55, 0.3), (1.0, 0.3)];
    let mut mark = el().size(BOX, BOX).pixel_snap(false).a11y_hidden();
    for i in 0..DOTS {
        let fraction = i as f32 / DOTS as f32;
        let angle = fraction * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let (x, y) = (BOX / 2.0 + RING * angle.cos() - SIDE / 2.0, BOX / 2.0 + RING * angle.sin() - SIDE / 2.0);
        let cycle = rune::Cycle { period: 0.9, phase: fraction, stops: SWEEP, still: 0.5, fps: 20.0 };
        mark = mark.child(el().key(format!("d{i}")).absolute(x, y).size(SIDE, SIDE).radius(SIDE / 2.0).fill(color).cycle(cycle));
    }
    mark
}

pub(super) fn agent_status(k: &Kit, st: &theme::Status, status: &str, compact: bool) -> El {
    match status {
        "working" => working_mark(st.working),
        "blocked" if compact => el().size(14.0, 14.0).radius(4.0).center().fill(st.blocked.alpha(0.15)).child(text("!").font(k.ty.small_medium).color(st.blocked)),
        "blocked" => row().px(6.0).h(18.0).radius(5.0).center_y().fill(st.blocked.alpha(0.15)).child(text("Needs you").font(rune::TextStyle { size: 10.5, line_height: 12.0, ..k.ty.small_medium }).color(st.blocked)),
        "idle" => ring(st.idle),
        "done" => dot(st.done),
        _ => dot(st.idle.alpha(0.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_explain::coverage::Tally;

    #[test]
    fn the_where_words_go_whole_or_not_at_all_beside_a_chip_and_are_cut_without_one() {
        let place = "rundr \u{b7} feature/hunk-signatures";
        let chip = chip_width(Entry::Figure(Tally { lines_seen: 12, lines_total: 40, files_viewed: 1, files_total: 3, ..Tally::default() }));
        let counts = 28.0 + chip + 5.0;
        // Without a chip they stay, however little room there is: the row cuts them with an ellipsis.
        assert!(keeps_place(place, 28.0, 10.0, false));
        // With one they are dropped when they do not fit whole beside the counts and the chip ...
        assert!(!keeps_place(place, counts, counts + 20.0, true));
        assert!(!keeps_place(place, counts, counts + place.chars().count() as f32 * WORD_GLYPH + 4.0, true));
        // ... and kept when they do.
        assert!(keeps_place(place, counts, counts + place.chars().count() as f32 * WORD_GLYPH + 5.0, true));
        // No words, nothing to keep.
        assert!(!keeps_place("", counts, 500.0, true) && !keeps_place("", 0.0, 500.0, false));
    }
}
