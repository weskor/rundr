//! The page: a header, "Needs you" over every repository, then a card for each repository and one line for those with nothing to list; and the count the sidebar shows.

use crate::model::{Item, Page, Problem, Quiet, Section, Standing, page, quiet, standing};
use crate::{RepositoriesHost, browse, close, making, refresh, review, summary, summing};
use opencode_ui::focus::FocusExt;
use rune::{Cx, El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};
use rune_theme_opencode::icons as ic;
use rundr_forge::open_requests::LIMIT;
use rundr_forge::reference;
use rundr_forge::merged_requests::MergedRequest;
use rundr_git::model::Forge;
use rundr_settings::rows::card;
use rundr_ui::agent_mark::{AgentState, MarkSize, agent_mark};
use rundr_ui::page::{Header, Search, Status, StatusKind, back};
use rundr_ui::tokens::{self, On, radius, space, ty};
use rundr_ui::tokens::border::Borders as _;
use rundr_ui::{card as frame, scrolls, when};

/// The widest a card is: a request's row still reads as one line.
const CARD_MAX: f32 = 1120.0;
/// Where the cards start: a section's name stands under the page's title, after the header's padding, its back button and the gap between them.
const LEAD: f32 = space::S5 + space::H_CONTROL + space::S4 - space::S1;
/// A request's row: its title over what it is.
const ROW_H: f32 = 52.0;
/// "Review", "Open" and "Opening\u{2026}" are one width, so the buttons are one column.
const BUTTON_W: f32 = 80.0;
/// The words of how a request stands, one column too.
const STANDING_W: f32 = 124.0;
/// Under this width of the page a row gives up its size, and under the next one the words too (the mark and the row's name still say how it stands).
const NO_SIZE: f32 = 700.0;
const NO_WORDS: f32 = 480.0;

fn words(standing: Standing) -> (AgentState, &'static str) {
    match standing {
        Standing::ReviewAsked => (AgentState::NeedsYou, "Your review"),
        Standing::Draft => (AgentState::Idle, "Draft"),
        Standing::ChecksFailing => (AgentState::Failed, "Checks failing"),
        Standing::Conflicts => (AgentState::Failed, "Has conflicts"),
        Standing::ChangesRequested => (AgentState::Failed, "Changes requested"),
        Standing::Approved => (AgentState::Done, "Approved"),
        Standing::InReview => (AgentState::Idle, "In review"),
    }
}

/// What every row needs of the page.
struct Look<'a> {
    k: &'a Kit,
    now: i64,
    making: &'a making::State,
    page: &'a crate::Repositories,
    searched: bool,
    width: f32,
    reading: bool,
}

/// The page.
pub fn build<H: RepositoriesHost>(s: &H, cx: &Cx<H>, k: &Kit) -> El {
    let p = rundr_ui::theme::pal(k.dark);
    let width = cx.layout_size("repositories-page").map_or(CARD_MAX, |[w, _]| w);
    let state = s.repositories();
    let places = s.repository_places();
    let query = state.query.text.trim();
    let listed = page(&places, |repo| state.read.get(repo), query);
    let mut header = Header::<H>::new("repositories", "Repositories")
        .back(back(k, "repositories-back").on_press(|s: &mut H, _: &mut Tx| close(s)))
        .count(listed.count, "open request", "open requests")
        .search(Search::new("repositories-search", "Search requests", &state.query, |s: &mut H| &mut s.repositories_mut().query));
    if state.summing != summing::State::Idle {
        header = header.status(Status::new(StatusKind::Working, "Summarising"));
    } else if state.poll.reading() {
        header = header.status(Status::new(StatusKind::Working, "Reading"));
    }
    if let Some(button) = summarise::<H>(k, state) {
        header = header.primary(button);
    }
    let look = Look { k, now: s.repositories_facts().now, making: &state.making, page: state, searched: !query.is_empty(), width, reading: state.poll.reading() };
    let body = if places.is_empty() {
        rundr_ui::empty::state(p, "repositories-empty", "No repositories", "Open a space in a git repository, and its open requests are listed here.", false, None)
    } else if !query.is_empty() && listed.count == 0 {
        rundr_ui::empty::state(p, "repositories-empty", "No request matches", "Search looks at titles, authors, repositories, branches and numbers.", false, None)
    } else {
        let lead = if width < NO_SIZE { space::S7 } else { LEAD };
        let column = col().key("repositories-column").w_full().max_w(lead + CARD_MAX + space::S7).pl(lead).pr(space::S7).pt(space::S7).pb(space::S8).gap(space::S7).children(cards::<H>(&look, &listed, state, !query.is_empty()));
        let column = rundr_ui::roving::list(column, "Requests");
        scrolls::area(p, "repositories-scroll", scrolls::Cue::Body, col().w_full().grow(1.0).shrink().min_h(0.0), row().w_full().child(column))
    };
    let page = frame::clipped(col().key("repositories-page").fill(p.bg_base)).child(header.build(k)).child(body);
    frame::area("main", p).child(frame::raised(p).w_full().grow(1.0).min_h(0.0).child(page))
}

/// The header's button: there while a repository has something merged that no summary knows of, and while the model is asked.
fn summarise<H: RepositoriesHost>(k: &Kit, state: &crate::Repositories) -> Option<El> {
    let due = state.read.iter().filter(|(repo, read)| summary::due(read, state.summaries.get(*repo))).count();
    let (label, help) = match state.summing {
        summing::State::Idle if due == 0 => return None,
        summing::State::Idle => ("Summarise merged", format!("Ask a small model what was merged in {due} {}. It gets the names, titles and authors only", if due == 1 { "repository" } else { "repositories" })),
        summing::State::Asking => ("Stop", "Stop summarising".to_owned()),
        summing::State::Stopping => ("Stopping\u{2026}", "The model is being stopped".to_owned()),
    };
    let b = Button::new(label).variant(ButtonVariant::Neutral).control_size(ControlSize::Large).disabled(state.summing == summing::State::Stopping).build(k);
    Some(b.key("repositories-summarise").help(help).on_press(|s: &mut H, _: &mut Tx| summary::pressed(s)))
}

fn cards<H: RepositoriesHost>(look: &Look, listed: &Page, state: &crate::Repositories, searched: bool) -> Vec<El> {
    let mut out = Vec::new();
    if !listed.needs.is_empty() {
        let rows = listed.needs.iter().map(|item| request::<H>(look, item, true)).collect();
        out.push(section(look.k, "needs", "Needs you", Some(listed.needs.len()), card(look.k, "repositories-needs", rows)));
    }
    // A search shows what it found, folded or not, and no repository it found nothing in.
    let carded = |s: &&Section| if searched { !s.open.is_empty() || !s.minor.is_empty() } else { quiet(s).is_none() };
    out.extend(listed.repos.iter().filter(carded).map(|s| repository::<H>(look, s, searched || state.unfolded.contains(&s.repo.repo))));
    out.extend((!searched).then(|| rest(look.k, listed)).flatten());
    out
}

/// The repositories that have no card, by name: one line for each reason, under the cards.
fn rest(k: &Kit, listed: &Page) -> Option<El> {
    let c = tokens::colors(k.dark);
    let of = |why: Quiet, said: &str| {
        let names: Vec<&str> = listed.repos.iter().filter(|s| quiet(s) == Some(why)).map(|s| s.repo.name.as_str()).collect();
        (!names.is_empty()).then(|| text(format!("{said} {}", names.join(", "))).font(ty::UI).color(c.dim(On::Card)).wrap())
    };
    let lines: Vec<El> = [of(Quiet::NothingOpen, "Nothing open in"), of(Quiet::NoForge, "Not on GitHub or GitLab:")].into_iter().flatten().collect();
    (!lines.is_empty()).then(|| col().key("repositories-rest").w_full().px(space::S1).gap(space::S2).children(lines))
}

fn section(k: &Kit, key: &str, title: &str, count: Option<usize>, card: El) -> El {
    let c = tokens::colors(k.dark);
    let head = row()
        .key(format!("repositories-head-{key}"))
        .gap(space::S3)
        .px(space::S1)
        .center_y()
        .role("heading")
        .label(title.to_owned())
        .child(text(title.to_owned()).font(ty::BODY_MED).color(c.text).single_line())
        .children(count.map(|n| text(n.to_string()).font(ty::UI_SMALL_TNUM).color(c.dim(On::Card))));
    col().key(format!("repositories-section-{key}")).w_full().gap(space::S4).child(head).child(card)
}

fn repository<H: RepositoriesHost>(look: &Look, s: &Section, unfolded: bool) -> El {
    let (k, repo) = (look.k, &key_of(&s.repo.repo));
    let mut rows: Vec<El> = Vec::new();
    match s.read.and_then(|r| r.problem.as_ref()) {
        Some(Problem::Failed(why)) => {
            let again = button(k, format!("repositories-retry-{repo}"), "Try again", false).on_press(|s: &mut H, _: &mut Tx| refresh(s));
            rows.push(line(k, agent_mark(k, &format!("repositories-problem-{repo}"), AgentState::Failed, MarkSize::Glyph), &format!("Its requests could not be read: {why}")).child(again));
        }
        // One on no forge has no card (`quiet`).
        Some(Problem::NoForge) | None => {}
    }
    rows.extend(s.open.iter().map(|item| request::<H>(look, item, false)));
    if s.read.is_none() {
        rows.push(line(k, slot(), if look.reading { "Reading its requests\u{2026}" } else { "Not read yet" }));
    } else if let Some(listed) = s.read.and_then(|r| r.listed.as_ref()) {
        if s.open.is_empty() && s.minor.is_empty() {
            rows.push(line(k, slot(), if listed.requests.is_empty() { "Nothing is open" } else { "Nothing else is open" }));
        }
        if !s.minor.is_empty() {
            let key = s.repo.repo.clone();
            let head = fold(k, format!("repositories-minor-{repo}"), &minor_words(s), unfolded).on_press(move |s: &mut H, _: &mut Tx| {
                let unfolded = &mut s.repositories_mut().unfolded;
                if !unfolded.remove(&key) {
                    unfolded.insert(key.clone());
                }
            });
            rows.push(head);
            if unfolded {
                rows.extend(s.minor.iter().map(|item| request::<H>(look, item, false)));
            }
        }
        if listed.more {
            rows.push(line(k, slot(), &format!("Only the {LIMIT} that changed last are listed")));
        }
    }
    rows.extend(s.read.and_then(|r| merged::<H>(look, repo, &s.repo.repo, r)));
    section(k, repo, &s.repo.name, None, card(k, format!("repositories-card-{repo}"), rows))
}

/// What was merged in the last three days: one row that unfolds, with how much of it is new since the last visit. A search is of the open requests only.
fn merged<H: RepositoriesHost>(look: &Look, key: &str, repo: &str, read: &crate::model::Read) -> Option<El> {
    let k = look.k;
    if look.searched {
        return None;
    }
    let Some(merged) = read.merged.as_ref() else {
        return read.merged_problem.as_ref().map(|why| line(k, slot(), &format!("What was merged could not be read: {why}")));
    };
    let (updates, people): (Vec<_>, Vec<_>) = merged.requests.iter().partition(|m| m.bot);
    if merged.requests.is_empty() {
        return None;
    }
    let new = people.iter().filter(|m| look.page.is_new(m.at)).count();
    let count = format!("{}{}", merged.requests.len(), if merged.more { "+" } else { "" });
    let said = format!("{count} merged in the last 3 days{}", if new > 0 { format!(" \u{b7} {new} new") } else { String::new() });
    let (open, id) = (look.page.merged_open.contains(repo), repo.to_owned());
    let head = fold(k, format!("repositories-merged-{key}"), &said, open).on_press(move |s: &mut H, _: &mut Tx| {
        let open = &mut s.repositories_mut().merged_open;
        if !open.remove(&id) {
            open.insert(id.clone());
        }
    });
    let mut all = col().key(format!("repositories-merged-all-{key}")).w_full().children(said_of(look, key, repo, read)).child(head);
    if open {
        let mut list = col().w_full().pb(space::S4).children(people.iter().map(|m| merged_row::<H>(look, key, merged.forge, m)));
        if !updates.is_empty() {
            let words = format!("{} automatic update{}", updates.len(), if updates.len() == 1 { "" } else { "s" });
            list = list.child(row().w_full().h(space::H_CONTROL).px(space::S6).gap(space::S5).center_y().child(slot()).child(text(words).font(ty::UI_SMALL_TNUM).color(tokens::colors(k.dark).dim(On::LAYER1)).single_line()));
        }
        all = all.child(list);
    }
    Some(all)
}

/// The repository's summary, over the row it is of; what was merged after it was written is said under it.
fn said_of(look: &Look, key: &str, repo: &str, read: &crate::model::Read) -> Option<El> {
    let c = tokens::colors(look.k.dark);
    let people = summary::people(read);
    let summary = look.page.summaries.get(repo).filter(|s| summary::speaks(s, &people))?;
    let behind = summary::behind(summary, &people);
    let mut said = col().grow(1.0).min_w(0.0).gap(space::S1).child(text(summary.text.clone()).font(ty::UI).color(c.text).wrap());
    if behind > 0 {
        said = said.child(text(format!("{behind} merged since this was written")).font(ty::UI_SMALL_TNUM).color(c.dim(On::LAYER1)).single_line());
    }
    let about = format!("Written by {} from the titles, {}", summary.by, when::ago(summary.at, look.now));
    Some(row().key(format!("repositories-summary-{key}")).w_full().px(space::S6).pt(space::S5).pb(space::S3).gap(space::S5).child(slot()).child(said).help(about))
}

/// One merged request: its title, which opens it in the browser, and who and when.
fn merged_row<H: RepositoriesHost>(look: &Look, key: &str, forge: Forge, m: &MergedRequest) -> El {
    let k = look.k;
    let c = tokens::colors(k.dark);
    let new = look.page.is_new(m.at);
    let sigil = if forge == Forge::Gitlab { '!' } else { '#' };
    let about = format!("{}{sigil}{} \u{b7} {} \u{b7} {}", if new { "New \u{b7} " } else { "" }, m.number, m.author, when::ago(m.at, look.now));
    let (url, title) = (m.url.clone(), m.title.clone());
    row()
        .key(format!("repositories-landed-{key}-{}", m.number))
        .role("link")
        .focusable(true)
        .radius(radius::CONTROL)
        .focus_inset(rundr_ui::theme::pal(k.dark))
        .label(format!("{title}, {about}: open in the browser"))
        .help(format!("{title}\nOpen in the browser"))
        .w_full()
        .h(space::H_CONTROL)
        .px(space::S6)
        .gap(space::S5)
        .center_y()
        .hover(c.hover)
        .child(slot())
        .child(text(m.title.clone()).font(if new { ty::UI_MED } else { ty::UI }).color(c.text).truncate_fade().grow(1.0).min_w(0.0))
        .child(text(about).font(ty::UI_SMALL_TNUM).color(c.dim(On::LAYER1)).single_line())
        .on_press(move |s: &mut H, _: &mut Tx| crate::browse_url(s, url.as_deref()))
}

/// "1 draft and 2 automatic updates".
fn minor_words(s: &Section) -> String {
    let drafts = s.minor.iter().filter(|i| i.request.info.draft).count();
    let said = |n: usize, one: &str, many: &str| (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }));
    [said(drafts, "draft", "drafts"), said(s.minor.len() - drafts, "automatic update", "automatic updates")].into_iter().flatten().collect::<Vec<_>>().join(" and ")
}

/// One request: how it stands; its title, which opens it in the browser, over its number, author and age; its size; and the one thing to do with it here.
fn request<H: RepositoriesHost>(look: &Look, item: &Item, named: bool) -> El {
    let (k, q) = (look.k, item.request);
    let c = tokens::colors(k.dark);
    let dim = c.dim(On::LAYER1);
    let id = format!("{}-{}", key_of(&item.repo.repo), q.info.number);
    let (state, said) = words(standing(q));
    let author = if q.mine { "you" } else { &q.author };
    let about = [named.then(|| item.repo.name.clone()), Some(reference(&q.info)), Some(author.to_owned()), q.updated.map(|at| when::ago(at, look.now))].into_iter().flatten().collect::<Vec<_>>().join(" \u{b7} ");
    let link = q.clone();
    let titles = col()
        .key(format!("repositories-title-{id}"))
        .role("link")
        .focusable(true)
        .radius(radius::CONTROL)
        .focus_inset(rundr_ui::theme::pal(k.dark))
        .label(format!("{}, {said}: open in the browser", q.info.title))
        .help(format!("{}\nOpen in the browser", q.info.title))
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .px(space::S3)
        .mx(-space::S3)
        .justify_center()
        .gap(space::S1)
        .child(text(q.info.title.clone()).font(ty::BODY_MED).color(c.text).truncate_fade())
        .child(text(about).font(ty::UI_SMALL_TNUM).color(dim).single_line())
        .on_press(move |s: &mut H, _: &mut Tx| browse(s, &link));
    let mut line = row().key(format!("repositories-request-{id}")).w_full().h(ROW_H).px(space::S6).gap(space::S5).center_y().hover_group().hover(c.hover).child(agent_mark(k, &format!("repositories-mark-{id}"), state, MarkSize::Glyph)).child(titles);
    if look.width >= NO_SIZE && let Some((adds, dels)) = q.size {
        line = line.child(row().key("size").gap(space::S3).child(text(format!("+{adds}")).font(ty::SMALL).color(c.success_text)).child(text(format!("\u{2212}{dels}")).font(ty::SMALL).color(c.danger_text)));
    }
    if look.width >= NO_WORDS {
        line = line.child(row().w(STANDING_W).child(text(said).font(ty::UI_SMALL).color(if crate::model::needs_you(q) { c.text } else { dim }).single_line()));
    }
    let this = matches!(look.making, making::State::Making { repo, number } if *repo == item.repo.repo && *number == q.info.number);
    let busy = *look.making != making::State::Idle && item.space.is_none();
    let label = if this { "Opening\u{2026}" } else if item.space.is_some() { "Open" } else { "Review" };
    let (place, request, space) = (item.repo.clone(), q.clone(), item.space.map(str::to_owned));
    let help = if item.space.is_some() { "Go to its space and show Review" } else { "Make a worktree of its branch, open it as a space and show Review" };
    let press = quiet_button(k, format!("repositories-review-{id}"), label, busy).w(BUTTON_W).label(format!("{label} {}", reference(&q.info))).help(help);
    line.child(if busy { press } else { press.on_press(move |s: &mut H, tx: &mut Tx| review(s, &place, &request, space.as_deref(), tx)) })
}

fn button(k: &Kit, key: String, label: &str, disabled: bool) -> El {
    Button::new(label.to_owned()).variant(ButtonVariant::Neutral).control_size(ControlSize::Large).disabled(disabled).build(k).key(key)
}

/// The button of a request's row: words at rest, a button's edge while the pointer or the keyboard is in the row, and its fill under the pointer. Every row has one, so at rest the titles are what is read.
fn quiet_button(k: &Kit, key: String, label: &str, disabled: bool) -> El {
    let c = tokens::colors(k.dark);
    let p = rundr_ui::theme::pal(k.dark);
    let words = text(label.to_owned()).font(ty::UI_MED).color(c.dim(On::LAYER1)).single_line();
    let b = row().key(key).role("button").h(space::H_CONTROL).center().radius(radius::CONTROL).child(if disabled { words } else { words.group_color(c.text) });
    if disabled { b.opacity(0.5).inert() } else { rundr_ui::buttons::member(b.edge(rune::Color::TRANSPARENT).group_border(c.border_strong).hover(c.layer3).press(c.pressed), p) }
}

/// A repository in an element's key: a slash there would read as a step of the tree.
fn key_of(repo: &str) -> String {
    repo.replace('/', ":")
}

/// The column of the marks, where a row has none.
fn slot() -> El {
    let side = MarkSize::Glyph.boxed();
    row().size(side, side)
}

fn line(k: &Kit, lead: El, said: &str) -> El {
    row().w_full().min_h(44.0).px(space::S6).py(space::S4).gap(space::S5).center_y().child(lead).child(text(said.to_owned()).font(ty::BODY).color(tokens::colors(k.dark).dim(On::LAYER1)).grow(1.0).min_w(0.0).wrap())
}

/// A quiet row that unfolds what is under it.
fn fold(k: &Kit, key: String, said: &str, open: bool) -> El {
    let c = tokens::colors(k.dark);
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .focus_inset(rundr_ui::theme::pal(k.dark))
        .expanded(open)
        .label(said.to_owned())
        .w_full()
        .h(36.0)
        .px(space::S6)
        .gap(space::S5)
        .center_y()
        .radius(radius::CONTROL)
        .hover(c.hover)
        .child(slot().center().child(icon(if open { &ic::CHEVRON_DOWN } else { &ic::CHEVRON_RIGHT }, space::ICON_ROW).color(c.icon_muted)))
        .child(text(said.to_owned()).font(ty::UI_SMALL_TNUM).color(c.dim(On::LAYER1)).single_line())
}
