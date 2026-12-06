//! The keymap in force: what a key is bound to, in which section, and the sequences of the Changes grammar ([`crate::seq`]). The shipped defaults and the person's `keys.json` are
//! read over the command table, which only the window knows: that loader is `app/src/keys.rs`; what a feature asks of the map is here (`Keymap::find`, `label_for`, `listing`).

use rune::{Chord, ChordMod, KeyEvent, KeyPlatform, Tx};
use std::sync::OnceLock;

/// The reserved shortcut that sets keys.json and the view aside.
pub const ESCAPE_HATCH: &str = "ctrl-alt-shift-escape";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Global,
    Terminal,
    /// The Change view's single keys.
    Change,
}

/// Which part of the window has the keyboard, which decides the sections a key is looked up in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// Nothing that takes keys of its own.
    Global,
    /// A terminal: its `terminal` keys come first.
    Terminal,
    /// The Change view: its `change` keys come first, for keys with no modifier.
    Change,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// A command name and its JSON arguments.
    Command(String, serde_json::Value),
    /// Text typed into the focused terminal.
    Send(String),
    /// The program gets the key: off where this section applies.
    Terminal,
}

#[derive(Clone, Debug)]
pub struct Binding {
    pub section: Section,
    /// The action string as written (`pane.split:right`).
    pub text: String,
    pub chord: Chord,
    pub action: Action,
}

#[derive(Clone, Debug)]
pub struct Keymap {
    pub bindings: Vec<Binding>,
    /// The Change view's keys that are more than one key (`g g`, `] c`, `space f`): the shipped ones with the person's own over them. Not a
    /// `rune::Chord`, which is one key, so they are the sequencer's (`seq`).
    pub sequences: Vec<crate::seq::Seq>,
}

impl Default for Keymap {
    fn default() -> Self {
        Keymap { bindings: Vec::new(), sequences: crate::seq::default_table() }
    }
}

/// Whether `word` is a key the sequencer can be given in a sequence (`seq::token_of`): one character, `space`, `escape`, `enter` or `ctrl-` and one character.
pub fn is_sequence_token(word: &str) -> bool {
    matches!(word, "space" | "escape" | "enter") || word.chars().count() == 1 || word.strip_prefix("ctrl-").is_some_and(|rest| rest.chars().count() == 1)
}

/// herdr-app's key words as a rune chord: `cmd-shift-]` is `cmd+shift+]`.
pub fn chord_of(keys: &str) -> Result<Chord, String> {
    let lower = keys.to_ascii_lowercase();
    // The key is whatever follows the last separator that isn't part of the key itself: `cmd--`, `ctrl-+`.
    let (mods, key) = match lower.rfind('-') {
        Some(i) if i + 1 == lower.len() && i > 0 => (&lower[..i - 1], "-"),
        Some(0) if lower.len() == 1 => ("", "-"),
        Some(i) => (&lower[..i], &lower[i + 1..]),
        None => ("", lower.as_str()),
    };
    let mut parts: Vec<String> = mods.split('-').filter(|m| !m.is_empty()).map(str::to_owned).collect();
    let key = match key {
        "-" => "minus",
        "+" => "plus",
        "?" => {
            if !parts.iter().any(|p| p == "shift") {
                parts.push("shift".into());
            }
            "/"
        }
        "pgup" => "pageup",
        "pgdn" => "pagedown",
        k => k,
    };
    parts.push(key.to_owned());
    Chord::parse(&parts.join("+")).map_err(|e| format!("{keys}: {e}"))
}

impl Keymap {
    /// What `ev` is bound to. The terminal section wins where a terminal has the keyboard. The change section wins over
    /// global where the Change view has it, for a key with no modifier but Shift (`j`, `G`); a key with another modifier
    /// held (`ctrl-d`) is global's if global binds it, and the view's otherwise.
    pub fn find(&self, ev: &KeyEvent, tx: &Tx, focus: Focus) -> Option<&Binding> {
        let hit = |s: Section| self.bindings.iter().find(|b| b.section == s && b.chord.matches_tx(ev, tx));
        match focus {
            Focus::Terminal => hit(Section::Terminal).or_else(|| hit(Section::Global)),
            Focus::Change => {
                let plain = |b: &&Binding| b.chord.mods_on(KeyPlatform::current()).iter().all(|m| *m == ChordMod::Shift);
                self.bindings.iter().filter(plain).find(|b| b.section == Section::Change && b.chord.matches_tx(ev, tx)).or_else(|| hit(Section::Global)).or_else(|| hit(Section::Change))
            }
            Focus::Global => hit(Section::Global),
        }
    }

    /// The key that runs `action` (`pane.split:right`), as it's drawn on this platform.
    pub fn label_for(&self, action: &str) -> Option<String> {
        self.binding_of(action).map(|b| b.chord.label()).or_else(|| crate::seq::sequence_label(action, &self.sequences))
    }

    /// The key that runs `action` written in a sentence, with the platform's names (`opencode_ui::keymap::sentence`: `Ctrl+Shift+G`, `⇧⌘G`).
    pub fn sentence_for(&self, action: &str) -> Option<String> {
        self.binding_of(action).map(|b| opencode_ui::keymap::sentence(b.chord)).or_else(|| crate::seq::sequence_label(action, &self.sequences))
    }

    /// The caps of the key that runs `action`: built from its chord (`rundr_ui::widgets::chord_caps`), so the platform spells them and a key like Page Down is one cap; the caps of a sequence's
    /// keys (`space u`) where the command has only that.
    pub fn caps_for(&self, action: &str) -> Option<Vec<String>> {
        self.binding_of(action).map(|b| rundr_ui::widgets::chord_caps(b.chord)).or_else(|| crate::seq::sequence_label(action, &self.sequences).map(|l| crate::seq::sequence_caps(&l)))
    }

    /// The binding that runs `action`: the one in the window-wide section when there are several. The Walkthrough's commands that are `space` keys have none: their key is a sequence.
    fn binding_of(&self, action: &str) -> Option<&Binding> {
        let mut of = self.bindings.iter().filter(|b| b.text == action);
        of.clone().find(|b| b.section == Section::Global).or_else(|| of.next())
    }

    /// Every binding as (section, label, action text), for the keys help.
    pub fn listing(&self) -> Vec<(Section, String, String)> {
        self.bindings.iter().map(|b| (b.section, b.chord.label(), b.text.clone())).collect()
    }
}

/// `e`'s tooltip: `label`, with the keycaps of `action`'s key in the live keymap when it has one.
pub fn tip_keys(keymap: &Keymap, e: rune::El, label: &str, action: Option<&str>) -> rune::El {
    let e = rundr_ui::widgets::tip(e, label);
    match action.and_then(|a| keymap.label_for(a).zip(keymap.caps_for(a))) {
        Some((binding, caps)) => rundr_ui::widgets::help_keys(e.shortcut_hint(binding), caps),
        None => e,
    }
}

/// The tooltip of a control that has its words on it (a footer row, a titlebar button that says "Open changes"): only the keycaps of `action`'s key, since the label is already there; no tooltip when the command has
/// no key. `row`: the control is a row of a list, so its tooltip is on its trailing side (`widgets::tip_row`).
pub fn tip_keys_only(keymap: &Keymap, e: rune::El, action: Option<&str>, row: bool) -> rune::El {
    match action.and_then(|a| keymap.label_for(a).zip(keymap.caps_for(a))) {
        Some((binding, caps)) => rundr_ui::widgets::tip_keys_only(e.shortcut_hint(binding), caps, row),
        None => e,
    }
}

/// What the keys know of the window's commands, which are the window's and its features' (`Registry::commands`): the shipped keys over them, a person's file over those, and the
/// palette's list of what a key may run. The window installs it once at the start ([`install`]); the shortcut editor reads it ([`catalog`]).
pub trait Catalog: Sync {
    /// The shipped keys.
    fn defaults(&self) -> Keymap;

    /// The shipped keys with the text of a person's keys file on top, and the problems with the file.
    fn with_overrides(&self, text: &str) -> (Keymap, Vec<String>);

    /// The palette's entries, `(title, action)`.
    fn palette_entries(&self) -> Vec<(String, String)>;

    /// Whether `action` names a command a key may run.
    fn keyable(&self, action: &str) -> bool;
}

static CATALOG: OnceLock<&'static dyn Catalog> = OnceLock::new();

/// Puts the window's catalog in place (the first one stays: a second call, from another test's window, changes nothing).
pub fn install(catalog: &'static dyn Catalog) {
    let _ = CATALOG.set(catalog);
}

/// The window's catalog. Only a window or a test of one installs it first; asking before that is a bug.
pub fn catalog() -> &'static dyn Catalog {
    *CATALOG.get().expect("the window installed its keys catalog (rundr_settings::keys::install)")
}
