//! The command palette's list, without the window: the entries it can run (`Entry`, `Pick`), the list of them kept between frames (`List`, with the ranking of what is typed: OpenCode's
//! `fuzzysort`, narrowed from the query before it), the rows as listed (`visible`) and the lines they make (`Rows`, found once and kept while the list, the query and the recent
//! commands are the same). The window makes the entries (`app/src/views/palette.rs`) and draws the rows.

use opencode_search::fuzzysort::{self, Target};
use crate::agent_mark::AgentState;
use opencode_ui::popover::{self, LIST};

/// What choosing an entry does.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    /// An action string (`pane.split:right`).
    Action(String),
    Space(String),
    Tab(String),
    Agent(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    /// The group it belongs to ("Command", "Space", "Tab", "Agent").
    pub kind: &'static str,
    /// What a command does in a few plain words (`palette_about`), shown on the lit row; empty where its name says it, and for the rest.
    pub about: &'static str,
    pub pick: Pick,
}

/// The entries as one moment of the window made them, and what ranking them has found so far (the window's `entries` makes one and keeps it while nothing it lists changes).
pub struct List {
    entries: Vec<Entry>,
    /// Where the entries of the window's own spaces, tabs and agents are, and the stress scene's extra commands the list was made with: what `entries` compares the next frame to.
    live: std::ops::Range<usize>,
    extra: usize,
    /// The titles as the matcher keeps them (lower-cased, split into words): made once for a list, not on each keystroke.
    targets: std::cell::OnceCell<Vec<[Target; 1]>>,
    /// The queries ranked on the way to the last one, each the start of the next (`g`, `go`, `go t`): what they matched and how it ranked.
    chain: std::cell::RefCell<Vec<Ranked>>,
}

/// One query ranked: what it matched (in the entries' order, to rank the next from) and the ranking.
struct Ranked {
    query: String,
    matched: Vec<usize>,
    found: Vec<usize>,
}

impl std::ops::Deref for List {
    type Target = [Entry];
    fn deref(&self) -> &[Entry] {
        &self.entries
    }
}

impl List {
    /// A list of `entries`, of which `live` are the window's own spaces, tabs and agents, made with `extra` stress-scene commands.
    pub fn new(entries: Vec<Entry>, live: std::ops::Range<usize>, extra: usize) -> List {
        List { entries, live, extra, targets: std::cell::OnceCell::new(), chain: std::cell::RefCell::new(Vec::new()) }
    }

    /// Whether the list was made from these window entries and this count: nothing it lists has changed since.
    pub fn made_from(&self, live: &[Entry], extra: usize) -> bool {
        self.extra == extra && self.entries[self.live.clone()] == *live
    }

    /// The full ranking of `query`, every entry and no memory of an earlier query: what `filter` must give.
    pub fn rank_all(&self, query: &str) -> Vec<usize> {
        rank(self.targets(), query.trim(), None)
    }

    fn targets(&self) -> &[[Target; 1]] {
        self.targets.get_or_init(|| self.entries.iter().map(|e| [Target::new(&e.title)]).collect())
    }

    /// The entries matching `query`, best first (the table's order for an empty query): OpenCode's fuzzysort over the titles. A query that goes on from one ranked before (one more
    /// letter typed) can only match what that one matched, so it ranks those and not every entry; one that goes back to one ranked before (a letter deleted) is that answer. A query
    /// that is neither (cleared, or changed in the middle) ranks everything again. The answer is the same each way (`rank`).
    pub fn filter(&self, query: &str) -> Vec<usize> {
        let query = query.trim();
        let mut chain = self.chain.borrow_mut();
        if query.is_empty() {
            chain.clear();
            return (0..self.entries.len()).collect();
        }
        // fuzzysort splits a query into words at any white space but takes it for one word with letters to match unless it holds an ASCII space: "go\u{a0}to" finds nothing a
        // "go\u{a0}to s" does, so a query with another kind of white space is not one to narrow from or to (it is rare: a paste).
        if query.chars().any(|c| c != ' ' && (c.is_whitespace() || c == '\u{feff}')) {
            return rank(self.targets(), query, None);
        }
        while chain.last().is_some_and(|r| !query.starts_with(r.query.as_str())) {
            chain.pop();
        }
        if let Some(same) = chain.last().filter(|r| r.query == query) {
            return same.found.clone();
        }
        let found = rank(self.targets(), query, chain.last().map(|r| r.matched.as_slice()));
        let mut matched = found.clone();
        matched.sort_unstable();
        chain.push(Ranked { query: query.to_owned(), matched, found: found.clone() });
        found
    }
}

/// Ranks the entries `among` (indices in ascending order; all of them for `None`) for a trimmed, non-empty `query`. `fuzzysort::go` scores each entry by itself and puts
/// the ones it keeps in a heap in the order it is given them, so the same entries in the same order give the same ranking whatever else was left out: handing it the
/// matches of an earlier query in ascending order is the full ranking, as long as the query's matches are among them, which holds for a query that starts with that one
/// (each of its words, whole or as a prefix of a longer one, is found in the title as letters in order, and so is the shorter query's; `List::filter` leaves out the one kind of
/// query where that is not so).
fn rank(targets: &[[Target; 1]], query: &str, among: Option<&[usize]>) -> Vec<usize> {
    match among {
        None => {
            let objects: Vec<&[Target]> = targets.iter().map(|t| t.as_slice()).collect();
            fuzzysort::go(query, &objects)
        }
        Some(ids) => {
            let objects: Vec<&[Target]> = ids.iter().map(|&i| targets[i].as_slice()).collect();
            fuzzysort::go(query, &objects).into_iter().map(|k| ids[k]).collect()
        }
    }
}

/// The group an entry is listed under.
fn group_of(kind: &str) -> &'static str {
    match kind {
        "Command" => "Commands",
        "Space" => "Spaces",
        "Tab" => "Tabs",
        "Setting" => "Settings",
        "Automations" => "Automations",
        _ => "Agents",
    }
}

/// One listed row: the entry it is, and the group it is listed under.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub group: &'static str,
    pub entry: usize,
}

/// Commands that end, rename or reorder something: found by typing, and listed after the others while nothing is typed.
const LAST: [&str; 10] = ["space.close", "space.rename", "space.shift:up", "space.shift:down", "tab.close", "tab.close_others", "tab.rename", "tab.settle", "tab.unsettle", "pane.close"];

/// Where a command stands while nothing is typed: those of the panel in front (`place`, the start of their actions: `change.`) first, then the table's, then [`LAST`].
fn standing(entry: &Entry, place: &str) -> u8 {
    match &entry.pick {
        Pick::Action(a) if entry.kind == "Command" && !place.is_empty() && a.starts_with(place) => 0,
        Pick::Action(a) if LAST.contains(&a.as_str()) => 2,
        _ => 1,
    }
}

/// The rows as listed. Typed: the matches, best first, grouped by the group of the best match of each and ranked within it. Empty: the agents that wait for the person ("Needs you"),
/// "Recent" (the commands last run, newest first, that are still commands), then each group in the table's order, the commands by [`standing`].
pub fn visible(entries: &List, query: &str, recent: &[String], place: &str) -> Vec<Shown> {
    let typed = !query.trim().is_empty();
    let mut rows: Vec<Shown> = Vec::new();
    if !typed {
        let blocked = AgentState::NeedsYou.words();
        rows.extend((0..entries.len()).filter(|i| entries[*i].kind == "Agent" && entries[*i].about == blocked).map(|entry| Shown { group: "Needs you", entry }));
        for action in recent {
            if let Some(entry) = entries.iter().position(|e| matches!(&e.pick, Pick::Action(a) if a == action)) {
                rows.push(Shown { group: "Recent", entry });
            }
        }
    }
    let mut found = entries.filter(query);
    if !typed {
        found.sort_by_key(|i| standing(&entries[*i], place));
    }
    for entry in found {
        // The settings' rows are found by typing; an empty palette lists the commands, not forty rows of the page.
        if !typed && entries[entry].kind == "Setting" {
            continue;
        }
        let kept = !typed && rows.iter().any(|r| matches!(r.group, "Recent" | "Needs you") && r.entry == entry);
        if !kept {
            rows.push(Shown { group: group_of(entries[entry].kind), entry });
        }
    }
    // A group's rows together, the groups in the order their best row came.
    let mut order: Vec<&'static str> = Vec::new();
    for r in &rows {
        if !order.contains(&r.group) {
            order.push(r.group);
        }
    }
    rows.sort_by_key(|r| order.iter().position(|g| *g == r.group));
    rows
}

/// One line of the list: a group's title, or the row `shown[n]`.
#[derive(Clone, Copy)]
pub enum Line {
    Head(&'static str),
    Row(usize),
}

/// What the palette lists for a query: the entries, the rows as listed and the lines they make, found once and kept while none of the four (the entries, the query, the recent commands, the panel in front) changes.
/// Ranking every entry takes a few milliseconds when there are thousands, and nothing about a frame (a toast, a status, a hover) changes the answer. The entries are the list the rows were
/// made from (`all`, the one `entries` keeps): a row's index is an index into it, the pick of the row that is run is read from it, and it is what the cache is compared to by identity.
pub struct Rows {
    pub all: std::rc::Rc<List>,
    /// The trimmed query and the recent commands the rows were made for.
    query: String,
    recent: Vec<String>,
    place: &'static str,
    pub shown: Vec<Shown>,
    pub lines: Vec<Line>,
    /// The height of the list with every line in.
    pub height: f32,
    /// Changes whenever the lines' keys do (a new number for every set of rows made), so layout does not ask for each row's key again.
    pub version: u64,
}

thread_local! {
    static ROWS: std::cell::RefCell<Option<std::rc::Rc<Rows>>> = const { std::cell::RefCell::new(None) };
    static ROWS_MADE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub fn rows_for(all: std::rc::Rc<List>, query: &str, recent: &[String], place: &'static str) -> std::rc::Rc<Rows> {
    let query = query.trim();
    if let Some(kept) = ROWS.with_borrow(|r| r.as_ref().filter(|k| std::rc::Rc::ptr_eq(&k.all, &all) && k.query == query && k.recent == recent && k.place == place).cloned()) {
        return kept;
    }
    let shown = visible(&all, query, recent, place);
    let mut lines = Vec::with_capacity(shown.len() + 4);
    let mut group = "";
    let mut height = 2.0 * LIST.inset;
    for (n, r) in shown.iter().enumerate() {
        if r.group != group {
            group = r.group;
            let top = if lines.is_empty() { (LIST.head - LIST.inset).max(0.0) } else { LIST.head };
            height += top + popover::HEADER_H + if lines.is_empty() { 0.0 } else { LIST.row_gap };
            lines.push(Line::Head(r.group));
        }
        height += LIST.row_h + if lines.is_empty() { 0.0 } else { LIST.row_gap };
        lines.push(Line::Row(n));
    }
    let version = ROWS_MADE.replace(ROWS_MADE.get() + 1);
    let rows = std::rc::Rc::new(Rows { all, query: query.to_owned(), recent: recent.to_vec(), place, shown, lines, height, version });
    ROWS.with_borrow_mut(|r| *r = Some(rows.clone()));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str) -> Entry {
        Entry { title: title.into(), kind: "Command", about: "", pick: Pick::Action(title.into()) }
    }

    fn names<'a>(entries: &'a [Entry], q: &str) -> Vec<&'a str> {
        List::new(entries.to_vec(), 0..0, 0).filter(q).into_iter().map(|i| entries[i].title.as_str()).collect()
    }

    // The order is `opencode-search`'s `fuzzysort` (fuzzysort 3.0.2: a match is scored by where its letters fall and how much of the title is left over, half of the
    // extra length counts against it), so each expectation below was worked out from that scoring, and says where it differs from the old table-order scorer.
    #[test]
    fn prefixes_beat_word_starts_beat_substrings_beat_letters_in_order() {
        let entries = [entry("Close pane"), entry("Split right"), entry("New space"), entry("Zoom pane"), entry("Settings")];
        // Both "Split right" and "New space" hold "sp" at the start of a word, and fuzzysort puts the shorter title first, so "New space" now comes before "Split right"
        // (the old scorer put every prefix of the whole title before every word start). Either way, a person typing "sp" gets the two commands that have a word
        // beginning with it, one row apart, and the one that only holds the letters in order ("Close pane") is below both.
        assert_eq!(names(&entries, "sp"), ["New space", "Split right", "Close pane"], "word starts before letters in order, the shorter title first");
        // The same, with "pane": both end in it at a word start, and the shorter title ("Zoom pane") is first; the old table order had `Close pane` first.
        assert_eq!(names(&entries, "pane"), ["Zoom pane", "Close pane"]);
        assert_eq!(names(&entries, "ttin"), ["Settings"], "inside a word");
        assert_eq!(names(&entries, "zp"), ["Zoom pane"], "letters in order");
        assert_eq!(names(&entries, "xyz"), Vec::<&str>::new());
        assert_eq!(names(&entries, ""), ["Close pane", "Split right", "New space", "Zoom pane", "Settings"], "an empty query lists everything in the table's order");
    }

    #[test]
    fn the_exact_title_is_first_then_titles_that_begin_with_it_then_the_ones_that_only_contain_it() {
        assert_eq!(names(&[entry("Open settings"), entry("Settings page"), entry("Settings")], "settings"), ["Settings", "Settings page", "Open settings"]);
        assert_eq!(names(&[entry("Open settings"), entry("Settings page"), entry("Settings")], "SETTINGS "), ["Settings", "Settings page", "Open settings"], "case and the edges do not matter");
    }
}
