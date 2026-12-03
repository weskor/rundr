//! The shown tab: its split tree of panes (`layout::Node`). Terminal panes are `rundr_term`
//! elements; mod panes (a herdr-app feature rundr doesn't run) stay in the layout and show
//! an inert placeholder naming the mod. Dividers resize, a pane's header drags it to a new
//! place, zoom shows one pane alone.

use crate::geometry;
use crate::state::{DividerDrag, Rundr};
use rundr_core::layout::{Axis, Content, Kind, Node, Size};
use rundr_core::model::Tab;
use rune::{Color, Cursor, Cx, Drag, El, Live, Phase, Tx, col, el, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;
use rundr_ui::tokens::{border::Borders as _, motion, radius, space};
use rundr_ui::{card, theme};
use serde_json::{Value, json};

/// A pane header's height: the 24 pt step (`space::H_SMALL`).
const HEADER: f32 = space::H_SMALL;

pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit) -> El {
    // The panes lie on the deep ground, `INSET` from the sidebar, the right edge and the bottom; each pane is its own raised card, `SEAM` from the next (`divider`).
    let frame = card::area("main", theme::pal(k.dark));
    let Some(tab) = s.model.active_tab() else {
        return frame.child(empty(s, k));
    };
    let multi = tab.root.panes().len() > 1;
    // A narrow window with panes too narrow to share it shows the focused pane alone under a switcher (`narrow::one_pane`); none of the others is built.
    if let Some(shown) = crate::narrow::one_pane(s, tab)
        && let Some(n) = tab.root.find(&shown)
        && let Kind::Block { content } = &n.kind
    {
        let switcher = crate::narrow::switcher(s, k, tab);
        let alone = el().key("tree").w_full().grow(1.0).min_h(0.0).child(pane(s, cx, k, n, content, tab, true));
        return frame.child(switcher).child(alone);
    }
    let tree = node(s, cx, k, tab.shown(), tab, multi);
    frame.child(el().key("tree").w_full().h_full().child(tree))
}

/// Nothing to show: the layout has not arrived (the mark and one faint line), no space yet (the empty window), or a space with no tab (a new tab). The window and a tab are the composed card of
/// `rundr_ui::empty`: a title, a sentence, and a launcher for each first thing worth doing, each the row of a command that exists.
fn empty(s: &Rundr, k: &Kit) -> El {
    let theme = theme::pal(k.dark);
    if let Some(slot) = s.documents.get("").filter(|slot| !slot.available) {
        return card::raised(theme).key("empty-card").w_full().h_full().child(card::clipped(col().key("empty")).child(rundr_ui::empty::note(k, &slot.error.clone().unwrap_or_else(|| "Reading the layout\u{2026}".into()))));
    }
    let launch = |key: &str, glyph: &'static rune::Icon, title: &str, detail: &str, command: &'static str| {
        let keys = s.keymap.label_for(command).map(|label| super::keycaps(&label)).unwrap_or_default();
        rundr_ui::empty::launcher(k, key, glyph, title, detail, &keys).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run(command, Value::Null, tx))
    };
    let space = launch("launch-space", &ic::WORKSPACE_NEW, "New space", "A folder to work in, with its first terminal", "space.new");
    let automations = launch("launch-automations", &crate::icons::CLOCK, "Automations", "What reacts to an agent, a branch or a timer", "automations.open");
    if s.model.spaces.is_empty() {
        let machine = launch("launch-machine", &ic::SERVER, "Add machine", "Work on another computer over ssh", "machine.add");
        return rundr_ui::empty::card(k, "No spaces yet", "A space holds work on one machine, usually in one repo.", vec![space, machine, automations]);
    }
    let terminal = launch("launch-terminal", &ic::TERMINAL, "New terminal", "A tab with a shell in this space", "tab.new");
    let changes = launch("launch-changes", &crate::icons::CHANGES, "Open changes", "This branch against the one it merges into", "change.open");
    let files = launch("launch-files", &ic::FILETREE, "Open files", "Browse the files of this space", "files.open");
    rundr_ui::empty::card(k, "Nothing open here", "This space has no tab yet.", vec![terminal, changes, files, space, automations])
}

fn slot_size(slot: El, n: &Node, axis: Axis, total_weight: f32) -> El {
    let row = axis == Axis::Row;
    let mut slot = match n.size {
        Some(Size::Px { px }) => {
            if row { slot.w(px).h_full() } else { slot.h(px).w_full() }
        }
        other => {
            let w = match other {
                Some(Size::Weight { weight }) => weight,
                _ => 1.0,
            };
            let slot = slot.grow(w / total_weight);
            if row { slot.h_full() } else { slot.w_full() }
        }
    };
    if let Some(min) = n.min {
        slot = if row { slot.min_w(min) } else { slot.min_h(min) };
    }
    if let Some(max) = n.max {
        slot = if row { slot.max_w(max) } else { slot.max_h(max) };
    }
    slot
}

/// Reports where layout puts a node, for neighbours, drops and dividers.
fn tracked(e: El, id: &str) -> El {
    let id = id.to_owned();
    e.on_layout(move |s: &mut Rundr, r: [f32; 4]| {
        if s.rects.get(&id) != Some(&r) {
            s.rects.insert(id.clone(), r);
        }
    })
}

fn node(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, n: &Node, tab: &Tab, multi: bool) -> El {
    match &n.kind {
        Kind::Block { content } => pane(s, cx, k, n, content, tab, multi),
        Kind::Row { children } | Kind::Column { children } => {
            let axis = n.axis().unwrap();
            let shown: Vec<&Node> = children.iter().filter(|c| !c.hidden).collect();
            // Weights are shares of what the fixed-size siblings leave, so they always fill it.
            let total: f32 = shown
                .iter()
                .filter_map(|c| match c.size {
                    Some(Size::Px { .. }) => None,
                    Some(Size::Weight { weight }) => Some(weight),
                    None => Some(1.0),
                })
                .sum::<f32>()
                .max(f32::EPSILON);
            let mut e = if axis == Axis::Row { row() } else { col() };
            e = e.key(format!("node-{}", n.id)).w_full().h_full().min_w(0.0).min_h(0.0);
            for (i, child) in shown.iter().enumerate() {
                if i > 0 {
                    e = e.child(divider(s, k, n, axis, i - 1, &shown));
                }
                let slot = slot_size(el().key(format!("slot-{}", child.id)).min_w(0.0).min_h(0.0), child, axis, total);
                e = e.child(tracked(slot, &child.id).child(node(s, cx, k, child, tab, multi)));
            }
            tracked(e, &n.id)
        }
        Kind::Stack { .. } => match n.active_child() {
            Some(c) => node(s, cx, k, c, tab, multi),
            None => el(),
        },
    }
}

/// The seam between two siblings, which resizes them when dragged: `SEAM` of the deep ground between two cards, space and not a line; only while it is dragged is a line drawn in it, in the
/// `focus` colour.
fn divider(s: &Rundr, k: &Kit, container: &Node, axis: Axis, index: usize, shown: &[&Node]) -> El {
    let horizontal = axis == Axis::Row;
    let dragging = s.divider_drag.as_ref().is_some_and(|d| d.container == container.id && d.index == index);
    let line = el().fill(if dragging { k.c.border_focus } else { Color::TRANSPARENT }).a11y_hidden();
    let line = if horizontal { line.w(space::S1).h_full() } else { line.h(space::S1).w_full() };
    let hit = if horizontal { row().w(space::SEAM).h_full() } else { col().w_full().h(space::SEAM) };
    let mut hit = hit.key(format!("divider-{}-{index}", container.id)).center().cursor(if horizontal { Cursor::ResizeColumn } else { Cursor::ResizeRow }).child(line);
    if container.resizable() {
        let (container_id, a_id, b_id) = (container.id.clone(), shown[index].id.clone(), shown[index + 1].id.clone());
        hit = hit.on_drag(move |s: &mut Rundr, d: &mut Drag, _tx: &mut Tx| {
            let along = |r: [f32; 4]| if horizontal { (r[0], r[2]) } else { (r[1], r[3]) };
            match d.phase {
                Phase::Down => {
                    s.divider_drag = Some(DividerDrag { container: container_id.clone(), index });
                }
                Phase::Move => {
                    let (Some(ra), Some(rb)) = (s.rects.get(&a_id).copied(), s.rects.get(&b_id).copied()) else { return };
                    let p = d.window_point();
                    let pointer = if horizontal { p[0] } else { p[1] };
                    let Some(parent) = s.find_node_mut(&container_id) else { return };
                    let Some(children) = parent.children_mut() else { return };
                    let (Some(ia), Some(ib)) = (children.iter().position(|c| c.id == a_id), children.iter().position(|c| c.id == b_id)) else { return };
                    let (sa, sb) = (children[ia].size, children[ib].size);
                    let (min, max) = (children[ia].min, children[ia].max);
                    let (na, nb) = geometry::resize_pair(along(ra), along(rb), pointer, sa, sb, min, max);
                    children[ia].size = na;
                    children[ib].size = nb;
                }
                Phase::Up => {
                    s.divider_drag = None;
                    s.flush_documents(false);
                }
            }
        });
    }
    hit
}

/// The terminal a pane shows: its own, or the one swapped in.
fn shown_address<'a>(s: &'a Rundr, n: &'a Node, content: &'a Content) -> Option<&'a str> {
    match content {
        Content::Terminal { terminal } => Some(s.swapped.get(&n.id).map(String::as_str).unwrap_or(terminal)),
        _ => None,
    }
}

/// The id a terminal's frame carries as `El::matched`, wherever it is drawn (a pane, the zoomed
/// pane, the peek over the tab), so the frame flies between those places.
pub fn flight_id(address: &str) -> String {
    format!("term:{address}")
}

/// What holds a pane's content at the top of its frame while the frame flies. rune centres a
/// `matched_crop` flight's content on the moving frame's height, `(moving - landed) / 2` below its
/// top, so a split that halves a pane's height would float its header mid-frame. rune reports a
/// flight's rect to no handler, but the view knows both ends: `shift` is set to a share of the
/// opposite of that offset when the flight starts, and released a frame later to zero on the
/// overlay spring, quicker than the flight's own (`disclosure`), so it catches up with it. The
/// shares are below the full offset (the flight has travelled a little by the frame the shift
/// lands, and a full one pushes the header above the frame): half the height change times
/// `HOLD_SHRINKING` or `HOLD_GROWING`, found by measuring the header in rendered pixels
/// (`app/tests/motion.rs`). The header stays whole inside the frame; it sits at most about 14
/// points below the frame's top on the flight's first frame and 9 after.
const HOLD_SHRINKING: f32 = 0.375;
const HOLD_GROWING: f32 = 0.43;

#[derive(Clone)]
pub struct Flight {
    /// The pane's parent (or `zoom`) in the last view: a split, a move or a zoom change it, a
    /// resize doesn't, and only those start a flight.
    place: String,
    /// The place changed in the last view: the frame's next layout starts a flight.
    armed: std::rc::Rc<std::cell::Cell<bool>>,
    shift: Live<[f32; 2]>,
}

fn pane(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, n: &Node, content: &Content, tab: &Tab, multi: bool) -> El {
    let focused = tab.focused_pane().as_deref() == Some(n.id.as_str()) && s.model.active_tab().is_some_and(|t| t.id == tab.id);
    let address = shown_address(s, n, content);
    // The peek card shows this terminal: the frame flies out to it, and leaves a hole.
    let lifted = address.is_some() && s.is_peeking() == address;
    let body = match content {
        _ if lifted => None,
        Content::Terminal { terminal } => Some(terminal_body(s, cx, k, n, terminal)),
        Content::Mod { name, .. } => Some(placeholder(k, &format!("mod: {name}"), "This pane is a herdr-app mod. rundr keeps it in the layout untouched but can't show it.")),
        Content::Context { .. } | Content::Agent { .. } => Some(placeholder(k, "layout block", "This block belongs to a herdr-app window layout; rundr doesn't draw it.")),
    };
    let dark = k.dark;
    let bg = crate::look::terminal_theme(dark, 1.0).bg;
    let fill = crate::look::color_of(bg);
    let id = address.map_or_else(|| format!("pane-{}", n.id), flight_id);
    // Each pane is its own raised card on the deep ground (`card::raised`), in the terminal's own ground; the focused pane is told by its title's ink (`header`), not by a border. Its content
    // is `card::clipped` to the corners, and the clip is the element that flies (`matched_crop`): a clip nested under the flier takes its landed rectangle and hides the header while it flies.
    let mut frame = card::raised(theme::pal(dark))
        .key(if lifted { format!("hole-{}", n.id) } else { format!("pane-{}", n.id) })
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(fill);
    let mut clip = card::clipped(col().key(format!("clip-{}", n.id)));
    if !lifted {
        // A split, a close, a move or a zoom put the frame somewhere else in the tree: it flies there, its grid already at the size it lands at and cropped to the moving frame. The card
        // (its ring and shadows) flies beside its clipped content, on the same spring: the content clips itself, which cuts its own shadow, so the two are one pair of elements.
        frame = frame.matched(format!("{id}:card")).motion(k.motion.disclosure);
        clip = clip.matched(id).matched_crop().motion(k.motion.disclosure);
    }
    if let Some(body) = body {
        let place = if tab.zoomed.as_deref() == Some(n.id.as_str()) { "zoom".to_owned() } else { tab.root.parent_of(&n.id).map_or_else(String::new, |p| p.id.clone()) };
        let flight = {
            let mut flights = s.flights.borrow_mut();
            let f = flights.entry(n.id.clone()).or_insert_with(|| Flight { place: place.clone(), armed: Default::default(), shift: Live::new([0.0; 2]) });
            if f.place != place {
                f.place = place;
                // Under Reduce Motion nothing flies, so nothing needs holding.
                f.armed.set(!cx.is_reduced_motion());
            }
            f.clone()
        };
        let mut inner = col().key(format!("content-{}", n.id)).w_full().grow(1.0).min_h(0.0).live_offset(flight.shift.smooth(k.motion.overlay));
        // A tab of one pane has no header; one where an automation typed a message that waits has it, for as long as the message waits.
        let waiting = address.and_then(|a| s.autos.marks.get(a)).is_some_and(|m| m.header().is_some());
        if multi || tab.zoomed.is_some() || waiting {
            inner = inner.child(header(s, k, n, content, tab, focused));
        }
        frame = frame.child(clip.child(inner.child(body)));
        let (id, armed, shift) = (format!("{}#frame", n.id), flight.armed, flight.shift);
        return frame.on_layout_tx(move |s: &mut Rundr, r: [f32; 4], tx: &mut Tx| {
            let before = s.rects.get(&id).copied();
            if before != Some(r) {
                s.rects.insert(id.clone(), r);
            }
            if armed.replace(false)
                && let Some(before) = before
                && (before[3] - r[3]).abs() > 0.5
            {
                shift.snap([0.0, (r[3] - before[3]) * if r[3] < before[3] { HOLD_SHRINKING } else { HOLD_GROWING }]);
                // Drawn at the start of the flight; the next poll lets it go to the spring.
                s.releases.push(shift.clone());
                tx.wake_after(std::time::Duration::ZERO);
            }
        });
    }
    tracked(frame, &format!("{}#frame", n.id))
}

fn header(s: &Rundr, k: &Kit, n: &Node, content: &Content, tab: &Tab, focused: bool) -> El {
    let c = &k.c;
    let id = n.id.clone();
    let (title, icon) = face(s, n, content);
    let zoomed = tab.zoomed.as_deref() == Some(n.id.as_str());
    let button = |icon: &'static rune::Icon, label: &'static str, key: String, action: &'static str, id: String| {
        let button = IconButton::new(icon)
            .variant(IconButtonVariant::GhostMuted)
            .label(label)
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run(action, json!({ "pane": id }), tx))
            .build(k)
            .key(key);
        // The keys act on the focused pane, so only its header shows them.
        super::tip_keys(&s.keymap, button, label, focused.then_some(action))
    };
    let buttons = row()
        .gap(0.0)
        .center_y()
        // Dictation's mic, on the focused pane's header, while it is on (`toolbox::dictation`).
        .children(crate::toolbox::dictation::mic(s, k, focused))
        // Close stays; the other action fades in on the pointer or the keyboard (`motion::reveal`).
        .child(motion::reveal(button(if zoomed { &ic::COLLAPSE } else { &ic::EXPAND }, if zoomed { "Show all panes" } else { "Zoom pane" }, format!("zoom-{id}"), "pane.zoom", id.clone())))
        .child(button(&ic::XMARK_SMALL, "Close pane", format!("close-{id}"), "pane.close", id.clone()));
    let drag_id = id.clone();
    let press_id = id.clone();
    let dragging = s.drag.state.dragging_pane() == Some(id.as_str());
    // Panes move by their header; the grip takes the icon's place on hover (and while it's being
    // dragged), so it never covers the title.
    let movable = tab.zoomed.is_none();
    let program = match icon {
        Some((icon, tint)) => super::program_icon(s, k, &icon, tint, 13.0, if focused { c.text_base } else { c.text_muted }),
        None => el().size(13.0, 13.0),
    };
    let lead = if movable {
        let program = if dragging { program.opacity(0.0) } else { motion::conceal(program) };
        el().key(format!("lead-{id}")).size(13.0, 13.0).child(program).child(grip(k, &id, dragging))
    } else {
        program
    };
    let marked = shown_address(s, n, content).and_then(|address| s.autos.marks.get(address)).and_then(|mark| mark.header());
    // The card's own fill and a hairline under it: no band of another grey.
    let header = motion::fade_group(row().key(format!("header-{id}")))
        .w_full()
        .h(HEADER)
        .px(space::S4)
        .gap(7.0)
        .center_y()
        .rule_bottom(c.border_muted)
        .child(lead)
        .child(text(title).font(k.ty.small).color(if focused { c.text_base } else { c.text_faint }).truncate().grow(1.0).shrink().min_w(0.0))
        // A message an automation typed waits on the terminal's input line: the header says so until it is submitted or cleared (`autopage::mark`).
        .children(marked.map(|words| text(words).key(format!("header-auto-{id}")).font(k.ty.small).color(c.warning.fg).single_line()))
        .child(buttons)
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", json!({ "pane": press_id }), tx));
    if movable { crate::drag::pane(header.cursor(if dragging { Cursor::Grabbing } else { Cursor::Grab }), &drag_id) } else { header }
}

/// What a pane's header names it by and its icon: the terminal's own title, else the name the core knows it by, else its program; its program's shipped
/// icon and whether it takes the colour it sits in.
fn face(s: &Rundr, n: &Node, content: &Content) -> (String, Option<(String, bool)>) {
    match content {
        Content::Terminal { terminal } => {
            let rec = s.live.get(terminal);
            let pname = rec.and_then(|r| r["program"]["name"].as_str()).unwrap_or("terminal").to_owned();
            // Its own title, else the name core knows it by, else the program.
            let own = s.terms.get(&s.pane_key(&n.id)).map(|t| t.title.clone()).filter(|t| !t.is_empty() && t != terminal);
            let named = rec.and_then(|r| r["name"].as_str()).filter(|n| !n.is_empty()).map(str::to_owned);
            let title = own.or_else(|| rec.and_then(|r| r["title"].as_str().filter(|t| !t.is_empty()).map(str::to_owned))).or(named).unwrap_or_else(|| pname.clone());
            let prog = rec.map(|r| &r["program"]);
            (title, prog.and_then(|p| p["icon"].as_str()).map(|i| (i.to_owned(), prog.is_none_or(|p| p["tint"] != false))))
        }
        Content::Mod { name, .. } => (format!("mod: {name}"), Some(("program".to_owned(), true))),
        _ => ("layout block".into(), Some(("program".to_owned(), true))),
    }
}

/// The title and icon of pane `pane` (by id), for what shows it away from its header: the drag's lifted copy, the narrow window's pane switcher.
pub fn pane_face(s: &Rundr, pane: &str) -> (String, Option<(String, bool)>) {
    let node = s.model.tabs().find_map(|t| t.root.find(pane));
    match node.and_then(|n| n.content().map(|c| (n, c))) {
        Some((n, content)) => face(s, n, content),
        None => (String::new(), None),
    }
}

/// The header's grip: two rows of three dots in the icon's slot, shown while the pointer is over
/// the header (a fade on `motion::HOVER_FADE`, as the program icon's) and while the pane is dragged. It takes no input: the
/// header drags.
fn grip(k: &Kit, pane: &str, dragging: bool) -> El {
    let c = &k.c;
    let dot = || el().size(2.0, 2.0).radius(radius::round(2.0)).fill(if dragging { c.text_base } else { c.text_muted });
    let line = || row().gap(2.0).child(dot()).child(dot()).child(dot());
    let dots = col().key(format!("grip-{pane}")).gap(2.0).child(line()).child(line());
    let dots = if dragging { dots } else { dots.group_opacity(0.0, 1.0) };
    row().absolute(0.0, 0.0).w_full().h_full().center().inert().a11y_hidden().child(dots)
}

fn placeholder(k: &Kit, title: &str, detail: &str) -> El {
    let c = &k.c;
    col()
        .key("placeholder")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .center()
        .gap(6.0)
        .padding(16.0)
        .child(text(title.to_owned()).font(k.ty.ui_medium).color(c.text_muted))
        .child(text(detail.to_owned()).font(k.ty.small).color(c.text_faint).wrap())
}

/// A terminal: its element once attached, else what it's waiting for.
fn terminal_body(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, n: &Node, own: &str) -> El {
    let key = s.pane_key(&n.id);
    let slot = s.terms.get(&key);
    let address = s.swapped.get(&n.id).map(String::as_str).unwrap_or(own);
    let Some(slot) = slot else {
        // The terminal is on its way: the mark and one faint line, sitting high (OpenCode's empty pane).
        return rundr_ui::empty::note(k, "Attaching\u{2026}");
    };
    let view = s.terminal_element(&key, cx, Some(&n.id));
    let mut body = col().key(format!("body-{}", n.id)).w_full().grow(1.0).min_h(0.0);
    if let Some(view) = view {
        body = body.child(view);
    }
    if let Some(why) = &slot.ended {
        body = body.child(banner(k, &format!("{address} ended: {why}")));
    } else if slot.lost {
        body = body.child(banner(k, "Lost the core; reconnecting\u{2026}"));
    }
    body
}

fn banner(k: &Kit, message: &str) -> El {
    row()
        .key("banner")
        .absolute(8.0, 8.0)
        .px(10.0)
        .py(4.0).radius(crate::tokens::radius::CONTROL)
        .fill(k.c.layer_03)
        .child(text(message.to_owned()).font(k.ty.small).color(k.c.text_base))
}

impl Rundr {
    /// Any node of any tab (a container to resize), by id.
    pub fn find_node_mut(&mut self, id: &str) -> Option<&mut Node> {
        self.model.spaces.iter_mut().flat_map(|p| p.tabs.iter_mut()).find_map(|c| c.root.find_mut(id))
    }
}
