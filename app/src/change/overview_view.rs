//! Drawing the Overview (`overview` is what it does): one scrolling page of the space's request, top to bottom: its head (number, title, Refresh and the
//! "⋯" menu, state, who and when, labels, reviewers), its checks (one summary line while all passed), the discussion, the description, the change's
//! commits and the change by kind. Kit tokens and components only; every row that presses is 28 pt high and does not take the keyboard
//! (`view::leaves_keys`), so the view's keys go on working after any press.

use super::commitpick::Entry;
use super::overview::{self, Item, Section, check_key, commit_key, grouped, took};
use super::layout::{self, space, ty};
use super::{mermaid, mermaid_view};
use super::view::leaves_keys;
use super::{ChangeView, Load};
use crate::requests::Fetch;
use crate::state::Rundr;
use crate::views;
use rune::{Cursor, El, KeyEvent, ScrollPos, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, Markdown, MarkdownStyle, Menu, MenuItem, Placement};
use rune_theme_opencode::icons as ic;
use rundr_explain::forge::{self, Check, CheckStatus, RequestDetails, RequestInfo, RequestState, ReviewState};
use serde_json::json;

/// The page's text column and the row height of what presses.
const COLUMN: f32 = 780.0;
const ROW_H: f32 = layout::row::LIST;
/// The slot a status mark sits in.
const MARK: f32 = layout::control::BOX;

fn dot(k: &Kit) -> El {
    text("\u{b7}").font(k.ty.small).color(k.c.text_faint).single_line().a11y_hidden()
}

fn quiet(k: &Kit, key: &'static str, words: impl Into<String>) -> El {
    text(words.into()).font(k.ty.ui).color(k.c.text_muted).key(key).wrap()
}

/// What a check's status looks like in its 16 pt slot: a check, a cross, the kit's spinner, a ring, a dash. Its word is the mark's label and tooltip.
fn mark(status: CheckStatus, k: &Kit) -> El {
    let c = &k.c;
    let slot = el().key("mark").size(MARK, MARK).center().label(status.word()).help(status.word());
    match status {
        CheckStatus::Passing => slot.child(icon(&ic::CHECK, MARK).color(c.success.icon)),
        CheckStatus::Failing => slot.child(icon(&ic::XMARK_SMALL, MARK).color(c.danger.icon)),
        CheckStatus::Running => slot.child(views::spinner(k, layout::icon::SMALL)),
        CheckStatus::Pending => slot.child(el().size(10.0, 10.0).radius(layout::radius::circle(10.0)).border(1.5, c.icon_muted)),
        CheckStatus::Skipped => slot.child(el().size(8.0, 2.0).radius(layout::radius::MARK).fill(c.icon_muted)),
        CheckStatus::Cancelled => slot.child(el().size(8.0, 8.0).radius(layout::radius::circle(8.0)).fill(c.text_faint)),
        CheckStatus::Unknown => slot.child(text("?").font(k.ty.small_medium).color(c.text_faint).single_line().a11y_hidden()),
    }
}

fn reviewer_mark(state: ReviewState, k: &Kit) -> El {
    let c = &k.c;
    let slot = el().key("mark").size(layout::icon::SMALL, layout::icon::SMALL).center().label(state.word());
    match state {
        ReviewState::Approved => slot.child(icon(&ic::CHECK, layout::icon::SMALL).color(c.success.icon)),
        ReviewState::ChangesRequested => slot.child(icon(&ic::XMARK_SMALL, layout::icon::SMALL).color(c.danger.icon)),
        ReviewState::Commented => slot.child(icon(&ic::COMMENT, layout::icon::SMALL).color(c.icon_muted)),
        ReviewState::Pending => slot.child(el().size(8.0, 8.0).radius(layout::radius::circle(8.0)).border(1.5, c.icon_muted)),
    }
}

/// A label of the request: quiet, on a faint fill.
fn chip(k: &Kit, n: usize, label: &str) -> El {
    let c = &k.c;
    row().key(format!("label-{n}")).h(layout::control::SMALL).px(space::SM).center().radius(k.radius.sm).fill(c.layer_02).child(text(label.to_owned()).font(k.ty.small).color(c.text_muted).single_line())
}

/// A section's heading: its title, what it counts, and after that a caveat mark where what it lists is partial (see [`super::caveat`]).
fn heading(k: &Kit, key: &'static str, title: &str, note: Option<String>, mark: Option<El>) -> El {
    heading_with(k, key, title, note, mark, None)
}

/// [`heading`] with `after` (a chevron, for a heading that opens its section) following the mark.
fn heading_with(k: &Kit, key: &'static str, title: &str, note: Option<String>, mark: Option<El>, after: Option<El>) -> El {
    let c = &k.c;
    let mut r = row().key(key).w_full().h(ROW_H).gap(space::SM).center_y().child(text(title.to_owned()).font(ty::section_heading(k)).color(c.text_base).single_line());
    if let Some(note) = note {
        r = r.child(text(note).font(k.ty.small).color(c.text_muted).single_line().key("note").shrink().min_w(0.0));
    }
    if let Some(mark) = mark {
        r = r.child(mark);
    }
    if let Some(after) = after {
        r = r.child(after);
    }
    r.child(el().key("grow").grow(1.0).min_w(0.0))
}

/// The text of the page's request: where it stands in words the sidebar knows, with the figures of its checks in the tooltip.
pub(super) fn state_word(info: &RequestInfo, details: Option<&RequestDetails>) -> String {
    match details.map(|d| d.state) {
        Some(RequestState::Merged) => "merged".to_owned(),
        Some(RequestState::Closed) => "closed".to_owned(),
        _ => forge::word(info).to_owned(),
    }
}

/// The page's state line as one string, for the Overview's sub-bar: the state word and, when it is not the same words, the latest event with its age
/// (`checks failing · review from alice 2m ago`). `None` for a space with no request.
pub(super) fn state_line(s: &Rundr, space: &str) -> Option<String> {
    let info = s.request_info(space)?;
    let words = state_word(info, s.request_details_of(space));
    match s.request_event(space).filter(|(what, _)| *what != words) {
        Some((what, age)) => {
            let when = if age.as_secs() < 5 { "just now".to_owned() } else { format!("{} ago", crate::agents::duration(age.as_millis() as u64)) };
            Some(format!("{words} \u{b7} {what} {when}"))
        }
        None => Some(words),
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

fn refresh_button(s: &Rundr, k: &Kit, fetching: bool) -> El {
    let b = IconButton::new(&ic::REFRESH)
        .control_size(ControlSize::Regular)
        .variant(IconButtonVariant::GhostMuted)
        .label("Refresh request")
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("requests.refresh", serde_json::Value::Null, tx))
        .build(k)
        .key("overview-refresh");
    let b = views::tip_keys(&s.keymap, leaves_keys(b), "Refresh", Some("requests.refresh"));
    if fetching {
        return row().key("overview-refreshing").gap(space::SM).center_y().child(views::spinner(k, layout::icon::SMALL).key("overview-spinner")).child(b);
    }
    b
}

/// The menu's least width: "Press Enter after it" and its one-line explanation whole.
const MORE_W: f32 = 380.0;
/// The head's "⋯" button, and the kit's menu under it: the keys of its items are `overview-more-menu-item{n}` (what the tests find them by).
pub const MORE: &str = "overview-more";
#[cfg(test)]
pub const MORE_MENU: &str = "overview-more-menu-menu";
/// With a request: the risk (a label, entry 0), "Tell the agent", "Press Enter after it", a separator, "Walkthrough instructions…".
#[cfg(test)]
pub const MORE_TELL: &str = "overview-more-menu-item1";
#[cfg(test)]
pub const MORE_ENTER: &str = "overview-more-menu-item2";
#[cfg(test)]
pub const MORE_INSTRUCTIONS: &str = "overview-more-menu-item4";
/// Without a request the menu is the instructions alone.
#[cfg(test)]
pub const MORE_INSTRUCTIONS_ALONE: &str = "overview-more-menu-item0";

/// The head's "⋯" menu: "Tell the agent" and "Press Enter after it" (the space's choice, `requests::tell`, the same commands as the space's
/// right-click menu; both off until turned on, the second only works with the first on) as checked items with what each does under its words and the
/// risk (text typed into an agent is an instruction to it) said above them, and "Walkthrough instructions…", which opens the dialog. A pick of a
/// switch keeps the menu open; the button does not take the keyboard, and while it is open a key the menu does not use closes it and goes to the
/// view ([`Rundr::change_options_key`], as in the Diff options' menu). None where it would be empty (no request and no repository). `with_tell`: the
/// page has a request.
fn more_menu(s: &Rundr, v: &ChangeView, k: &Kit, space: &str, with_tell: bool, layer: &mut Vec<El>) -> Option<El> {
    let instructions = v.all_ref().change.is_some();
    if !with_tell && !instructions {
        return None;
    }
    let button = IconButton::new(&ic::OUTLINE_DOTS)
        .control_size(ControlSize::Regular)
        .variant(IconButtonVariant::GhostMuted)
        .label("More")
        .expanded(s.change_options_open)
        .on_press_tx(|s: &mut Rundr, _tx: &mut Tx| s.change_options_open = !s.change_options_open)
        .build(k)
        .key(MORE);
    let button = views::tip(leaves_keys(button), "Tell the agent and walkthrough instructions");
    let mut menu = Menu::new("overview-more-menu").trigger(button).open(s.change_options_open).min_width(MORE_W).placement(Placement::BottomEnd).gutter(space::XS).on_close(|s: &mut Rundr| s.change_options_open = false);
    if with_tell {
        let setting = s.tell_setting(space);
        let toggle = |command: &'static str, on: bool| {
            let target = space.to_owned();
            move |s: &mut Rundr, tx: &mut Tx| s.run(command, json!({ "space": target, "value": if on { "off" } else { "on" } }), tx)
        };
        menu = menu
            .group_label(crate::requests::tell::RISK)
            .item(MenuItem::new("Tell the agent").description(crate::requests::tell::DETAIL).checked(setting.on).on_select_tx(toggle("request.tell", setting.on)))
            .item(MenuItem::new("Press Enter after it").description(crate::requests::tell::ENTER_DETAIL).checked(setting.enter).disabled(!setting.on).on_select_tx(toggle("request.tell_enter", setting.enter)));
        if instructions {
            menu = menu.separator();
        }
    }
    if instructions {
        let target = space.to_owned();
        menu = menu.item(MenuItem::new(super::instructions::BUTTON_LABEL).on_select_tx(move |s: &mut Rundr, tx: &mut Tx| {
            s.change_options_open = false;
            s.run("change.instructions", json!({ "space": target }), tx);
        }));
    }
    let trigger = menu.build(k, layer);
    // The open menu's surface is the last thing the kit put in the layer (after its scrim; this menu has no submenu): its keys are offered here
    // before the kit's items and focus navigation see them.
    if s.change_options_open
        && let Some(surface) = layer.pop()
    {
        layer.push(surface.on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.change_options_key(ev, tx)));
    }
    Some(trigger)
}

/// The head's tools, at the right of the title: Refresh (with the kit's spinner while the request is read) and the "⋯" menu.
fn head_tools(s: &Rundr, v: &ChangeView, k: &Kit, space: &str, with_tell: bool, fetching: bool, layer: &mut Vec<El>) -> El {
    row().key("overview-tools").gap(space::XS).center_y().child(refresh_button(s, k, fetching)).children(more_menu(s, v, k, space, with_tell, layer))
}

/// What the watcher's last failure says, and, once the request was given up on after 8 failed reads in a row, what to do.
pub(super) fn problem_words(s: &Rundr, space: &str, error: &rundr_explain::forge::ForgeError) -> String {
    if s.requests.is_given_up(space) {
        format!("{error}. The request was not read 8 times in a row, so it is not watched until Refresh asks again.")
    } else {
        error.to_string()
    }
}

/// The request's own words at the top of the page, for a space that has one.
#[allow(clippy::too_many_arguments)]
fn request_head(s: &Rundr, v: &ChangeView, k: &Kit, space: &str, info: &RequestInfo, details: Option<&RequestDetails>, fetching: bool, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let now_ms = rundr_core::model::now_ms();
    let against = v.all_ref().change.as_ref().and_then(|ch| ch.against.as_deref());
    let reference = forge::reference(info);
    let title = details.map_or(info.title.as_str(), |d| d.title.as_str());
    // The state word always stays (`checks failing`); the latest event follows it, muted, for ten minutes (`review from alice 2m ago`). Red is for
    // failing and conflicts only: an event never colours the state.
    let event = s.request_event(space);
    let words = state_word(info, details);
    let tone = match (details.map(|d| d.state), forge::status(info)) {
        (Some(RequestState::Merged), _) => c.text_muted,
        (_, "blocked") => c.danger.fg,
        (_, "done") => c.success.fg,
        _ => c.text_muted,
    };
    // The request's number: a link that opens it, where the address may be opened.
    let mut name = row().key("overview-title").w_full().gap(space::SM).items_start();
    let number = text(reference.clone()).font(k.ty.small_medium).color(c.text_muted).single_line();
    let number = if info.openable_url().is_some() || details.is_some_and(|d| d.openable_url().is_some()) {
        let space = space.to_owned();
        let link = row()
            .key("overview-open")
            .h(layout::control::SMALL)
            .px(space::XS)
            .ml(-space::XS)
            .center()
            .radius(k.radius.sm)
            .hover(c.hover)
            .cursor(Cursor::Pointer)
            .role("link")
            .label(format!("Open {reference} in the browser"))
            .child(number.a11y_hidden())
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("request.open", json!({ "space": space }), tx));
        views::tip_keys(&s.keymap, leaves_keys(link), "Open request in browser", Some("change.walk:open"))
    } else {
        row().key("overview-open").h(layout::control::SMALL).px(space::XS).ml(-space::XS).center().child(number)
    };
    name = name.child(number).child(text(title.to_owned()).font(ty::page_title(k)).color(c.text_base).key("title").wrap().grow(1.0).min_w(0.0)).child(head_tools(s, v, k, space, true, fetching, layer));
    let mut state = row().key("overview-state").w_full().gap(space::SM).center_y().flex_wrap().gaps(space::XS, space::SM);
    let mut word = text(words.clone()).font(k.ty.small_medium).color(tone).single_line().key("state");
    if let Some(tip) = checks_tip(Some(info), details) {
        word = word.help(tip);
    }
    state = state.child(word);
    // An event that is the state word itself (`checks failing` after `checks failing`) says nothing twice.
    if let Some((what, age)) = event.filter(|(what, _)| *what != words) {
        let when = if age.as_secs() < 5 { "just now".to_owned() } else { format!("{} ago", crate::agents::duration(age.as_millis() as u64)) };
        state = state.child(dot(k)).child(text(format!("{what} {when}")).font(k.ty.small).color(c.text_muted).single_line().key("event"));
    }
    let target = details.map_or(info.target_branch.as_str(), |d| d.target_branch.as_str());
    if !target.is_empty() {
        state = state.child(dot(k)).child(text(format!("merges into {target}")).font(k.ty.small).color(c.text_muted).single_line().key("target"));
        if crate::requests::targets_elsewhere(against, target) {
            state = state.child(dot(k)).child(text(format!("this view compares with {}", against.unwrap_or_default())).font(k.ty.small).color(c.text_faint).single_line().key("target-differs"));
        }
    }
    if let Some(d) = details {
        if d.conflicts {
            state = state.child(dot(k)).child(text("conflicts").font(k.ty.small_medium).color(c.danger.fg).single_line().key("conflicts"));
        }
        let mut who = String::new();
        if !d.author.is_empty() {
            who.push_str(&d.author);
        }
        if let Some(t) = d.created_at {
            who.push_str(&format!("{}opened {}", if who.is_empty() { "" } else { " " }, overview::ago(now_ms, t)));
        }
        if let Some(t) = d.updated_at.filter(|t| Some(*t) != d.created_at) {
            who.push_str(&format!("{}updated {}", if who.is_empty() { "" } else { " \u{b7} " }, overview::ago(now_ms, t)));
        }
        if !who.is_empty() {
            state = state.child(dot(k)).child(text(who).font(k.ty.small).color(c.text_muted).single_line().key("who"));
        }
    }
    let mut head = col().key("overview-head").w_full().gap(space::SM).child(name).child(state);
    // The watcher's own trouble (a rate limit, a login, 8 failed reads in a row) is said quietly under the state: what is shown may be old.
    if let Some(error) = s.requests.problem(space) {
        head = head.child(text(problem_words(s, space, error)).font(k.ty.small).color(c.text_muted).key("overview-problem").wrap());
    }
    if let Some(d) = details {
        if !d.labels.is_empty() {
            let mut labels = row().key("overview-labels").w_full().flex_wrap().gaps(space::SM, space::SM);
            for (n, label) in d.labels.iter().enumerate() {
                labels = labels.child(chip(k, n, label));
            }
            head = head.child(labels);
        }
        if !d.reviewers.is_empty() {
            let mut people = row().key("overview-reviewers").w_full().flex_wrap().gaps(space::XS, space::MD).center_y();
            for (n, r) in d.reviewers.iter().enumerate() {
                let who = row()
                    .key(format!("reviewer-{n}"))
                    .gap(space::XS)
                    .center_y()
                    .label(format!("{}, {}", r.login, r.state.word()))
                    .help(format!("{}: {}", r.login, r.state.word()))
                    .child(reviewer_mark(r.state, k))
                    .child(text(r.login.clone()).font(k.ty.small).color(c.text_muted).single_line().key("login"));
                people = people.child(who);
            }
            head = head.child(people);
        }
    }
    head
}

/// The words of a request that is not read yet, failed, or is not there.
fn unread(k: &Kit, fetch: Option<&Fetch>) -> El {
    let c = &k.c;
    match fetch {
        Some(Fetch::Failed(error)) => col().key("overview-error").gap(space::XS).child(text("Could not read the request").font(k.ty.ui_medium).color(c.text_base)).child(text(error.to_string()).font(k.ty.ui).color(c.text_muted).key("detail").wrap()),
        _ => row().key("overview-reading").gap(space::SM).center_y().child(views::spinner(k, layout::icon::SMALL)).child(text("Reading the request\u{2026}").font(k.ty.ui).color(c.text_muted)),
    }
}

/// The description as the kit draws Markdown: headings, lists, code, tables, task lists (read-only) and links that may be pressed (see `overview`).
/// Its headings are one step down from the kit's (the first level is `ui_medium`, under the page's own section headings in `body_medium`), so the
/// page's headings are the largest type on it, in order. A fenced ```` ```mermaid ```` block is a diagram (see `mermaid_view`): the text is cut at each
/// one and the Markdown draws what is between; a description with none is one Markdown as it always was.
fn description_body(v: &ChangeView, k: &Kit, space: &str, source: &str, host: &str) -> El {
    let style = MarkdownStyle::from_kit(k).heading_font(1, k.ty.ui_medium).heading_font(2, k.ty.ui_medium).heading_font(3, k.ty.ui_medium);
    let safe = overview::sanitize(source, host);
    let safe = mermaid::guard(&safe).unwrap_or(safe);
    let draw = |markdown: String, key: String| {
        let host_for_open = host.to_owned();
        Markdown::new(markdown)
            .style(style.clone())
            .autolink(false)
            .tasks_read_only()
            .selectable(true)
            .scroll_wide(true)
            .on_link_tx(move |s: &mut Rundr, url: &str, tx: &mut Tx| {
                s.change_open_link(url, &host_for_open);
                tx.blur();
            })
            .link_help(|url| Some(url.to_owned()))
            .build(k)
            .key(key)
    };
    let site = mermaid_view::Site { panes: &v.mermaid, home: mermaid_view::Home::Change, k, style: style.clone(), space, scope: "overview".to_owned(), width: layout::PROSE_MEASURE };
    match site.flow(&safe, |range, i| draw(safe[range].to_owned(), format!("overview-markdown-{i}"))) {
        Some(runs) => col().key("overview-markdown").w_full().max_w(layout::PROSE_MEASURE).gap(space::MD).children(runs),
        None => draw(safe.clone(), "overview-markdown".to_owned()).max_w(layout::PROSE_MEASURE),
    }
}

fn check_row(k: &Kit, space: &str, i: usize, check: &Check, cursor: bool) -> El {
    let c = &k.c;
    let mut r = row().key(check_key(i)).w_full().h(ROW_H).px(space::SM).gap(space::SM).center_y().radius(k.radius.md).label(format!("{}, {}", check.name, check.status.word()));
    r = r.child(mark(check.status, k)).child(text(check.name.clone()).font(k.ty.ui).color(c.text_base).truncate().key("name").grow(1.0).min_w(0.0));
    if let Some(d) = check.duration {
        r = r.child(text(took(d)).font(k.ty.small).color(c.text_faint).single_line().key("took"));
    }
    if let Some(url) = check.link() {
        r = r.child(icon(&ic::OUTLINE_ARROW_UP_RIGHT, layout::icon::SMALL).color(c.icon_muted).key("open-icon").a11y_hidden());
        let space = space.to_owned();
        r = leaves_keys(r.role("button").cursor(Cursor::Pointer).hover(c.hover).help(url.to_owned()).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.overview_press(&space, Item::Check(i), tx)));
    }
    if cursor {
        r = r.fill(c.pressed).child(el().key("cursor").pin(Some(0.0), Some(space::XS), None, Some(space::XS)).w(layout::BAR).radius(layout::radius::MARK).fill(c.border_focus).inert());
    }
    r
}

/// The checks. While every one passed the section is its heading and one summary line ("5 passing"), a press on the heading opens the list (and
/// closes it again); a check that failed, runs or waits keeps the list open, and the heading is then no button.
fn checks_section(k: &Kit, v: &ChangeView, space: &str, details: Option<&RequestDetails>, fetch: Option<&Fetch>) -> El {
    let c = &k.c;
    let cursor = v.overview.cursor;
    let note = details.map(|d| d.counts().line());
    // A list the forge cut at what was asked for: the heading says so, by a mark, besides the line under the last check.
    let more = details.filter(|d| d.checks_more).map(|d| super::caveat::mark(k, super::caveat::KEY_CHECKS, super::caveat::checks(d.checks.len())));
    let opened = v.overview.checks_open;
    let head = if details.is_some_and(overview::checks_passed) {
        let (glyph, words) = if opened { (&ic::CHEVRON_DOWN, "Hide the checks") } else { (&ic::CHEVRON_RIGHT, "Show the checks") };
        let lead = icon(glyph, layout::icon::SMALL).color(c.icon_muted).key("overview-checks-chevron").a11y_hidden();
        let target = space.to_owned();
        let head = heading_with(k, "overview-checks-head", "Checks", note, more, Some(lead));
        leaves_keys(head.role("button").label(format!("Checks: {words}")).expanded(opened).cursor(Cursor::Pointer).hover(c.hover).radius(k.radius.md).help(words).on_press_tx(move |s: &mut Rundr, _tx: &mut Tx| s.overview_toggle_checks(&target)))
    } else {
        heading(k, "overview-checks-head", "Checks", note, more).help("The checks of the request's latest commit")
    };
    let mut section = col().key("overview-checks").w_full().child(head);
    let Some(d) = details else { return section.child(unread(k, fetch)) };
    if d.checks.is_empty() {
        return section.child(quiet(k, "overview-no-checks", "This request has no checks."));
    }
    if overview::checks_collapsed(d, opened) {
        return section;
    }
    let mut index = 0;
    let groups = grouped(d);
    let named = groups.iter().any(|g| g.name.is_some());
    for (g, group) in groups.iter().enumerate() {
        if let Some(name) = group.name.as_ref().filter(|_| named) {
            section = section.child(row().key(format!("overview-group-{g}")).w_full().h(ROW_H).px(space::SM).center_y().child(text(name.clone()).font(ty::group_label(k)).color(c.text_faint).truncate().key("name")));
        }
        for check in &group.checks {
            section = section.child(check_row(k, space, index, check, cursor == Some(Item::Check(index))));
            index += 1;
        }
    }
    if d.checks_more {
        section = section.child(quiet(k, "overview-checks-more", "There are more checks than are listed here."));
    }
    section
}

fn commit_row(k: &Kit, space: &str, i: usize, e: &Entry, cursor: bool) -> El {
    let c = &k.c;
    let mono = ty::list_code(k);
    let mut r = row().key(commit_key(&e.short)).w_full().h(ROW_H).px(space::SM).gap(space::SM).center_y().radius(k.radius.md).label(format!("{} {}", e.short, e.subject));
    r = r.child(text(e.short.clone()).font(mono).color(c.text_faint).single_line().key("sha"));
    if e.merge {
        r = r.child(text("merge").font(k.ty.text_xsmall).color(c.text_muted).single_line().key("merge"));
    }
    r = r.child(text(e.subject.clone()).font(if e.current { k.ty.ui_medium } else { k.ty.ui }).color(c.text_base).truncate().key("subject").grow(1.0).min_w(0.0));
    if e.done {
        r = r.child(icon(&ic::CHECK, MARK).color(c.success.icon).key("tick").help("Every line of this commit that counts is seen"));
    } else if e.half {
        r = r.child(icon(&ic::MINUS, MARK).color(c.success.icon).key("tick-half").help(super::commitpick::FOOTER));
    }
    r = r.child(text(e.age.clone()).font(k.ty.small).color(c.text_faint).single_line().key("age"));
    if e.adds > 0 || e.dels > 0 {
        r = r.child(text(format!("+{}", e.adds)).font(ty::list_code(k)).color(c.success.fg).single_line().key("adds")).child(text(format!("\u{2212}{}", e.dels)).font(ty::list_code(k)).color(c.danger.fg).single_line().key("dels"));
    }
    let space = space.to_owned();
    r = leaves_keys(r.role("button").cursor(Cursor::Pointer).hover(c.hover).help(if e.current { "Shown in Review now" } else { "Show this commit in Review" }).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.overview_press(&space, Item::Commit(i), tx)));
    if cursor {
        r = r.fill(c.pressed).child(el().key("cursor").pin(Some(0.0), Some(space::XS), None, Some(space::XS)).w(layout::BAR).radius(layout::radius::MARK).fill(c.border_focus).inert());
    }
    r
}

/// "N uncommitted files": the quiet line above the commits while the working tree is dirty, a press on it shows them in Review (see `uncommitted`).
fn uncommitted_line(v: &ChangeView, k: &Kit, space: &str) -> Option<El> {
    let c = &k.c;
    let dirty = v.all_ref().worktree.dirty()?;
    let words = super::uncommitted::files_text(dirty.files);
    let space = space.to_owned();
    let mut r = row().key("overview-uncommitted").w_full().h(ROW_H).px(space::SM).gap(space::SM).center_y().radius(k.radius.md).label(words.clone());
    r = r.child(text(words).font(if v.is_worktree() { k.ty.ui_medium } else { k.ty.ui }).color(c.text_base).truncate().key("words").grow(1.0).min_w(0.0));
    r = r.child(text(format!("+{}", dirty.additions)).font(ty::list_code(k)).color(c.success.fg).single_line().key("adds")).child(text(format!("\u{2212}{}", dirty.deletions)).font(ty::list_code(k)).color(c.danger.fg).single_line().key("dels"));
    let help = if v.is_worktree() { "Shown in Review now" } else { "Show what is on disk and not committed yet in Review" };
    Some(leaves_keys(r.role("button").cursor(Cursor::Pointer).hover(c.hover).help(help).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.overview_open_worktree(&space, tx))))
}

/// The change by kind, as a grid (see `kinds::grid`): the files, lines and lines seen of each kind and the total. None while there is no file.
fn kinds_section(v: &ChangeView, k: &Kit) -> Option<El> {
    let b = v.all_ref().breakdown();
    if b.rows.is_empty() {
        return None;
    }
    let note = if b.total.files == 1 { "1 file".to_owned() } else { format!("{} files", b.total.files) };
    Some(col().key("overview-kinds").w_full().gap(space::SM).child(heading(k, "overview-kinds-head", "By kind", Some(note), None)).child(super::kinds::grid(&b, k, "overview-kinds-grid")))
}

fn commits_section(v: &ChangeView, k: &Kit, space: &str) -> El {
    use super::commits::Listing;
    let all = v.all_ref();
    let total = all.commits.total.max(all.change.as_ref().map_or(0, |ch| ch.commits.len()));
    let note = (total > 0).then(|| if total == 1 { "1 commit".to_owned() } else { format!("{total} commits") });
    let note = match (note, all.change.as_ref().and_then(|ch| ch.against.as_deref())) {
        (Some(n), Some(against)) => Some(format!("{n} \u{b7} vs {against}")),
        (n, _) => n,
    };
    let mut section = col().key("overview-commits").w_full().child(heading(k, "overview-commits-head", "Commits", note, None));
    // What is on disk and not committed yet, while the tree is dirty: a line before the commits, and a way to it.
    if let Some(line) = uncommitted_line(v, k, space) {
        section = section.child(line);
    }
    match (&all.load, &all.commits.state) {
        (Load::Loading, _) => return section.child(quiet(k, "overview-commits-state", "Loading the change\u{2026}")),
        (Load::Failed(message), _) => return section.child(quiet(k, "overview-commits-state", message.clone())),
        (Load::Empty, _) => {
            let (title, detail) = super::view::empty_copy(all.change.as_ref().and_then(|ch| ch.against.as_deref()));
            return section.child(quiet(k, "overview-commits-state", format!("{title}. {detail}")));
        }
        (Load::Ready, Listing::Failed(message)) => return section.child(quiet(k, "overview-commits-state", message.clone())),
        (Load::Ready, Listing::NotAsked | Listing::Loading) => return section.child(quiet(k, "overview-commits-state", "Reading the commits\u{2026}")),
        (Load::Ready, Listing::Ready) => {}
    }
    let rows = v.overview_commits(rundr_core::model::now_ms());
    if rows.is_empty() {
        return section.child(quiet(k, "overview-commits-state", "No commits."));
    }
    for (i, e) in rows.iter().enumerate() {
        section = section.child(commit_row(k, space, i, e, v.overview.cursor == Some(Item::Commit(i))));
    }
    if total > rows.len() {
        section = section.child(quiet(k, "overview-commits-more", format!("The newest {} of {total} commits are listed.", rows.len())));
    }
    section
}

/// The page, as the body of the Change card in Overview mode: the request's head, its checks (one line while they all passed), the discussion, the
/// description, the commits and the change by kind. `layer` takes the head's "⋯" menu.
pub fn build(s: &Rundr, v: &ChangeView, k: &Kit, space: &str, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let frame = v.overview.frame.clone();
    let top = |section: Section| &frame.tops[section.index()];
    let detail = s.request_detail(space);
    let details = detail.and_then(|d| d.details.as_ref());
    let fetch = detail.map(|d| &d.fetch);
    let fetching = detail.is_some_and(|d| d.fetch == Fetch::Loading);
    let found = s.request_info(space).cloned().or_else(|| details.map(RequestDetails::info));
    let host = details.map(|d| d.host.as_str()).or(found.as_ref().map(|i| i.host.as_str())).unwrap_or("");
    let mut page = col().key("overview").w_full().max_w(COLUMN).px(space::XL).py(space::XL).gap(space::XXL);
    match &found {
        Some(info) => {
            page = page.child(request_head(s, v, k, space, info, details, fetching, layer));
            page = page.child(checks_section(k, v, space, details, fetch).drawn_rect_into(top(Section::Checks)));
            // The request's existing review threads, after its checks (none: no section, and `]c` skips it).
            match super::discussview::overview_section(v, k, space, v.overview.cursor) {
                Some(section) => page = page.child(section.drawn_rect_into(top(Section::Discussion))),
                None => {
                    top(Section::Discussion).set([0.0; 4]);
                }
            }
            let description = match details {
                Some(d) if d.description.trim().is_empty() => quiet(k, "overview-no-description", "No description."),
                Some(d) => description_body(v, k, space, &d.description, host),
                None => unread(k, fetch),
            };
            let cut = details.filter(|d| d.description_cut).map(|_| "cut at 200 KB".to_owned());
            page = page.child(col().key("overview-description").w_full().gap(space::SM).drawn_rect_into(top(Section::Description)).child(heading(k, "overview-description-head", "Description", cut, None)).child(description));
        }
        None => {
            // No request: the change is named by its first commit, and the page says so quietly.
            let (subject, body) = v.first_commit().map_or_else(|| (v.all_ref().change.as_ref().map_or("", |ch| ch.title.as_str()), ""), |(s, b)| (s, b));
            let none = match (s.requests.problem(space), detail.map(|d| &d.fetch)) {
                (Some(error), _) => problem_words(s, space, error),
                (None, Some(Fetch::Failed(error))) => error.to_string(),
                (None, _) if !s.settings.watch_requests => "Watching requests is off, so this branch's request is not looked for. Refresh looks once.".to_owned(),
                (None, _) => "No open request for this branch".to_owned(),
            };
            let mut head = col().key("overview-head").w_full().gap(space::SM);
            head = head.child(row().key("overview-title").w_full().gap(space::SM).items_start().child(text(subject.to_owned()).font(ty::page_title(k)).color(c.text_base).key("title").wrap().grow(1.0).min_w(0.0)).child(head_tools(s, v, k, space, false, fetching, layer)));
            head = head.child(text(none).font(k.ty.small).color(c.text_muted).key("overview-none").wrap());
            page = page.child(head);
            let description = if body.trim().is_empty() { quiet(k, "overview-no-description", "No description.") } else { description_body(v, k, space, body, "") };
            page = page.child(col().key("overview-description").w_full().gap(space::SM).drawn_rect_into(top(Section::Description)).child(heading(k, "overview-description-head", "Description", Some("from the first commit".to_owned()), None)).child(description));
            top(Section::Checks).set([0.0; 4]);
            top(Section::Discussion).set([0.0; 4]);
        }
    }
    page = page.child(commits_section(v, k, space).drawn_rect_into(top(Section::Commits)));
    // The change by kind, under the commits (see `kinds`).
    if let Some(section) = kinds_section(v, k) {
        page = page.child(section);
    }
    let cell = frame.scroll.clone();
    let scroll = col()
        .key(overview::SCROLL)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .fill(c.bg_base)
        .scroll(ScrollSpec { stick_bottom: false })
        .on_scroll_offset(move |p: ScrollPos| cell.set([p.offset[1], p.max[1], p.viewport[1]]))
        .drawn_rect_into(&frame.view)
        .child(page);
    col().key("change-body").w_full().grow(1.0).min_h(0.0).child(scroll)
}

