//! The review board: the lead's work as a flow diagram over the window. One lane per project, starting at the
//! project's lead; in each lane the stations a request moves through (drafting, in review, ready, merged; under
//! "in review" the fix loop, "needs fixing"; and the exit, closed), joined by lines; a small token per work item
//! standing at its station. Nothing is dragged: an item moves along the lines by itself when its request changes
//! state, and the line it travels lights up (`crate::flow` has the geometry and the trips).
//!
//! Drawn with rune's `canvas` (strokes and fills in the lane's own points) and `Tween`s on `live_trim`: a trip
//! is a short stretch of its route that travels along it and a lit stretch that grows behind it, both traced by
//! the renderer from the lane's polyline, so the curves are the curves the lines are drawn with and no frame is
//! stepped by the app.

use super::review::{menu, request_facts, state_word, tone};
use super::sidebar::{agent_status, header_menu};
use crate::agents::Agent;
use crate::flow::{self, Edge, Geo, Kind, STATIONS, Station, Trip};
use crate::lead::{LeadStatus, Tracked};
use crate::state::Rundr;
use crate::theme;
use crate::tree::{Group, project_id_of};
use rune::{Color, Cx, El, LineCap, Shape, SpringPair, Transition, Tx, canvas, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;
use rundr_lead::{CheckState, ReviewState, WorkItem};
use serde_json::{Value, json};
use std::collections::HashMap;

/// The board's top bar.
const BAR: f32 = 48.0;
/// The lines' width, and the lit line's, and the travelling spark's.
const LINE: f32 = 1.5;
const LIT: f32 = 2.5;
const SPARK: f32 = 8.0;

/// What every token of one build is drawn from.
struct Cx2<'a> {
    s: &'a Rundr,
    k: &'a Kit,
    st: &'a theme::Status,
    /// The status word of each agent, by terminal.
    words: HashMap<&'a str, &'a str>,
    /// What the sidebar calls each project (`Group::label`), by project id.
    projects: HashMap<String, String>,
    reduced: bool,
}

/// The board: a card over the window with a lane per project and, when a token is pressed, its detail below.
pub fn board(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) {
    let c = &k.c;
    let size = cx.layout_size("window").unwrap_or([1000.0, 700.0]);
    let close = IconButton::new(&ic::XMARK_SMALL).variant(IconButtonVariant::GhostMuted).label("Close the board").on_press(|s: &mut Rundr| s.close_overlay()).build(k).key("board-close");
    let close = super::tip(close, "Close the board");
    let fetching = s.lead.tracked.values().any(|t| t.fetching);
    let refresh = if fetching {
        row().key("board-refresh").size(28.0, 28.0).center().child(rune_kit::Spinner::new().size(14.0).color(c.icon_muted).build(k))
    } else {
        let b = IconButton::new(&ic::OUTLINE_ROTATE_CLOCKWISE)
            .variant(IconButtonVariant::GhostMuted)
            .label("Refresh reviews")
            .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("review.refresh", Value::Null, tx))
            .build(k)
            .key("board-refresh");
        super::tip_keys(&s.keymap, b, "Refresh reviews", Some("review.refresh"))
    };
    let waiting = s.lead.items.iter().filter(|i| matches!(Station::of(s.lead.state(&i.id)), Station::Fixing)).count();
    let summary = match (s.lead.items.len(), waiting) {
        (0, _) => String::new(),
        (n, 0) => format!("{n} in flight"),
        (n, w) => format!("{n} in flight \u{b7} {w} need fixing"),
    };
    let bar = row()
        .key("board-bar")
        .w_full()
        .h(BAR)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .fill(c.surface_base)
        .border_sides([0.0, 0.0, 0.0, 1.0], c.border_weak)
        .child(text("Review").font(k.ty.body_medium).color(c.text_base))
        .child(text(summary).key("board-summary").font(k.ty.ui).color(c.text_faint))
        .child(el().grow(1.0))
        .child(refresh)
        .child(close);
    let width = super::centred(size[0], (size[0] * 0.94).max(760.0).min(size[0] - 16.0).max(520.0));
    let height = (size[1] * 0.88).max(400.0);
    let st = theme::status(k.dark);
    let agents: Vec<Agent> = s.agent_rows();
    let tree = s.tree();
    let projects = tree.groups.iter().map(|g| (g.id.clone(), g.label.clone())).collect();
    let cx2 = Cx2 { s, k, st: &st, words: agents.iter().map(|a| (a.address.as_str(), a.status.as_str())).collect(), projects, reduced: cx.is_reduced_motion() };
    let lanes: Vec<El> = tree.groups.iter().filter(|g| s.lead.items.iter().any(|i| project_id_of(i) == g.id)).map(|g| lane(&cx2, g, width - 24.0)).collect();
    let body = if lanes.is_empty() {
        col().key("board-empty").w_full().grow(1.0).center().child(text("No work yet. The lead starts work with rundr work start.").font(k.ty.ui).color(c.text_faint))
    } else {
        // One scroll area for every lane: a lane is as wide as the diagram needs (it scrolls sideways when the window is
        // narrower) and as tall as its tokens stack.
        col().key("board-scroll").w_full().shrink().min_h(0.0).scroll_xy().child(col().key("board-lanes").padding(12.0).gap(12.0).motion(k.motion.disclosure).children(lanes))
    };
    let mut card = col()
        .key("board")
        .w(width)
        .max_h(height)
        .radius(k.radius.lg)
        .clip_rounded(k.radius.lg)
        .fill(c.layer_01)
        .motion(k.motion.overlay)
        .role("dialog")
        .label("Review board")
        .modal(true, |s: &mut Rundr| s.close_overlay())
        .child(bar)
        .child(body);
    if let Some(item) = s.lead.flow.selected.as_deref().and_then(|id| s.lead.item(id)) {
        card = card.child(detail(&cx2, item));
    }
    // From the top, so the detail opening below grows the card downward and nothing above it moves.
    layer.extend(super::modal(k, "board", Some((size[1] * 0.06).round()), super::elevate(k, card, &k.elevation.overlay)));
}

// ---- one project's lane ----------------------------------------------------------------

fn lane(cx: &Cx2, g: &Group, avail: f32) -> El {
    let (s, k) = (cx.s, cx.k);
    let c = &k.c;
    // The project's items at their stations, the most urgent first.
    let mine: Vec<WorkItem> = s.lead.items.iter().filter(|i| project_id_of(i) == g.id).cloned().collect();
    let ordered = crate::lead::ordered(&mine, &s.lead.tracked);
    let mut counts = [0usize; 6];
    let mut placed: Vec<(&WorkItem, Station, usize)> = Vec::new();
    for item in ordered {
        let station = Station::of(s.lead.state(&item.id));
        placed.push((item, station, counts[station.index()]));
        counts[station.index()] += 1;
    }
    let geo = Geo::new(avail, counts);
    let mut lane = el().key(format!("lane-{}", g.key)).w(geo.width()).h(geo.height()).radius(k.radius.lg).fill(c.layer_02).border(1.0, c.border_weak).motion(k.motion.disclosure);
    lane = lane.child(lines(k, &geo));
    // A trip runs on the lines, under the stations: where its route passes through a station's label it goes behind it.
    if !cx.reduced {
        for trip in s.lead.flow.trips.iter().filter(|t| placed.iter().any(|(item, ..)| item.id == t.item)) {
            lane = lane.children(trip_marks(k, &geo, trip));
        }
    }
    lane = lane.child(lead_node(cx, g, &geo));
    for station in STATIONS {
        lane = lane.child(station_node(cx, g, station, &geo));
    }
    for (item, station, i) in &placed {
        lane = lane.child(token(cx, item, *station, geo.token_rect(*station, *i)));
    }
    lane
}

/// The lines: each drawn once, with its arrowhead; the exit dashed.
fn lines(k: &Kit, geo: &Geo) -> El {
    let c = &k.c;
    let mut shape = Shape::new();
    for edge in flow::EDGES {
        let points = geo.edge_points(edge);
        if edge == Edge::Exit {
            for dash in flow::dashes(&points, 5.0, 4.0) {
                shape = shape.stroke_with(dash, false, LINE, LineCap::Butt, c.border_strong);
            }
        } else {
            shape = shape.stroke(points, LINE, c.border_strong);
        }
        shape = shape.fill(geo.arrow(edge).to_vec(), c.border_strong);
    }
    canvas(shape).key("lines").absolute(0.0, 0.0).size(geo.width(), geo.height())
}

/// A trip's marks: a faint wide glow and a lit line that grow along the route behind a spark that travels it and
/// shrinks into where it arrives. News is the accent's; a move takes the colour of the state the item moved to.
fn trip_marks(k: &Kit, geo: &Geo, trip: &Trip) -> Vec<El> {
    let points = geo.route_points(&trip.steps());
    let colour = match trip.kind {
        Kind::News => k.c.text_accent,
        Kind::Move => tone(k, trip.state).mark,
    };
    let size = (geo.width(), geo.height());
    let layer = |name: &str, width: f32, a: f32| canvas(Shape::new().stroke(points.clone(), width, colour.alpha(a))).key(format!("trip-{name}-{}", trip.id)).absolute(0.0, 0.0).size(size.0, size.1);
    vec![layer("glow", 8.0, 0.18).live_trim(&trip.lit).live_opacity(&trip.glow), layer("lit", LIT, 0.9).live_trim(&trip.lit).live_opacity(&trip.glow), layer("spark", SPARK, 1.0).live_trim(&trip.spark)]
}

// ---- nodes -------------------------------------------------------------------------------

/// The project's lead, where its lane starts: its name and status. Pressing it opens the lead (or starts it), as the
/// project's header does, and closes the board.
fn lead_node(cx: &Cx2, g: &Group, geo: &Geo) -> El {
    let (s, k, st) = (cx.s, cx.k, cx.st);
    let c = &k.c;
    let status = s.lead_status(&g.id);
    let running = status != LeadStatus::NotRunning;
    let word_color = match status {
        LeadStatus::Working => st.working,
        LeadStatus::NeedsYou => st.blocked,
        _ => c.text_muted,
    };
    let mark = if running { agent_status(k, st, status.word(), true) } else { el().size(7.0, 7.0).radius(3.5).border(1.5, c.icon_faint) };
    let [x, y, w, h] = geo.lead_rect();
    let id = g.id.clone();
    let node = row()
        .key(format!("lead-{}", g.key))
        .absolute(x, y)
        .size(w, h)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(k.radius.md)
        .fill(c.layer_03)
        .border(1.0, c.border_weak)
        .hover(c.hover)
        .role("button")
        .label(format!("Lead of {}, {}", g.label, status.label()))
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
            s.close_overlay();
            s.run("lead.open", json!({ "project": id }), tx);
        })
        .child(row().size(16.0, 16.0).center().child(mark))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(g.label.clone()).font(k.ty.small_medium).color(c.text_base).truncate())
                .child(text(format!("lead {}{}", status.label(), if s.effective_of(&g.id).merge_when_ready.0 { " \u{b7} may merge" } else { "" })).key(format!("lead-status-{}", g.key)).font(k.ty.caption()).color(word_color)),
        );
    let node = super::tip(node, if running { "Open the lead" } else { "Start the lead" });
    header_menu(node, g.id.clone())
}

/// A station's label with the number of items standing at it.
fn station_node(cx: &Cx2, g: &Group, station: Station, geo: &Geo) -> El {
    let k = cx.k;
    let c = &k.c;
    let n = geo.counts[station.index()];
    let tone = tone(k, Some(station.state()));
    let [x, y, w, h] = geo.node_rect(station);
    let mark = if n > 0 { el().size(7.0, 7.0).radius(3.5).fill(tone.mark) } else { el().size(7.0, 7.0).radius(3.5).border(1.5, c.icon_faint) };
    row()
        .key(format!("node-{}-{}", g.key, station.id()))
        .absolute(x, y)
        .size(w, h)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(h / 2.0)
        .fill(c.layer_03)
        .border(1.0, c.border_weak)
        .child(mark)
        .child(text(station.label()).font(k.ty.small_medium).color(if n > 0 { c.text_base } else { c.text_muted }).truncate())
        .child(el().grow(1.0))
        .child(text(n.to_string()).key(format!("count-{}-{}", g.key, station.id())).font(k.ty.small).color(c.text_faint))
}

// ---- tokens --------------------------------------------------------------------------------

/// What a token says when hovered: the branch, the request, its checks, what waits on the worker, a failed fetch.
fn summary_lines(item: &WorkItem, tracked: Option<&Tracked>) -> Vec<String> {
    let mut lines = vec![item.branch.clone()];
    let review = tracked.and_then(|t| t.review.as_ref());
    match review.filter(|r| r.number.is_some()) {
        Some(r) => {
            lines.push(format!("#{} {}", r.number.unwrap_or(0), r.title));
            if r.checks.state != CheckState::None && r.state != ReviewState::Merged {
                lines.push(r.checks.summary());
            }
            if r.unresolved > 0 {
                lines.push(format!("{} unresolved", r.unresolved));
            }
        }
        None => lines.push(request_facts(review, tracked.is_some())),
    }
    if let Some(error) = tracked.and_then(|t| t.error.as_deref()) {
        lines.push(format!("Could not read the request: {error}"));
    }
    lines
}

/// One work item at its station: the worker's mark, the branch, and what is wrong in one glyph (comments to
/// answer, checks failing, a fetch that failed). Its left edge has the state's colour. Pressing it shows its detail.
/// It is keyed by where it stands, so an item that changes station is a new token there: it waits (while its spark
/// travels the lines) and then settles in, and the old one fades out where it was.
fn token(cx: &Cx2, item: &WorkItem, station: Station, rect: [f32; 4]) -> El {
    let (s, k, st) = (cx.s, cx.k, cx.st);
    let c = &k.c;
    let tracked = s.lead.tracked.get(&item.id);
    let review = tracked.and_then(|t| t.review.as_ref());
    let state = review.map(|r| r.state);
    let tone = tone(k, state);
    let failed = tracked.is_some_and(|t| t.error.is_some());
    let selected = s.lead.flow.selected.as_deref() == Some(item.id.as_str());
    let worker = match cx.words.get(item.terminal.as_str()) {
        Some(word) => agent_status(k, st, word, true),
        None => el().size(7.0, 7.0).radius(3.5).border(1.5, c.icon_faint),
    };
    let glyph: Option<El> = match state {
        Some(ReviewState::Comments) => Some(rune::icon(&ic::COMMENT, 13.0).color(c.warning.fg)),
        Some(ReviewState::ChecksFailing) => Some(rune::icon(&ic::CIRCLE_XMARK, 13.0).color(c.danger.fg)),
        _ => None,
    };
    let [x, y, w, h] = rect;
    let id = item.id.clone();
    let fade = Transition::opacity().combined(Transition::scale(0.9)).springs(SpringPair::new(k.motion.control, k.motion.control));
    let mut t = row()
        .key(format!("token-{}@{}", item.id, station.id()))
        .absolute(x, y)
        .size(w, h)
        .pl(4.0)
        .pr(8.0)
        .gap(6.0)
        .center_y()
        .radius(k.radius.sm)
        .fill(if selected { c.layer_03 } else { c.layer_01 })
        .border(1.0, c.border_weak)
        .hover(c.hover)
        .role("button")
        .label(format!("{}, {}", item.branch, state_word(state)))
        .motion(k.motion.disclosure)
        .on_press({
            let id = id.clone();
            move |s: &mut Rundr| s.lead.flow.select(&id)
        })
        .child(el().w(3.0).h(h - 12.0).radius(1.5).fill(tone.mark))
        .child(row().size(14.0, 14.0).center().child(worker))
        .child(text(item.branch.clone()).font(k.ty.small).color(c.text_base).truncate().grow(1.0).min_w(0.0));
    if let Some(g) = glyph {
        // An even box: a 13 pt icon centred in an even row would start on half a point and draw soft at scale 1.
        t = t.child(row().size(13.0, 14.0).child(g));
    }
    if failed {
        t = t.child(row().key("fetch-error").size(14.0, 14.0).radius(4.0).center().fill(c.danger.bg).child(text("!").font(k.ty.small_medium).color(c.danger.fg)));
    }
    if selected {
        t = t.border(1.5, c.border_strong);
    }
    t = super::tip(t, &summary_lines(item, tracked).join("\n")).transition(fade);
    // A token that has just arrived by a trip waits for the spark; under Reduce Motion nothing travels, so it lands at once.
    if let Some(trip) = s.lead.flow.arriving(&item.id, station).filter(|_| !cx.reduced) {
        t = t.enter_delay(trip.arrival());
    }
    menu(t, id)
}

// ---- the detail ------------------------------------------------------------------------------

/// The pressed token's detail under the lanes: the request, its checks and threads, a failed fetch in full, and
/// what the old cards offered: go to the worker, open the request, merge (only when it is ready; it asks first).
fn detail(cx: &Cx2, item: &WorkItem) -> El {
    let (s, k) = (cx.s, cx.k);
    let c = &k.c;
    let tracked = s.lead.tracked.get(&item.id);
    let review = tracked.and_then(|t| t.review.as_ref());
    let state = review.map(|r| r.state);
    let tone = tone(k, state);
    let id = item.id.clone();
    let chip = row().px(6.0).h(18.0).radius(5.0).center_y().fill(tone.tint).child(text(state_word(state)).font(k.ty.small_medium).color(tone.ink));
    let line = |text_: String, color: Color| text(text_).font(k.ty.small).color(color).wrap();
    let project = cx.projects.get(&project_id_of(item)).map_or(item.repo_name.as_str(), String::as_str);
    let mut facts = col().key("detail-facts").grow(1.0).min_w(0.0).gap(3.0);
    facts = facts.child(row().gap(8.0).center_y().child(text(item.branch.clone()).font(k.ty.ui_medium).color(c.text_base).truncate()).child(chip));
    match review.filter(|r| r.number.is_some()) {
        Some(r) => {
            facts = facts.child(line(format!("{} \u{b7} #{} {}", project, r.number.unwrap_or(0), r.title), c.text_muted));
            if r.checks.state != CheckState::None && r.state != ReviewState::Merged {
                facts = facts.child(line(r.checks.summary(), if r.checks.state == CheckState::Failing { c.danger.fg } else { c.text_faint }));
            }
            if r.unresolved > 0 {
                facts = facts.child(line(format!("{} unresolved", r.unresolved), c.warning.fg));
            }
        }
        None => facts = facts.child(line(format!("{} \u{b7} {}", project, request_facts(review, tracked.is_some())), c.text_faint)),
    }
    if let Some(error) = tracked.and_then(|t| t.error.as_deref()) {
        facts = facts.child(text(error.to_owned()).key("detail-error").font(k.ty.small).color(c.danger.fg).wrap());
    }
    let go = Button::new("Go to worker").variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press_tx(super::review::go(id.clone())).build(k).key(format!("board-go-{id}"));
    let browser = Button::new("Open request")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .disabled(review.is_none_or(|r| r.number.is_none()))
        .on_press_tx({
            let id = id.clone();
            move |s: &mut Rundr, tx: &mut Tx| s.run("review.request", json!({ "id": id }), tx)
        })
        .build(k)
        .key(format!("board-open-{id}"));
    let review_btn = Button::new("Review changes").variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press_tx({
        let id = id.clone();
        move |s: &mut Rundr, tx: &mut Tx| s.run("review.open", json!({ "id": id }), tx)
    }).build(k).key(format!("board-review-{id}"));
    let mut actions = row().key("detail-actions").gap(6.0).center_y().child(review_btn).child(go).child(browser);
    if state == Some(ReviewState::Ready) {
        let merging = s.lead.merging.contains(&id);
        actions = actions.child(
            Button::new(if merging { "Merging\u{2026}" } else { "Merge\u{2026}" })
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Small)
                .disabled(merging)
                .on_press_tx({
                    let id = id.clone();
                    move |s: &mut Rundr, tx: &mut Tx| s.run("review.merge", json!({ "id": id }), tx)
                })
                .build(k)
                .key(format!("board-merge-{id}")),
        );
    }
    let close = IconButton::new(&ic::XMARK_SMALL)
        .control_size(ControlSize::Small)
        .variant(IconButtonVariant::GhostMuted)
        .label("Close the detail")
        .on_press({
            let id = id.clone();
            move |s: &mut Rundr| s.lead.flow.select(&id)
        })
        .build(k)
        .key("detail-close");
    row()
        .key("board-detail")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(16.0)
        .fill(c.surface_base)
        .border_sides([0.0, 1.0, 0.0, 0.0], c.border_weak)
        .motion(k.motion.disclosure)
        .transition(Transition::opacity().springs(SpringPair::new(k.motion.control, k.motion.control)))
        .child(el().w(3.0).radius(1.5).fill(tone.mark))
        .child(facts)
        .child(actions)
        .child(super::tip(close, "Close the detail"))
}
