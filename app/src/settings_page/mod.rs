//! Settings, a page of the main window in OpenCode's pattern (`features/settings`: a page that takes the window's body, a rail of sections with a search that
//! finds rows across all of them, each section a column of titled cards of rows with the control at the right). It opens from `cmd-,` (`app.settings`) and the
//! sidebar's Settings row, replaces the panes under the tab strip (the sidebar folds to its rail), and Escape, "Back to app" or pressing any tab or space returns.
//! Every row edits `settings.json` through [`Rundr::settings_changed`]: written at once, applied at once, as the rows of the separate Settings window did.
//!
//! A row is an [`Entry`]: its element key, the section and card it is in, its words (what the search looks in), the `Settings` fields it edits (the parity
//! test reads that every field of `Settings` has a row) and a function that builds it. The sections are in files of their own; the shortcut editor's model is
//! `keyedit`, its page is `shortcuts`.

pub mod lit;
pub mod recorder;
pub mod reveal;
pub mod scroll;
mod cards;
mod narrow;
mod appearance;
pub(crate) mod automations;
mod changes;
mod files;
pub mod machines;
pub mod models;
mod notifications;
mod open_in;
mod requests;
pub mod rows;
pub mod shortcuts;
mod terminal;
#[cfg(test)]
mod tests;
pub(crate) mod themes;
mod tools;
mod walkthrough;

pub use models::Offer;

use crate::settings::Settings;
use crate::state::Rundr;
use rune::{Cx, El, KeyEvent, TextEdit, Tx, col, icon, row, text};
use rune_kit::{ComboboxState, Kit, TextInput};
use rune_theme_opencode::icons as ic;

/// The sections of the rail, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Appearance,
    Terminal,
    Changes,
    Files,
    Requests,
    Walkthrough,
    Notifications,
    Automations,
    Shortcuts,
    Machines,
    Developer,
}

impl Section {
    pub const ALL: [Section; 11] = [Section::Appearance, Section::Terminal, Section::Changes, Section::Files, Section::Requests, Section::Walkthrough, Section::Notifications, Section::Automations, Section::Shortcuts, Section::Machines, Section::Developer];

    /// The name the rail, the keys and `app.settings:<section>` use.
    pub fn id(self) -> &'static str {
        match self {
            Section::Appearance => "appearance",
            Section::Terminal => "terminal",
            Section::Changes => "changes",
            Section::Files => "files",
            Section::Requests => "requests",
            Section::Walkthrough => "walkthrough",
            Section::Notifications => "notifications",
            Section::Automations => "automations",
            Section::Shortcuts => "shortcuts",
            Section::Machines => "machines",
            Section::Developer => "developer",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Section::Appearance => "Appearance",
            Section::Terminal => "Terminal",
            Section::Changes => "Changes",
            Section::Files => "Files",
            Section::Requests => "Requests",
            Section::Walkthrough => "Walkthrough",
            Section::Notifications => "Notifications",
            Section::Automations => "Automations",
            Section::Shortcuts => "Shortcuts",
            Section::Machines => "Machines",
            Section::Developer => "Developer",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Section::Appearance => "Customize theme, accent, zoom and fonts",
            Section::Terminal => "How a terminal draws its text and background",
            Section::Changes => "How the Changes view draws a diff and a walkthrough",
            Section::Files => "What the Files pane lists, and how it opens and wraps a file",
            Section::Requests => "GitLab merge requests and GitHub pull requests",
            Section::Walkthrough => "Which model writes walkthroughs, your instructions and the narration",
            Section::Notifications => "What rundr tells you about, and how",
            Section::Automations => "Run automations, what they may do, and what they are limited to",
            Section::Shortcuts => "Customize shortcuts for every command, in the window and in the Changes view",
            Section::Machines => "This computer and the machines you reach over ssh",
            Section::Developer => "Aids for debugging the window itself: off unless you are chasing a glitch",
        }
    }

    fn icon(self) -> &'static rune::Icon {
        match self {
            Section::Appearance => &ic::APPEARANCE,
            Section::Terminal => &ic::TERMINAL,
            Section::Changes => &ic::REVIEW,
            Section::Files => &ic::FILETREE,
            Section::Requests => &ic::LINK,
            Section::Walkthrough => &ic::MODELS,
            Section::Notifications => &ic::NOTIFICATIONS,
            Section::Automations => &ic::TASK,
            Section::Shortcuts => &ic::KEYBOARD,
            Section::Machines => &ic::SERVER,
            Section::Developer => &ic::CODE_SLASH,
        }
    }

    /// What `app.settings:<name>` opens: a section by its id, or one of the card keys that other parts of the app point at (`walkthrough-model`, which "Choose
    /// model…" scrolls to), with the key to scroll to.
    pub fn locate(name: &str) -> Option<(Section, Option<String>)> {
        if let Some(section) = Section::ALL.iter().find(|s| s.id() == name) {
            return Some((*section, None));
        }
        // One row by its element key (`app.settings:accent`).
        if let Some(entry) = registry().into_iter().find(|e| e.key == name) {
            return Some((entry.section, Some(name.to_owned())));
        }
        Section::ALL.iter().find_map(|s| name.strip_prefix(s.id()).filter(|rest| rest.starts_with('-')).map(|_| (*s, Some(name.to_owned()))))
    }
}

/// One row (or the few rows of one setting) of the page.
pub struct Entry {
    /// The element key of its row, or of its first.
    pub key: &'static str,
    pub section: Section,
    /// The card it is in; the card's title is this.
    pub group: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
    /// The `Settings` fields it edits, by their name in `settings.json`.
    pub fields: &'static [&'static str],
    /// More words the search finds it by.
    pub find: &'static str,
    /// Whether it is there on this platform (the narration rows are the Mac's).
    pub shown: fn() -> bool,
    pub build: fn(&Rundr, &Kit, &mut Vec<El>) -> Vec<El>,
}

pub fn always() -> bool {
    true
}

/// Every entry, in the page's order.
pub fn registry() -> Vec<&'static Entry> {
    [appearance::ENTRIES, terminal::ENTRIES, open_in::ENTRIES, changes::ENTRIES, files::ENTRIES, requests::ENTRIES, walkthrough::ENTRIES, notifications::ENTRIES, automations::ENTRIES, machines::ENTRIES, tools::ENTRIES].into_iter().flatten().collect()
}

/// What the page keeps: where it is, what is typed into its fields, what the model chooser read.
pub struct Page {
    pub open: bool,
    pub section: Section,
    pub search: TextEdit,
    pub font: TextEdit,
    /// Claude Code's model alias (`explain_model` while Claude Code is what makes walkthroughs).
    pub alias: TextEdit,
    /// The names of `explain_env`, as typed: separated by commas.
    pub env_input: TextEdit,
    /// The text of `explain_instructions`, as typed.
    pub instructions: TextEdit,
    /// The person's own kind rules, a line each.
    pub kinds: TextEdit,
    /// The command typed for "Open in" (`open_in_custom`), and its editor chooser.
    pub open_in_custom: TextEdit,
    pub open_in_box: ComboboxState,
    pub theme_search: TextEdit,
    /// What omp and claude offer, read off the UI thread each time the page opens (`models`).
    pub offer: Offer,
    pub offer_id: u64,
    pub provider_box: ComboboxState,
    pub model_box: ComboboxState,
    /// The voices installed on this computer, read each time the page opens.
    pub voices: Vec<crate::speech::Voice>,
    pub voice_language: String,
    pub voice_box: ComboboxState,
    pub shortcuts: shortcuts::State,
    /// The row a search or the palette opened, while it is lit and fading (`lit`), and the scroll the page owes it (`scroll`).
    pub lit: lit::State,
    pub scroll: scroll::State,
}

impl Default for Page {
    fn default() -> Self {
        Page {
            open: false,
            section: Section::Appearance,
            search: TextEdit::new(""),
            font: TextEdit::new(""),
            alias: TextEdit::new(""),
            env_input: TextEdit::new(""),
            instructions: TextEdit::new(""),
            kinds: TextEdit::new(""),
            open_in_custom: TextEdit::new(""),
            open_in_box: ComboboxState::default(),
            theme_search: TextEdit::new(""),
            offer: Offer::NotAsked,
            offer_id: 0,
            provider_box: ComboboxState::default(),
            model_box: ComboboxState::default(),
            voices: Vec::new(),
            voice_language: String::new(),
            voice_box: ComboboxState::default(),
            shortcuts: shortcuts::State::default(),
            lit: lit::State::Idle,
            scroll: scroll::State::None,
        }
    }
}

impl Page {
    /// Puts what the settings say into the fields that hold text, where it is not what they hold.
    pub fn sync_edits(&mut self, s: &Settings) {
        if self.font.text.trim() != s.font {
            self.font = TextEdit::new(s.font.clone());
        }
        if self.alias.text.trim() != s.claude_alias() {
            self.alias = TextEdit::new(s.claude_alias().to_owned());
        }
        if crate::settings::env_names_from_text(&self.env_input.text) != s.explain_env {
            self.env_input = TextEdit::new(crate::settings::env_names_text(&s.explain_env));
        }
        if self.instructions.text != s.explain_instructions {
            self.instructions = TextEdit::new(s.explain_instructions.clone());
        }
        if changes::rules_from_text(&self.kinds.text) != s.change_kinds {
            self.kinds = TextEdit::new(changes::rules_text(&s.change_kinds));
        }
        if self.open_in_custom.text.trim() != s.open_in_custom {
            self.open_in_custom = TextEdit::new(s.open_in_custom.clone());
        }
    }
}

impl Rundr {
    pub fn settings_open(&self) -> bool {
        self.page.open
    }

    /// Opens the page, at a section (`app.settings:walkthrough-model`: which provider and model make walkthroughs): with what omp and claude offer read again.
    pub fn open_settings(&mut self, section: Option<&str>) {
        self.close_autos();
        self.page.open = true;
        self.page.sync_edits(&self.settings);
        self.page.voices = crate::speech::voices();
        self.page.voice_language = crate::speech::narration_language(&crate::speech::system_language());
        self.page.shortcuts.leave();
        self.page.shortcuts.editor = None;
        self.begin_offer();
        // A reveal or a scroll asked for before is not wanted now.
        lit::step(&mut self.page.lit, lit::Event::Leave);
        scroll::step(&mut self.page.scroll, scroll::Event::Leave);
        if let Some((section, scroll)) = section.and_then(Section::locate) {
            self.page.section = section;
            self.page.search = TextEdit::new("");
            if let Some(key) = scroll {
                scroll::step(&mut self.page.scroll, scroll::Event::To(key.clone()));
                if registry().iter().any(|e| e.key == key) {
                    self.reveal_setting(&key);
                }
            }
        }
        // Whatever is fixed in there (a login, a model) is met when the page closes: what will be used is found again.
        self.forget_walk_plan();
    }

    /// Back to the app.
    pub fn close_settings(&mut self) {
        if self.page.open {
            self.page.open = false;
            lit::step(&mut self.page.lit, lit::Event::Leave);
            scroll::step(&mut self.page.scroll, scroll::Event::Leave);
            self.page.shortcuts.leave();
            self.page.search = TextEdit::new("");
            self.forget_walk_plan();
        }
    }

    /// What follows a change to `self.settings` made on the page: it is put in range, written, and applied to the window as a reload of the file would.
    pub fn settings_changed(&mut self) {
        self.settings = self.settings.clone().clamped();
        crate::theme::apply(&self.settings);
        self.write_settings();
        self.change_apply_options();
        self.instructions_read_all();
    }

    /// A key while the page is open: true when it was taken. Recording a shortcut takes every key; Escape leaves the page (after clearing a search).
    pub fn settings_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if !self.page.open {
            return false;
        }
        if shortcuts::key(self, ev, tx) {
            return true;
        }
        // Enter in the search opens the first row it found: its page, scrolled to it and lit.
        if ev.key == rune::Key::Enter && ev.mods == rune::Mods::default() && self.page.search.focused && !self.page.search.text.trim().is_empty() {
            let query = self.page.search.text.trim().to_owned();
            return self.reveal_hit(&query, None);
        }
        if ev.key == rune::Key::Escape && ev.mods == rune::Mods::default() {
            if !self.page.search.text.is_empty() {
                self.page.search = TextEdit::new("");
            } else if self.page.shortcuts.recorder.says() {
                self.shortcut_event(recorder::Event::Dismiss, tx);
            } else {
                self.close_settings();
            }
            return true;
        }
        false
    }
}

// ---- the page ------------------------------------------------------------------------------------------------------------------------------

/// Whether `entry` is a hit for the words of `query`: every word is in its title, its detail, its card's or section's name, or what it is also found by.
fn matches(entry: &Entry, query: &str) -> bool {
    let hay = format!("{} {} {} {} {} {}", entry.title, entry.detail, entry.group, entry.section.title(), entry.find, entry.fields.join(" ")).to_lowercase();
    query.split_whitespace().all(|w| hay.contains(&w.to_lowercase()))
}

/// The entries of a section that are on this platform.
fn of_section(section: Section) -> Vec<&'static Entry> {
    registry().into_iter().filter(|e| e.section == section && (e.shown)()).collect()
}

/// The key of a card's title: the section's and the card's name (`walkthrough-model`).
fn group_key(section: Section, group: &str) -> String {
    format!("{}-{}", section.id(), group.to_lowercase().replace(' ', "-"))
}

/// The cards of `entries`: each card's title over its rows.
fn cards(s: &Rundr, k: &Kit, layer: &mut Vec<El>, entries: &[&'static Entry], title_with_section: bool) -> Vec<El> {
    let mut out: Vec<El> = Vec::new();
    let mut order: Vec<(Section, &str)> = Vec::new();
    for e in entries {
        if !order.contains(&(e.section, e.group)) {
            order.push((e.section, e.group));
        }
    }
    for (section, group) in order {
        let mut rows: Vec<El> = Vec::new();
        for e in entries.iter().filter(|e| e.section == section && e.group == group) {
            rows.extend(reveal::rows_of(s, k, e, (e.build)(s, k, layer)));
        }
        let title = if title_with_section { format!("{} \u{b7} {group}", section.title()) } else { group.to_owned() };
        out.push(rows::heading(k, group_key(section, group), &title));
        out.push(rows::card(k, format!("{}-card", group_key(section, group)), rows));
    }
    out
}

/// A section's page: its title and description, its cards.
fn section_page(s: &Rundr, k: &Kit, layer: &mut Vec<El>, section: Section) -> Vec<El> {
    let c = &k.c;
    let mut out = vec![
        col()
            .key("settings-header")
            .w_full()
            .gap(4.0)
            .child(text(section.title()).font(k.ty.body_medium).color(c.text_base).key("settings-title"))
            .child(text(section.description()).font(k.ty.ui).color(c.text_muted).wrap().key("settings-description")),
    ];
    if section == Section::Shortcuts {
        out.push(shortcuts::head(s, k));
        out.extend(shortcuts::build(s, k, &s.page.shortcuts.filter.text));
    } else {
        out.extend(cards(s, k, layer, &of_section(section), false));
    }
    out
}

/// What a search over every section finds: the matching rows in their cards, and the commands whose shortcuts match.
fn results(s: &Rundr, k: &Kit, layer: &mut Vec<El>, query: &str) -> Vec<El> {
    let c = &k.c;
    let hits: Vec<&'static Entry> = registry().into_iter().filter(|e| (e.shown)() && matches(e, query)).collect();
    let mut out = vec![
        col()
            .key("settings-header")
            .w_full()
            .gap(4.0)
            .child(text("Search results").font(k.ty.body_medium).color(c.text_base).key("settings-title"))
            .child(text(format!("Settings that match \u{201c}{query}\u{201d}")).font(k.ty.ui).color(c.text_muted).wrap().key("settings-description")),
    ];
    out.extend(cards(s, k, layer, &hits, true));
    let shortcut_rows: Vec<El> = {
        let mut editor = s.page.shortcuts.editor.clone();
        let all = match &mut editor {
            Some(e) => e.rows(),
            None => crate::keyedit::Editor::new(&std::fs::read_to_string(crate::settings::file("keys.json")).unwrap_or_default()).map(|e| e.rows()).unwrap_or_default(),
        };
        all.iter().filter(|r| r.keys.iter().any(|key| key.label.to_lowercase().contains(&query.to_lowercase())) || query.split_whitespace().all(|w| r.title.to_lowercase().contains(&w.to_lowercase()))).take(12).map(|r| shortcuts_row(k, r)).collect()
    };
    if !shortcut_rows.is_empty() {
        out.push(rows::heading(k, "settings-results-shortcuts", "Shortcuts"));
        out.push(rows::card(k, "settings-results-shortcuts-card", shortcut_rows));
    }
    if hits.is_empty() && out.len() == 1 {
        out.push(col().key("settings-none").w_full().py(16.0).child(text(format!("Nothing in Settings matches \u{201c}{query}\u{201d}")).font(k.ty.ui).color(c.text_muted)));
    }
    out
}

/// A command with a shortcut found by the search: its title and keys, read-only (the Shortcuts section edits them).
fn shortcuts_row(k: &Kit, r: &crate::keyedit::Row) -> El {
    let keys = if r.keys.is_empty() { text("Unassigned").font(k.ty.ui).color(k.c.text_muted) } else { text(r.keys.iter().map(|key| key.label.clone()).collect::<Vec<_>>().join(", ")).font(k.ty.ui_medium).color(k.c.text_base) };
    let id = r.id.clone();
    row()
        .key(format!("result-shortcut-{id}"))
        .w_full()
        .min_h(rows::ROW_MIN)
        .px(16.0)
        .py(8.0)
        .gap(16.0)
        .center_y()
        .justify_between()
        .hover(k.c.hover)
        .role("button")
        .label(format!("{}: open in Shortcuts", r.title))
        .on_press(|s: &mut Rundr| {
            s.page.section = Section::Shortcuts;
            s.page.shortcuts.filter = TextEdit::new("");
            s.page.search = TextEdit::new("");
        })
        .child(text(r.title.clone()).font(k.ty.ui).color(k.c.text_base).grow(1.0).shrink().min_w(0.0).truncate())
        .child(keys)
}

/// The search field of the rail, and of the bar of a narrow window.
fn search_field(s: &Rundr, k: &Kit) -> El {
    TextInput::new(&s.page.search)
        .placeholder("Search settings")
        .label("Search settings")
        .leading_icon(&ic::MAGNIFYING_GLASS)
        // As wide as its container leaves it (the kit's field is 280 by default, which is wider than a rail of 200).
        .width(None)
        .on_edit(|s: &mut Rundr| &mut s.page.search)
        .on_key(|_: &mut Rundr, _: &KeyEvent, _: &mut Tx| false)
        .build(k)
        .key("settings-search")
}

/// The rail: Back to app, the search, and a row per section (with how many rows of it the search finds, while there is one).
fn rail(s: &Rundr, k: &Kit, query: &str, width: f32) -> El {
    let c = &k.c;
    let back = row()
        .key("settings-back")
        .role("button")
        .label("Back to app")
        .h(28.0)
        .px(6.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .self_start()
        .hover(c.hover)
        .on_press(|s: &mut Rundr| s.close_settings())
        .child(icon(&ic::ARROW_LEFT, 16.0).color(c.icon_muted))
        .child(text("Back to app").font(k.ty.ui).color(c.text_muted));
    let back = crate::views::tip(back, "Back to app (Escape)");
    let search = search_field(s, k);
    let counts: Vec<usize> = Section::ALL.iter().map(|sec| if query.is_empty() { 0 } else { registry().iter().filter(|e| e.section == *sec && (e.shown)() && matches(e, query)).count() }).collect();
    let mut list = col().key("settings-nav").w_full().gap(2.0);
    for (i, section) in Section::ALL.into_iter().enumerate() {
        let on = query.is_empty() && s.page.section == section;
        let mut item = row()
            .key(format!("settings-nav-{}", section.id()))
            .role("tab")
            .label(section.title())
            .focus_selected(on)
            .w_full()
            .h(28.0)
            .px(6.0)
            .gap(8.0)
            .center_y()
            .radius(6.0)
            .fill(if on { c.layer_02 } else { rune::Color::TRANSPARENT })
            .hover(if on { c.layer_02 } else { c.hover })
            .on_press({
                // While a search shows its counts, a section opens on the first row of it the search found, lit.
                let query = query.to_owned();
                move |s: &mut Rundr| {
                    if !query.is_empty() && s.reveal_hit(&query, Some(section)) {
                        return;
                    }
                    s.page.section = section;
                    s.page.search = TextEdit::new("");
                    s.page.shortcuts.leave();
                }
            })
            .child(icon(section.icon(), 16.0).color(if on { c.icon_base } else { c.icon_muted }))
            .child(text(section.title()).font(k.ty.ui).color(if on { c.text_base } else { c.text_muted }).truncate().grow(1.0));
        if counts[i] > 0 {
            item = item.child(text(counts[i].to_string()).font(k.ty.small).color(c.text_faint).key(format!("settings-nav-{}-count", section.id())));
        }
        list = list.child(item);
    }
    col().key("settings-rail").w(width).h_full().px(12.0).pt(16.0).pb(16.0).gap(14.0).child(back).child(search).child(list)
}

/// The page, in place of the panes: the rail and the section (or the results) beside it.
pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let window = cx.layout_size("kit-root").map_or(1280.0, |size| size[0]);
    let rail_width = if window < 900.0 { 200.0 } else { 240.0 };
    let query = s.page.search.text.trim().to_owned();
    let mut blocks = if query.is_empty() { section_page(s, k, layer, s.page.section) } else { results(s, k, layer, &query) };
    // Where the file on disk is broken the page does not write it.
    let mut foot = col().key("settings-foot").w_full().gap(4.0).pt(4.0);
    foot = foot.child(text(format!("Saved in {}", crate::settings::file("settings.json").display())).font(k.ty.small).color(c.text_faint).wrap());
    if let Some(e) = &s.settings_error {
        foot = foot.child(text(format!("settings.json has a problem and isn't changed from here: {e}")).key("settings-error").font(k.ty.small).color(crate::theme::status(k.dark).blocked).wrap());
    }
    if !s.keys_problems.is_empty() && s.page.section == Section::Shortcuts && query.is_empty() {
        foot = foot.child(text(format!("keys.json: {}", s.keys_problems.join("; "))).key("keys-error").font(k.ty.small).color(crate::theme::status(k.dark).blocked).wrap());
    }
    blocks.push(foot);
    // A key the page was asked to scroll to (`app.settings:walkthrough-model`) once it is laid out (`scroll`).
    if let Some(target) = s.page.scroll.target().map(str::to_owned)
        && cx.layout_size(&target).is_some()
    {
        s.host.post(move |s, tx| {
            for effect in self::scroll::step(&mut s.page.scroll, self::scroll::Event::Laid(target)) {
                let self::scroll::Effect::Center(key) = effect;
                tx.scroll_center(key);
            }
        });
    }
    let narrow = crate::narrow::is(s);
    let column = col().key("settings-column").w_full().max_w(720.0).px(if narrow { 12.0 } else { 24.0 }).pt(24.0).pb(48.0).gap(24.0).children(blocks);
    let scroll = crate::scrolls::area(crate::theme::pal(k.dark), "settings-scroll", crate::scrolls::Cue::Body, col().grow(1.0).h_full().min_w(0.0), row().w_full().justify_center().child(column));
    // A narrow window has no room for the rail beside the page: the bar at the top has its sections as a menu (`narrow`).
    let page = if narrow {
        col().key("settings-page").w_full().h_full().radius(8.0).fill(c.bg_base).clip_rounded(8.0).child(narrow::bar(s, k, !query.is_empty())).child(narrow::search(s, k)).child(scroll)
    } else {
        row().key("settings-page").w_full().h_full().radius(8.0).fill(c.bg_base).clip_rounded(8.0).child(rail(s, k, &query, rail_width)).child(scroll)
    };
    col().key("main").grow(1.0).w_full().min_w(0.0).min_h(0.0).pr(8.0).pb(8.0).fill(c.bg_deep).child(page)
}
