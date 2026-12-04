//! The Overview of the Changes view (STUDY 4.7): a centred column of 696, one page that says what the change is and where it stands. What it does (the keys, the
//! cursor over the rows, `]c` by section, what a press opens) is `change::overview`'s, unchanged; this is what it looks like in OpenCode's language.
//!
//! - **The head:** the title in the page-title type (17/600), one muted line (`!565 · feature/branch → develop · weskor · updated 2h ago`: the number is the link
//!   that opens the request), the request's labels as OpenCode's badges, its reviewers as letter avatars with the state of their review as a small mark on them.
//!   Refresh and the request's settings are in the header's `⋯` menu, not on the page.
//! - **Sections in the settings pattern:** a title in 13/530 over one `layer1` card of 6 pt corners whose rows are at least 48 high with 0.5 pt rules between them.
//!   *Checks* (the title carries `1 failing` in the danger ink; a row has the duration and, on hover, the arrow that opens the check's page; while every check passed
//!   the card is one row that opens the list), *Discussion* (a row per thread; a press shows it in Review), *Description* (the Markdown, in the card), *Commits* (a
//!   press shows that commit in Review), *By kind* (the change's files and lines by kind, moved here from the summary).
//! - **A change with no request, and the uncommitted source,** get the same page with what applies: the first commit's subject and body, the branch it merges into,
//!   what the watcher said, the commits and the uncommitted files.

use crate::{OverviewHost, Pages};
use crate::checks::{check_key, commit_key, group_of, order, took};
use crate::keys::{press, toggle_checks};
use crate::state::{Item, Section};
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{CONTENT_W, H1, UI, UI_MED, markdown_style};
use rundr_change::commitpick::Entry;
use rundr_change::request::{Fetch, Watch};
use rundr_change::{Change, Load};
use rundr_explain::forge::{self, Check, CheckStatus, RequestDetails, RequestInfo, RequestState, ReviewState};
use rundr_ui::buttons::leaves_keys;
use rundr_ui::progress_row::{self, Progress};
use rundr_ui::tokens::border::Borders as _;
use rundr_ui::{mermaid, mermaid_view};
use rune::{Color, El, GrowthSpec, ScrollPos, Tx, col, el, icon, memo, row, text};
use rune_kit::Markdown;
use rune_theme_opencode::icons as ic;
use std::borrow::Cow;
use std::rc::Rc;

/// What the page reads of the view's own state while it is drawn: whether the checks were opened, and the commits as rows (the working tree's row is drawn apart, so `listed`
/// has only the commits; `slot` is whether any row of the picker's own list has a tick).
struct Seen {
    checks_open: bool,
    slot: bool,
    listed: Rc<Vec<Entry>>,
}

/// A row of a card: at least this high.
const ROW_MIN: f32 = 48.0;
/// The page's top, and the room between its sections.
const TOP: f32 = 32.0;
const SECTIONS: f32 = 24.0;
const MONO: rune::TextStyle = rune::TextStyle::new(12.0, 440.0).mono().lh(16.0);

fn muted(p: &Pal, key: &'static str, words: impl Into<String>) -> El {
    text(words.into()).font(UI.lh(20.0)).color(p.muted).key(key).wrap()
}

fn dot(p: &Pal) -> El {
    text("\u{b7}").font(UI).color(p.muted).single_line().a11y_hidden()
}

// ---- the sections' anatomy -----------------------------------------------------------------------------------------------------------------

/// What a card is made of, top to bottom: a row, or a list whose rows are built by index when they are in and near the view.
enum Part<H> {
    Row(El),
    List(List<H>),
}

/// Row `i` of a list, and whether a rule goes over it.
type Build<H> = Rc<dyn Fn(&H, usize, bool) -> El>;

/// `count` rows that are built (and laid out) only while they are in and near the view (`virtual_rows`, as the palette's and the Automations' lists are): 400 threads cost what a
/// screenful does. A row is asked for by its place and reads what it shows from the window's state, which holds the same data the view was made from.
struct List<H> {
    count: usize,
    /// Where an unmeasured row is taken to end: what a row of this list measures.
    estimate: f32,
    /// The key of row `i`, and a stamp of all of them: a list whose keys are its places has a constant one (the keys are not asked for again while it holds), one whose keys are
    /// its contents' (the commits') has a hash of them.
    key: Rc<dyn Fn(usize) -> String>,
    keys: u64,
    /// Row `i`, and whether a rule goes over it.
    build: Build<H>,
}

/// A rule over a row of a card: the row's own top border (0.5 pt, taking its room as a CSS border does), not an element of its own.
fn ruled(p: &Pal, r: El) -> El {
    r.rule_top(p.border).border_layout()
}

/// A section: its title (13/530) with what it counts after it (13/440; `tone` gives it a colour: the danger ink for "1 failing"), then the card of its parts.
/// A rule is drawn over every row of the card but the first.
fn section<H: OverviewHost>(p: &'static Pal, key: &'static str, head_key: &'static str, title: &str, note: Option<(String, Color)>, mark: Option<El>, parts: Vec<Part<H>>) -> El {
    let mut head = row().key(head_key).w_full().h(28.0).gap(8.0).center_y().child(text(title.to_owned()).font(UI_MED).color(p.text).single_line());
    if let Some((note, tone)) = note {
        head = head.child(text(note).font(UI).color(tone).single_line().key("note").shrink().min_w(0.0));
    }
    head = head.children(mark);
    let mut card = col().key(format!("{key}-card")).w_full().radius(rundr_ui::tokens::radius::CONTROL).fill(p.layer1).clip_rounded(rundr_ui::tokens::radius::CONTROL).box_shadow(rundr_ui::tokens::elevation::ring_in(p.border_muted));
    let mut over = false;
    for part in parts {
        match part {
            Part::Row(r) => {
                card = card.child(if over { ruled(p, r) } else { r });
                over = true;
            }
            Part::List(list) if list.count > 0 => {
                let (rule_first, estimate, count, keys) = (over, list.estimate, list.count, list.keys);
                let (key_of, build) = (list.key, list.build);
                card = card.child(
                    col()
                        .key(format!("{key}-rows"))
                        .w_full()
                        .growth(GrowthSpec::default())
                        .virtual_rows(count, estimate, move |_: &H, i| Cow::Owned(key_of(i)), move |s: &H, i| build(s, i, rule_first || i > 0))
                        .virtual_rows_version(keys),
                );
                over = true;
            }
            Part::List(_) => {}
        }
    }
    col().key(key).w_full().gap(8.0).child(head).child(card)
}

/// A row of a card: 48 at least, 16 in from each side, the cursor (the `pressed` wash and a 3 pt bar of the focus ink, the key `cursor` inside it) when it is the
/// one the keys are on. The wash is a child, inside the row's padding box, and not the row's fill: a row's rule is its own top border (`ruled`), and a fill would run under it.
fn shell(p: &Pal, key: String, cursor: bool) -> El {
    let r = row().key(key).w_full().min_h(ROW_MIN).px(16.0).py(8.0).gap(12.0).center_y();
    if cursor {
        r.child(el().key("wash").absolute(0.0, 0.0).w_full().h_full().fill(p.pressed).inert())
            .child(el().key("cursor").absolute(0.0, 6.0).w(3.0).h_full().radius(rundr_ui::tokens::radius::round(3.0)).fill(p.accent).inert())
    } else {
        r
    }
}

/// A row that presses: the pointer's hover overlay, the pointing cursor, no key taken.
fn pressable(p: &Pal, r: El, help: &str) -> El {
    leaves_keys(r.role("button").hover(p.hover).help(help.to_owned()))
}

/// A title in 13/530 over what it says in 13/440 muted (a row's two lines).
fn words(p: &Pal, title: String, title_font: rune::TextStyle, description: Option<String>) -> El {
    col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .child(text(title).font(title_font).color(p.text).truncate_fade().key("title"))
        .children(description.map(|d| text(d).font(UI).color(p.muted).truncate().key("description")))
}

// ---- the head --------------------------------------------------------------------------------------------------------------------------------

/// A check's mark in its 16 pt slot: a check, a cross, the ring of a running one, a ring, a dash.
fn mark(p: &Pal, status: CheckStatus) -> El {
    let slot = el().key("mark").size(16.0, 16.0).center().label(status.word()).help(status.word());
    match status {
        CheckStatus::Passing => slot.child(icon(&ic::CHECK, 16.0).color(p.success)),
        CheckStatus::Failing => slot.child(icon(&ic::XMARK_SMALL, 16.0).color(p.danger)),
        CheckStatus::Running => slot.child(opencode_ui::style::activity_ring_sized(p, 14.0)),
        CheckStatus::Pending => slot.child(el().size(10.0, 10.0).radius(rundr_ui::tokens::radius::round(10.0)).ring(p.icon_muted)),
        CheckStatus::Skipped => slot.child(el().size(8.0, 2.0).radius(rundr_ui::tokens::radius::round(2.0)).fill(p.icon_muted)),
        CheckStatus::Cancelled => slot.child(el().size(8.0, 8.0).radius(rundr_ui::tokens::radius::round(8.0)).fill(p.faint)),
        CheckStatus::Unknown => slot.child(text("?").font(UI_MED).color(p.muted).single_line().a11y_hidden()),
    }
}

/// A reviewer: the first letter of the login in a 24 pt square of one of the palette's avatar colours (always the same one for a login), and where the review stands
/// as a 12 pt mark on its corner. Who and what is the label and the tooltip.
fn reviewer(p: &Pal, n: usize, login: &str, state: ReviewState) -> El {
    let (bg, fg) = p.avatars[login.bytes().fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % p.avatars.len()];
    let letter = login.chars().next().map_or("?".to_owned(), |c| c.to_uppercase().to_string());
    let overlay = match state {
        ReviewState::Approved => icon(&ic::CHECK_SMALL, 12.0).color(p.success),
        ReviewState::ChangesRequested => icon(&ic::XMARK_SMALL, 12.0).color(p.danger),
        ReviewState::Commented => icon(&ic::COMMENT, 10.0).color(p.icon_muted),
        ReviewState::Pending => icon(&ic::CIRCLE_XMARK, 10.0).color(p.icon_faint),
    };
    let overlay = el().key("state").absolute(14.0, 14.0).size(14.0, 14.0).radius(rundr_ui::tokens::radius::CONTROL).fill(p.bg_base).center().child(overlay);
    el()
        .key(format!("reviewer-{n}"))
        .size(28.0, 28.0)
        .label(format!("{login}, {}", state.word()))
        .help(format!("{login}: {}", state.word()))
        .child(el().key("avatar").size(24.0, 24.0).radius(rundr_ui::tokens::radius::SMALL).fill(bg).center().child(text(letter).font(rune::TextStyle::new(12.0, 530.0).lh(16.0)).color(fg).single_line().a11y_hidden()))
        .child(overlay)
}

/// The muted line under the title: the number (a link where the address may be opened), the branch and where it merges, who and when; then what the watcher last
/// heard of the request, and anything that is wrong with it (conflicts, a request that was merged or closed).
fn meta<H: OverviewHost>(s: &H, v: &Change<H::Views>, p: &Pal, space: &str, info: &RequestInfo, details: Option<&RequestDetails>) -> El {
    let now_ms = rundr_core::model::now_ms();
    let reference = forge::reference(info);
    let openable = info.openable_url().is_some() || details.is_some_and(|d| d.openable_url().is_some());
    let number = text(reference.clone()).font(UI_MED).color(p.muted).single_line().a11y_hidden();
    let number = if openable {
        let space = space.to_owned();
        let link = row().key("overview-open").h(20.0).px(4.0).ml(-4.0).center().radius(rundr_ui::tokens::radius::SMALL).hover(p.hover).role("link").label(format!("Open {reference} in the browser")).child(number).on_press_tx(move |s: &mut H, tx: &mut Tx| s.run("request.open", serde_json::json!({ "space": space }), tx));
        rundr_settings::keys::tip_keys(s.keymap(), leaves_keys(link), "Open request in browser", Some("change.walk:open"))
    } else {
        row().key("overview-open").h(20.0).center().child(number)
    };
    let source = details.map(|d| d.source_branch.as_str()).filter(|b| !b.is_empty()).or_else(|| v.all_ref().subject.change.as_ref().and_then(|c| c.branch.as_deref()));
    let target = details.map_or(info.target_branch.as_str(), |d| d.target_branch.as_str());
    let against = v.all_ref().subject.change.as_ref().and_then(|ch| ch.against.as_deref());
    let mut line = row().key("overview-state").w_full().gap(6.0).center_y().flex_wrap().gaps(2.0, 6.0).child(number);
    let part = |line: El, key: &'static str, words: String, ink: Color| line.child(dot(p)).child(text(words).font(UI).color(ink).single_line().key(key));
    match (source, target.is_empty()) {
        (Some(b), false) => line = part(line, "target", format!("{b} \u{2192} {target}"), p.muted),
        (Some(b), true) => line = part(line, "target", b.to_owned(), p.muted),
        (None, false) => line = part(line, "target", format!("merges into {target}"), p.muted),
        _ => {}
    }
    if !target.is_empty() && rundr_change::request::targets_elsewhere(against, target) {
        line = part(line, "target-differs", format!("this view compares with {}", against.unwrap_or_default()), p.muted);
    }
    if let Some(d) = details {
        if !d.author.is_empty() {
            line = part(line, "who", d.author.clone(), p.muted);
        }
        let when = match (d.updated_at, d.created_at) {
            (Some(t), _) => Some(format!("updated {}", rundr_change::safe::ago(now_ms, t))),
            (None, Some(t)) => Some(format!("opened {}", rundr_change::safe::ago(now_ms, t))),
            _ => None,
        };
        if let Some(when) = when {
            line = part(line, "age", when, p.muted);
        }
        match d.state {
            RequestState::Merged => line = part(line, "state", "merged".to_owned(), p.muted),
            RequestState::Closed => line = part(line, "state", "closed".to_owned(), p.muted),
            RequestState::Open => {}
        }
        if d.conflicts {
            line = part(line, "conflicts", "conflicts".to_owned(), p.danger);
        }
    } else {
        // Not read yet: what the sidebar knows of it.
        line = part(line, "state", state_word(info, details), p.muted);
    }
    if let Some((what, age)) = s.request(space).event {
        let when = if age.as_secs() < 5 { "just now".to_owned() } else { format!("{} ago", rundr_core::model::duration(age.as_millis() as u64)) };
        line = part(line, "event", format!("{what} {when}"), p.muted);
    }
    line
}

fn head<H: OverviewHost>(s: &H, v: &Change<H::Views>, p: &Pal, space: &str, found: Option<&RequestInfo>, details: Option<&RequestDetails>) -> El {
    let mut head = col().key("overview-head").w_full().gap(8.0);
    match found {
        Some(info) => {
            let title = details.map_or(info.title.as_str(), |d| d.title.as_str());
            head = head.child(row().key("overview-title").w_full().child(text(title.to_owned()).font(H1).color(p.text).wrap().grow(1.0).min_w(0.0).key("title")));
            head = head.child(meta(s, v, p, space, info, details));
        }
        None => {
            // No request: the change is named by its first commit, and the page says so quietly.
            let (subject, _) = v.first_commit().map_or_else(|| (v.all_ref().subject.change.as_ref().map_or("", |ch| ch.title.as_str()), ""), |(a, b)| (a, b));
            head = head.child(row().key("overview-title").w_full().child(text(subject.to_owned()).font(H1).color(p.text).wrap().grow(1.0).min_w(0.0).key("title")));
            let ch = v.all_ref().subject.change.as_ref();
            let mut line = row().key("overview-state").w_full().gap(6.0).center_y().flex_wrap().gaps(2.0, 6.0);
            if let Some(branch) = ch.and_then(|c| c.branch.as_deref()) {
                let against = ch.and_then(|c| c.against.as_deref());
                line = line.child(text(match against {
                    Some(a) => format!("{branch} \u{2192} {a}"),
                    None => branch.to_owned(),
                }).font(UI).color(p.muted).single_line().key("target"));
            }
            head = head.child(line);
            let facts = s.request(space);
            let none = match (facts.problem, facts.fetch) {
                (Some(error), _) => problem_words(s, space, error),
                (None, Some(Fetch::Failed(error))) => error.to_string(),
                (None, _) if !s.settings().watch_requests => "Watching requests is off, so this branch's request is not looked for. Refresh looks once.".to_owned(),
                (None, _) => "No open request for this branch".to_owned(),
            };
            head = head.child(muted(p, "overview-none", none));
        }
    }
    // The watcher's own trouble (a rate limit, a login, 8 failed reads in a row) is said quietly under the line: what is shown may be old.
    if found.is_some()
        && let Some(error) = s.request(space).problem
    {
        head = head.child(muted(p, "overview-problem", problem_words(s, space, error)));
    }
    if let Some(d) = details {
        if !d.labels.is_empty() {
            let mut labels = row().key("overview-labels").w_full().flex_wrap().gaps(6.0, 6.0);
            for (n, label) in d.labels.iter().enumerate() {
                labels = labels.child(row().key(format!("label-{n}")).child(opencode_ui::widgets::badge(p, label.clone())));
            }
            head = head.child(labels);
        }
        if !d.reviewers.is_empty() {
            let mut people = row().key("overview-reviewers").w_full().flex_wrap().gaps(4.0, 8.0).center_y();
            for (n, r) in d.reviewers.iter().enumerate() {
                people = people.child(reviewer(p, n, &r.login, r.state));
            }
            head = head.child(people);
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
            .child(text(error.to_string()).font(UI.lh(20.0)).color(p.muted).key("detail").wrap())
            .child(row().key("overview-error-actions").pt(8.0).child(rundr_ui::buttons::ghost_button(p, "overview-try-again", "Try again").on_press_tx(|s: &mut H, tx: &mut Tx| s.run("requests.refresh", serde_json::Value::Null, tx)))),
        _ => rundr_ui::motion::loading(row().key("overview-reading").w_full().px(16.0).py(12.0).gap(8.0).center_y().child(opencode_ui::style::activity_ring_sized(p, 14.0)).child(text("Reading the request\u{2026}").font(UI).color(p.muted))),
    }
}

fn plain(p: &Pal, key: &'static str, words: impl Into<String>) -> El {
    row().key(key).w_full().px(16.0).py(12.0).child(muted(p, "words", words))
}

fn check_row<H: OverviewHost>(p: &Pal, space: &str, i: usize, check: &Check, group: Option<&str>, cursor: bool) -> El {
    let mut r = shell(p, check_key(i), cursor).label(format!("{}, {}", check.name, check.status.word())).child(mark(p, check.status)).child(words(p, check.name.clone(), UI_MED, group.map(str::to_owned)));
    if let Some(d) = check.duration {
        r = r.child(text(took(d)).font(UI.features("'tnum' 1")).color(p.muted).single_line().key("took"));
    }
    if let Some(url) = check.link() {
        r = r.hover_group().child(rundr_ui::tokens::motion::reveal(icon(&ic::OUTLINE_ARROW_UP_RIGHT, 16.0).color(p.icon_muted).key("open-icon").a11y_hidden()));
        let space = space.to_owned();
        r = pressable(p, r, url).on_press_tx(move |s: &mut H, tx: &mut Tx| press(s, &space, Item::Check(i), tx));
    }
    r
}

/// What a row of a list is when its data is no longer in the window's state: nothing (the view and the layout of one frame read the same state, so no handler lands between them).
fn gone(key: String) -> El {
    el().key(key)
}

/// A row of a list, with its rule over it where one goes.
fn with_rule(p: &Pal, r: El, rule: bool) -> El {
    if rule { ruled(p, r) } else { r }
}

/// What a card's row measures: `ROW_MIN` and the 0.5 pt rule over it.
const ROW_ESTIMATE: f32 = ROW_MIN + 0.5;

/// Checks. The title carries what is failing; while every check passed or was skipped the card is one row (`8 passing`) that opens the list and closes it again;
/// a check that failed, runs or waits keeps the list open.
fn checks<H: OverviewHost>(p: &'static Pal, space: &str, details: Option<&RequestDetails>, fetch: Option<&Fetch>, seen: &Seen) -> El {
    let counts = details.map(RequestDetails::counts);
    let note = counts.as_ref().and_then(|c| (c.failing > 0).then(|| (format!("{} failing", c.failing), p.danger)));
    let more = details.filter(|d| d.checks_more).map(|d| rundr_ui::caveat::mark(kit(p), rundr_change::caveat::KEY_CHECKS, rundr_change::caveat::checks(d.checks.len())));
    let Some(d) = details else { return section::<H>(p, "overview-checks", "overview-checks-head", "Checks", None, None, vec![Part::Row(unread::<H>(p, fetch))]) };
    if d.checks.is_empty() {
        return section::<H>(p, "overview-checks", "overview-checks-head", "Checks", None, more, vec![Part::Row(plain(p, "overview-no-checks", "This request has no checks."))]);
    }
    let opened = seen.checks_open;
    if crate::checks::checks_passed(d) {
        let summary = counts.map_or_else(String::new, |c| c.line());
        let (glyph, words_on) = if opened { (&ic::CHEVRON_DOWN, "Hide the checks") } else { (&ic::CHEVRON_RIGHT, "Show the checks") };
        let target = space.to_owned();
        let top = shell(p, "overview-checks-summary".to_owned(), false)
            .label(format!("Checks: {words_on}"))
            .expanded(opened)
            .child(icon(&ic::CHECK, 16.0).color(p.success).key("summary-mark"))
            .child(words(p, summary, UI_MED, None))
            .child(icon(glyph, 16.0).color(p.icon_muted).key("overview-checks-chevron").a11y_hidden());
        let top = pressable(p, top, words_on).on_press_tx(move |s: &mut H, _tx: &mut Tx| toggle_checks(s, &target));
        let mut parts = vec![Part::Row(top)];
        if !crate::checks::checks_collapsed(d, opened) {
            parts.push(Part::List(check_list::<H>(p, space, d)));
        }
        return section::<H>(p, "overview-checks", "overview-checks-head", "Checks", None, more, parts);
    }
    let mut parts = vec![Part::List(check_list::<H>(p, space, d))];
    if d.checks_more {
        parts.push(Part::Row(plain(p, "overview-checks-more", "There are more checks than are listed here.")));
    }
    section::<H>(p, "overview-checks", "overview-checks-head", "Checks", note, more, parts).help("The checks of the request's latest commit")
}

/// The checks in the page's order (`crate::checks::order`, worked out once for the frame; no check is copied): row `i` is the check at `order[i]` of the request's.
fn check_list<H: OverviewHost>(p: &'static Pal, space: &str, d: &RequestDetails) -> List<H> {
    let rows = Rc::new(order(d));
    let any_named = d.checks.iter().any(|c| c.group.is_some());
    let space = space.to_owned();
    let count = rows.len();
    let build = move |s: &H, i: usize, rule: bool| {
        let Some(check) = s.request(&space).details.and_then(|d| d.checks.get(rows[i])) else { return gone(check_key(i)) };
        let cursor = s.overview(&space).and_then(|o| o.cursor) == Some(Item::Check(i));
        with_rule(p, check_row::<H>(p, &space, i, check, group_of(check, any_named), cursor), rule)
    };
    List { count, estimate: ROW_ESTIMATE, key: Rc::new(check_key), keys: 0, build: Rc::new(build) }
}

/// Discussion: a row per thread of the request, the ones that wait for an answer first.
fn discussion<H: OverviewHost>(p: &'static Pal, v: &Change<H::Views>, space: &str) -> Option<El> {
    let d = &v.all_ref().discuss;
    if d.list.is_empty() {
        return None;
    }
    let unresolved = d.unresolved();
    let total = d.list.len();
    let threads = format!("{total} {}", if total == 1 { "thread" } else { "threads" });
    let note = if unresolved > 0 { format!("{} \u{b7} {threads}", rundr_change::discuss::unresolved_words(unresolved)) } else { threads };
    let more = d.truncated.then(|| rundr_ui::caveat::mark(kit(p), rundr_change::caveat::KEY_THREADS, rundr_change::caveat::threads(total)));
    let space = space.to_owned();
    let build = move |s: &H, n: usize, rule: bool| thread_row::<H>(p, s, &space, n, rule);
    // The keys are the rows' places, so they are the same for as long as there are as many.
    let list = List { count: total, estimate: ROW_ESTIMATE, key: Rc::new(rundr_change::ids::thread_key), keys: 0, build: Rc::new(build) };
    Some(section::<H>(p, "overview-discussion", "overview-discussion-head", "Discussion", Some((note, p.muted)), more, vec![Part::List(list)]).help("The request's existing review threads: read-only"))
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
        let mut sub = Vec::new();
        if let Some(place) = &place {
            sub.push(place.clone());
        }
        if e.replies() > 0 {
            sub.push(rundr_change::discuss::replies_words(e.replies()));
        }
        if let Some(at) = first.and_then(|n| n.created_at) {
            sub.push(rundr_change::safe::ago(now_ms, at));
        }
        let bubble = el().key("mark").size(16.0, 16.0).center().label(state).help(state).child(icon(&ic::SPEECH_BUBBLE, 16.0).color(if e.is_resolved() { p.icon_faint } else { p.icon }));
        let mut r = shell(p, rundr_change::ids::thread_key(n), cursor)
            .label(format!("{who}, {state}{}", place.as_ref().map(|p| format!(", {p}")).unwrap_or_default()))
            .child(bubble)
            .child(words(p, format!("{who}: {body}"), if e.is_resolved() { UI } else { UI_MED }, (!sub.is_empty()).then(|| sub.join(" \u{b7} "))));
        if let Some(why) = e.outdated() {
            r = r.child(rundr_ui::caveat::mark(kit(p), rundr_change::caveat::KEY_OUTDATED, rundr_change::caveat::outdated(why)));
        }
        let help = if e.at.is_some() { "Show this thread in Review" } else { e.outdated().map_or("This thread is not on a line of this change", rundr_change::discuss::outdated_words) };
        with_rule(p, pressable(p, r, help).on_press_tx(move |s: &mut H, tx: &mut Tx| press(s, &space, Item::Thread(n), tx)), rule)
    })
}

/// The description as the kit draws Markdown on OpenCode's type: headings, lists, code, tables, task lists (read-only), links that may be pressed (see
/// `rundr_change::safe::sanitize`). A fenced ```` ```mermaid ```` block is a diagram (see `mermaid_view`): the text is cut at each one and the Markdown draws what is
/// between; a description with none is one Markdown as it always was.
fn description_body<H: OverviewHost>(p: &Pal, panes: &mermaid_view::Panes, space: &str, source: &str, host: &str) -> El {
    let style = markdown_style(p, p.text, CONTENT_W - 32.0);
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
    let site = mermaid_view::Site { panes, home: mermaid_view::Home::Change, ui: Some(&rundr_ui::richview::BLOCKS), k: kit(p), style: style.clone(), space, scope: "overview".to_owned(), width: CONTENT_W - 32.0 };
    match site.flow::<H>(&safe, |range, i| draw(safe[range].to_owned(), format!("overview-markdown-{i}"))) {
        Some(runs) => col().key("overview-markdown").w_full().gap(12.0).children(runs),
        None => draw(safe.clone(), "overview-markdown".to_owned()),
    }
}

fn description<H: OverviewHost>(p: &'static Pal, body: El, note: Option<String>) -> El {
    section::<H>(p, "overview-description", "overview-description-head", "Description", note.map(|n| (n, p.muted)), None, vec![Part::Row(row().key("overview-body").w_full().px(16.0).py(12.0).child(col().w_full().min_w(0.0).child(body)))])
}

fn commit_row<H: OverviewHost>(p: &Pal, space: &str, i: usize, e: &Entry, slotted: bool, cursor: bool) -> El {
    let slot = el().key("tick-slot").size(16.0, 16.0).center().a11y_hidden();
    let tick = if e.done {
        Some(slot.child(icon(&ic::CHECK_SMALL, 16.0).color(p.success).key("tick").help("Every line of this commit that counts is seen")))
    } else if e.half {
        Some(slot.child(icon(&ic::MINUS, 14.0).color(p.success).key("tick-half").help(rundr_change::commitpick::FOOTER)))
    } else {
        slotted.then_some(slot)
    };
    let mut sub = vec![e.short.clone()];
    if e.merge {
        sub.push("merge".to_owned());
    }
    sub.push(e.age.clone());
    let mut r = shell(p, commit_key(&e.short), cursor).label(format!("{} {}", e.short, e.subject)).children(tick).child(
        col()
            .key("words")
            .grow(1.0)
            .min_w(0.0)
            .child(text(e.subject.clone()).font(if e.current { UI_MED } else { UI }).color(p.text).truncate_fade().key("subject"))
            .child(text(sub.join(" \u{b7} ")).font(MONO).color(p.muted).truncate_fade().key("sha")),
    );
    if e.adds > 0 || e.dels > 0 {
        r = r.child(text(format!("+{}", e.adds)).font(MONO).color(p.diff.add_text).single_line().key("adds")).child(text(format!("\u{2212}{}", e.dels)).font(MONO).color(p.diff.del_text).single_line().key("dels"));
    }
    let space = space.to_owned();
    pressable(p, r, if e.current { "Shown in Review now" } else { "Show this commit in Review" }).on_press_tx(move |s: &mut H, tx: &mut Tx| press(s, &space, Item::Commit(i), tx))
}

/// "N uncommitted files": the row before the commits while the working tree is dirty; a press shows them in Review.
fn uncommitted_row<H: OverviewHost>(v: &Change<H::Views>, p: &Pal, space: &str, slotted: bool) -> Option<El> {
    let dirty = v.all_ref().subject.worktree.dirty()?;
    let words_text = rundr_change::uncommitted::files_text(dirty.files);
    let space = space.to_owned();
    let r = shell(p, "overview-uncommitted".to_owned(), false)
        .label(words_text.clone())
        .children(slotted.then(|| el().key("tick-slot").size(16.0, 16.0).a11y_hidden()))
        .child(words(p, words_text, if v.is_worktree() { UI_MED } else { UI }, None))
        .child(text(format!("+{}", dirty.additions)).font(MONO).color(p.diff.add_text).single_line().key("adds"))
        .child(text(format!("\u{2212}{}", dirty.deletions)).font(MONO).color(p.diff.del_text).single_line().key("dels"));
    let help = if v.is_worktree() { "Shown in Review now" } else { "Show what is on disk and not committed yet in Review" };
    Some(pressable(p, r, help).on_press_tx(move |s: &mut H, tx: &mut Tx| s.open_worktree(&space, tx)))
}

fn commits<H: OverviewHost>(p: &'static Pal, v: &Change<H::Views>, space: &str, seen: &Seen) -> El {
    use rundr_change::commits::Listing;
    let all = v.all_ref();
    let total = all.subject.commits.total.max(all.subject.change.as_ref().map_or(0, |ch| ch.commits.len()));
    let note = (total > 0).then(|| if total == 1 { "1 commit".to_owned() } else { format!("{total} commits") });
    let note = match (note, all.subject.change.as_ref().and_then(|ch| ch.against.as_deref())) {
        (Some(n), Some(against)) => Some(format!("{n} \u{b7} vs {against}")),
        (n, _) => n,
    };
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
    parts.push(Part::List(List { count: listed_count, estimate: ROW_ESTIMATE, key: Rc::new(move |i| commit_key(&key_of[i].short)), keys, build: Rc::new(build) }));
    if total > listed_count {
        parts.push(Part::Row(plain(p, "overview-commits-more", format!("The newest {listed_count} of {total} commits are listed."))));
    }
    head(parts)
}

/// By kind: the files, the lines and the lines seen of each kind of file, and the total (the closing summary's table, moved here).
fn kinds<H: OverviewHost>(p: &'static Pal, v: &Change<H::Views>) -> Option<El> {
    let b = v.all_ref().breakdown();
    if b.rows.is_empty() {
        return None;
    }
    let note = if b.total.files == 1 { "1 file".to_owned() } else { format!("{} files", b.total.files) };
    let line = |key: String, label: String, t: &rundr_explain::kinds::KindTally, _strong: bool| {
        let seen = rundr_change::kinds::seen_text(t.seen, t.total);
        let share = if t.total == 0 { 0.0 } else { t.seen as f32 / t.total as f32 };
        let figures = vec![
            text(format!("{} {}", t.files, if t.files == 1 { "file" } else { "files" })).font(UI).color(p.muted).single_line().key("files"),
            text(format!("+{}", t.additions)).font(MONO).color(p.diff.add_text).single_line().key("adds"),
            text(format!("\u{2212}{}", t.deletions)).font(MONO).color(p.diff.del_text).single_line().key("dels"),
        ];
        let progress = Progress::new(key, label, format!("{seen} seen"), share).extra(figures).value_key("seen", None);
        progress_row::build(p, progress).min_h(ROW_MIN).px(16.0).py(12.0)
    };
    let mut rows: Vec<Part<H>> = b.rows.iter().map(|(kind, t)| Part::Row(line(format!("overview-kinds-grid-{}", kind.word()), kind.label().to_owned(), t, false))).collect();
    rows.push(Part::Row(line("overview-kinds-grid-total".to_owned(), "Total".to_owned(), &b.total, true)));
    Some(section::<H>(p, "overview-kinds", "overview-kinds-head", "By kind", Some((note, p.muted)), None, rows))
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
    let seen = Seen { checks_open: state.is_some_and(|o| o.checks_open), slot, listed };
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
    let mut page = col().key("overview").w_full().max_w(CONTENT_W + 32.0).px(16.0).pt(TOP).pb(TOP).gap(SECTIONS);
    page = page.child(head(s, v, p, space, found.as_ref(), details));
    match &found {
        Some(_) => {
            page = page.child(checks::<H>(p, space, sections, fetch, &seen).drawn_rect_into(top(Section::Checks)));
            // The request's existing review threads, after its checks (none: no section, and `]c` skips it).
            match discussion::<H>(p, v, space) {
                Some(section) => page = page.child(section.drawn_rect_into(top(Section::Discussion))),
                None => {
                    top(Section::Discussion).set([0.0; 4]);
                }
            }
            let (body, note) = match sections {
                Some(d) if d.description.trim().is_empty() => (plain(p, "overview-no-description", "No description."), None),
                Some(d) => (description_body::<H>(p, panes, space, &d.description, host), d.description_cut.then(|| "cut at 200 KB".to_owned())),
                None => (unread::<H>(p, fetch), None),
            };
            page = page.child(description::<H>(p, body, note).drawn_rect_into(top(Section::Description)));
        }
        None => {
            let (_, body) = v.first_commit().unwrap_or(("", ""));
            let (body, note) = if body.trim().is_empty() { (plain(p, "overview-no-description", "No description."), None) } else { (description_body::<H>(p, panes, space, body, ""), Some("from the first commit".to_owned())) };
            page = page.child(description::<H>(p, body, note).drawn_rect_into(top(Section::Description)));
            top(Section::Checks).set([0.0; 4]);
            top(Section::Discussion).set([0.0; 4]);
        }
    }
    if let Some(section) = sent::<H>(p, v) {
        page = page.child(section);
    }
    page = page.child(commits::<H>(p, v, space, &seen).drawn_rect_into(top(Section::Commits)));
    if let Some(section) = kinds::<H>(p, v) {
        page = page.child(section);
    }
    let cell = frame.scroll.clone();
    let viewport = col().w_full().grow(1.0).min_h(0.0).fill(p.bg_base).on_scroll_offset(move |pos: ScrollPos| cell.set([pos.offset[1], pos.max[1], pos.viewport[1]])).drawn_rect_into(&frame.view);
    let scroll = rundr_ui::scrolls::area(p, crate::state::SCROLL, rundr_ui::scrolls::Cue::Body, viewport, col().w_full().items_center().child(page));
    col().key("change-body").w_full().grow(1.0).min_h(0.0).child(scroll)
}

/// "Sent to agents": the notes and questions this space sent that are still going, need the person or were answered and not looked at yet, each with what became of it and the same two actions the notes
/// carry (the Review source "Since your note" and the agent's terminal). None while there is nothing to say: the section is not an empty card.
fn sent<H: OverviewHost>(p: &'static Pal, v: &Change<H::Views>) -> Option<El> {
    let k = rundr_ui::theme::kit(p.dark);
    let now = rundr_core::model::now_ms() as i64;
    let ago = |now: i64, then: i64| rundr_change::safe::ago(now.max(0) as u64, then / 1000);
    let open: Vec<&rundr_automations::sendrec::Record> = v.sends.records.iter().rev().filter(|r| r.state.is_open() || r.unseen_answer()).take(5).collect();
    if open.is_empty() {
        return None;
    }
    let rows = open
        .iter()
        .map(|r| {
            let l = v.sends.line(r, now, &ago);
            let what = r.places.first().map_or_else(|| "your message".to_owned(), rundr_automations::sendrec::Place::words);
            let what = if r.places.len() > 1 { format!("{what} and {} more", r.places.len() - 1) } else { what };
            let acts: Vec<El> = l
                .acts
                .iter()
                .map(|a| {
                    let (id, key) = (r.id.clone(), format!("sent-{}-{:?}", r.id, a).to_lowercase());
                    match a {
                        rundr_change::sends::Act::ShowChanges => rundr_ui::send_line::act(k, &key, "Show changes").on_press_tx(move |s: &mut H, tx: &mut Tx| s.run("sends.show_changes", serde_json::json!({ "record": id }), tx)),
                        rundr_change::sends::Act::ShowTerminal => rundr_ui::send_line::act(k, &key, "Show").on_press_tx(move |s: &mut H, tx: &mut Tx| s.run("sends.show_terminal", serde_json::json!({ "record": id }), tx)),
                    }
                })
                .collect();
            let tone = match l.tone {
                rundr_change::sends::Tone::Waiting => rundr_ui::send_line::Tone::Waiting,
                rundr_change::sends::Tone::Busy => rundr_ui::send_line::Tone::Busy,
                rundr_change::sends::Tone::Done => rundr_ui::send_line::Tone::Done,
                rundr_change::sends::Tone::Needs => rundr_ui::send_line::Tone::Needs,
                rundr_change::sends::Tone::Muted => rundr_ui::send_line::Tone::Muted,
            };
            Part::Row(col().key(format!("sent-row-{}", r.id)).w_full().px(16.0).py(8.0).gap(2.0).child(text(what).font(rune::TextStyle::new(12.0, 440.0).mono().lh(16.0)).color(p.muted).truncate_head().w_full().key("sent-place")).child(rundr_ui::send_line::line(k, &format!("sent-line-{}", r.id), tone, &l.text, l.why.as_deref(), acts, false)))
        })
        .collect();
    Some(section::<H>(p, "overview-sent", "overview-sent-head", "Sent to agents", Some((open.len().to_string(), p.muted)), None, rows))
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
