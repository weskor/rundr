//! The shown tab: its split tree of panes (`layout::Node`). Terminal panes are `rundr_term`
//! elements; mod panes (a herdr-app feature rundr doesn't run) stay in the layout and show
//! an inert placeholder naming the mod. Dividers resize, a pane's header drags it to a new
//! place, zoom shows one pane alone.

use opencode_ui::focus::FocusExt as _;
use rundr_core::geometry;
use crate::state::{DividerDrag, Rundr};
use rundr_core::layout::{Axis, Content, Kind, Node, Size};
use rundr_core::model::Tab;
use rune::{Cursor, Cx, Drag, El, Live, Phase, Transition, Tx, col, el, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;
use rundr_ui::tokens::{border::Borders as _, motion, radius, space};
use rundr_ui::{card, pane, pane_lit as lit, theme};
use serde_json::{Value, json};

pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, right: f32) -> El {
    // The panes lie on the deep ground, `INSET` from the sidebar, the right edge (`right`: none while the side region is beside them) and the bottom; each pane is its own raised card, `SEAM` from the next (`divider`).
    let frame = card::area_beside("main", theme::pal(k.dark), right);
    let Some(tab) = s.model.active_tab() else {
        return frame.child(empty(s, k));
    };
    // The tree never draws the floating pane (its card does): a tab with nothing else to draw says where its pane is.
    if s.float_pane().is_some() && s.tree_blocks(tab).is_empty() {
        return frame.child(floating_empty(k));
    }
    // A split, or a side panel beside a single pane, says which card has the keyboard: the title's ink, and the ring when a key put it there.
    let multi = tab.root.panes().len() > 1 || s.side_state().is_open();
    // A narrow window with panes too narrow to share it shows the focused pane alone under a switcher (`narrow::one_pane`); none of the others is built.
    if let Some(shown) = crate::narrow::one_pane(s, tab)
        && let Some(n) = tab.root.find(&shown)
        && let Kind::Block { content } = &n.kind
    {
        let switcher = crate::narrow::switcher(s, k, tab);
        let alone = el().key("tree").w_full().grow(1.0).min_h(0.0).child(pane(s, cx, k, n, content, tab, true));
        return frame.child(switcher).child(alone);
    }
    let tree = node(s, cx, k, s.tree_root(tab), tab, multi);
    frame.child(el().key("tree").w_full().h_full().child(tree))
}

/// A tab whose only pane floats: its card is over the main area, and this card says so, with the way back (`float.dock`).
fn floating_empty(k: &Kit) -> El {
    let p = theme::pal(k.dark);
    let dock = rundr_ui::buttons::text_button(p, "float-empty-dock", "Dock back", false).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("float.dock", Value::Null, tx));
    card::raised(p).key("empty-card").w_full().h_full().child(card::clipped(col().key("empty")).child(rundr_ui::empty::state(p, "float-empty", "Its pane is floating", "The card over this tab holds it.", false, Some(dock))))
}

/// Nothing to show: the layout has not arrived (the mark and one faint line), no space yet (the empty window), or a space with no tab (a new tab). The window and a tab are the composed card of
/// `rundr_ui::empty`: a title, a sentence, and a launcher for each first thing worth doing, each the row of a command that exists.
fn empty(s: &Rundr, k: &Kit) -> El {
    let theme = theme::pal(k.dark);
    if let Some(slot) = s.documents.get("").filter(|slot| !slot.available) {
        return card::raised(theme).key("empty-card").w_full().h_full().child(card::clipped(col().key("empty")).child(rundr_ui::empty::note(k, &slot.error.clone().unwrap_or_else(|| "Reading the layout\u{2026}".into()))));
    }
    let launch = |key: &str, glyph: &'static rune::Icon, title: &str, detail: &str, command: &'static str| {
        let keys = s.keymap.caps_for(command).unwrap_or_default();
        rundr_ui::empty::launcher(k, key, glyph, title, detail, &keys).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run(command, Value::Null, tx))
    };
    let space = launch("launch-space", &ic::WORKSPACE_NEW, "New space", "A folder with its first terminal", "space.new");
    let automations = launch("launch-automations", &rundr_ui::icons::CLOCK, "Automations", "Run things when agents finish", "automations.open");
    if s.model.spaces.is_empty() {
        let machine = launch("launch-machine", &ic::SERVER, "Add machine", "Work on another computer over ssh", "machine.add");
        return rundr_ui::empty::card(k, "No spaces yet", "A space holds work on one machine, usually in one repo.", vec![space, machine, automations]);
    }
    let terminal = launch("launch-terminal", &ic::TERMINAL, "New terminal", "A tab with a shell in this space", "tab.new");
    let changes = launch("launch-changes", &rundr_ui::icons::CHANGES, "Open changes", "Diff against the base branch", "change.open");
    let files = launch("launch-files", &ic::FILETREE, "Open files", "Browse the files of this space", "files.open");
    rundr_ui::empty::card(k, "Nothing open here", "This space has no tab yet.", vec![terminal, changes, files, space, automations])
}

fn slot_size(slot: El, n: &Node, axis: Axis, total_weight: f32, skip: Option<&str>) -> El {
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
    // In a row a slot is never narrower than the floors of the panes in it (`narrow::one_pane` shows one pane alone when they do not fit the room).
    if row {
        slot = slot.min_w(rundr_core::narrow::slot_min(n, axis, skip, rundr_ui::tokens::space::SEAM));
    } else if let Some(min) = n.min {
        slot = slot.min_h(min);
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
            let shown: Vec<&Node> = children.iter().filter(|c| !c.hidden && s.float_pane() != Some(c.id.as_str())).collect();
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
                let slot = slot_size(el().key(format!("slot-{}", child.id)).min_w(0.0).min_h(0.0), child, axis, total, s.float_pane());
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

/// The seam between two siblings, which resizes them when dragged: `SEAM` of the deep ground between two cards (`pane::seam`), space and not a line; the resize cursor over it, and a line while it is dragged.
fn divider(s: &Rundr, k: &Kit, container: &Node, axis: Axis, index: usize, shown: &[&Node]) -> El {
    let horizontal = axis == Axis::Row;
    let dragging = s.drag.divider.as_ref().is_some_and(|d| d.container == container.id && d.index == index);
    let mut hit = pane::seam(theme::pal(k.dark), format!("divider-{}-{index}", container.id), horizontal, dragging, container.resizable());
    if container.resizable() {
        let (container_id, a_id, b_id) = (container.id.clone(), shown[index].id.clone(), shown[index + 1].id.clone());
        hit = hit.on_drag(move |s: &mut Rundr, d: &mut Drag, _tx: &mut Tx| {
            let along = |r: [f32; 4]| if horizontal { (r[0], r[2]) } else { (r[1], r[3]) };
            match d.phase {
                Phase::Down => {
                    s.drag.divider = Some(DividerDrag { container: container_id.clone(), index });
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
                    s.drag.divider = None;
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
/// pane), so the frame flies between those places when a drag drops it somewhere else (`motion::Reason::Flight`: a command lands at once).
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
    let focused = tab.focused_pane().as_deref() == Some(n.id.as_str()) && s.model.active_tab().is_some_and(|t| t.id == tab.id) && !s.side_keys() && s.float_keys().is_none();
    let address = shown_address(s, n, content);
    // The peek card shows this terminal: the frame leaves a hole.
    let lifted = address.is_some() && s.is_peeking() == address;
    let body = match content {
        _ if lifted => None,
        Content::Terminal { terminal } => Some(terminal_body(s, cx, k, n, terminal)),
        Content::Mod { name, .. } => Some(placeholder(k, &format!("mod: {name}"), "This pane is a herdr-app mod. rundr keeps it in the layout untouched but can't show it.")),
        Content::Context { .. } | Content::Agent { .. } => Some(placeholder(k, "layout block", "This block belongs to a herdr-app window layout; rundr doesn't draw it.")),
        // A terminal that is being started: its title is the header's, the body the empty pane (`starts`).
        Content::Starting { .. } => Some(crate::starts::body(s, k, &n.id)),
    };
    let dark = k.dark;
    let fill = rundr_feature_settings::colours::color_of(rundr_feature_settings::colours::terminal_theme(dark, 1.0).bg);
    let id = address.map_or_else(|| format!("pane-{}", n.id), flight_id);
    // Each pane is its own raised card on the deep ground (`card::raised`), in the terminal's own ground; the focused pane is told by its title's ink and weight (`header`) and, while the keyboard put focus in a
    // split, by the 2 pt `focus` ring inset in the card (an overlay painted after the content, which would cover the card's own edge), never by a border or a band. Its content is `card::clipped` to the corners,
    // and the clip is the element that flies (`matched_crop`): a clip nested under the flier takes its landed rectangle and hides the header while it flies.
    let pal = theme::pal(dark);
    let mut frame = card::raised(pal).key(if lifted { format!("hole-{}", n.id) } else { format!("pane-{}", n.id) }).w_full().h_full().min_w(0.0).min_h(0.0).fill(fill);
    let mut clip = card::clipped(col().key(format!("clip-{}", n.id)));
    if !lifted {
        // A drag that drops the pane somewhere else in the tree: the frame flies there, its grid already at the size it lands at and cropped to the moving frame (a split, a close, a zoom land at once). The card
        // (its ring and shadows) flies beside its clipped content, on the same spring: the content clips itself, which cuts its own shadow, so the two are one pair of elements.
        // A pane that comes or goes with its tab appears and leaves at once (no transition): only a card that moves flies.
        frame = rundr_ui::motion::animated(frame.matched(format!("{id}:card")).matched_motion(motion::flight()).frame_motion(motion::INSTANT).transition(Transition::none()), rundr_ui::motion::Reason::Flight);
        clip = rundr_ui::motion::animated(clip.matched(id).matched_crop().matched_motion(motion::flight()).frame_motion(motion::INSTANT).transition(Transition::none()), rundr_ui::motion::Reason::Flight);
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
        let mut inner = rundr_ui::motion::instant(col().key(format!("content-{}", n.id)).w_full().grow(1.0).min_h(0.0).live_offset(flight.shift.smooth(k.motion.overlay)));
        inner = inner.child(rundr_ui::region::wrap("headers", rundr_ui::region::Fill::Width, header(s, k, n, content, tab, focused, fill)));
        // The element that has the keyboard for the pane: its terminal, or, while it starts, the placeholder.
        let holder = s.terms.get(&s.pane_key(&n.id)).map(|slot| slot.term.key().to_owned()).or_else(|| s.starts.get(&n.id).map(|_| crate::starts::element_key(&n.id)));
        let ring = holder.filter(|_| multi).map(|holder| {
            use opencode_ui::focus::{INSET, WIDTH, color};
            el().key(format!("ring-{}", n.id)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert().a11y_hidden().focus_ring_for(holder, WIDTH, INSET, color(pal)).focus_ring_radius(radius::CARD)
        });
        frame = frame.child(clip.child(inner.child(body))).children(ring);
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

fn header(s: &Rundr, k: &Kit, n: &Node, content: &Content, tab: &Tab, focused: bool, fill: rune::Color) -> El {
    /// One of the header's 24 pt icon buttons; `keys` is the command whose keys its tooltip shows (they act on the focused pane, so only its header passes one).
    fn action(s: &Rundr, k: &Kit, icon: &'static rune::Icon, label: &'static str, key: String, keys: Option<&'static str>, press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
        // The header is the top of a clipped card: the ring is drawn inside the button, as a row's is (an outer ring was cut to its bottom arc: census `pose-focus-clipped`).
        let button = IconButton::new(icon).variant(IconButtonVariant::GhostMuted).label(label).on_press_tx(press).build(k).key(key).focus_inset(rundr_ui::theme::pal(k.dark)).preserve_focus_on_press(true);
        rundr_settings::keys::tip_keys(&s.keymap, button, label, keys)
    }
    let id = n.id.clone();
    let (title, icon) = face(s, n, content);
    // Shown by itself under the switcher, whose lit chip is its title: the header keeps its lead and actions and drops the words.
    let alone = crate::narrow::one_pane(s, tab).is_some();
    let zoomed = tab.zoomed.as_deref() == Some(n.id.as_str());
    let (zoom_id, split_id, menu_id, close_id, press_id, drag_id, context_id, hover_id, focus_id) = (id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
    let (zoom_label, zoom_icon) = if zoomed { ("Show all panes", &ic::COLLAPSE) } else { ("Zoom pane", &ic::EXPAND) };
    // Every action but close fades in on the pointer or the keyboard (`motion::reveal`); the dictation's mic is one, while no recording is on.
    let mic = rundr_feature_dictation::mic(s, k, focused);
    let has_mic = mic.is_some();
    // What the pointer reveals (zoom, split, the menu) is laid by `pane::header` over the title's end, before the mark, the chip and the mic: nothing is reserved at rest.
    let revealed = row()
        .key(format!("reveal-{id}"))
        .center_y()
        .child(action(s, k, zoom_icon, zoom_label, format!("zoom-{id}"), focused.then_some("pane.zoom"), move |s, tx| s.run("pane.zoom", json!({ "pane": zoom_id }), tx)))
        .child(action(s, k, &ic::SPLIT, "Split right", format!("split-{id}"), focused.then_some("pane.split:right"), move |s, tx| s.run("pane.split", json!({ "direction": "right", "pane": split_id }), tx)))
        .child(rundr_ui::menu::trigger(action(s, k, &ic::OUTLINE_DOTS, "Pane menu", format!("menu-{id}"), None, move |s, tx| crate::menus::pane_under(s, &menu_id, tx)), rundr_ui::tokens::colors(k.dark), s.menu_open_at(&format!("menu-{id}"))));
    let close = action(s, k, &ic::XMARK_SMALL, "Close pane", format!("close-{id}"), focused.then_some("pane.close"), move |s, tx| s.run("pane.close", json!({ "pane": close_id }), tx));
    let actions = pane::Actions { mic, revealed: s.drag.lit.shows(&id).then_some(revealed), always: close, fill };
    let dragging = s.drag.state.dragging_pane() == Some(id.as_str());
    // Panes move by their header; the grip takes the icon's place on hover (and while it's being dragged), so it never covers the title.
    let movable = tab.zoomed.is_none();
    let program = match icon {
        // The focused header's lead is in the full icon ink, the others' in the faint one at 60 %: a second cue beside the title's weight, which light needs.
        Some((icon, tint)) if focused => super::program_icon(s, k, &icon, tint, space::ICON, rundr_ui::tokens::colors(k.dark).icon),
        Some((icon, tint)) => super::program_icon(s, k, &icon, tint, space::ICON, rundr_ui::tokens::colors(k.dark).icon_faint).opacity(0.6),
        None => el().size(space::ICON, space::ICON),
    };
    let marked = shown_address(s, n, content).and_then(|address| held_strip(s, k, &id, address).or_else(|| s.sends.waiting_ticket(address).map(|_| waiting_strip(k, &id, address))).or_else(|| s.sends.marked(address).then(|| pane::sent(k, &id, "Sent"))));
    let ports = shown_address(s, n, content).and_then(|address| rundr_feature_ports::chip(s, k, &id, address, rune::memo::layout_size(&format!("header-{id}")).zip(rune::memo::layout_size(&format!("close-{id}"))).map(|(h, c)| pane::chip_room(h[0], c[0] + if has_mic { rune::memo::layout_size("dictate").map_or(0.0, |m| m[0]) } else { 0.0 }))));
    let header = pane::header(k, &id, pane::lead(k, &id, program, movable, dragging), if alone { "" } else { &title }, focused, marked.into_iter().chain(ports).collect(), actions)
        // Named by the pane's title even where the switcher's lit chip is what draws it.
        .label(title.clone())
        .on_hover_change(move |s: &mut Rundr, inside, _: &mut Tx| lit::step(&mut s.drag.lit, lit::Event::Pointer { pane: hover_id.clone(), inside }))
        .on_focus_within_change(move |s: &mut Rundr, inside, _: &mut Tx| lit::step(&mut s.drag.lit, lit::Event::Keys { pane: focus_id.clone(), inside }))
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("pane.focus", json!({ "pane": press_id }), tx))
        .on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| crate::menus::pane_at(s, &context_id, [press.x, press.y], tx));
    // A live microphone is unmistakable: the rule under the header of the pane that is heard is `danger` while it records.
    let header = if focused && rundr_feature_dictation::recording(s) { header.rule_bottom(rundr_ui::tokens::colors(k.dark).danger) } else { header };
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
        // The program it will be, from the first frame: the header has its lead, and what replaces it later does not move.
        Content::Starting { starting } => {
            let program = s.starts.get(&n.id).map(|i| rundr_core::programs::of(None, &i.request.argv));
            (starting.clone(), program.and_then(|p| p.icon.map(|icon| (icon, p.tint))))
        }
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
        // The terminal is on its way: a wait (`problem::Waiting`: the working mark and its one line, sitting high), or, for the first 300 ms of a saved window, the faint mark alone.
        return match s.pane_wait() {
            "" => rundr_ui::empty::note(k, ""),
            line => rundr_ui::problem::Waiting::<Rundr>::new(&format!("pane-wait-{}", n.id), line).build(k),
        };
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
        .py(4.0).radius(rundr_ui::tokens::radius::CONTROL)
        .fill(k.c.layer_03)
        .child(text(message.to_owned()).font(k.ty.small).color(k.c.text_base))
}

impl Rundr {
    /// Any node of any tab (a container to resize), by id.
    pub fn find_node_mut(&mut self, id: &str) -> Option<&mut Node> {
        self.model.spaces.iter_mut().flat_map(|p| p.tabs.iter_mut()).find_map(|c| c.root.find_mut(id))
    }
}

/// The strip a pane's header draws while the core holds a person's own send for them to finish typing there: what it is waiting for, and Cancel (the window stops waiting; the core may still type it).
fn waiting_strip(k: &Kit, id: &str, address: &str) -> El {
    let address = address.to_owned();
    let cancel = pane::held_action(k, id, "Cancel").on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.send_give_up(&address, tx));
    pane::held(k, id, "Waiting for you to finish typing in the terminal\u{2026}", vec![cancel])
}

/// The strip a pane's header draws for the messages an automation holds for its terminal (Hold for me: nothing was sent): "An automation has a message for this agent", and Send, Edit and Discard. While
/// the send is in flight there are no actions; when it failed the reason is the words and Send tries again.
fn held_strip(s: &Rundr, k: &Kit, id: &str, address: &str) -> Option<El> {
    use rundr_automations::engine::HeldPhase;
    let client = &s.automations.as_ref()?.client;
    // The person's own queue has its strip; what an automation holds for them has this one.
    let queue = client.queued_for(address).and_then(|held| s.queued_for(&held).map(|q| (held, q))).map(|(held, q)| {
        let (workspace, terminal) = (held.workspace.clone(), held.terminal.clone());
        let show = pane::queue_show(k, id).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.queue_open(&workspace, &terminal, tx));
        match held.phase {
            HeldPhase::Sending => pane::queued(k, id, None, "Sending the next queued message\u{2026}", Vec::new()),
            HeldPhase::Editing => pane::queued(k, id, None, "Editing a queued message\u{2026}", vec![show]),
            _ => pane::queued(k, id, Some(q.count), &q.detail(), vec![show]),
        }
    });
    let Some(held) = client.held_for(address) else { return queue };
    let (workspace, terminal) = (held.workspace.clone(), held.terminal.clone());
    let button = |label: &'static str| pane::held_action(k, id, label);
    // What the buttons act on is what this strip shows: each carries the stamp it was drawn with.
    let shown = rundr_automations::engine::stamp(&held.items);
    let (send, edit, discard) = ((workspace.clone(), terminal.clone(), shown.clone()), (workspace.clone(), terminal.clone(), shown.clone()), (workspace, terminal, shown));
    // The strip's buttons go while it sends. A keyboard that was on one of them (a key had reached it) is the strip's own terminal's again, by Space or by a press, never the neighbour Rune picks (Close pane); one that was elsewhere stays there.
    let send = pane::held_send(k, id).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
        rundr_feature_automations_ui::autos_held_send(s, &send.0, &send.1, Some(&send.2));
        if tx.focused().is_some_and(|key| key.starts_with("held-")) { s.model.focus_pane_of(&send.1); s.follow_focus(tx); s.focus_element_ringed(tx, false) }
    });
    let edit = button("Edit").on_press_tx(move |s: &mut Rundr, tx: &mut Tx| rundr_feature_automations_ui::autos_held_edit(s, &edit.0, &edit.1, Some(&edit.2), tx));
    let discard = button("Discard").on_press_tx(move |s: &mut Rundr, tx: &mut Tx| rundr_feature_automations_ui::autos_held_discard_ask(s, &discard.0, &discard.1, &discard.2, tx));
    // What this window asked a moment ago and the engine has not answered: no buttons; one it would not take (or did not answer): why, and the buttons again (Send is "Try again").
    let calls = &s.autos.calls;
    let held_key = rundr_feature_automations_ui::calls::keys::held(&held.terminal);
    let auto = match held.phase {
        _ if calls.is_pending(&held_key) => pane::held(k, id, "Sending the message\u{2026}", Vec::new()),
        _ if calls.failure(&held_key).is_some() => pane::held(k, id, &format!("Not done: {}", calls.failure(&held_key).unwrap_or_default()), vec![send, discard]),
        HeldPhase::Sending => pane::held(k, id, "Sending the message\u{2026}", Vec::new()),
        // Also Edit: a dialog that died with its window leaves the hold being edited, and Edit (Show, for the queue's messages) is the way back the engine's words name.
        HeldPhase::Editing => pane::held(k, id, "Editing the message\u{2026}", vec![edit]),
        HeldPhase::Failed => pane::held(k, id, &format!("Not sent: {}", held.failure.as_deref().unwrap_or("it did not go in")), vec![send, discard]),
        HeldPhase::Waiting => pane::held(k, id, "An automation has a message for this agent", vec![send, edit, discard]),
    };
    Some(match queue {
        Some(queue) => row().key(format!("header-strips-{id}")).gap(rundr_ui::tokens::space::S4).center_y().shrink().min_w(0.0).child(auto).child(queue),
        None => auto,
    })
}
