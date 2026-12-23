//! Settings, a page of the main window in OpenCode's pattern (`features/settings`: a page that takes the window's body, a rail of sections with a search that
//! finds rows across all of them, each section a column of titled cards of rows with the control at the right). It opens from `cmd-,` (`app.settings`) and the
//! sidebar's Settings row, replaces the panes under the tab strip (the sidebar folds to its rail), and Escape, "Back to app" or pressing any tab or space returns.
//! Every row edits `settings.json` through [`Rundr::settings_changed`]: written at once, applied at once, as the rows of the separate Settings window did.
//!
//! A row is an [`Entry`]: its element key, the section and card it is in, its words (what the search looks in), the `Settings` fields it edits (the parity
//! test reads that every field of `Settings` has a row) and a function that builds it. The sections are in files of their own; the shortcut editor's model is
//! `keyedit`, its page is `shortcuts`.

#![forbid(unsafe_code)]

pub mod lit;
pub mod reveal;
pub mod scroll;
pub mod cards;
pub mod narrow;
pub mod appearance;
pub mod changes;
pub mod files;
pub mod machines;
pub mod notifications;
pub mod requests;
pub mod rows;
pub mod rebind;
pub mod shortcuts;

pub use reveal::*;
pub use shortcuts::*;
pub mod colours;
pub mod terminal;
pub mod themes;

use opencode_ui::popup::PopupHost;
use rundr_settings::{Settings, SettingsHost};
use rundr_ui::dialog::DialogHost;
use rundr_ui::window::Commands;
use opencode_ui::popup::Menu;
use rundr_settings::keys::Keymap;
use opencode_ui::focus::FocusExt as _;
use rune::{Cx, El, KeyEvent, TextEdit, Tx, col, el, icon, row, text};
use rundr_ui::page as pages;
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;
use rundr_ui::card;

/// What a menu's pick does once a row is chosen (or the menu closed).
pub type Pick<H> = Box<dyn FnOnce(&mut H, Option<&str>, &mut Tx)>;

/// What a later turn of the window does: the window's thread runs it.
pub type Later<H> = Box<dyn FnOnce(&mut H, &mut Tx) + Send>;

/// What the page asks of the window: its own state, the settings ([`SettingsHost`]), what the window does when the page opens and closes, the machines it lists, the keys it edits
/// and the few facts of the window around it.
pub trait PageHost: SettingsHost + DialogHost + Commands + Sized {
    /// What the window keeps in the page for the sections of its own.
    type App: Default + 'static;

    /// The page's state, which the window owns.
    fn page(&self) -> &Page<Self::App>;

    fn page_mut(&mut self) -> &mut Page<Self::App>;

    /// The Automations page leaves when this one opens (one page is in front).
    fn leave_other_pages(&mut self);

    /// The page opened: the window reads what its own sections show (what omp and claude offer, the narration voices) and puts what the settings say into its own fields.
    fn page_opened(&mut self);

    /// A walkthrough plan that was fixed (a login, a model) is met again when the page opens or closes: what will be used is found again.
    fn forget_walk_plan(&mut self);

    /// The window is the narrow one (the page shows a bar in place of the rail).
    fn is_narrow(&self) -> bool;

    /// A scene or a test runs: nothing is moved aside on the disk.
    fn headless(&self) -> bool;


    /// Opens a drawn menu under the element keyed `anchor`; the pick runs when a row is chosen or the menu closes. Whether the menu under `anchor` is open.
    fn show_menu(&mut self, menu: Menu, anchor: &str, tx: &mut Tx, pick: Pick<Self>);

    fn menu_open_at(&self, anchor: &str) -> bool;

    /// Runs `later` on the window's thread, at the next turn.
    fn post(&self, later: Later<Self>);

    /// The machines the Machines section lists: this computer first, then the others.
    fn machines(&self) -> Vec<machines::Machine>;

    /// Why `settings.json` is not written from here (it does not read), if it does not.
    fn settings_error(&self) -> Option<&str>;

    /// What is wrong with the person's `keys.json`, as the window last read it.
    fn keys_problems(&self) -> &[String];

    /// The keys the shortcut editor made the window's: the keymap, what is wrong with the file, and the file's time (so that the window does not read its own write again).
    fn set_keys(&mut self, keymap: Keymap, problems: Vec<String>, stamp: Option<std::time::SystemTime>);

    /// A colour theme chosen on the page: it is saved and applied to the whole window.
    fn choose_color_theme(&mut self, id: &str);

    /// The Test button of a notification kind: sends a sample, with its sound where the kind has one.
    fn alert_test(&mut self, kind: rundr_settings::alerts::Kind);
}

/// What the page's views are generic over: the window's state, which the drawn menus of `opencode-ui` also ask for, and the window's own rows: the page lists its entries in
/// order, the window's own (the ones that need the open-in menu, the narration voices, the agents' models) among them.
pub trait PageView: PageHost + PopupHost + Sized + 'static {
    /// Every entry, in the page's order.
    fn registry() -> Vec<Entry<Self>>;
}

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
    Updates,
    Developer,
}

impl Section {
    pub const ALL: [Section; 12] = [Section::Appearance, Section::Terminal, Section::Changes, Section::Files, Section::Requests, Section::Walkthrough, Section::Notifications, Section::Automations, Section::Shortcuts, Section::Machines, Section::Updates, Section::Developer];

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
            Section::Updates => "updates",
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
            Section::Updates => "Updates",
            Section::Developer => "Developer",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Section::Appearance => "Customise the theme, accent, zoom and fonts",
            Section::Terminal => "How a terminal draws its text and background",
            Section::Changes => "How the Changes view draws a diff and a walkthrough",
            Section::Files => "What the Files pane lists, and how it opens and wraps a file",
            Section::Requests => "GitLab merge requests and GitHub pull requests",
            Section::Walkthrough => "Which model writes walkthroughs, your instructions and the narration",
            Section::Notifications => "What rundr tells you about, and how",
            Section::Automations => "Run automations, what they may do, and what they are limited to",
            Section::Shortcuts => "Customise the shortcut of every command",
            Section::Machines => "This computer and the machines you reach over ssh",
            Section::Updates => "Which version this is, and how a newer one gets here",
            Section::Developer => "Aids for debugging the window itself: off unless you are chasing a glitch",
        }
    }

    fn icon(self) -> &'static rune::Icon {
        match self {
            Section::Appearance => &ic::APPEARANCE,
            Section::Terminal => &ic::TERMINAL,
            Section::Changes => &ic::REVIEW,
            Section::Files => &ic::FILETREE,
            Section::Requests => &ic::BRANCH,
            Section::Walkthrough => &ic::MODELS,
            Section::Notifications => &ic::NOTIFICATIONS,
            Section::Automations => &rundr_ui::icons::CLOCK,
            Section::Shortcuts => &ic::KEYBOARD,
            Section::Machines => &ic::SERVER,
            Section::Updates => &rundr_ui::icons::UPDATE,
            Section::Developer => &ic::CODE,
        }
    }

    /// What `app.settings:<name>` opens: a section by its id, or one of the card keys that other parts of the app point at (`walkthrough-model`, which "Choose
    /// model…" scrolls to), with the key to scroll to.
    pub fn locate<H: PageView>(name: &str) -> Option<(Section, Option<String>)> {
        if let Some(section) = Section::ALL.iter().find(|s| s.id() == name) {
            return Some((*section, None));
        }
        // One row by its element key (`app.settings:accent`).
        if let Some(entry) = H::registry().into_iter().find(|e| e.key == name) {
            return Some((entry.section, Some(name.to_owned())));
        }
        Section::ALL.iter().find_map(|s| name.strip_prefix(s.id()).filter(|rest| rest.starts_with('-')).map(|_| (*s, Some(name.to_owned()))))
    }
}

/// One row (or the few rows of one setting) of the page.
pub struct Entry<H> {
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
    pub build: fn(&H, &Kit, &mut Vec<El>) -> Vec<El>,
}

impl<H> Clone for Entry<H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Entry<H> {}

pub fn always() -> bool {
    true
}

/// What the page keeps: where it is, what is typed into its fields, what the model chooser read.
pub struct Page<A> {
    pub open: bool,
    pub section: Section,
    pub search: TextEdit,
    pub font: TextEdit,
    /// The installed family typed for the code font (empty while one of the choices is in force).
    pub code_font: TextEdit,
    /// The Text rendering chooser.
    pub render_box: rune_kit::ComboboxState,
    /// The person's own kind rules, a line each.
    pub kinds: TextEdit,
    pub shortcuts: shortcuts::State,
    /// The row a search or the palette opened, while it is lit and fading (`lit`), and the scroll the page owes it (`scroll`).
    pub lit: lit::State,
    pub scroll: scroll::State,
    /// Settings › Terminal › Colours.
    pub colours: colours::Colours,
    /// What the window keeps for the sections of its own.
    pub app: A,
}

impl<A: Default> Default for Page<A> {
    fn default() -> Self {
        Page {
            open: false,
            section: Section::Appearance,
            search: TextEdit::new(""),
            font: TextEdit::new(""),
            code_font: TextEdit::new(""),
            render_box: rune_kit::ComboboxState::default(),
            kinds: TextEdit::new(""),
            shortcuts: shortcuts::State::default(),
            lit: lit::State::Idle,
            scroll: scroll::State::None,
            colours: Default::default(),
            app: A::default(),
        }
    }
}

impl<A> Page<A> {
    /// Puts what the settings say into the fields that hold text, where it is not what they hold.
    pub fn sync_edits(&mut self, s: &Settings) {
        if self.font.text.trim() != s.font {
            self.font = TextEdit::new(s.font.clone());
        }
        let family = match rundr_settings::code_font::choice(&s.code_font) {
            rundr_settings::code_font::Choice::Family(name) => name,
            _ => "",
        };
        if self.code_font.text.trim() != family {
            self.code_font = TextEdit::new(family.to_owned());
        }
        if changes::rules_from_text(&self.kinds.text) != s.change_kinds {
            self.kinds = TextEdit::new(changes::rules_text(&s.change_kinds));
        }
    }
}

pub fn settings_open<H: PageView>(s: &H) -> bool {
    s.page().open
}

/// Opens the page, at a section (`app.settings:walkthrough-model`: which provider and model make walkthroughs): with what omp and claude offer read again.
pub fn open_settings<H: PageView>(s: &mut H, section: Option<&str>) {
    s.leave_other_pages();
    s.page_mut().open = true;
    let settings = s.settings().clone();
    s.page_mut().sync_edits(&settings);
    s.page_mut().shortcuts.leave();
    shortcuts::shortcuts_reload(s);
    s.page_opened();
    // A reveal or a scroll asked for before is not wanted now.
    lit::step(&mut s.page_mut().lit, lit::Event::Leave);
    scroll::step(&mut s.page_mut().scroll, scroll::Event::Leave);
    if let Some((section, scroll)) = section.and_then(Section::locate::<H>) {
        s.page_mut().section = section;
        s.page_mut().search = TextEdit::new("");
        if let Some(key) = scroll {
            scroll::step(&mut s.page_mut().scroll, scroll::Event::To(key.clone()));
            if H::registry().iter().any(|e| e.key == key) {
                reveal_setting(s, &key);
            }
        }
    }
    // Whatever is fixed in there (a login, a model) is met when the page closes: what will be used is found again.
    s.forget_walk_plan();
}

/// Back to the app.
pub fn close_settings<H: PageView>(s: &mut H) {
    if s.page().open {
        s.page_mut().open = false;
        // A theme the pointer or the keyboard was on is only a preview, and ends with the page.
        rundr_ui::theme::preview_color_theme(None);
        rundr_ui::theme::preview_color_theme_keys(None);
        lit::step(&mut s.page_mut().lit, lit::Event::Leave);
        scroll::step(&mut s.page_mut().scroll, scroll::Event::Leave);
        s.page_mut().shortcuts.leave();
        s.page_mut().search = TextEdit::new("");
        s.forget_walk_plan();
    }
}

/// A key while the page is open: true when it was taken. Recording a shortcut takes every key; Escape leaves the page (after clearing a search).
pub fn settings_key<H: PageView>(s: &mut H, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.page().open {
        return false;
    }
    if shortcuts::key(s, ev, tx) {
        return true;
    }
    // Enter in the search opens the first row it found: its page, scrolled to it and lit.
    if ev.key == rune::Key::Enter && ev.mods == rune::Mods::default() && s.page().search.focused && !s.page().search.text.trim().is_empty() {
        let query = s.page().search.text.trim().to_owned();
        return reveal_hit(s, &query, None);
    }
    if ev.key == rune::Key::Escape && ev.mods == rune::Mods::default() {
        if !s.page().search.text.is_empty() {
            s.page_mut().search = TextEdit::new("");
        } else if s.page().shortcuts.recorder.says() {
            shortcut_event(s, rundr_settings::recorder::Event::Dismiss, tx);
        } else {
            close_settings(s);
        }
        return true;
    }
    false
}


// ---- the page ------------------------------------------------------------------------------------------------------------------------------

/// Whether `entry` is a hit for the words of `query`: every word is in its title, its detail, its card's or section's name, or what it is also found by.
fn matches<H>(entry: &Entry<H>, query: &str) -> bool {
    let hay = format!("{} {} {} {} {} {}", entry.title, entry.detail, entry.group, entry.section.title(), entry.find, entry.fields.join(" ")).to_lowercase();
    query.split_whitespace().all(|w| hay.contains(&w.to_lowercase()))
}

/// The entries of a section that are on this platform.
fn of_section<H: PageView>(section: Section) -> Vec<Entry<H>> {
    H::registry().into_iter().filter(|e| e.section == section && (e.shown)()).collect()
}

/// The key of a card's title: the section's and the card's name (`walkthrough-model`).
fn group_key(section: Section, group: &str) -> String {
    format!("{}-{}", section.id(), group.to_lowercase().replace(' ', "-"))
}

/// The cards of `entries`: each card's title over its rows.
fn cards<H: PageView>(s: &H, k: &Kit, layer: &mut Vec<El>, entries: &[Entry<H>], title_with_section: bool) -> Vec<El> {
    let mut out: Vec<El> = Vec::new();
    let mut order: Vec<(Section, &str)> = Vec::new();
    for e in entries {
        if !order.contains(&(e.section, e.group)) {
            order.push((e.section, e.group));
        }
    }
    for (section, group) in order {
        let mut rows: Vec<El> = Vec::new();
        let mut named: Vec<&str> = Vec::new();
        for e in entries.iter().filter(|e| e.section == section && e.group == group) {
            rows.extend(reveal::rows_of(s, k, e, (e.build)(s, k, layer)));
            named.push(e.title);
        }
        // A card whose one row is named as the card is (Colours › Colours) has no heading: the eye would read the same word twice.
        if title_with_section || named.len() != 1 || !named[0].eq_ignore_ascii_case(group) {
            let title = if title_with_section { format!("{} \u{b7} {group}", section.title()) } else { group.to_owned() };
            out.push(rundr_settings::rows::heading(k, group_key(section, group), &title));
        }
        // A card of rows is not a group: each of its controls is a Tab stop in reading order.
        out.push(rundr_settings::rows::card(k, format!("{}-card", group_key(section, group)), rows));
    }
    out
}

/// A section's page: its title and description, its cards.
fn section_page<H: PageView>(s: &H, k: &Kit, layer: &mut Vec<El>, section: Section) -> Vec<El> {
    let c = &k.c;
    let mut out = vec![
        col()
            .key("settings-section-head")
            .w_full()
            .gap(4.0)
            .child(text(section.title()).font(k.ty.body_medium).color(c.text_base).key("settings-title"))
            .child(text(section.description()).font(k.ty.ui).color(c.text_muted).wrap().key("settings-description")),
    ];
    if section == Section::Shortcuts {
        out.push(shortcuts::head(s, k));
        layer.extend(shortcuts::reset_all_dialog(s, k));
        out.extend(shortcuts::build(s, k, &s.page().shortcuts.filter.text));
    } else {
        out.extend(cards(s, k, layer, &of_section(section), false));
    }
    out
}

/// What a search over every section finds: the matching rows in their cards, and the commands whose shortcuts match.
fn results<H: PageView>(s: &H, k: &Kit, layer: &mut Vec<El>, query: &str) -> Vec<El> {
    let c = &k.c;
    let hits: Vec<Entry<H>> = H::registry().into_iter().filter(|e| (e.shown)() && matches(e, query)).collect();
    let mut out = vec![
        col()
            .key("settings-section-head")
            .w_full()
            .gap(4.0)
            .child(text("Search results").font(k.ty.body_medium).color(c.text_base).key("settings-title"))
            .child(text(format!("Settings that match \u{201c}{query}\u{201d}")).font(k.ty.ui).color(c.text_muted).wrap().key("settings-description")),
    ];
    out.extend(cards(s, k, layer, &hits, true));
    let shortcut_rows: Vec<El> = {
        let all = match &s.page().shortcuts.editor {
            Some(e) => e.clone().rows(),
            None => rundr_settings::keyedit::Editor::new("").map(|e| e.rows()).unwrap_or_default(),
        };
        all.iter().filter(|r| r.keys.iter().any(|key| key.label.to_lowercase().contains(&query.to_lowercase())) || query.split_whitespace().all(|w| r.title.to_lowercase().contains(&w.to_lowercase()))).take(12).map(|r| shortcuts_row::<H>(k, r)).collect()
    };
    if !shortcut_rows.is_empty() {
        out.push(rundr_settings::rows::heading(k, "settings-results-shortcuts", "Shortcuts"));
        out.push(rundr_ui::roving::list(rundr_settings::rows::card(k, "settings-results-shortcuts-card", shortcut_rows), "Shortcuts"));
    }
    if hits.is_empty() && out.len() == 1 {
        out.push(col().key("settings-none").w_full().py(16.0).child(text(format!("Nothing in Settings matches \u{201c}{query}\u{201d}")).font(k.ty.ui).color(c.text_muted)));
    }
    out
}

/// A command with a shortcut found by the search: its title and keys, read-only (the Shortcuts section edits them).
fn shortcuts_row<H: PageView>(k: &Kit, r: &rundr_settings::keyedit::Row) -> El {
    let keys = if r.keys.is_empty() { text("Unassigned").font(k.ty.ui).color(rundr_ui::tokens::colors(k.dark).dim(rundr_ui::tokens::On::LAYER1)) } else { text(r.keys.iter().map(|key| key.label.clone()).collect::<Vec<_>>().join(", ")).font(k.ty.ui_medium).color(k.c.text_base) };
    let id = r.id.clone();
    row()
        .key(format!("result-shortcut-{id}"))
        .w_full()
        .min_h(rundr_settings::rows::ROW_MIN)
        .px(16.0)
        .py(8.0)
        .gap(16.0)
        .center_y()
        .justify_between()
        .hover(k.c.hover)
        .role("button")
        .focusable(true)
        .focus_inset(rundr_ui::theme::pal(k.dark))
        .label(format!("{}: open in Shortcuts", r.title))
        .on_press(|s: &mut H| {
            s.page_mut().section = Section::Shortcuts;
            s.page_mut().shortcuts.filter = TextEdit::new("");
            s.page_mut().search = TextEdit::new("");
        })
        .child(text(r.title.clone()).font(k.ty.ui).color(k.c.text_base).grow(1.0).shrink().min_w(0.0).truncate_fade())
        .child(keys)
}

/// The nav column: a row per section (with how many rows of it the search finds, while there is one), in three groups with a gap between them: Look, Work and App.
fn nav<H: PageView>(s: &H, k: &Kit, query: &str) -> El {
    let c = &k.c;
    let counts: Vec<usize> = Section::ALL.iter().map(|sec| if query.is_empty() { 0 } else { H::registry().iter().filter(|e| e.section == *sec && (e.shown)() && matches(e, query)).count() }).collect();
    let tc = rundr_ui::tokens::colors(k.dark);
    let mut list = col().key("settings-nav").w_full().gap(2.0);
    for (i, section) in Section::ALL.into_iter().enumerate() {
        // The groups start at Appearance, Changes (the first of the work) and Shortcuts (the first of the app's own).
        if matches!(section, Section::Changes | Section::Shortcuts) {
            list = list.child(el().key(format!("settings-nav-gap-{}", section.id())).h(rundr_ui::tokens::space::S5).w_full());
        }
        let on = query.is_empty() && s.page().section == section;
        let mut item = row()
            .key(format!("settings-nav-{}", section.id()))
            .role("button")
            .label(section.title())
            .focusable(true)
            .focus_inset(rundr_ui::theme::pal(k.dark))
            .focus_selected(on)
            .w_full()
            .h(28.0)
            .px(6.0)
            .gap(8.0)
            .center_y().radius(rundr_ui::tokens::radius::CONTROL)
            // Selected is `pressed` with its name in `UI_MED` `text`; a row under the pointer is `hover`, never both ("Hover is not selection").
            .fill(if on { tc.pressed } else { rune::Color::TRANSPARENT })
            .hover(if on { tc.pressed } else { tc.hover })
            .on_press({
                // While a search shows its counts, a section opens on the first row of it the search found, lit.
                let query = query.to_owned();
                move |s: &mut H| {
                    if !query.is_empty() && reveal_hit(s, &query, Some(section)) {
                        return;
                    }
                    s.page_mut().section = section;
                    s.page_mut().search = TextEdit::new("");
                    s.page_mut().shortcuts.leave();
                }
            })
            .child(icon(section.icon(), 16.0).color(if on { c.icon_base } else { c.icon_muted }))
            .child(text(section.title()).font(if on { rundr_ui::tokens::ty::UI_MED } else { k.ty.ui }).color(if on { tc.text } else { c.text_muted }).truncate_fade().grow(1.0));
        if counts[i] > 0 {
            item = item.child(text(counts[i].to_string()).font(k.ty.small).color(rundr_ui::tokens::colors(k.dark).muted).key(format!("settings-nav-{}-count", section.id())));
        }
        list = list.child(item);
    }
    col().key("settings-rail").w_full().child(rundr_ui::roving::list(list, "Sections"))
}

/// The page, in place of the panes: the page kit's header (back, "Settings", the search) over its nav column beside the section (or the results) in the page's one split. In one column (a page under
/// 720 pt) the section has the sections as a menu at its top, as a narrow window always had.
pub fn build<H: PageView>(s: &H, cx: &mut Cx<H>, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let query = s.page().search.text.trim().to_owned();
    let mut blocks = if query.is_empty() { section_page(s, k, layer, s.page().section) } else { results(s, k, layer, &query) };
    // Where the file on disk is broken the page does not write it.
    let mut foot = col().key("settings-foot").w_full().gap(4.0).pt(4.0);
    foot = foot.child(text(format!("Saved in {}", rundr_settings::shown(&rundr_settings::file("settings.json")))).font(k.ty.small).color(rundr_ui::tokens::colors(k.dark).muted).wrap());
    if let Some(e) = s.settings_error() {
        foot = foot.child(text(format!("settings.json has a problem and isn't changed from here: {e}")).key("settings-file-problem").font(k.ty.small).color(rundr_ui::tokens::colors(k.dark).danger_text).wrap());
    }
    if !s.keys_problems().is_empty() && s.page().section == Section::Shortcuts && query.is_empty() {
        foot = foot.child(text(format!("keys.json: {}", s.keys_problems().join("; "))).key("keys-file-problem").font(k.ty.small).color(rundr_ui::tokens::colors(k.dark).danger_text).wrap());
    }
    blocks.push(foot);
    let _ = c;
    // A key the page was asked to scroll to (`app.settings:walkthrough-model`) once it is laid out (`scroll`).
    if let Some(target) = s.page().scroll.target().map(str::to_owned)
        && cx.layout_size(&target).is_some()
    {
        s.post(Box::new(move |s: &mut H, tx: &mut Tx| {
            for effect in self::scroll::step(&mut s.page_mut().scroll, self::scroll::Event::Laid(target)) {
                let self::scroll::Effect::Center(key) = effect;
                tx.scroll_center(key);
            }
        }));
    }
    let p = rundr_ui::theme::pal(k.dark);
    let header = pages::Header::<H>::new("settings", "Settings").back(pages::back(k, "settings-back").on_press(|s: &mut H| close_settings(s))).search(pages::Search::new("settings-search", "Search settings", &s.page().search, |s: &mut H| &mut s.page_mut().search)).build(k);
    let one_column = cx.layout_size("settings-body").is_some_and(|[w, _]| w < pages::TWO_COLUMNS);
    let section = col().w_full().gap(24.0).children(blocks);
    let section = if one_column { col().w_full().gap(16.0).child(narrow::bar(s, k, !query.is_empty())).child(section) } else { section };
    // The nav is the list; in one column the section is always the detail, so the nav is not reached and the menu above it is the way.
    let to_list = pages::back_to(k, "settings-to-nav", "Back to the sections").on_press(|_: &mut H| {});
    let body = pages::split(k, "settings-body", pages::Side::NavFirst(200.0), true, nav(s, k, &query), section, to_list);
    let page = card::clipped(col().key("settings-page").fill(p.bg_base)).child(header).child(body);
    card::area("main", p).child(card::raised(p).w_full().grow(1.0).min_h(0.0).child(page))
}

/// The commands of the page that are not in the window's table: the terminal colours' (`colours`).
pub fn register<H, S>(r: &mut rundr_kernel::registry::Registry<H, S>) {
    use rundr_kernel::command::{Arg, cmd, opt};
    const NAME: &[Arg] = &[opt("name")];
    const PATH: &[Arg] = &[opt("path")];
    r.command(cmd("terminal.colors", NAME, "Choose the colours the terminals draw in: an imported colour scheme by name, or, with no name, the app's theme."));
    r.command(cmd("terminal.colors-import", PATH, "Import a Ghostty theme or config, or an iTerm2 .itermcolors file, as a terminal colour scheme and use it (asks for the file when there is no path)."));
    r.command(cmd("terminal.colors-ghostty", &[], "Use the theme your Ghostty config names as the terminal colour scheme (the light and the dark one when it names both)."));
    r.palette("Terminal colours: follow the app's theme", "terminal.colors", Some("terminal.prompt-next"));
    r.palette("Terminal colours: import a scheme\u{2026}", "terminal.colors-import", Some("terminal.colors"));
    r.palette("Terminal colours: use my Ghostty config", "terminal.colors-ghostty", Some("terminal.colors-import"));
}
