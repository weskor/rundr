//! The page's frame: the header (title, search, "New automation"), the banners (the engine cannot read its files; automations are paused; a refusal), and the body: the list beside the inspector
//! (OpenCode's two columns: 256 or 360 for the list, the inspector at most 728 wide), the editor in the inspector's place while an automation is edited, a workspace's own view with its
//! history, and the empty state. Under the narrow breakpoint the list and the inspector take turns.

use rundr_ui::tokens::border::line_end;
use opencode_ui::palette::Pal;
use opencode_ui::widgets::{BODY, BODY_MED, button};
use rune::{Cx, El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, SegmentedControl, TextInput};
use rune_theme_opencode::icons as ic;
use rundr_ui::card;

use super::mode::{self, State};
use super::parts::{Reach as _, Tone, banner};
use super::{Tab, calls, dialogs, editor, failed, history, list, model, detail};
use crate::*;

/// The list's width where there is room for two columns, and the least width that has room.
const LIST_W: f32 = 360.0;
const LIST_W_NARROW: f32 = 300.0;
const TWO_COLUMNS: f32 = 720.0;
/// The inspector's content is at most this wide (OpenCode: 728).
const INSPECTOR_W: f32 = 728.0;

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
    let narrow = s.is_narrow();
    let groups = autos_groups(s);
    let engine_error = autos_engine(s).and_then(|e| e.error().map(str::to_owned));
    let settings = autos_settings(s);
    let mut page = card::clipped(col().key("autos-page").fill(p.bg_base)).child(header(s, p, k, narrow, window));
    if autos_engine(s).is_none() {
        page = page.child(state(p, "autos-off", "Automations are not running in this window", "They start with the app. Nothing is listed until they do."));
        return frame(page, p);
    }
    // The engine is the first fact: whether it runs, and since when; the page says so before anything it lists.
    page = page.child(engine_row(s, p, k));
    // The old "Tell the agent" switches are being carried over to an engine of this build: nothing else of the page waits for it.
    let handing_over = s.autos().start.is_starting() && autos_engine(s).is_some_and(|e| matches!(e.engine(), rundr_automations::engine::live::EngineState::Running { older: true, .. }));
    if s.autos().calls.is_pending(&calls::keys::migrate()) || handing_over {
        page = page.child(row().key("autos-updating").w_full().px(16.0).pb(8.0).gap(8.0).center_y().children(failed::glyph(k, "migrate", true)).child(text("Updating the automation engine\u{2026}").font(parts::META).color(p.muted)));
    }
    page = page.children(failed::of_page(s, p, k));
    if let Some(since) = s.autos().since {
        page = page.child(row().key("autos-since").w_full().px(16.0).pb(8.0).child(text(format!("Since you were last here: {}", autos_since_words(since))).font(parts::META).color(p.muted)));
    }
    if let Some(error) = engine_error {
        page = page.child(banner_row(banner(p, "autos-error", Tone::Danger, "Automations cannot read their files", &error, Vec::new())));
    }
    if !settings.run {
        let resume = button("Resume all", ButtonVariant::Neutral).control_size(ControlSize::Small).on_press(|s: &mut H| autos_run_all(s, true)).build(k).key("autos-resume-all");
        page = page.child(banner_row(banner(p, "autos-paused", Tone::Warning, "Automations are paused", "\u{201c}Run automations\u{201d} is off: nothing runs, nothing is sent, and timers wait. Each automation keeps the status it had.", vec![resume])));
    }
    let body = match &s.autos().mode {
        State::Editing { .. } | State::Discarding { .. } => editor::form(s, cx, k, narrow),
        _ if s.autos().workspace.is_some() && s.autos().tab == Tab::History => workspace_history(s, p),
        _ if groups.is_empty() && s.autos().query.text.trim().is_empty() => empty(s, p, k),
        _ => split(s, p, &groups, window, narrow),
    };
    page = page.child(body);
    layer.extend(dialogs::all(s, p, [window, cx.layout_size("kit-root").map_or(800.0, |size| size[1])]));
    frame(page, p)
}

/// The automation engine's state, first on the page: running (since when, which build, which core), an older build, or not running and why, with the button that starts it.
fn engine_row<H: AutosView>(s: &H, p: &Pal, k: &Kit) -> El {
    use rundr_automations::engine::live::EngineState;
    let Some(client) = autos_engine(s) else { return el().w(0.0).h(0.0) };
    let now = autos_now(s);
    let starting = s.autos().start.is_starting();
    let failure = s.autos().start.failure().map(str::to_owned);
    let start_button = |label: &str| Button::new(label.to_owned()).variant(ButtonVariant::Contrast).control_size(ControlSize::Small).disabled(starting).on_press_tx(|s: &mut H, tx: &mut Tx| s.engine_start(tx)).build(k).key("autos-engine-start");
    match client.engine() {
        EngineState::NotRunning(why) => {
            let mut detail = format!("{}. Nothing is listening. Automations run in their own process, in herdr-core, so they keep working when this window is closed; none runs until it is started.", words::capital(&why.words_with(&|at| words::relative(at, now))));
            if let Some(f) = failure {
                detail.push_str(&format!(" The last start failed: {f}."));
            }
            banner_row(banner(p, "autos-engine", Tone::Warning, "The automation engine is not running", &detail, vec![start_button(if starting { "Starting\u{2026}" } else { "Start the engine" })]))
        }
        EngineState::Running { older: true, version, .. } => banner_row(banner(p, "autos-engine", Tone::Warning, "The automation engine is an older version", &format!("It is {}. Restart it to run this version: the run in flight finishes first.", version.words()), vec![start_button(if starting { "Restarting\u{2026}" } else { "Restart the engine" })])),
        // Running and current: nothing to say on the page; the facts are the tooltip of the dot in the header ([`engine_facts`]).
        EngineState::Running { .. } => el().w(0.0).h(0.0),
    }
}

/// The facts of an engine that runs as it should: since when, which build, which process, which core. `None` where the page says something else (not running, an older build).
fn engine_facts<H: AutosView>(s: &H) -> Option<String> {
    use rundr_automations::engine::live::EngineState;
    use rundr_automations::engine::CoreFact;
    let client = autos_engine(s)?;
    let now = autos_now(s);
    let EngineState::Running { since, version, pid, core, draining, older: false, .. } = client.engine() else { return None };
    let on = match core {
        Some(CoreFact::Connected { version, .. }) => format!("herdr-core {version}"),
        Some(CoreFact::Waiting { why, .. }) => format!("waiting for herdr-core ({why})"),
        None => "herdr-core".to_owned(),
    };
    let mut words = format!("Automation engine running since {} \u{b7} {} \u{b7} pid {pid} \u{b7} {on}", words::relative(*since, now), version.words());
    if *draining {
        words.push_str(" \u{b7} handing over");
    }
    Some(words)
}

fn frame(page: El, p: &Pal) -> El {
    card::area("main", p).child(card::raised(p).w_full().grow(1.0).min_h(0.0).child(page))
}

fn banner_row(b: El) -> El {
    row().w_full().px(16.0).py(12.0).child(b)
}

/// A state with nothing to show: a title and a line under it.
fn state(p: &Pal, key: &'static str, title: &str, detail: &str) -> El {
    rundr_ui::empty::state(p, key, title, detail, false, None)
}

fn header<H: AutosView>(s: &H, p: &Pal, k: &Kit, narrow: bool, window: f32) -> El {
    // Where the bar has no room for the search field (a narrow window, or a workspace's own view with its tabs in a window under 1180) it gets a row of its own under the bar.
    let search_below = narrow || (s.autos().workspace.is_some() && window < 1180.0);
    let workspace = s.autos().workspace.as_ref().and_then(|key| autos_workspaces(s).into_iter().find(|(k, _)| k == key));
    let back = row()
        .key("autos-back")
        .role("button")
        .reach()
        .label("Back to app")
        .help("Back to app")
        .size(28.0, 28.0)
        .center().radius(rundr_ui::tokens::radius::CONTROL)
        .hover(p.hover)
        .press(p.pressed)
        .on_press(|s: &mut H| close_autos(s))
        .child(icon(&ic::ARROW_LEFT, 16.0).color(p.icon_muted));
    let back = rundr_ui::widgets::help_keys(back, ["Esc"]);
    let mut title = row().gap(8.0).center_y().min_w(0.0).shrink().child(text("Automations").key("autos-title").font(opencode_ui::widgets::LABEL).color(p.text));
    if let Some((_, name)) = &workspace {
        title = title.child(text("\u{b7}").font(BODY).color(p.faint)).child(text(name.clone()).key("autos-workspace").font(BODY).color(p.muted).truncate_fade());
    }
    let mut bar = row().key("autos-header").w_full().h(48.0).px(12.0).gap(8.0).center_y().window_drag().child(back).child(title).child(el().grow(1.0));
    if workspace.is_some() {
        let tab = match s.autos().tab {
            Tab::Automations => 0,
            Tab::History => 1,
        };
        bar = bar.child(SegmentedControl::new(&["Automations", "History"], Some(tab)).label("What this workspace shows").fit().on_pick(|s: &mut H, i: usize, _tx: &mut Tx| s.autos_mut().tab = if i == 0 { Tab::Automations } else { Tab::History }).build(k).key("autos-tabs"));
        bar = bar.child(button("All workspaces", ButtonVariant::Neutral).control_size(ControlSize::Small).on_press(|s: &mut H| open_autos(s, None)).build(k).key("autos-all"));
    }
    if !search_below && !matches!(s.autos().mode, State::Editing { .. } | State::Discarding { .. }) {
        let search = TextInput::new(&s.autos().query)
            .placeholder("Search")
            .label("Search automations")
            .leading_icon(&ic::MAGNIFYING_GLASS)
            .spellcheck(false)
            .width(Some(200.0))
            .height(28.0)
            .on_edit(|s: &mut H| &mut s.autos_mut().query)
            .build(k)
            .key("autos-search");
        bar = bar.child(search);
    }
    let editing = matches!(s.autos().mode, State::Editing { .. } | State::Discarding { .. });
    if let Some(facts) = engine_facts(s) {
        bar = bar.child(row().key("autos-engine-fact").size(16.0, 16.0).center().help(facts).child(parts::dot(p, model::Dot::Active)));
    }
    if !editing {
        bar = bar.child(button("New automation", ButtonVariant::Contrast).control_size(ControlSize::Small).on_press_tx(|s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::New, tx)).build(k).key("automations-new"));
    }
    let mut head = col().w_full().child(bar);
    if search_below && !editing {
        let search = TextInput::new(&s.autos().query).placeholder("Search").label("Search automations").leading_icon(&ic::MAGNIFYING_GLASS).spellcheck(false).width(None).height(28.0).on_edit(|s: &mut H| &mut s.autos_mut().query).build(k).key("autos-search");
        head = head.child(row().w_full().px(12.0).pb(8.0).child(search));
    }
    head.child(rundr_ui::tokens::border::rule_h(p.border).key("autos-rule"))
}

/// The empty state: nothing listed and nothing searched for.
fn empty<H: AutosView>(s: &H, p: &Pal, k: &Kit) -> El {
    let _ = s;
    let defaults = button("Add the shipped automations", ButtonVariant::Neutral).control_size(ControlSize::Small).on_press(|s: &mut H| autos_restore_defaults(s)).build(k).key("autos-add-defaults");
    let new = button("Create an automation", ButtonVariant::Neutral).control_size(ControlSize::Small).on_press_tx(|s: &mut H, tx: &mut Tx| autos_event(s, mode::Event::New, tx)).build(k).key("autos-empty-new");
    let inner = col()
        .key("autos-empty")
        .w_full()
        .max_w(440.0)
        .px(24.0)
        .gap(16.0)
        .items_center()
        .child(col().w_full().gap(4.0).items_center().child(text("No automations yet").font(BODY_MED).color(p.text)).child(text("An automation reacts to something (a pipeline fails, a reviewer comments, a timer fires) by sending a message to an agent, which rundr holds for you or sends when the agent is idle.").font(BODY).color(p.muted).wrap().align(rune::Align::Center)).child(text("The shipped ones are a start: they arrive paused, and nothing acts until you resume one.").font(BODY).color(p.faint).wrap().align(rune::Align::Center)))
        .child(row().gap(8.0).center_y().child(defaults).child(new));
    col().w_full().grow(1.0).min_h(0.0).center().child(inner)
}

/// The list beside the inspector.
fn split<H: AutosView>(s: &H, p: &'static Pal, groups: &std::rc::Rc<Vec<model::Group>>, window: f32, narrow: bool) -> El {
    let workspace_view = s.autos().workspace.is_some();
    // The groups were made for this frame: the selected row is found in them, not in a second set.
    let selected = selected_in(s, groups);
    let two = window >= TWO_COLUMNS && !narrow;
    let list_el = list::pane(s, p, groups, selected.as_ref().map(|r| r.id.as_str()), workspace_view);
    let inspector = match &selected {
        Some(r) => detail::inspector(s, p, r, workspace_view),
        None => text("Nothing is selected.").font(BODY).color(p.faint),
    };
    let scroll = |content: El| rundr_ui::scrolls::area(p, "autos-detail-scroll", rundr_ui::scrolls::Cue::Body, col().grow(1.0).shrink().min_w(0.0).h_full().min_h(0.0), col().key("autos-content").w_full().max_w(INSPECTOR_W).px(24.0).pt(24.0).pb(48.0).child(content));
    if two {
        let side_w = if window < 1100.0 { LIST_W_NARROW } else { LIST_W };
        row()
            .key("autos-split")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(line_end(col().key("autos-sidebar").w(side_w).h_full().min_h(0.0).px(12.0).pt(12.0), p.border).child(list_el))
            .child(scroll(inspector))
    } else if s.autos().show_detail && selected.is_some() {
        let back = row()
            .key("autos-list-back")
            .role("button")
            .reach()
            .label("Back to the list")
            .h(28.0)
            .px(12.0)
            .gap(6.0)
            .center_y()
            .hover(p.hover)
            .on_press(|s: &mut H| s.autos_mut().show_detail = false)
            .child(icon(&ic::ARROW_LEFT, 16.0).color(p.icon_muted))
            .child(text("Automations").font(BODY).color(p.muted));
        col().key("autos-stack").w_full().grow(1.0).min_h(0.0).child(back).child(scroll(inspector))
    } else {
        col().key("autos-stack").w_full().grow(1.0).min_h(0.0).px(12.0).pt(8.0).child(list_el)
    }
}

/// A workspace's history: every automation's runs in it, newest first.
fn workspace_history<H: AutosView>(s: &H, p: &Pal) -> El {
    let lines = match (autos_engine(s), s.autos().workspace.as_ref()) {
        (Some(engine), Some(key)) => {
            let names = autos_workspaces(s).into_iter().filter(|(k, _)| k == key).collect::<Vec<_>>();
            model::history(engine, &names, None)
        }
        _ => Default::default(),
    };
    let content = col().key("autos-ws-history").w_full().gap(12.0).child(text("History").font(opencode_ui::widgets::LABEL).color(p.text)).child(text("Everything the automations did in this workspace, newest first: the exact text sent and where, or why nothing was.").font(BODY).color(p.muted).wrap()).child(history::list(s, p, "auto-ws-hist", &lines, true, s.autos().history_shown));
    rundr_ui::scrolls::area(p, "autos-history-scroll", rundr_ui::scrolls::Cue::Body, col().grow(1.0).shrink().min_w(0.0).h_full().min_h(0.0), col().w_full().max_w(INSPECTOR_W).px(24.0).pt(24.0).pb(48.0).child(content))
}
