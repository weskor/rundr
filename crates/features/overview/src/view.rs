//! The Overview of the Changes view (STUDY 4.7): one page that says what the change is, where it stands and what needs the person, in OpenCode's language. What it does (the keys, the
//! cursor over the rows, `]c` by section, what a press opens) is `keys.rs`'s; how it uses the room it has is `layout.rs`'s, a pure function of the panel's width.
//!
//! - **Narrow** (the side panel): one column. The head (the title in the page-title type, one muted line of facts, the labels and the reviewers as chips with their names), then what needs
//!   the person, the checks, the discussion, the description, what was sent to agents, the commits and the change by kind.
//! - **Wide:** a main column (the title, the discussion, the description, the commits) of a comfortable measure and a right rail that holds its place while the main column scrolls: what needs
//!   the person, the request's facts with its reviewers and labels, the checks, the person's own review, the change by kind and what was sent to agents.
//! - **Sections in the settings pattern:** a title in 13/530 over one `layer1` card of 6 pt corners whose rows are 32 high (a thread's two lines, 48) with 0.5 pt rules between them.
//!   *Checks* (a summary row, `1 failing · 2 running · 5 passing`, over the ones that are not passing; "Show all" lists the rest), *Discussion* (the threads that wait for an answer,
//!   then plain comments; "N resolved" opens the rest), *Description* (the Markdown, in the card), *Commits*, *By kind*.
//! - **A change with no request, and the uncommitted source,** get the same page with what applies: the first commit's subject and body, the branch it merges into, what the watcher said,
//!   the commits and the uncommitted files.

use crate::checks::{check_key, commit_key, group_of, is_quiet, summary, took, visible};
use rundr_ui::tokens::ty;
use crate::keys::{press, toggle_checks, toggle_description, toggle_resolved};
use crate::layout::{self, Layout};
use crate::parts::{COMPACT_ESTIMATE, List, MONO, Part, ROOMY_ESTIMATE, disclosure, gone, muted, plain, pressable, section, shell, with_rule};
use crate::rail;
use crate::state::{Item, Section};
use crate::{OverviewHost, Pages};
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{H1, UI, UI_MED, markdown_style};
use rundr_change::commitpick::Entry;
use rundr_change::request::{Fetch, Watch};
use rundr_change::{Change, Load};
use rundr_explain::forge::{self, Check, CheckStatus, RequestDetails, RequestInfo, RequestState};
use rundr_ui::tokens::border::Borders as _;
use rundr_ui::tokens::space::H_LIST;
use rundr_ui::{mermaid, mermaid_view};
use rune::{El, ScrollPos, Tx, col, el, icon, memo, row, text};
use rune_kit::Markdown;
use rune_theme_opencode::icons as ic;
use std::rc::Rc;

/// What the page reads of the view's own state while it is drawn: whether every check and every resolved thread were asked for, and the commits as rows (the working tree's row is drawn
/// apart, so `listed` has only the commits; `slot` is whether any row of the picker's own list has a tick).
struct Seen {
    checks_open: bool,
    resolved_open: bool,
    description_open: bool,
    slot: bool,
    listed: Rc<Vec<Entry>>,
}

/// The page's top, and the room between its sections.
const TOP: f32 = 32.0;
const SECTIONS: f32 = 24.0;
/// The room between the blocks of the rail.
const RAIL_GAP: f32 = 16.0;

// ---- the head --------------------------------------------------------------------------------------------------------------------------------

/// A check's mark in its 16 pt slot: a check, a cross, the ring of a running one, a ring, a dash.
fn mark(p: &Pal, status: CheckStatus) -> El {
    let slot = el().key("mark").size(16.0, 16.0).center().label(status.word()).help(status.word());
    match status {
        CheckStatus::Passing => slot.child(icon(&ic::CHECK, 16.0).color(p.success)),
        CheckStatus::Failing => slot.child(icon(&ic::XMARK_SMALL, 16.0).color(p.danger)),
        CheckStatus::Running => slot.child(rundr_ui::widgets::spinner(opencode_ui::palette::kit(p), 14.0)),
        CheckStatus::Pending => slot.child(el().size(10.0, 10.0).radius(rundr_ui::tokens::radius::round(10.0)).ring(p.icon_muted)),
        CheckStatus::Skipped => slot.child(el().size(8.0, 2.0).radius(rundr_ui::tokens::radius::round(2.0)).fill(p.icon_muted)),
        // A dash, as skipped, in the faintest ink: a solid disc is the unread dot's.
        CheckStatus::Cancelled => slot.child(el().size(8.0, 2.0).radius(rundr_ui::tokens::radius::round(2.0)).fill(p.faint)),
        CheckStatus::Unknown => slot.child(text("?").font(UI_MED).color(p.muted).single_line().a11y_hidden()),
    }
}

/// The title, and under it what the page has to say of the request's state in the narrow column (the wide one has them in the rail): the line of facts, the labels and the reviewers.
fn head<H: OverviewHost>(s: &H, v: &Change<H::Views>, p: &Pal, space: &str, found: Option<&RequestInfo>, details: Option<&RequestDetails>, lay: &Layout) -> El {
    let mut head = col().key("overview-head").w_full().gap(8.0);
    let title = match found {
        Some(info) => details.map_or(info.title.as_str(), |d| d.title.as_str()),
        // No request: the change is named by its first commit, and the page says so quietly.
        None => v.first_commit().map_or_else(|| v.all_ref().subject.change.as_ref().map_or("", |ch| ch.title.as_str()), |(subject, _)| subject),
    };
    head = head.child(row().key("overview-title").w_full().child(text(title.to_owned()).font(H1).color(p.text).wrap().grow(1.0).min_w(0.0).key("title")));
    if !lay.wide() {
        head = head.child(rail::facts_line(p, rail::facts(s, v, p, space, found, details)));
    }
    if found.is_none() {
        let facts = s.request(space);
        let none = match (facts.problem, facts.fetch) {
            (Some(error), _) => problem_words(s, space, error),
            (None, Some(Fetch::Failed(error))) => error.to_string(),
            (None, _) if !s.settings().watch_requests => "Watching requests is off, so this branch's request is not looked for. Refresh looks once.".to_owned(),
            (None, _) => "No open request for this branch".to_owned(),
        };
        head = head.child(muted(p, "overview-none", none));
    }
    // The watcher's own trouble (a rate limit, a login, 8 failed reads in a row) is said quietly under the line: what is shown may be old.
    if found.is_some()
        && let Some(error) = s.request(space).problem
    {
        head = head.child(muted(p, "overview-problem", problem_words(s, space, error)));
    }
    if !lay.wide()
        && let Some(d) = details
    {
        if !d.labels.is_empty() {
            head = head.child(rail::labels(p, d));
        }
        if !d.reviewers.is_empty() {
            head = head.child(rail::people(p, d, false));
        }
    }
    head
}

// ---- the sections ----------------------------------------------------------------------------------------------------------------------------

fn unread<H: OverviewHost>(p: &Pal, fetch: Option<&Fetch>) -> El {
    match fetch {
        // A request that could not be read: what the forge CLI said (not installed, not signed in, not reachable, not found), and the one next action. "Try again"
        // reads the request once more and spends no model run.
        Some(Fetch::Failed(error)) => col()
            .key("overview-error")
            .w_full()
            .px(16.0)
            .py(12.0)
            .gap(2.0)
            .child(text("Could not read the request").font(UI_MED).color(p.text))
            .child(text(error.to_string()).font(ty::BODY).color(p.muted).key("detail").wrap())
            .child(row().key("overview-error-actions").pt(8.0).child(rundr_ui::buttons::ghost_button(p, "overview-try-again", "Try again").on_press_tx(|s: &mut H, tx: &mut Tx| s.run("requests.refresh", serde_json::Value::Null, tx)))),
        _ => rundr_ui::motion::loading(row().key("overview-reading").w_full().px(16.0).py(12.0).gap(8.0).center_y().child(rundr_ui::widgets::spinner(opencode_ui::palette::kit(p), 14.0)).child(text("Reading the request\u{2026}").font(UI).color(p.muted))),
    }
}

fn check_row<H: OverviewHost>(p: &Pal, space: &str, i: usize, check: &Check, group: Option<&str>, cursor: bool) -> El {
    let name = text(check.name.clone()).font(UI_MED).color(p.text).truncate_fade().key("title").shrink().min_w(0.0);
    let stage = group.map(|g| text(g.to_owned()).font(UI).color(p.muted).truncate().key("description").shrink().min_w(0.0));
    let mut r = shell(p, check_key(i), cursor, H_LIST, 12.0).label(format!("{}, {}", check.name, check.status.word())).child(mark(p, check.status)).child(row().key("words").grow(1.0).min_w(0.0).gap(8.0).center_y().child(name).children(stage));
    // A mark has no legend: a row that is not passing or failing says its state in a word after the stage (`pending`, `skipped`).
    if !matches!(check.status, CheckStatus::Passing | CheckStatus::Failing) {
        r = r.child(text(check.status.word()).font(UI).color(p.muted).single_line().key("state"));
    }
    if let Some(d) = check.duration {
        r = r.child(text(took(d)).font(rundr_ui::tokens::ty::UI_TNUM).color(p.muted).single_line().key("took"));
    }
    // Every row holds the room of the arrow that shows on hover, so the words and the times line up whether or not the check has a page to open.
    if check.link().is_none() {
        r = r.child(el().key("open-slot").size(16.0, 16.0).a11y_hidden());
    }
    if let Some(url) = check.link() {
        r = r.hover_group().child(rundr_ui::tokens::motion::reveal(icon(&ic::OUTLINE_ARROW_UP_RIGHT, 16.0).color(p.icon_muted).key("open-icon").a11y_hidden()));
        let space = space.to_owned();
        r = pressable(p, r, url).on_press_tx(move |s: &mut H, tx: &mut Tx| press(s, &space, Item::Check(i), tx));
    }
    r
}

/// Checks: a summary row (`1 failing · 2 running · 5 passing`) over the checks that are not passing, one line each (the name, its stage muted, how long it took); "Show all" on the summary
/// lists the passing and skipped ones too. A failing check keeps its arrow that opens its page.
fn checks<H: OverviewHost>(p: &'static Pal, space: &str, details: Option<&RequestDetails>, fetch: Option<&Fetch>, seen: &Seen) -> El {
    let more = details.filter(|d| d.checks_more).map(|d| rundr_ui::caveat::mark(kit(p), rundr_change::caveat::KEY_CHECKS, rundr_change::caveat::checks(d.checks.len())));
    let Some(d) = details else { return section::<H>(p, "overview-checks", "overview-checks-head", "Checks", None, None, vec![Part::Row(unread::<H>(p, fetch))]) };
    if d.checks.is_empty() {
        return section::<H>(p, "overview-checks", "overview-checks-head", "Checks", None, more, vec![Part::Row(plain(p, "overview-no-checks", "This request has no checks."))]);
    }
    let counts = d.counts();
    let all = seen.checks_open;
    // The summary's own mark is for what it says: the failing ones are the rows' and Needs you's.
    let worst = if counts.running > 0 {
        CheckStatus::Running
    } else if counts.pending > 0 {
        CheckStatus::Pending
    } else if counts.cancelled + counts.unknown > 0 {
        CheckStatus::Cancelled
    } else {
        CheckStatus::Passing
    };
    // A few checks are listed whole, failing first, and have no summary over them: the rows are the summary.
    if crate::checks::whole(d, false) {
        return section::<H>(p, "overview-checks", "overview-checks-head", "Checks", None, more, vec![Part::List(check_list::<H>(p, space, d, true))]).help("The checks of the request's latest commit");
    }
    // The pieces wrap between one another (a rail 280 wide holds two or three of them); each carries its dot but the last.
    let mut pieces = row().key("pieces").grow(1.0).min_w(0.0).flex_wrap().gaps(0.0, 6.0).center_y();
    // The worst states first and the rest behind "Show all" (a rail 280 wide holds two): `1 failing, 2 running`.
    // What Needs you says (the failing ones) is not said again here: the summary leads with what is still going on.
    let mut words = summary(&counts);
    words.retain(|w| !w.ends_with("failing"));
    if !all {
        words.truncate(2);
    }
    let last = words.len().saturating_sub(1);
    for (n, piece) in words.into_iter().enumerate() {
        pieces = pieces.child(text(if n < last { format!("{piece},") } else { piece }).font(UI_MED).color(p.muted).single_line());
    }
    let hideable = d.checks.iter().any(|c| is_quiet(c.status));
    let top = if hideable {
        let what = if all { "Hide passing" } else { "Show all" };
        let target = space.to_owned();
        let r = disclosure(p, "overview-checks-summary", Some(mark(p, worst)), pieces, what, all);
        pressable(p, r, if all { "List only the checks that are not passing" } else { "List every check, the passing ones too" }).on_press_tx(move |s: &mut H, _tx: &mut Tx| toggle_checks(s, &target))
    } else {
        shell(p, "overview-checks-summary".to_owned(), false, H_LIST, 12.0).child(mark(p, worst)).child(pieces)
    };
    let mut parts = vec![Part::Row(top), Part::List(check_list::<H>(p, space, d, all))];
    if d.checks_more {
        parts.push(Part::Row(plain(p, "overview-checks-more", "There are more checks than are listed here.")));
    }
    section::<H>(p, "overview-checks", "overview-checks-head", "Checks", None, more, parts).help("The checks of the request's latest commit")
}

/// The checks in the page's order (`crate::checks::visible`, worked out once for the frame; no check is copied): row `i` is the check at `rows[i]` of the request's.
fn check_list<H: OverviewHost>(p: &'static Pal, space: &str, d: &RequestDetails, all: bool) -> List<H> {
    let rows = Rc::new(visible(d, all));
    let any_named = d.checks.iter().any(|c| c.group.is_some());
    let space = space.to_owned();
    let count = rows.len();
    let build = move |s: &H, i: usize, rule: bool| {
        let Some(check) = s.request(&space).details.and_then(|d| rows.get(i).and_then(|c| d.checks.get(*c))) else { return gone(check_key(i)) };
        let cursor = s.overview(&space).and_then(|o| o.cursor) == Some(Item::Check(i));
        with_rule(p, check_row::<H>(p, &space, i, check, group_of(check, any_named), cursor), rule)
    };
    List { count, estimate: COMPACT_ESTIMATE, key: Rc::new(check_key), keys: count as u64, build: Rc::new(build) }
}

/// Discussion: a row per thread of the request, the ones that wait for an answer first; the resolved ones are behind "N resolved".
fn discussion<H: OverviewHost>(p: &'static Pal, v: &Change<H::Views>, space: &str, all: bool) -> Option<El> {
    let d = &v.all_ref().discuss;
    if d.list.is_empty() {
        return None;
    }
    let unresolved = d.unresolved();
    let total = d.list.len();
    let resolved = d.list.iter().filter(|e| e.is_resolved()).count();
    let shown = crate::keys::threads_listed(resolved, total, all);
    let threads = format!("{total} {}", if total == 1 { "thread" } else { "threads" });
    let note = if unresolved > 0 { format!("{} \u{b7} {threads}", rundr_change::discuss::unresolved_words(unresolved)) } else { threads };
    let more = d.truncated.then(|| rundr_ui::caveat::mark(kit(p), rundr_change::caveat::KEY_THREADS, rundr_change::caveat::threads(total)));
    let target = space.to_owned();
    let space = space.to_owned();
    let build = move |s: &H, n: usize, rule: bool| thread_row::<H>(p, s, &space, n, rule);
    // The keys are the rows' places, so they are the same for as long as there are as many.
    let mut parts = vec![Part::List(List { count: shown, estimate: ROOMY_ESTIMATE, key: Rc::new(rundr_change::ids::thread_key), keys: shown as u64, build: Rc::new(build) })];
    if resolved > 0 {
        let pieces = row().key("pieces").grow(1.0).min_w(0.0).child(text(format!("{resolved} resolved")).font(UI).color(p.muted).single_line());
        let what = if all { "Hide" } else { "Show" };
        let r = disclosure(p, "overview-resolved", None, pieces, what, all);
        parts.push(Part::Row(pressable(p, r, if all { "Fold the resolved threads away" } else { "List the resolved threads too" }).on_press_tx(move |s: &mut H, _tx: &mut Tx| toggle_resolved(s, &target))));
    }
    Some(section::<H>(p, "overview-discussion", "overview-discussion-head", "Discussion", Some((note, p.muted)), more, parts).help("The request's existing review threads: read-only"))
}

/// The n-th row of the discussion, as it stands now: built again only when something it shows changed (`memo`: the version is what it shows, the minutes since the first note
/// among it, and where the cursor is), so the words of a note are read out of its Markdown once, not at every frame its row is in view.
fn thread_row<H: OverviewHost>(p: &'static Pal, s: &H, space: &str, n: usize, rule: bool) -> El {
    let Some(v) = s.view(space) else { return gone(rundr_change::ids::thread_key(n)) };
    let d = &v.all_ref().discuss;
    let Some(e) = d.listed().get(n).and_then(|t| d.list.get(*t)) else { return gone(rundr_change::ids::thread_key(n)) };
    let cursor = s.overview(space).and_then(|o| o.cursor) == Some(Item::Thread(n));
    let now_ms = rundr_core::model::now_ms();
    let first = e.thread.notes.first();
    let minutes = first.and_then(|n| n.created_at).map(|at| now_ms.saturating_sub(at.max(0) as u64 * 1000) / 60_000);
    let version = (
        (n, cursor, rule, e.thread.id.as_str(), e.is_resolved(), e.is_unresolved(), e.at.is_some(), e.outdated().map(|why| why as u8), std::ptr::from_ref(p) as usize),
        (e.thread.notes.len(), first.map(|n| (n.author.as_str(), n.body.as_str())), minutes),
        e.thread.position.as_ref().map(|at| (at.path.as_str(), at.line, at.start)),
    );
    let space = space.to_owned();
    memo(rundr_change::ids::thread_key(n), version, move || {
        let who = if e.author().is_empty() { "someone" } else { e.author() };
        let state = if e.is_resolved() { "resolved" } else if e.is_unresolved() { "unresolved" } else { "comment" };
        let body: String = first.map(|n| rundr_change::discuss::plain_text(&n.body)).unwrap_or_default();
        let place = e.place_words();
        // The second line: where (a link into Review: the row is the press), how many replies, how long ago.
        let mut rest = Vec::new();
        let mut outdated: Option<String> = None;
        if e.replies() > 0 {
            rest.push(rundr_change::discuss::replies_words(e.replies()));
        }
        if let Some(at) = first.and_then(|n| n.created_at) {
            rest.push(rundr_ui::when::ago(at * 1000, now_ms as i64));
        }
        // Line two is all sans, all muted: where (the link is the row's press), replies, age, and the word `Outdated` where the thread is not on a line.
        if let Some(why) = e.outdated() {
            rest.push("Outdated".to_owned());
            outdated = Some(rundr_change::caveat::outdated(why));
        }
        let mut sub = row().key("description").w_full().gap(8.0).center_y();
        if let Some(place) = &place {
            sub = sub.child(text(place.clone()).font(UI).color(p.muted).truncate_fade().key("place").shrink().min_w(0.0));
        }
        if !rest.is_empty() {
            let mut said = text(rest.join(" \u{b7} ")).font(UI).color(p.muted).single_line().key("rest");
            if let Some(why) = outdated {
                said = said.help(why);
            }
            sub = sub.child(said);
        }
        let bubble = el().key("mark").size(16.0, 16.0).center().label(state).help(state).child(icon(&ic::SPEECH_BUBBLE, 16.0).color(if e.is_resolved() { p.icon_faint } else { p.icon }));
        // Line one: the author in the medium weight, the words after them in the plain one.
        let title = row().key("title").w_full().gap(6.0).center_y().child(text(who.to_owned()).font(UI_MED).color(p.text).single_line().key("author")).child(text(body).font(UI).color(p.muted).truncate_fade().key("body").shrink().min_w(0.0));
        let lines = col().key("words").grow(1.0).min_w(0.0).child(title).child(sub);
        let r = shell(p, rundr_change::ids::thread_key(n), cursor, crate::parts::ROW_MIN, 16.0)
            .label(format!("{who}, {state}{}", place.as_ref().map(|p| format!(", {p}")).unwrap_or_default()))
            .child(bubble)
            .child(lines);
        let help = if e.at.is_some() { "Show this thread in Review" } else { e.outdated().map_or("This thread is not on a line of this change", rundr_change::discuss::outdated_words) };
        with_rule(p, pressable(p, r, help).on_press_tx(move |s: &mut H, tx: &mut Tx| press(s, &space, Item::Thread(n), tx)), rule)
    })
}

/// The description as the kit draws Markdown on OpenCode's type: headings, lists, code, tables, task lists (read-only), links that may be pressed (see
/// `rundr_change::safe::sanitize`). A fenced ```` ```mermaid ```` block is a diagram (see `mermaid_view`): the text is cut at each one and the Markdown draws what is
/// between; a description with none is one Markdown as it always was. Code and diagrams have the main column's width, less the card's padding.
fn description_body<H: OverviewHost>(p: &Pal, panes: &mermaid_view::Panes, space: &str, source: &str, host: &str, width: f32) -> El {
    // The page's own heads (13/530) outrank the description's: its headings are one step down, in the same size and weight.
    let style = markdown_style(p, p.text, width).heading_font(1, UI_MED).heading_font(2, UI_MED).heading_font(3, UI_MED).heading_font(4, UI_MED);
    let safe = rundr_change::safe::sanitize(source, host);
    let safe = mermaid::guard(&safe).unwrap_or(safe);
    let draw = |markdown: String, key: String| {
        let host_for_open = host.to_owned();
        Markdown::new(markdown)
            .style(style.clone())
            .autolink(false)
            .tasks_read_only()
            .selectable(true)
            .scroll_wide(true)
            .on_link_tx(move |s: &mut H, url: &str, tx: &mut Tx| {
                crate::keys::open_link(s, url, &host_for_open);
                tx.blur();
            })
            .link_help(|url| Some(url.to_owned()))
            .build(kit(p))
            .key(key)
    };
    let site = mermaid_view::Site { panes, home: mermaid_view::Home::Change, ui: Some(&rundr_ui::richview::BLOCKS), k: kit(p), style: style.clone(), space, scope: "overview".to_owned(), width };
    match site.flow::<H>(&safe, |range, i| draw(safe[range].to_owned(), format!("overview-markdown-{i}"))) {
        Some(runs) => col().key("overview-markdown").w_full().gap(12.0).children(runs),
        None => draw(safe.clone(), "overview-markdown".to_owned()),
    }
}

/// How many lines of a description show before "Show all", and the height they take (a line of the page's body type is 20 pt).
const DESCRIPTION_LINES: usize = 12;
const DESCRIPTION_CAP: f32 = DESCRIPTION_LINES as f32 * 20.0;

/// The key of the description's own box, whose laid-out height (its natural one, whatever the cap above it) says whether the description is longer than its first twelve lines.
const DESCRIPTION_BOX: &str = "overview-description-box";

/// The description's section. A long one (taller than twelve lines as the last frame laid it out) shows about twelve lines, cut there, and a row under them says "Show all" (and "Show less"
/// once open); a short one is drawn whole.
fn description<H: OverviewHost>(p: &'static Pal, space: &str, body: El, measured: bool, open: bool, note: Option<String>) -> El {
    let long = measured && memo::layout_size(DESCRIPTION_BOX).is_some_and(|[_, h]| h > DESCRIPTION_CAP + 20.0);
    let capped = long && !open;
    let body = col().key(DESCRIPTION_BOX).w_full().min_w(0.0).child(body);
    let body = if capped { col().w_full().max_h(DESCRIPTION_CAP).clip_rounded(0.0).child(body) } else { body };
    let mut rows = vec![Part::Row(row().key("overview-body").w_full().px(16.0).py(12.0).child(body))];
    if long {
        let target = space.to_owned();
        let r = disclosure(p, "overview-description-more", None, row().key("pieces").grow(1.0).min_w(0.0), if open { "Show less" } else { "Show all" }, open);
        rows.push(Part::Row(pressable(p, r, if open { "Show the first lines of the description only" } else { "Show the whole description" }).on_press_tx(move |s: &mut H, _tx: &mut Tx| toggle_description(s, &target))));
    }
    section::<H>(p, "overview-description", "overview-description-head", "Description", note.map(|n| (n, p.muted)), None, rows)
}

fn commit_row<H: OverviewHost>(p: &Pal, space: &str, i: usize, e: &Entry, slotted: bool, cursor: bool) -> El {
    let slot = el().key("tick-slot").size(16.0, 16.0).center().a11y_hidden();
    let tick = if e.done {
        Some(slot.child(icon(&ic::CHECK_SMALL, 16.0).color(p.accent).key("tick").help("Every line of this commit that counts is seen")))
    } else if e.half {
        Some(slot.child(icon(&ic::MINUS, 14.0).color(p.accent).key("tick-half").help(rundr_change::commitpick::FOOTER)))
    } else {
        slotted.then_some(slot)
    };
    let mut r = shell(p, commit_key(&e.short), cursor, H_LIST, 16.0)
        .label(format!("{} {}", e.short, e.subject))
        .children(tick)
        .child(text(e.subject.clone()).font(if e.current { UI_MED } else { UI }).color(p.text).truncate_fade().key("subject").grow(1.0).min_w(0.0))
        .child(text(e.short.clone()).font(MONO).color(p.muted).single_line().key("sha"));
    let age = if e.merge { format!("merge \u{b7} {}", e.age) } else { e.age.clone() };
    r = r.child(text(age).font(UI).color(p.muted).single_line().key("age"));
    r = r.children(crate::rail::counts(p, e.adds as u64, e.dels as u64));
    let space = space.to_owned();
    pressable(p, r, if e.current { "Shown in Review now" } else { "Show this commit in Review" }).on_press_tx(move |s: &mut H, tx: &mut Tx| press(s, &space, Item::Commit(i), tx))
}

/// "N uncommitted files": the row before the commits while the working tree is dirty; a press shows them in Review.
fn uncommitted_row<H: OverviewHost>(v: &Change<H::Views>, p: &Pal, space: &str, slotted: bool) -> Option<El> {
    let dirty = v.all_ref().subject.worktree.dirty()?;
    let words_text = rundr_change::uncommitted::files_text(dirty.files);
    let space = space.to_owned();
    let r = shell(p, "overview-uncommitted".to_owned(), false, H_LIST, 16.0)
        .label(words_text.clone())
        .children(slotted.then(|| el().key("tick-slot").size(16.0, 16.0).a11y_hidden()))
        .child(text(words_text).font(if v.is_worktree() { UI_MED } else { UI }).color(p.text).truncate_fade().key("title").grow(1.0).min_w(0.0))
        .children(crate::rail::counts(p, dirty.additions as u64, dirty.deletions as u64));
    let help = if v.is_worktree() { "Shown in Review now" } else { "Show what is on disk and not committed yet in Review" };
    Some(pressable(p, r, help).on_press_tx(move |s: &mut H, tx: &mut Tx| s.open_worktree(&space, tx)))
}

fn commits<H: OverviewHost>(p: &'static Pal, v: &Change<H::Views>, space: &str, seen: &Seen) -> El {
    use rundr_change::commits::Listing;
    let all = v.all_ref();
    let total = all.subject.commits.total.max(all.subject.change.as_ref().map_or(0, |ch| ch.commits.len()));
    let note = (total > 0).then(|| if total == 1 { "1 commit".to_owned() } else { format!("{total} commits") });
    let note = note.map(|n| (n, p.muted));
    let head = |parts: Vec<Part<H>>| section::<H>(p, "overview-commits", "overview-commits-head", "Commits", note.clone(), None, parts);
    // A slot for the "every line seen" tick only where some row has one: else the titles start where the section's own start.
    let slot = seen.slot;
    let mut parts: Vec<Part<H>> = uncommitted_row::<H>(v, p, space, slot).into_iter().map(Part::Row).collect();
    let say = |parts: Vec<Part<H>>, words: String| {
        let mut parts = parts;
        parts.push(Part::Row(plain(p, "overview-commits-state", words)));
        head(parts)
    };
    match (&all.subject.load, &all.subject.commits.state) {
        (Load::Loading, _) => return say(parts, "Loading the change\u{2026}".to_owned()),
        (Load::Failed(message), _) => return say(parts, message.clone()),
        (Load::Empty, _) => {
            let (title, detail) = rundr_change::words::empty_copy(all.subject.change.as_ref().and_then(|ch| ch.against.as_deref()));
            return say(parts, format!("{title}. {detail}"));
        }
        (Load::Ready, Listing::Failed(message)) => return say(parts, message.clone()),
        (Load::Ready, Listing::NotAsked | Listing::Loading) => return say(parts, "Reading the commits\u{2026}".to_owned()),
        (Load::Ready, Listing::Ready) => {}
    }
    // The working tree is the row before them (`uncommitted_row`), and `Item::Commit(i)` counts the commits only.
    let listed = seen.listed.clone();
    if listed.is_empty() {
        return say(parts, "No commits.".to_owned());
    }
    let listed_count = listed.len();
    let keys = listed.iter().fold(0u64, |h, e| e.short.bytes().fold(h.wrapping_mul(1_000_003).wrapping_add(1), |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b))));
    let space = space.to_owned();
    let key_of = listed.clone();
    let build = move |s: &H, i: usize, rule: bool| {
        let cursor = s.overview(&space).and_then(|o| o.cursor) == Some(Item::Commit(i));
        with_rule(p, commit_row::<H>(p, &space, i, &listed[i], slot, cursor), rule)
    };
    parts.push(Part::List(List { count: listed_count, estimate: COMPACT_ESTIMATE, key: Rc::new(move |i| commit_key(&key_of[i].short)), keys, build: Rc::new(build) }));
    if total > listed_count {
        parts.push(Part::Row(plain(p, "overview-commits-more", format!("The newest {listed_count} of {total} commits are listed."))));
    }
    head(parts)
}

// ---- the page --------------------------------------------------------------------------------------------------------------------------------

/// The commits of the change as rows of the page: the picker's own entries without "All changes" and the snapshots (which are not commits).
pub fn commit_rows<H: OverviewHost>(s: &H, v: &Change<H::Views>) -> Vec<Entry> {
    rundr_change::commitpick::entries(v, rundr_core::model::now_ms(), &|at| rundr_change::since::clock(at, s.seams_allowed())).into_iter().skip(1).filter(|e| rundr_change::since::kind_of_id(&e.id).is_none()).collect()
}

/// The page, as the body of the card in Overview mode.
pub fn build<H: OverviewHost>(s: &H, v: &Change<H::Views>, p: &'static Pal, space: &str) -> El {
    let state = s.overview(space);
    let frame = state.map(|o| o.frame.clone()).unwrap_or_default();
    let all_commits = commit_rows(s, v);
    let slot = all_commits.iter().any(|e| e.done || e.half);
    let listed = Rc::new(all_commits.into_iter().filter(|e| e.id != rundr_change::commitpick::WORKTREE_ID).collect::<Vec<_>>());
    let seen = Seen { checks_open: state.is_some_and(|o| o.checks_open), resolved_open: state.is_some_and(|o| o.resolved_open), description_open: state.is_some_and(|o| o.description_open), slot, listed };
    let top = |section: Section| &frame.tops[section.index()];
    let facts = s.request(space);
    let (details, fetch) = (facts.details, facts.fetch);
    let found = facts.info.cloned().or_else(|| details.map(RequestDetails::info));
    // "Reading the request…" is a loading indicator like the others (`rundr_ui::loading`): it shows only after its delay and stays its hold once the request landed, where it stood in the sections.
    let reading = details.is_none() && !matches!(fetch, Some(Fetch::Failed(_)));
    let held = rundr_ui::loading::held(&format!("overview-reading-{space}"), reading);
    let (sections, fetch) = (details.filter(|_| !held), if held { None } else { fetch });
    let host = details.map(|d| d.host.as_str()).or(found.as_ref().map(|i| i.host.as_str())).unwrap_or("");
    let none = mermaid_view::Panes::default();
    let panes = s.mermaid(space).unwrap_or(&none);
    let lay = layout::of(v.browse.tree.card_w);
    frame.in_rail.set(lay.wide() && found.is_some());

    // The pieces, each once; the layout decides where they go.
    let head = head(s, v, p, space, found.as_ref(), details, &lay);
    let needs = (found.is_none() || sections.is_some()).then(|| rail::needs_block::<H>(p, space, rail::needs::<H>(v, sections, seen.checks_open)));
    let checks_el = found.as_ref().map(|_| checks::<H>(p, space, sections, fetch, &seen).drawn_rect_into(top(Section::Checks)));
    if checks_el.is_none() {
        top(Section::Checks).set([0.0; 4]);
    }
    let discussion_el = found.as_ref().and_then(|_| discussion::<H>(p, v, space, seen.resolved_open));
    match &discussion_el {
        Some(_) => {}
        None => {
            top(Section::Discussion).set([0.0; 4]);
        }
    }
    let discussion_el = discussion_el.map(|e| e.drawn_rect_into(top(Section::Discussion)));
    let description_el = {
        let (body, note, long) = match (&found, sections) {
            (Some(_), Some(d)) if d.description.trim().is_empty() => (plain(p, "overview-no-description", "No description."), None, false),
            (Some(_), Some(d)) => (description_body::<H>(p, panes, space, &d.description, host, lay.body()), d.description_cut.then(|| "cut at 200 KB".to_owned()), true),
            (Some(_), None) => (unread::<H>(p, fetch), None, false),
            (None, _) => {
                let (_, body) = v.first_commit().unwrap_or(("", ""));
                if body.trim().is_empty() { (plain(p, "overview-no-description", "No description."), None, false) } else { (description_body::<H>(p, panes, space, body, "", lay.body()), Some("from the first commit".to_owned()), true) }
            }
        };
        description::<H>(p, space, body, long, seen.description_open, note).drawn_rect_into(top(Section::Description))
    };
    let commits_el = commits::<H>(p, v, space, &seen).drawn_rect_into(top(Section::Commits));
    let px = if lay.wide() { 12.0 } else { 16.0 };
    let sent = rail::sent::<H>(p, v, px);
    let kinds = rail::kinds::<H>(p, v, px);

    let page = if lay.wide() {
        let main = col().key("overview-main").grow(1.0).min_w(0.0).gap(SECTIONS).child(head).children(discussion_el).child(description_el).child(commits_el);
        // What needs the person, then where the checks and their own review stand, then who and what the request is, then the change by kind and what was sent.
        let mut rail_col = col().key("overview-rail").w_full().gap(RAIL_GAP).children(needs).children(checks_el).children(rail::progress::<H>(p, v));
        if found.is_some() || v.all_ref().subject.change.as_ref().is_some_and(|c| c.branch.is_some()) {
            rail_col = rail_col.child(rail::request_block::<H>(p, rail::facts(s, v, p, space, found.as_ref(), details), details));
        }
        rail_col = rail_col.children(kinds).children(sent);
        // The rail holds its place at the top of the viewport while the main column scrolls; one taller than the viewport scrolls inside it.
        let view_h = frame.view.get()[3];
        let rail_view = col().key("overview-rail-view").w_full().fill(p.bg_base).max_h(if view_h > 0.0 { (view_h - 2.0 * TOP).max(120.0) } else { f32::MAX });
        let rail_view = rundr_ui::scrolls::area(p, "overview-rail-scroll", rundr_ui::scrolls::Cue::Body, rail_view, rail_col);
        let held = col().key("overview-rail-held").w_full().sticky_top(TOP).child(rail_view);
        row().key("overview").w_full().max_w(lay.page() + 2.0 * lay.pad).px(lay.pad).pt(TOP).pb(TOP).gap(layout::GAP).items_stretch().child(main).child(col().key("overview-rail-slot").w(lay.rail).min_w(lay.rail).child(held))
    } else {
        let mut page = col().key("overview").w_full().max_w(lay.main + 2.0 * lay.pad).px(lay.pad).pt(TOP).pb(TOP).gap(SECTIONS).child(head).children(needs).children(checks_el).children(discussion_el).child(description_el);
        page = page.children(sent).child(commits_el).children(kinds);
        page
    };
    let cell = frame.scroll.clone();
    let viewport = col().w_full().grow(1.0).min_h(0.0).fill(p.bg_base).on_scroll_offset(move |pos: ScrollPos| cell.set([pos.offset[1], pos.max[1], pos.viewport[1]])).drawn_rect_into(&frame.view);
    let scroll = rundr_ui::scrolls::area(p, crate::state::SCROLL, rundr_ui::scrolls::Cue::Body, viewport, col().w_full().items_center().child(page));
    col().key("change-body").w_full().grow(1.0).min_h(0.0).child(scroll)
}

/// What the watcher's last failure says, and, once the request was given up on after 8 failed reads in a row, what to do.
pub fn problem_words<H: OverviewHost>(s: &H, space: &str, error: &rundr_explain::forge::ForgeError) -> String {
    if s.request(space).watch == Watch::GivenUp {
        format!("{error}. The request was not read 8 times in a row, so it is not watched until Refresh asks again.")
    } else {
        error.to_string()
    }
}

/// The text of the page's request: where it stands in words the sidebar knows, with the figures of its checks in the tooltip.
pub fn state_word(info: &RequestInfo, details: Option<&RequestDetails>) -> String {
    match details.map(|d| d.state) {
        Some(RequestState::Merged) => "merged".to_owned(),
        Some(RequestState::Closed) => "closed".to_owned(),
        _ => forge::word(info).to_owned(),
    }
}

/// The checks as a sentence for a tooltip: the counts where they were read, else what the watcher knows of them.
pub fn checks_tip(info: Option<&RequestInfo>, details: Option<&RequestDetails>) -> Option<String> {
    match (details, info) {
        (Some(d), _) => Some(d.counts().line()),
        (None, Some(i)) => Some(
            match i.checks {
                forge::Checks::Passing => "Checks passing",
                forge::Checks::Failing => "Checks failing",
                forge::Checks::Running => "Checks running",
                forge::Checks::None => "No checks",
                forge::Checks::Unknown => "Checks unknown",
            }
            .to_owned(),
        ),
        (None, None) => None,
    }
}
