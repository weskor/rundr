//! What the keys and the presses do on the Overview page: `j` and `k` scroll the page until `]c` puts the cursor on a row of the checks, the discussion or the commits, `Enter` and a press act on
//! the row, and a jump asked for before the page was drawn waits for its layout. All of it over the window's [`OverviewHost`]: the page's own state (`State`) is the feature's, the change is the
//! model's, and what a row opens in Review is the window's.

use crate::checks::{check_key, commit_key, listed, visible};
use crate::state::{Item, SCROLL, STEP, Section};
use crate::{OverviewHost, Pages};
use rundr_change::Mode;
use rundr_change::safe::{Link, open_rule};
use rundr_settings::seq::Act;
use rune::Tx;

/// How many threads, checks and commits the page lists for the space: the threads that are not resolved (and the resolved ones once the person opened them), the checks that are not
/// passing (and the passing ones once the person asked for all).
pub fn counts<H: OverviewHost>(s: &H, id: &str) -> (usize, usize, usize) {
    let (all_checks, all_threads) = s.overview(id).map_or((false, false), |o| (o.checks_open, o.resolved_open));
    let threads = s.view(id).map_or(0, |v| threads_listed(v.all_ref().discuss.list.iter().filter(|e| e.is_resolved()).count(), v.all_ref().discuss.list.len(), all_threads));
    let checks = s.request(id).details.map_or(0, |d| visible(d, all_checks).len());
    let commits = s.view(id).map_or(0, |v| v.all_ref().subject.commits.list.len());
    (threads, checks, commits)
}

/// How many threads the page lists: the resolved ones are the last of the order it lists them in, so they are a suffix that `all` adds.
pub fn threads_listed(resolved: usize, total: usize, all: bool) -> usize {
    if all { total } else { total - resolved }
}

/// The n-th row of the page, which lists the checks, then the threads, then the commits.
fn item_at<H: OverviewHost>(s: &H, id: &str, n: usize) -> Option<Item> {
    let (threads, checks, commits) = counts(s, id);
    match n {
        n if n < checks => Some(Item::Check(n)),
        n if n < checks + threads => Some(Item::Thread(n - checks)),
        n if n < checks + threads + commits => Some(Item::Commit(n - checks - threads)),
        _ => None,
    }
}

fn position<H: OverviewHost>(s: &H, id: &str, item: Item) -> usize {
    let (threads, checks, _) = counts(s, id);
    match item {
        Item::Check(i) => i,
        Item::Thread(i) => checks + i,
        Item::Commit(i) => checks + threads + i,
    }
}

/// "Show all" under the checks' summary: every check is listed, or only the ones that are not passing again. The cursor leaves a row that goes.
pub fn toggle_checks<H: OverviewHost>(s: &mut H, id: &str) {
    let Some(o) = s.overview_mut(id) else { return };
    o.checks_open = !o.checks_open;
    clamp_cursor(s, id);
}

/// "Show all" under a long description: the whole of it is drawn, or its first lines again.
pub fn toggle_description<H: OverviewHost>(s: &mut H, id: &str) {
    if let Some(o) = s.overview_mut(id) {
        o.description_open = !o.description_open;
    }
}

/// "N resolved" under the discussion: the resolved threads are listed, or folded away again. The cursor leaves a row that goes.
pub fn toggle_resolved<H: OverviewHost>(s: &mut H, id: &str) {
    let Some(o) = s.overview_mut(id) else { return };
    o.resolved_open = !o.resolved_open;
    clamp_cursor(s, id);
}

/// The cursor goes when the row it was on is not listed any more.
fn clamp_cursor<H: OverviewHost>(s: &mut H, id: &str) {
    let (threads, checks, commits) = counts(s, id);
    let Some(o) = s.overview_mut(id) else { return };
    let gone = match o.cursor {
        Some(Item::Thread(i)) => i >= threads,
        Some(Item::Check(i)) => i >= checks,
        Some(Item::Commit(i)) => i >= commits,
        None => false,
    };
    if gone {
        o.cursor = None;
    }
}

/// The first row of `section`, if it has one.
fn first<H: OverviewHost>(s: &H, id: &str, section: Section) -> Option<Item> {
    let (threads, checks, commits) = counts(s, id);
    match section {
        Section::Description => None,
        Section::Discussion => (threads > 0).then_some(Item::Thread(0)),
        Section::Checks => (checks > 0).then_some(Item::Check(0)),
        Section::Commits => (commits > 0).then_some(Item::Commit(0)),
    }
}

fn row_key<H: OverviewHost>(s: &H, id: &str, item: Item) -> Option<String> {
    match item {
        Item::Thread(i) => Some(rundr_change::ids::thread_key(i)),
        Item::Check(i) => Some(check_key(i)),
        Item::Commit(i) => s.view(id)?.all_ref().subject.commits.list.get(i).map(|c| commit_key(rundr_change::commits::short(&c.sha))),
    }
}

/// Scrolls the page by `by` points (or to `to`), clamped to its ends.
fn scroll<H: OverviewHost>(s: &mut H, id: &str, by: Option<f32>, to: Option<f32>, tx: &mut Tx) {
    let Some(o) = s.overview_mut(id) else { return };
    let frame = &o.frame;
    let [offset, max, view] = frame.scroll.get();
    let y = to.unwrap_or(offset + by.unwrap_or(0.0)).clamp(0.0, max.max(0.0));
    // The sections' places come from the last frame, drawn at the old offset: read them before the new one is set.
    let tops: Vec<(Section, f32)> = Section::ALL.iter().filter_map(|s| frame.top_of(*s).map(|t| (*s, t))).collect();
    frame.scroll.set([y, max, view]);
    tx.scroll_to_y(SCROLL, y);
    // The section the page is at now: the last whose top has been passed (none above the first).
    o.section = tops.iter().rev().find(|(_, t)| *t <= y + 2.0).map(|(s, _)| *s);
    if max > 0.0 && y >= max - 1.0 {
        o.section = tops.last().map(|(s, _)| *s).or(o.section);
    }
}

/// The motions and `Enter` in the Overview. `j` and `k` scroll the page until `]c` puts the cursor on a row of the checks or the commits;
/// they move it from there (and `k` from the first row lets the page scroll again).
pub fn act<H: OverviewHost>(s: &mut H, id: &str, act: Act, tx: &mut Tx) {
    match act {
        Act::Down | Act::Up => {
            let down = act == Act::Down;
            let cursor = s.overview(id).and_then(|o| o.cursor);
            let Some(from) = cursor else {
                return scroll(s, id, Some(if down { STEP } else { -STEP }), None, tx);
            };
            let at = position(s, id, from);
            let next = if down { Some(at + 1) } else { at.checked_sub(1) };
            let moved = next.and_then(|n| item_at(s, id, n));
            match (moved, down) {
                (Some(item), _) => {
                    if let Some(o) = s.overview_mut(id) {
                        o.cursor = Some(item);
                        o.section = Some(match item {
                            Item::Thread(_) => Section::Discussion,
                            Item::Check(_) => Section::Checks,
                            Item::Commit(_) => Section::Commits,
                        });
                    }
                    if let Some(key) = row_key(s, id, item) {
                        tx.scroll_into_view(key);
                    }
                }
                (None, false) => {
                    if let Some(o) = s.overview_mut(id) {
                        o.cursor = None;
                    }
                    scroll(s, id, Some(-STEP), None, tx);
                }
                (None, true) => {}
            }
        }
        Act::HalfDown | Act::HalfUp => {
            if let Some(o) = s.overview_mut(id) {
                o.cursor = None;
            }
            let half = s.overview(id).map_or(0.0, |o| o.frame.scroll.get()[2] / 2.0);
            scroll(s, id, Some(if act == Act::HalfDown { half } else { -half }), None, tx);
        }
        Act::Top | Act::Bottom => {
            if let Some(o) = s.overview_mut(id) {
                o.cursor = None;
            }
            let end = s.overview(id).map_or(0.0, |o| o.frame.scroll.get()[1]);
            scroll(s, id, None, Some(if act == Act::Top { 0.0 } else { end }), tx);
        }
        Act::NextHunk | Act::PrevHunk => step_section(s, id, act == Act::NextHunk, tx),
        Act::NextThread | Act::PrevThread => {
            let (threads, ..) = counts(s, id);
            let at = match s.overview(id).and_then(|o| o.cursor) {
                Some(Item::Thread(i)) => Some(i),
                _ => None,
            };
            let to = match (at, act == Act::NextThread) {
                (None, true) => Some(0),
                (None, false) => threads.checked_sub(1),
                (Some(i), true) => Some(i + 1),
                (Some(i), false) => i.checked_sub(1),
            };
            if let Some(to) = to.filter(|n| *n < threads) {
                if let Some(o) = s.overview_mut(id) {
                    o.cursor = Some(Item::Thread(to));
                    o.section = Some(Section::Discussion);
                }
                tx.scroll_into_view(rundr_change::ids::thread_key(to));
            }
        }
        Act::Activate => {
            if let Some(item) = s.overview(id).and_then(|o| o.cursor) {
                perform(s, id, item, tx);
            }
        }
        _ => {}
    }
}

/// `]c` and `[c`: the next or the previous section that is on the page, the page scrolled to it and the cursor on its first row.
fn step_section<H: OverviewHost>(s: &mut H, id: &str, forward: bool, tx: &mut Tx) {
    let Some(o) = s.overview(id) else { return };
    let here = o.section.map(Section::index);
    let present: Vec<Section> = Section::ALL.iter().copied().filter(|sec| o.frame.top_of(*sec).is_some()).collect();
    // Above the first section (none is the page's) `]c` goes to the first and `[c` to nothing.
    let target = if forward { present.iter().find(|sec| here.is_none_or(|h| sec.index() > h)) } else { present.iter().rev().find(|sec| here.is_some_and(|h| sec.index() < h)) };
    if let Some(section) = target.copied() {
        goto(s, id, section, tx);
    }
}

/// Scrolls the page to `section` and puts the cursor on its first row (none for the description). Before the page has been drawn the jump
/// waits for it ([`poll`]).
pub fn goto<H: OverviewHost>(s: &mut H, id: &str, section: Section, tx: &mut Tx) {
    let row = first(s, id, section);
    let Some(o) = s.overview_mut(id) else { return };
    let Some(top) = o.frame.top_of(section) else {
        o.pending = Some(section);
        return;
    };
    o.pending = None;
    o.cursor = row;
    o.section = Some(section);
    let max = o.frame.scroll.get()[1];
    scroll(s, id, None, Some(top.min(max)), tx);
    if let Some(o) = s.overview_mut(id) {
        o.section = Some(section);
    }
}

/// Makes a jump that was asked for before the page was drawn, once its layout has settled (the section is where it was on the frame before:
/// the first frames of a page of Markdown have not measured it all). Whether anything changed, which asks for the frame that makes it.
pub fn poll<H: OverviewHost>(s: &mut H, id: &str, tx: &mut Tx) -> bool {
    if s.view(id).is_none_or(|v| v.mode != Mode::Overview) {
        return false;
    }
    let Some(o) = s.overview_mut(id) else { return false };
    let Some(section) = o.pending else { return false };
    let Some(top) = o.frame.top_of(section) else { return false };
    let seen = (section, top, o.frame.scroll.get()[1]);
    if o.settled != Some(seen) {
        o.settled = Some(seen);
        return true;
    }
    o.settled = None;
    goto(s, id, section, tx);
    true
}

/// A press on a row, or `Enter` on the one with the cursor.
pub fn perform<H: OverviewHost>(s: &mut H, id: &str, item: Item, tx: &mut Tx) {
    match item {
        Item::Thread(n) => {
            // The page lists the threads unresolved first (`Threads::listed`): the n-th row is that thread.
            let Some(t) = s.view(id).and_then(|v| v.all_ref().discuss.listed().get(n).copied()) else { return };
            s.goto_thread(id, t, tx);
        }
        Item::Check(i) => {
            let all = s.overview(id).is_some_and(|o| o.checks_open);
            let Some(details) = s.request(id).details else { return };
            let (host, check) = (details.host.clone(), listed(details, all).into_iter().nth(i));
            let Some(check) = check else { return };
            match check.link() {
                Some(url) => open_link(s, url, &host),
                None => s.toast(&check.name, "This check has no address to open.", false),
            }
        }
        Item::Commit(i) => {
            let Some(sha) = s.view(id).and_then(|v| v.all_ref().subject.commits.list.get(i)).map(|c| c.sha.clone()) else { return };
            // Review first: the commit's own view takes the mode it finds.
            s.change_mode(Mode::Review, tx);
            if let Err(message) = s.pick_commit(id, sha, tx) {
                s.change_mode(Mode::Overview, tx);
                s.toast("Commits", &message, false);
            }
        }
    }
}

/// "Your review" in the status block: Review at the first lines the person has not seen (`change.unseen`: it is Review's to find them).
pub fn show_unseen<H: OverviewHost>(s: &mut H, tx: &mut Tx) {
    s.run("change.unseen", serde_json::Value::Null, tx);
}

/// A press on a row of the page: the cursor goes to it, and it acts.
pub fn press<H: OverviewHost>(s: &mut H, id: &str, item: Item, tx: &mut Tx) {
    if let Some(o) = s.overview_mut(id) {
        o.cursor = Some(item);
    }
    perform(s, id, item, tx);
}

/// Opens an address from the forge's text, if it may be: `https://`, and then whatever host it is on (its whole address was in the tooltip).
pub fn open_link<H: OverviewHost>(s: &mut H, url: &str, host: &str) {
    match open_rule(url, host) {
        Link::Refused => s.toast("Link not opened", &format!("{url} is not an https address, so it is not opened."), false),
        Link::Origin | Link::Https => s.open_url(url),
    }
}
