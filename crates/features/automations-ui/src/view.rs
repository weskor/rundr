//! The page's frame: the header (title, search, "New automation"), the banners (the engine cannot read its files; automations are paused; a refusal), and the body: the list beside the inspector
//! (OpenCode's two columns: 256 or 360 for the list, the inspector at most 728 wide), the editor in the inspector's place while an automation is edited, a workspace's own view with its
//! history, and the empty state. Under the narrow breakpoint the list and the inspector take turns.

use opencode_ui::palette::Pal;
use opencode_ui::widgets::{BODY, button};
use rune::{Cx, El, Tx, col, el, icon, row, text};
use opencode_ui::popup::{Align, Item, Menu, MenuButton as _};
use rune_theme_opencode::icons as ic;
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, SegmentedControl};
use rundr_ui::card;
use rundr_ui::page::{self, Side};

use super::mode::{self, State};
use super::{Tab, calls, dialogs, editor, failed, history, list, model, detail};
use crate::*;

/// The page, in place of the panes. `layer` takes what floats over it (the dialogs).
pub fn build<H: AutosView>(s: &H, cx: &mut Cx<H>, k: &Kit, layer: &mut Vec<El>) -> El {
    // A section asked for (a scene, a refused save) is brought into view once it is laid out.
    if let Some(target) = s.autos().scroll_to.clone()
        && cx.layout_size(&target).is_some()
    {
        s.post(Box::new(move |s: &mut dyn AutosHost, tx: &mut Tx| {
            s.autos_mut().scroll_to = None;
            tx.scroll_center(target);
        }));
    }
    let p = rundr_ui::theme::pal(k.dark);
    let window = cx.layout_size("kit-root").map_or(1280.0, |size| size[0]);
    let groups = autos_groups(s);
    let engine_error = autos_engine(s).and_then(|e| e.error().map(str::to_owned));
    let settings = autos_settings(s);
    let mut page = card::clipped(col().key("autos-page").fill(p.bg_base)).child(header(s, k));
    if autos_engine(s).is_none() {
        page = page.child(state(p, "autos-off", "Automations are not running in this window", "They start with the app. Nothing is listed until they do."));
        return frame(page, p);
    }
    // The engine is the first fact: whether it runs, and since when; the page says so before anything it lists.
    page = page.child(engine_row(s, k));
    // The old "Tell the agent" switches are being carried over to an engine of this build: nothing else of the page waits for it.
    let handing_over = s.autos().start.is_starting() && autos_engine(s).is_some_and(|e| matches!(e.engine(), rundr_automations::engine::live::EngineState::Running { older: true, .. }));
    if s.autos().calls.is_pending(&calls::keys::migrate()) || handing_over {
        page = page.child(row().key("autos-updating").w_full().px(16.0).pb(8.0).gap(8.0).center_y().children(failed::glyph(k, "migrate", true)).child(text("Updating the automation engine\u{2026}").font(parts::META).color(p.muted)));
    }
    page = page.children(failed::of_page(s, k));
    if let Some(since) = s.autos().since {
        let see = Button::new(format!("Since you were last here: {}", autos_since_words(since))).variant(ButtonVariant::Ghost).control_size(ControlSize::Regular).on_press(|s: &mut H| {
            s.autos_mut().tab = Tab::Activity;
            trace::saw(s);
        });
        page = page.child(row().key("autos-since-row").w_full().px(8.0).pt(6.0).child(see.build(k).key("autos-since")));
    }
    if let Some(error) = engine_error {
        page = page.child(page::banner_row(page::banner(k, "autos-error", page::Tone::Failed, "Automations cannot read their files", &error, Vec::new())));
    }
    if !settings.run {
        let resume = button("Resume all", ButtonVariant::Neutral).control_size(ControlSize::Regular).on_press(|s: &mut H| autos_run_all(s, true)).build(k).key("autos-resume-all");
        page = page.child(page::banner_row(page::banner(k, "autos-paused", page::Tone::Waits, "Automations are paused", "\u{201c}Run automations\u{201d} is off: nothing runs, nothing is sent, and timers wait. Each automation keeps the status it had.", vec![resume])));
    }
    let own = groups.iter().flat_map(|g| g.rows.iter()).filter(|r| !r.example);
    if settings.run && s.autos().query.text.trim().is_empty() && own.clone().next().is_some() && own.clone().all(|r| r.paused() || r.finished()) {
        page = page.child(row().key("autos-none-on").w_full().px(16.0).pb(8.0).child(text("None is on: nothing runs until you turn one on.").font(parts::META).color(p.muted)));
    }
    let body = match &s.autos().mode {
        State::Editing { .. } | State::Discarding { .. } => editor::form(s, cx, k, s.is_narrow()),
        _ if s.autos().tab == Tab::Activity => activity(s, p),
        _ if groups.is_empty() && s.autos().query.text.trim().is_empty() => empty::<H>(k),
        _ => split(s, p, k, &groups),
    };
    page = page.child(body);
    layer.extend(dialogs::all(s, p, [window, cx.layout_size("kit-root").map_or(800.0, |size| size[1])]));
    frame(page, p)
}

/// The automation engine's state, first on the page: running (since when, which build, which core), an older build, or not running and why, with the button that starts it.
fn engine_row<H: AutosView>(s: &H, k: &Kit) -> El {
    use rundr_automations::engine::live::EngineState;
    let Some(client) = autos_engine(s) else { return el().w(0.0).h(0.0) };
    let now = autos_now(s);
    let starting = s.autos().start.is_starting();
    let failure = s.autos().start.failure().map(str::to_owned);
    let start_button = |label: &str| Button::new(label.to_owned()).variant(ButtonVariant::Contrast).control_size(ControlSize::Regular).disabled(starting).on_press(|s: &mut H, tx: &mut Tx| s.engine_start(tx)).build(k).key("autos-engine-start");
    match client.engine() {
        EngineState::NotRunning(why) => {
            let mut detail = format!("{} Nothing runs until it is started.", why.person(now));
            if let Some(f) = failure {
                detail.push_str(&format!(" The last start failed: {f}."));
            }
            page::banner_row(page::banner(k, "autos-engine", page::Tone::Waits, "The automation engine is not running", &detail, vec![start_button(if starting { "Starting\u{2026}" } else { "Start the engine" })]))
        }
        EngineState::Running { older: true, version, .. } => page::banner_row(page::banner(k, "autos-engine", page::Tone::Waits, "The automation engine is an older version", &format!("It is {}. Restart it to run this version: the run in flight finishes first.", version.words()), vec![start_button(if starting { "Restarting\u{2026}" } else { "Restart the engine" })])),
        // Running and current: nothing to say (a status that is fine says nothing).
        EngineState::Running { .. } => el().w(0.0).h(0.0),
    }
}

fn frame(page: El, p: &Pal) -> El {
    card::area("main", p).child(card::raised(p).w_full().grow(1.0).min_h(0.0).child(page))
}

/// A state with nothing to show: a title and a line under it.
fn state(p: &Pal, key: &'static str, title: &str, detail: &str) -> El {
    rundr_ui::empty::state(p, key, title, detail, false, None)
}

/// The header, built from the page kit: where the person is ("Automations", "Automations · workspace", "New automation", "Edit name"), how many there are, the search, the one primary. A running engine says
/// nothing here (a status that is fine has none); one that is not is the banner under it. A workspace's own view puts its tabs and "All workspaces" in a strip under the bar.
fn header<H: AutosView>(s: &H, k: &Kit) -> El {
    let editing = matches!(s.autos().mode, State::Editing { .. } | State::Discarding { .. });
    let workspace = s.autos().workspace.as_ref().and_then(|key| autos_workspaces(s).into_iter().find(|(k, _)| k == key));
    let title = match (&s.autos().draft, editing, &workspace) {
        (Some(d), true, _) if d.id.is_none() => "New automation".to_owned(),
        (Some(d), true, _) if !d.name.text.trim().is_empty() => format!("Edit {}", d.name.text.trim()),
        (_, true, _) => "Edit automation".to_owned(),
        (_, _, Some((_, name))) => format!("Automations \u{b7} {name}"),
        _ => "Automations".to_owned(),
    };
    let mut bar = page::Header::<H>::new("autos", &title).back(page::back(k, "autos-back").on_press(|s: &mut H| close_autos(s)));
    if !editing {
        bar = bar.count(autos_groups(s).iter().flat_map(|g| g.rows.iter()).filter(|r| !r.example).count(), "automation", "automations").search(page::Search::new("autos-search", "Search automations", &s.autos().query, |s: &mut H| &mut s.autos_mut().query));
        bar = bar.primary(page::primary("New automation").on_press(|s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::Describe, tx)).build(k).key("automations-new"));
    }
    let head = col().w_full().child(bar.build(k));
    if editing {
        return head;
    }
    let tab = match s.autos().tab {
        Tab::Automations => 0,
        Tab::Activity => 1,
    };
    let tabs = SegmentedControl::new(&["Automations", "Activity"], Some(tab)).label("What the page shows").fit().on_pick(|s: &mut H, i: usize, _tx: &mut Tx| {
        s.autos_mut().tab = if i == 0 { Tab::Automations } else { Tab::Activity };
        trace::saw(s);
    }).build(k).key("autos-tabs");
    // Every space's automations need no choice of space (and the keyboard no stop on the way to them); what ran does.
    let pick = (workspace.is_some() || s.autos().tab == Tab::Activity).then(|| scope::<H>(k, workspace.as_ref().map(|(_, name)| name.as_str())));
    head.child(row().key("autos-strip").w_full().px(16.0).py(8.0).gap(8.0).center_y().child(tabs).child(el().grow(1.0)).children(pick))
}

/// Whose automations and activity the page shows: every space's, or one's. The tab stays as it is.
fn scope<H: AutosView>(k: &Kit, name: Option<&str>) -> El {
    const ANCHOR: &str = "autos-scope";
    let label = name.unwrap_or("All spaces");
    Button::new(label).variant(ButtonVariant::Neutral).control_size(ControlSize::Regular).trailing_with(|ink| icon(&ic::CHEVRON_DOWN, 14.0).color(ink)).build(k).key(ANCHOR).label(format!("Show: {label}")).menu_button(ANCHOR, |s: &mut H, tx: &mut Tx| {
        let (now, list) = (s.autos().workspace.clone(), autos_workspaces(s));
        let mut menu = Menu::new("Show").align(Align::End).min_width(200.0).item(Item::new("all", "All spaces").checked(now.is_none())).separator();
        for (n, (key, name)) in list.iter().enumerate() {
            menu = menu.item(Item::new(format!("w{n}"), name.clone()).checked(now.as_ref() == Some(key)));
        }
        s.show_menu(menu, ANCHOR, tx, Box::new(move |s: &mut dyn AutosHost, picked: Option<&str>, _tx: &mut Tx| {
            let workspace = match picked {
                None => return,
                Some("all") => None,
                Some(one) => match one.strip_prefix('w').and_then(|n| n.parse::<usize>().ok()).and_then(|n| list.get(n)) {
                    Some((key, _)) => Some(key.clone()),
                    None => return,
                },
            };
            if s.autos().tab == Tab::Activity { trace::autos_activity(s, workspace) } else { open_autos(s, workspace) }
        }));
    })
}

/// The empty state: nothing listed and nothing searched for. The window's empty composition: the page's own mark, a title, one sentence, and the one thing the header does not offer (the header has "New automation").
fn empty<H: AutosView>(k: &Kit) -> El {
    let defaults = rundr_ui::empty::launcher(k, "autos-add-defaults", &rundr_ui::icons::CLOCK, "Add the shipped ones", "They arrive paused", &[]).on_press(|s: &mut H| autos_restore_defaults(s));
    col().key("autos-none").w_full().grow(1.0).min_h(0.0).items_center().child(rundr_ui::empty::column(k, &rundr_ui::icons::CLOCK, "No automations yet", "An automation sends a message to an agent when something happens or a timer fires.", vec![defaults]))
}

/// The list and the inspector: the page's one split ([`page::split`]); in one column they take turns.
fn split<H: AutosView>(s: &H, p: &'static Pal, k: &Kit, groups: &std::rc::Rc<Vec<model::Group>>) -> El {
    let workspace_view = s.autos().workspace.is_some();
    // The groups were made for this frame: the selected row is found in them, not in a second set.
    let selected = selected_in(s, groups);
    let list_el = list::pane(s, p, groups, selected.as_ref().map(|r| r.id.as_str()), workspace_view);
    let inspector = match &selected {
        Some(r) => detail::inspector(s, p, r, workspace_view),
        None => none_yet(k),
    };
    let to_list = page::back_to(k, "autos-list-back", "Back to the list").on_press(|s: &mut H| s.autos_mut().show_detail = false);
    page::split(k, "autos-split", Side::ListFirst, s.autos().show_detail && selected.is_some(), list_el, inspector, to_list)
}

/// The inspector's place while the person has no automation of their own and looked at no example: what is true (nothing runs) and the two ways on.
fn none_yet(k: &Kit) -> El {
    rundr_ui::empty::column(k, &rundr_ui::icons::CLOCK, "No automations yet", "Nothing runs in the background. Describe one with \u{201c}New automation\u{201d}, or pick an example: Try it shows what it would do, and sends nothing.", Vec::new())
}

/// What the automations did, newest first: in every space, or in the one the page is about; of what the search names.
fn activity<H: AutosView>(s: &H, p: &Pal) -> El {
    let of = s.autos().workspace.as_ref();
    let mut lines = match autos_engine(s) {
        Some(engine) => {
            let names = autos_workspaces(s).into_iter().filter(|(k, _)| of.is_none_or(|w| w == k)).collect::<Vec<_>>();
            model::history(engine, &names, None)
        }
        None => Default::default(),
    };
    let query = s.autos().query.text.trim().to_lowercase();
    if !query.is_empty() {
        lines = std::rc::Rc::new(lines.iter().filter(|l| [&l.name, &l.workspace, &l.event, &l.output].iter().any(|t| t.to_lowercase().contains(&query))).cloned().collect());
    }
    let words = if of.is_some() { "Everything the automations did in this space, newest first: the exact text sent and where, or why nothing was." } else { "Everything the automations did in your open spaces, newest first: the exact text sent and where, or why nothing was." };
    let list = if lines.is_empty() && !query.is_empty() {
        text("No run matches your search.").font(BODY).color(p.faint)
    } else {
        history::list(s, p, "autos-activity-list", &lines, if of.is_some() { history::Of::Space } else { history::Of::All }, s.autos().history_shown)
    };
    let content = col().key("autos-activity").w_full().gap(12.0).child(text(words).font(BODY).color(p.muted).wrap()).child(list);
    rundr_ui::scrolls::area(p, "autos-history-scroll", rundr_ui::scrolls::Cue::Body, col().w_full().grow(1.0).shrink().min_w(0.0).min_h(0.0), col().w_full().max_w(rundr_ui::page::DETAIL_W).px(24.0).pt(16.0).pb(48.0).child(content))
}
