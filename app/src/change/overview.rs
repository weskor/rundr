//! The Overview mode of the Change view: the space's request (title, description, reviewers, checks) and the change's commits on one page, for
//! every change, request or not. This file is what it does (its state, its keys, what opens, how a description is made safe to draw); what it
//! looks like is [`super::overview_view`]. What it shows of the request comes from `requests::Watcher` (`Rundr::request_detail`).
//!
//! The description is the forge's text and is not trusted. The kit's `Markdown` draws it after [`sanitize`] has read its source once: an image
//! becomes its alt text and address as text (nothing is fetched: the kit is given no pictures to show), a link whose address is not `https://` is
//! its text with the address after it as code (it is not a link at all), and a bare `https://` address is made a link. A link that is left opens
//! only after its whole address was in its tooltip, and only through the opener a link in a terminal uses (never by itself).

use super::commitpick;
use super::keys::Act;
use super::{ChangeView, Mode};
use crate::state::Rundr;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, TextMergeWithOffset};
use rune::{Live, Tx};
use rundr_explain::forge::{self, Check, CheckStatus, RequestDetails};
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

/// The key of the page's scroll viewport.
pub const SCROLL: &str = "overview-scroll";
/// How far `j` and `k` scroll the page when no row has the cursor.
const STEP: f32 = 48.0;

/// The page's sections, in the order it draws them (and `]c` visits them): the request's checks first (collapsed to their summary while all of them
/// passed), then what people said, then the description and the commits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Checks,
    /// The request's existing review threads (see `discuss`): only on a page whose request has some.
    Discussion,
    Description,
    Commits,
}

impl Section {
    pub const ALL: [Section; 4] = [Section::Checks, Section::Discussion, Section::Description, Section::Commits];

    pub fn parse(name: &str) -> Option<Section> {
        match name {
            "description" => Some(Section::Description),
            "discussion" => Some(Section::Discussion),
            "checks" => Some(Section::Checks),
            "commits" => Some(Section::Commits),
            _ => None,
        }
    }

    /// Where the section is in the page's order (and in `Frame::tops`).
    pub fn index(self) -> usize {
        Section::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// A row that acts: a thread of the discussion (by its place in the order the page lists them), a check (by its place in the order the page lists
/// them) or a commit (by its place in the list, newest first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Thread(usize),
    Check(usize),
    Commit(usize),
}

/// Where the last frame drew the page: its scroll, its viewport and each section, which `]c` and `[c` jump by.
#[derive(Clone)]
pub struct Frame {
    /// The scroll offset, its end and the viewport's height, as the scroll viewport last reported them.
    pub scroll: Rc<Cell<[f32; 3]>>,
    pub view: Live<[f32; 4]>,
    pub tops: [Live<[f32; 4]>; 4],
}

impl Default for Frame {
    fn default() -> Frame {
        Frame { scroll: Rc::new(Cell::new([0.0; 3])), view: Live::new([0.0; 4]), tops: [Live::new([0.0; 4]), Live::new([0.0; 4]), Live::new([0.0; 4]), Live::new([0.0; 4])] }
    }
}

impl Frame {
    /// Where the section starts in the page's own coordinates, once it has been drawn.
    fn top_of(&self, section: Section) -> Option<f32> {
        let (view, at) = (self.view.get(), self.tops[section.index()].get());
        (at[2] > 0.0 && view[2] > 0.0).then(|| at[1] - view[1] + self.scroll.get()[0])
    }
}

/// What a view keeps of its Overview.
#[derive(Default)]
pub struct State {
    /// The row `Enter` acts on: put there by `]c` and `[c` (and moved by `j` and `k` from there); none while the keys scroll the page.
    pub cursor: Option<Item>,
    /// The section the keys last went to; none while the page is above its first section.
    pub section: Option<Section>,
    /// Whether the person opened the checks of a request whose checks all passed (they are collapsed to their summary until then).
    pub checks_open: bool,
    /// A jump asked for before the page was drawn (by `change.overview`): made once it has been laid out.
    pub pending: Option<Section>,
    /// Where the pending jump's section was, and how far the page could scroll, at the last poll.
    settled: Option<(Section, f32, f32)>,
    pub frame: Frame,
}

// ---- what the page lists ---------------------------------------------------------------------------------------------------------------

/// The checks as the page lists them: by workflow or stage in the order the forge gave them, the groups with a failing check first, and in a
/// group failing first, then what is running or waiting, and passing last. A check with no group is listed under none while there are no groups
/// at all, else under "Other".
pub struct Group {
    pub name: Option<String>,
    pub checks: Vec<Check>,
}

pub fn grouped(details: &RequestDetails) -> Vec<Group> {
    let any_named = details.checks.iter().any(|c| c.group.is_some());
    let mut groups: Vec<Group> = Vec::new();
    for check in &details.checks {
        let name = match (&check.group, any_named) {
            (Some(g), _) => Some(g.clone()),
            (None, true) => Some("Other".to_owned()),
            (None, false) => None,
        };
        match groups.iter_mut().find(|g| g.name == name) {
            Some(group) => group.checks.push(check.clone()),
            None => groups.push(Group { name, checks: vec![check.clone()] }),
        }
    }
    for group in &mut groups {
        group.checks.sort_by_key(|c| c.status.rank());
    }
    groups.sort_by_key(|g| !g.checks.iter().any(|c| c.status == CheckStatus::Failing));
    groups
}

/// Every check in the order the page lists them (the index of [`Item::Check`]).
pub fn listed(details: &RequestDetails) -> Vec<Check> {
    grouped(details).into_iter().flat_map(|g| g.checks).collect()
}

/// Whether the request has checks and every one passed (or was skipped): then the page offers its checks as one summary line. A failing, running or
/// waiting check keeps the list open: that is what the section is for.
pub fn checks_passed(details: &RequestDetails) -> bool {
    !details.checks.is_empty() && details.checks.iter().all(|c| matches!(c.status, CheckStatus::Passing | CheckStatus::Skipped))
}

/// Whether the page shows the checks as their summary line only: they all passed and the person has not opened them.
pub fn checks_collapsed(details: &RequestDetails, opened: bool) -> bool {
    !opened && checks_passed(details)
}

pub fn check_key(i: usize) -> String {
    format!("overview-check-{i}")
}

pub fn commit_key(short: &str) -> String {
    format!("overview-commit-{short}")
}

/// How long ago `then` (unix seconds) was, in the words the sidebar and the commit list use.
pub fn ago(now_ms: u64, then: i64) -> String {
    format!("{} ago", crate::agents::duration(now_ms.saturating_sub(then.max(0) as u64 * 1000)))
}

/// `1m 23s`, `42s`, `1h 2m`: how long a check took.
pub fn took(d: std::time::Duration) -> String {
    let s = d.as_secs();
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m {}s", s / 60, s % 60),
        _ => format!("{}h {}m", s / 3600, s % 3600 / 60),
    }
}

// ---- what opens ------------------------------------------------------------------------------------------------------------------------

/// What may be done with an address from the forge's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// `https://` on the origin's own host.
    Origin,
    /// `https://` anywhere else: opened only after its whole address was in the tooltip.
    Https,
    /// Not `https://` (a script, a file, `http://`, a relative address): never opened.
    Refused,
}

pub fn open_rule(url: &str, host: &str) -> Open {
    if forge::safe_url(url, host).is_some() {
        Open::Origin
    } else if forge::https_host(url).is_some() {
        Open::Https
    } else {
        Open::Refused
    }
}

#[cfg(test)]
thread_local! {
    /// What a test's opener was asked to open: a test never starts the system's.
    pub static OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Hands `url` to the system's opener, as a link in a terminal is. The caller has decided that it may be opened.
pub fn open_url(url: &str) {
    #[cfg(test)]
    OPENED.with(|o| o.borrow_mut().push(url.to_owned()));
    #[cfg(not(test))]
    rundr_term::links::open(&rundr_term::links::Target::Url(url.to_owned()));
}

// ---- a description that is safe to draw -----------------------------------------------------------------------------------------------

/// Text that is read as itself when drawn as Markdown: the characters that mean something are escaped.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\`*_{}[]<>()#+-.!|~&".contains(c) {
            out.push('\\');
        }
        out.push(if c == '\n' { ' ' } else { c });
    }
    out
}

/// `text` as an inline code span (a fence longer than any run of backticks inside it, and a space inside the fence where it touches one).
fn code(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') { " " } else { "" };
    format!("{fence}{pad}{}{pad}{fence}", text.replace('\n', " "))
}

/// The plain text of the events up to the end matching the start just read.
fn inner_text<'a>(events: &mut impl Iterator<Item = (Event<'a>, Range<usize>)>) -> String {
    let (mut depth, mut text) = (1, String::new());
    for (event, _) in events {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            Event::Text(t) | Event::Code(t) => text.push_str(&t),
            Event::SoftBreak | Event::HardBreak => text.push(' '),
            _ => {}
        }
    }
    text
}

/// The bare `https://` addresses of `text` as `(start, end)` byte offsets: a run that starts a word and goes to the next space, minus the
/// punctuation that ends a sentence and a closing bracket that has no opening one.
fn bare_addresses(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find("https://") {
        let start = from + at;
        from = start + 8;
        let word_start = start == 0 || text[..start].chars().next_back().is_some_and(|c| c.is_whitespace() || c == '(');
        if !word_start {
            continue;
        }
        let mut end = start + text[start..].find(|c: char| c.is_whitespace() || c == '<' || c == '>').unwrap_or(text.len() - start);
        loop {
            let last = text[start..end].chars().next_back();
            let opens = text[start..end].matches('(').count();
            let closes = text[start..end].matches(')').count();
            match last {
                Some('.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"') => end -= 1,
                Some(')') if closes > opens => end -= 1,
                _ => break,
            }
        }
        if end > start + 8 && forge::https_host(&text[start..end]).is_some() {
            found.push((start, end));
        }
        from = from.max(end);
    }
    found
}

/// The description with nothing in it that can be pressed or fetched but what may be: see the module's words. `host` is the origin's.
pub fn sanitize(source: &str, host: &str) -> String {
    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut events = TextMergeWithOffset::new(Parser::new_ext(source, opts).into_offset_iter());
    let (mut skip_to, mut links, mut code_blocks) = (0usize, 0usize, 0usize);
    while let Some((event, range)) = events.next() {
        if range.start < skip_to {
            continue;
        }
        match event {
            Event::Start(Tag::Link { dest_url, .. }) => {
                if open_rule(&dest_url, host) == Open::Refused {
                    let text = inner_text(&mut events);
                    let shown = if dest_url.is_empty() { escaped(&text) } else { format!("{} ({})", escaped(&text), code(&dest_url)) };
                    skip_to = range.end;
                    edits.push((range, shown));
                } else {
                    links += 1;
                }
            }
            Event::End(TagEnd::Link) => links = links.saturating_sub(1),
            Event::Start(Tag::Image { dest_url, .. }) => {
                let alt = inner_text(&mut events);
                let shown = match (alt.trim().is_empty(), dest_url.is_empty()) {
                    (true, true) => "Image".to_owned(),
                    (true, false) => format!("Image ({})", code(&dest_url)),
                    (false, true) => format!("Image: {}", escaped(&alt)),
                    (false, false) => format!("Image: {} ({})", escaped(&alt), code(&dest_url)),
                };
                skip_to = range.end;
                edits.push((range, shown));
            }
            Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock) => code_blocks += 1,
            Event::End(TagEnd::CodeBlock | TagEnd::HtmlBlock) => code_blocks = code_blocks.saturating_sub(1),
            // Plain text only where the source is the text itself (an escape or an entity is not touched).
            Event::Text(text) if links == 0 && code_blocks == 0 && source.get(range.clone()) == Some(&*text) => {
                for (a, b) in bare_addresses(&text) {
                    edits.push((range.start + a..range.start + b, format!("<{}>", &text[a..b])));
                }
            }
            _ => {}
        }
    }
    if edits.is_empty() {
        return source.to_owned();
    }
    edits.sort_by_key(|(r, _)| r.start);
    let (mut out, mut at) = (String::with_capacity(source.len() + 64), 0);
    for (range, shown) in edits {
        if range.start < at {
            continue;
        }
        out.push_str(&source[at..range.start]);
        out.push_str(&shown);
        at = range.end;
    }
    out.push_str(&source[at..]);
    out
}

// ---- keys ------------------------------------------------------------------------------------------------------------------------------

impl Rundr {
    /// How many threads, checks and commits the page lists for the space (none of the checks while they are collapsed to their summary).
    pub(super) fn overview_counts(&self, id: &str) -> (usize, usize, usize) {
        let threads = self.changes.get(id).map_or(0, |v| v.all_ref().discuss.list.len());
        let opened = self.changes.get(id).is_some_and(|v| v.overview.checks_open);
        let checks = self.request_details_of(id).filter(|d| !checks_collapsed(d, opened)).map_or(0, |d| d.checks.len());
        let commits = self.changes.get(id).map_or(0, |v| v.all_ref().commits.list.len());
        (threads, checks, commits)
    }

    /// The n-th row of the page, which lists the checks, then the threads, then the commits.
    fn overview_item_at(&self, id: &str, n: usize) -> Option<Item> {
        let (threads, checks, commits) = self.overview_counts(id);
        match n {
            n if n < checks => Some(Item::Check(n)),
            n if n < checks + threads => Some(Item::Thread(n - checks)),
            n if n < checks + threads + commits => Some(Item::Commit(n - checks - threads)),
            _ => None,
        }
    }

    fn overview_position(&self, id: &str, item: Item) -> usize {
        let (threads, checks, _) = self.overview_counts(id);
        match item {
            Item::Check(i) => i,
            Item::Thread(i) => checks + i,
            Item::Commit(i) => checks + threads + i,
        }
    }

    /// Opens the checks of a request whose checks all passed, or collapses them to their summary again. The cursor leaves a row that goes.
    pub fn overview_toggle_checks(&mut self, id: &str) {
        let Some(v) = self.changes.get_mut(id) else { return };
        v.overview.checks_open = !v.overview.checks_open;
        if !v.overview.checks_open && matches!(v.overview.cursor, Some(Item::Check(_))) {
            v.overview.cursor = None;
        }
    }

    /// The first row of `section`, if it has one.
    fn overview_first(&self, id: &str, section: Section) -> Option<Item> {
        let (threads, checks, commits) = self.overview_counts(id);
        match section {
            Section::Description => None,
            Section::Discussion => (threads > 0).then_some(Item::Thread(0)),
            Section::Checks => (checks > 0).then_some(Item::Check(0)),
            Section::Commits => (commits > 0).then_some(Item::Commit(0)),
        }
    }

    fn overview_row_key(&self, id: &str, item: Item) -> Option<String> {
        match item {
            Item::Thread(i) => Some(super::discussview::thread_key(i)),
            Item::Check(i) => Some(check_key(i)),
            Item::Commit(i) => self.changes.get(id)?.all_ref().commits.list.get(i).map(|c| commit_key(super::commits::short(&c.sha))),
        }
    }

    /// Scrolls the page by `by` points (or to `to`), clamped to its ends.
    fn overview_scroll(&mut self, id: &str, by: Option<f32>, to: Option<f32>, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id) else { return };
        let frame = &v.overview.frame;
        let [offset, max, view] = frame.scroll.get();
        let y = to.unwrap_or(offset + by.unwrap_or(0.0)).clamp(0.0, max.max(0.0));
        // The sections' places come from the last frame, drawn at the old offset: read them before the new one is set.
        let tops: Vec<(Section, f32)> = Section::ALL.iter().filter_map(|s| frame.top_of(*s).map(|t| (*s, t))).collect();
        frame.scroll.set([y, max, view]);
        tx.scroll_to_y(SCROLL, y);
        // The section the page is at now: the last whose top has been passed (none above the first).
        v.overview.section = tops.iter().rev().find(|(_, t)| *t <= y + 2.0).map(|(s, _)| *s);
        if max > 0.0 && y >= max - 1.0 {
            v.overview.section = tops.last().map(|(s, _)| *s).or(v.overview.section);
        }
    }

    /// The motions and `Enter` in the Overview. `j` and `k` scroll the page until `]c` puts the cursor on a row of the checks or the commits;
    /// they move it from there (and `k` from the first row lets the page scroll again).
    pub(super) fn overview_act(&mut self, id: &str, act: Act, tx: &mut Tx) {
        match act {
            Act::Down | Act::Up => {
                let down = act == Act::Down;
                let cursor = self.changes.get(id).and_then(|v| v.overview.cursor);
                let Some(from) = cursor else {
                    return self.overview_scroll(id, Some(if down { STEP } else { -STEP }), None, tx);
                };
                let at = self.overview_position(id, from);
                let next = if down { Some(at + 1) } else { at.checked_sub(1) };
                let moved = next.and_then(|n| self.overview_item_at(id, n));
                match (moved, down) {
                    (Some(item), _) => {
                        if let Some(v) = self.changes.get_mut(id) {
                            v.overview.cursor = Some(item);
                            v.overview.section = Some(match item {
                                Item::Thread(_) => Section::Discussion,
                                Item::Check(_) => Section::Checks,
                                Item::Commit(_) => Section::Commits,
                            });
                        }
                        if let Some(key) = self.overview_row_key(id, item) {
                            tx.scroll_into_view(key);
                        }
                    }
                    (None, false) => {
                        if let Some(v) = self.changes.get_mut(id) {
                            v.overview.cursor = None;
                        }
                        self.overview_scroll(id, Some(-STEP), None, tx);
                    }
                    (None, true) => {}
                }
            }
            Act::HalfDown | Act::HalfUp => {
                if let Some(v) = self.changes.get_mut(id) {
                    v.overview.cursor = None;
                }
                let half = self.changes.get(id).map_or(0.0, |v| v.overview.frame.scroll.get()[2] / 2.0);
                self.overview_scroll(id, Some(if act == Act::HalfDown { half } else { -half }), None, tx);
            }
            Act::Top | Act::Bottom => {
                if let Some(v) = self.changes.get_mut(id) {
                    v.overview.cursor = None;
                }
                let end = self.changes.get(id).map_or(0.0, |v| v.overview.frame.scroll.get()[1]);
                self.overview_scroll(id, None, Some(if act == Act::Top { 0.0 } else { end }), tx);
            }
            Act::NextHunk | Act::PrevHunk => self.overview_step_section(id, act == Act::NextHunk, tx),
            Act::NextThread | Act::PrevThread => {
                let (threads, ..) = self.overview_counts(id);
                let at = match self.changes.get(id).and_then(|v| v.overview.cursor) {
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
                    if let Some(v) = self.changes.get_mut(id) {
                        v.overview.cursor = Some(Item::Thread(to));
                        v.overview.section = Some(Section::Discussion);
                    }
                    tx.scroll_into_view(super::discussview::thread_key(to));
                }
            }
            Act::Activate => {
                if let Some(item) = self.changes.get(id).and_then(|v| v.overview.cursor) {
                    self.overview_do(id, item, tx);
                }
            }
            _ => {}
        }
    }

    /// `]c` and `[c`: the next or the previous section that is on the page, the page scrolled to it and the cursor on its first row.
    fn overview_step_section(&mut self, id: &str, forward: bool, tx: &mut Tx) {
        let Some(v) = self.changes.get(id) else { return };
        let here = v.overview.section.map(Section::index);
        let present: Vec<Section> = Section::ALL.iter().copied().filter(|s| v.overview.frame.top_of(*s).is_some()).collect();
        // Above the first section (none is the page's) `]c` goes to the first and `[c` to nothing.
        let target = if forward { present.iter().find(|s| here.is_none_or(|h| s.index() > h)) } else { present.iter().rev().find(|s| here.is_some_and(|h| s.index() < h)) };
        if let Some(section) = target.copied() {
            self.overview_goto(id, section, tx);
        }
    }

    /// Scrolls the page to `section` and puts the cursor on its first row (none for the description). Before the page has been drawn the jump
    /// waits for it (`overview_poll`).
    pub fn overview_goto(&mut self, id: &str, section: Section, tx: &mut Tx) {
        let first = self.overview_first(id, section);
        let Some(v) = self.changes.get_mut(id) else { return };
        let Some(top) = v.overview.frame.top_of(section) else {
            v.overview.pending = Some(section);
            return;
        };
        v.overview.pending = None;
        v.overview.cursor = first;
        v.overview.section = Some(section);
        let max = v.overview.frame.scroll.get()[1];
        self.overview_scroll(id, None, Some(top.min(max)), tx);
        if let Some(v) = self.changes.get_mut(id) {
            v.overview.section = Some(section);
        }
    }

    /// Makes a jump that was asked for before the page was drawn, once its layout has settled (the section is where it was on the frame before:
    /// the first frames of a page of Markdown have not measured it all). Whether anything changed, which asks for the frame that makes it.
    pub(super) fn overview_poll(&mut self, id: &str, tx: &mut Tx) -> bool {
        let Some(v) = self.changes.get_mut(id).filter(|v| v.mode == Mode::Overview) else { return false };
        let Some(section) = v.overview.pending else { return false };
        let Some(top) = v.overview.frame.top_of(section) else { return false };
        let seen = (section, top, v.overview.frame.scroll.get()[1]);
        if v.overview.settled != Some(seen) {
            v.overview.settled = Some(seen);
            return true;
        }
        v.overview.settled = None;
        self.overview_goto(id, section, tx);
        true
    }

    /// A press on a row, or `Enter` on the one with the cursor.
    pub fn overview_do(&mut self, id: &str, item: Item, tx: &mut Tx) {
        match item {
            Item::Thread(n) => {
                // The page lists the threads unresolved first (`Threads::listed`): the n-th row is that thread.
                let Some(t) = self.changes.get(id).and_then(|v| v.all_ref().discuss.listed().get(n).copied()) else { return };
                self.change_goto_thread(id, t, tx);
            }
            Item::Check(i) => {
                let Some(details) = self.request_details_of(id) else { return };
                let (host, check) = (details.host.clone(), listed(details).into_iter().nth(i));
                let Some(check) = check else { return };
                match check.link() {
                    Some(url) => self.change_open_link(url, &host),
                    None => self.toast(check.name.clone(), "This check has no address to open.", false, None),
                }
            }
            Item::Commit(i) => {
                let Some(sha) = self.changes.get(id).and_then(|v| v.all_ref().commits.list.get(i)).map(|c| c.sha.clone()) else { return };
                // Review first: the commit's own view takes the mode it finds.
                self.change_mode(Mode::Review, tx);
                if let Err(message) = self.change_pick_source(id, super::commits::Pick::Commit(sha), tx) {
                    self.change_mode(Mode::Overview, tx);
                    self.toast("Commits", message, false, None);
                }
            }
        }
    }

    /// A press on a row of the page: the cursor goes to it, and it acts.
    pub fn overview_press(&mut self, id: &str, item: Item, tx: &mut Tx) {
        if let Some(v) = self.changes.get_mut(id) {
            v.overview.cursor = Some(item);
        }
        self.overview_do(id, item, tx);
    }

    /// Opens an address from the forge's text, if it may be: `https://`, and then whatever host it is on (its whole address was in the tooltip).
    pub fn change_open_link(&mut self, url: &str, host: &str) {
        match open_rule(url, host) {
            Open::Refused => self.toast("Link not opened", format!("{url} is not an https address, so it is not opened."), false, None),
            Open::Origin | Open::Https => open_url(url),
        }
    }
}

impl ChangeView {
    /// The first commit's subject and body: what a change with no request is titled and described by.
    pub fn first_commit(&self) -> Option<(&str, &str)> {
        self.all_ref().change.as_ref().and_then(|c| c.commits.first()).map(|c| (c.subject.as_str(), c.body.as_str()))
    }

    /// The commits as rows of the page: the picker's own entries without "All changes" and the snapshot sources (which are not commits).
    pub fn overview_commits(&self, now_ms: u64) -> Vec<commitpick::Entry> {
        commitpick::entries(self, now_ms).into_iter().skip(1).filter(|e| super::since::kind_of_id(&e.id).is_none()).collect()
    }
}
