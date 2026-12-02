//! Settings › Changes: how the Changes view draws a diff (style, layout, wrapping, what it hides, the request's discussion), the person's own rules for what
//! kind a file is, and how Walkthrough mode lays a step out. The Diff options menu and the keys change the same settings (`change.option`).

use super::cards::{Pick, Sketch, choice};
use super::rows::{segments, stacked, switch};
use super::{Entry, Section, always};
use crate::settings::{ChangeLayout, ChangeStyle, WalkLayout};
use crate::state::Rundr;
use rune::{El, Key, KeyEvent, Tx};
use rune_kit::{Kit, TextArea};
use rundr_explain::kinds::{Kind, KindRule};

pub const ENTRIES: &[Entry] = &[
    Entry {
        key: "change-style",
        section: Section::Changes,
        group: "Diff",
        title: "Added and removed lines",
        detail: "How the classic Changes view marks them; changed words stay marked",
        fields: &["change_style"],
        find: "diff fill bars classic",
        shown: always,
        build: style,
    },
    Entry {
        key: "change-layout",
        section: Section::Changes,
        group: "Diff",
        title: "Layout",
        detail: "Unified, or split with the old text left and the new right where the diff has room",
        fields: &["change_layout"],
        find: "unified split side by side",
        shown: always,
        build: layout,
    },
    Entry {
        key: "change-wrap",
        section: Section::Changes,
        group: "Diff",
        title: "Wrap long lines",
        detail: "In the classic view: inside the text column, or scroll them sideways",
        fields: &["change_wrap"],
        find: "diff lines scroll",
        shown: always,
        build: wrap,
    },
    Entry {
        key: "change-next-wrap",
        section: Section::Changes,
        group: "Diff",
        title: "Wrap long lines in Next",
        detail: "The Next Changes view's own switch, on as OpenCode's review has it",
        fields: &["change_next_wrap"],
        find: "diff lines scroll",
        shown: always,
        build: next_wrap,
    },
    Entry {
        key: "change-hide-whitespace",
        section: Section::Changes,
        group: "Diff",
        title: "Hide whitespace changes",
        detail: "A display filter: hunk ids, notes and coverage do not change, and those lines are outside the totals while it is on",
        fields: &["change_hide_whitespace"],
        find: "diff space",
        shown: always,
        build: hide_whitespace,
    },
    Entry {
        key: "change-hide-tests",
        section: Section::Changes,
        group: "Diff",
        title: "Hide test files",
        detail: "They stay in every total; a bar at the end says how many are hidden",
        fields: &["change_hide_tests"],
        find: "diff",
        shown: always,
        build: hide_tests,
    },
    Entry {
        key: "change-discussion",
        section: Section::Changes,
        group: "Diff",
        title: "Show the request's discussion",
        detail: "The forge's review threads under the lines they are on, read-only; only for a space that has a request",
        fields: &["change_discussion"],
        find: "comments threads gitlab github",
        shown: always,
        build: discussion,
    },
    Entry {
        key: "change-snapshots",
        section: Section::Changes,
        group: "Sources",
        title: "Remember the working tree for Since",
        detail: "When an agent of a space stops, and when you close or leave the Changes tab, a copy of the changed files is kept in rundr's own folder (never in the repository) so Since the agent last stopped and Since my last look can show what changed after",
        fields: &["change_snapshots"],
        find: "since agent stopped last look snapshot copy",
        shown: always,
        build: snapshots,
    },
    Entry {
        key: "change-kinds",
        section: Section::Changes,
        group: "Kinds of file",
        title: "Your own rules for kinds",
        detail: "One rule a line: a glob, then source, tests, generated, docs or config. The first that matches a path wins and they come before the built-in rules",
        fields: &["change_kinds"],
        find: "glob test generated docs config",
        shown: always,
        build: kinds,
    },
    Entry {
        key: "walk-layout",
        section: Section::Changes,
        group: "Walkthrough",
        title: "Walkthrough layout",
        detail: "Read: a page per step. Play: the player, with its diagram stage, caption band and transport",
        fields: &["walk_layout"],
        find: "read play player",
        shown: always,
        build: walk_layout,
    },
    Entry {
        key: "walk-map",
        section: Section::Changes,
        group: "Walkthrough",
        title: "Open the Map in Read",
        detail: "The Read layout's diagram section is open, not folded",
        fields: &["walk_map"],
        find: "diagram",
        shown: always,
        build: walk_map,
    },
];

fn style(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![segments(k, "change-style", "Added and removed lines", "How the classic Changes view marks them; changed words stay marked", &ChangeStyle::ALL.map(ChangeStyle::label), ChangeStyle::ALL.iter().position(|m| *m == s.settings.change_style), |st, i| {
        st.change_style = ChangeStyle::ALL[i.min(2)];
    })]
}

fn layout(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let picks = ChangeLayout::ALL.into_iter().map(|m| Pick { sketch: if m == ChangeLayout::Split { Sketch::Split } else { Sketch::Unified }, label: m.label(), on: s.settings.change_layout == m }).collect();
    vec![choice(k, "change-layout", "Layout", "Unified, or split with the old text left and the new right where the diff has room", picks, |st, i| {
        st.change_layout = ChangeLayout::ALL[i.min(1)];
    })]
}

fn wrap(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch(k, "change-wrap", "Wrap long lines", "In the classic view: inside the text column, or scroll them sideways", s.settings.change_wrap, |st| st.change_wrap = !st.change_wrap)]
}

fn next_wrap(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch(k, "change-next-wrap", "Wrap long lines in Next", "The Next Changes view's own switch, on as OpenCode's review has it", s.settings.change_next_wrap, |st| st.change_next_wrap = !st.change_next_wrap)]
}

fn hide_whitespace(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch(
        k,
        "change-hide-whitespace",
        "Hide whitespace changes",
        "A display filter: hunk ids, notes and coverage do not change, and those lines are outside the totals while it is on",
        s.settings.change_hide_whitespace,
        |st| st.change_hide_whitespace = !st.change_hide_whitespace,
    )]
}

fn hide_tests(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch(k, "change-hide-tests", "Hide test files", "They stay in every total; a bar at the end says how many are hidden", s.settings.change_hide_tests, |st| st.change_hide_tests = !st.change_hide_tests)]
}

fn discussion(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch(
        k,
        "change-discussion",
        "Show the request's discussion",
        "The forge's review threads under the lines they are on, read-only; only for a space that has a request",
        s.settings.change_discussion,
        |st| st.change_discussion = !st.change_discussion,
    )]
}

fn snapshots(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch(
        k,
        "change-snapshots",
        "Remember the working tree for Since",
        "When an agent of a space stops, and when you close or leave the Changes tab, a copy of the changed files is kept in rundr's own folder (never in the repository) so Since the agent last stopped and Since my last look can show what changed after",
        s.settings.change_snapshots,
        |st| st.change_snapshots = !st.change_snapshots,
    )]
}

fn walk_layout(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let picks = WalkLayout::ALL.into_iter().map(|m| Pick { sketch: if m == WalkLayout::Play { Sketch::Play } else { Sketch::Read }, label: m.label(), on: s.settings.walk_layout == m }).collect();
    vec![choice(
        k,
        "walk-layout",
        "Walkthrough layout",
        "Read: a page per step. Play: the player, with its diagram stage, caption band and transport",
        picks,
        |st, i| st.walk_layout = WalkLayout::ALL[i.min(1)],
    )]
}

fn walk_map(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch(k, "walk-map", "Open the Map in Read", "The Read layout's diagram section is open, not folded", s.settings.walk_map, |st| st.walk_map = !st.walk_map)]
}

/// The person's kind rules as the field holds them: one a line, the glob and then the kind.
pub fn rules_text(rules: &[KindRule]) -> String {
    rules.iter().map(|r| format!("{} {}", r.glob, r.kind.word())).collect::<Vec<_>>().join("\n")
}

/// The rules a field's text says: a line is a glob and, as its last word, a kind; a line that is not is left out.
pub fn rules_from_text(text: &str) -> Vec<KindRule> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let (glob, kind) = line.rsplit_once(char::is_whitespace)?;
            Some(KindRule { glob: glob.trim().to_owned(), kind: Kind::parse(kind.trim())? })
        })
        .collect()
}

fn kinds(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let field = TextArea::new(&s.page.kinds)
        .placeholder("legacy/ docs\n*.snap generated")
        .label("Your own rules for kinds of file")
        .width(None)
        .auto_grow(3, 8)
        .on_edit(|s: &mut Rundr| &mut s.page.kinds)
        .on_key(|s: &mut Rundr, ev: &KeyEvent, _tx: &mut Tx| match ev.key {
            Key::Enter if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.logo && !ev.mods.shift && !ev.mods.alt => {
                s.page.kinds.insert("\n");
                s.settings.change_kinds = rules_from_text(&s.page.kinds.text);
                s.settings_changed();
                true
            }
            _ => false,
        })
        .on_change(|s: &mut Rundr, _tx: &mut Tx| {
            s.settings.change_kinds = rules_from_text(&s.page.kinds.text);
            s.settings_changed();
        })
        .build(k)
        .key("change-kinds-input");
    vec![stacked(k, "change-kinds", "Your own rules for kinds", "One rule a line: a glob, then source, tests, generated, docs or config. The first that matches a path wins and they come before the built-in rules", field)]
}
