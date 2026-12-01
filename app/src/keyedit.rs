//! The shortcut editor's model: every command with the keys it has now, and the changes a person makes to them, written to `keys.json` in the format
//! `keys.rs` loads (herdr-app's key words, `none` to take a key off, a `change` key of several words for a sequence, `seq:<name>` for an act that has
//! no command). Nothing here draws or touches the window: an [`Editor`] holds the person's file and the shipped keys, answers what the keys are, and
//! refuses a change that would clash, would break the Changes view's grammar (one key, one meaning, in every mode: `change::grammar`) or would not load.
//!
//! The recording of a key press is adapted from `anomalyco/opencode-rune@be828df features/settings/src/pages/shortcuts.rs` (MIT): `chord_of` and the
//! rule that a key a sequence starts with, or that starts with it, is refused.

use crate::change::grammar;
use crate::change::keys::{self as seq, Act};
use crate::commands;
use crate::keys::{Action, Keymap, Section, is_sequence_token};
use rune::{Chord, ChordKey, ChordMod, Key, KeyEvent, KeyPlatform, Tx};
use std::collections::BTreeMap;

/// The most strokes a sequence has.
pub const MAX_STROKES: usize = 4;

/// Where a row is listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    General,
    Terminal,
    Changes,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::General, Group::Terminal, Group::Changes];

    pub fn title(self) -> &'static str {
        match self {
            Group::General => "General",
            Group::Terminal => "In a terminal",
            Group::Changes => "Changes view",
        }
    }

    fn section(self) -> &'static str {
        match self {
            Group::General => "global",
            Group::Terminal => "terminal",
            Group::Changes => "change",
        }
    }
}

/// One way to press a command: where it is bound, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Press {
    pub section: &'static str,
    /// As the file writes it: `ctrl-shift-t`, or `space f` for a sequence.
    pub words: String,
    /// As it is drawn: `Ctrl+Shift+T`, `space f`.
    pub label: String,
    pub sequence: bool,
    /// The same key on this platform, whichever way it is spelled: what two keys are compared by.
    canon: String,
}

/// A command and its keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The action text (`pane.split:right`), or `seq:<name>` for a sequence act that has no command.
    pub id: String,
    pub title: String,
    pub group: Group,
    pub keys: Vec<Press>,
    /// Its keys are not the shipped ones.
    pub changed: bool,
}

/// One key press as the recorder takes it: the chord it is, and the word the sequencer knows it by where it has one.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub chord: Chord,
    pub token: Option<String>,
}

/// Why a change was not made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Another command has this key; the person may give it over (`reassign`).
    Clash { id: String, title: String, key: String },
    /// Said in words: the grammar, a key that cannot be used there, a file that does not load.
    Said(String),
}

fn section_of(section: Section) -> &'static str {
    match section {
        Section::Global => "global",
        Section::Terminal => "terminal",
        Section::Change => "change",
    }
}

/// A chord as the file writes it: modifiers and key, each by name, with `-` between (`mod-shift-t`; `mod` is the platform's own: ⌘ on a Mac, Ctrl elsewhere).
pub fn chord_words(chord: &Chord) -> String {
    let mut parts: Vec<String> = chord
        .mods_on(KeyPlatform::current())
        .into_iter()
        .map(|m| {
            match m {
                ChordMod::Primary => "mod",
                ChordMod::Ctrl => "ctrl",
                ChordMod::Alt => "alt",
                ChordMod::Shift => "shift",
                ChordMod::Super => "super",
            }
            .to_owned()
        })
        .collect();
    parts.push(match chord.key() {
        ChordKey::Char('-') => "minus".to_owned(),
        ChordKey::Char('+') => "plus".to_owned(),
        ChordKey::Char(' ') => "space".to_owned(),
        ChordKey::Char(c) => c.to_string(),
        ChordKey::Enter => "enter".to_owned(),
        ChordKey::Tab => "tab".to_owned(),
        ChordKey::Escape => "escape".to_owned(),
        ChordKey::Backspace => "backspace".to_owned(),
        ChordKey::Delete => "delete".to_owned(),
        ChordKey::Insert => "insert".to_owned(),
        ChordKey::Home => "home".to_owned(),
        ChordKey::End => "end".to_owned(),
        ChordKey::PageUp => "pageup".to_owned(),
        ChordKey::PageDown => "pagedown".to_owned(),
        ChordKey::Left => "left".to_owned(),
        ChordKey::Right => "right".to_owned(),
        ChordKey::Up => "up".to_owned(),
        ChordKey::Down => "down".to_owned(),
        ChordKey::Function(n) => format!("f{n}"),
        other => format!("{other:?}").to_lowercase(),
    });
    parts.join("-")
}

/// A chord as this platform sees it, for comparing two: the modifiers it needs and its key.
fn canon_chord(chord: &Chord) -> String {
    format!("{:?} {:?}", chord.mods_on(KeyPlatform::current()), chord.key())
}

/// What the recorder makes of a key press: its chord (the platform's primary modifier is ⌘ on a Mac and Ctrl elsewhere, `Chord::matches` follows that), and its
/// sequence word. `None` for a bare modifier and a key a chord has no name for.
pub fn stroke_of(ev: &KeyEvent, tx: &Tx) -> Option<Stroke> {
    let mac = KeyPlatform::current() == KeyPlatform::Mac;
    let key = match &ev.key {
        Key::Command(c) => ChordKey::Char(*c),
        Key::Text(t) => {
            let mut chars = t.chars();
            let c = chars.next().filter(|_| chars.next().is_none())?;
            let c = if c == ' ' { ' ' } else { tx.key_base().filter(|b| b.is_ascii() && !b.is_whitespace()).unwrap_or(c) };
            ChordKey::Char(c.to_ascii_lowercase())
        }
        Key::Enter => ChordKey::Enter,
        Key::Tab => ChordKey::Tab,
        Key::Escape => ChordKey::Escape,
        Key::Backspace => ChordKey::Backspace,
        Key::Delete => ChordKey::Delete,
        Key::Insert => ChordKey::Insert,
        Key::Home => ChordKey::Home,
        Key::End => ChordKey::End,
        Key::PageUp => ChordKey::PageUp,
        Key::PageDown => ChordKey::PageDown,
        Key::Left => ChordKey::Left,
        Key::Right => ChordKey::Right,
        Key::Up => ChordKey::Up,
        Key::Down => ChordKey::Down,
        Key::Function(n) => ChordKey::Function(*n),
        _ => return None,
    };
    let m = ev.mods;
    let mut chord = Chord::new(key);
    if if mac { m.cmd || m.logo } else { m.cmd || m.ctrl } {
        chord = chord.with(ChordMod::Primary);
    }
    if mac && m.ctrl {
        chord = chord.with(ChordMod::Ctrl);
    }
    if !mac && m.logo {
        chord = chord.with(ChordMod::Super);
    }
    if m.alt {
        chord = chord.with(ChordMod::Alt);
    }
    if m.shift {
        // A shifted letter or symbol is its own key as the sequencer knows it (`G`), and Shift with the unshifted key as a chord.
        chord = chord.with(ChordMod::Shift);
    }
    Some(Stroke { chord, token: crate::change::keys::token_of(ev) })
}

/// The shipped title of a command, in the palette's words; the fallbacks say what a key does when the palette has no entry for it.
pub fn title_of(action: &str) -> String {
    if let Some(act) = action.strip_prefix("seq:").and_then(Act::from_name) {
        return act.title().to_owned();
    }
    if let Some((title, _)) = commands::palette_entries().into_iter().find(|(_, a)| a == action) {
        return title;
    }
    if let Some(act) = Act::of_command(action) {
        return act.title().to_owned();
    }
    if let Some(text) = action.strip_prefix("send:") {
        // What the key sends, as a person reads a control key: `^W`, `Esc b`.
        let shown: String = text
            .chars()
            .map(|c| match c {
                '\u{1b}' => "Esc ".to_owned(),
                '\u{7f}' => "Del ".to_owned(),
                c if c < ' ' => format!("^{}", char::from((c as u8) + 64)),
                c => c.to_string(),
            })
            .collect();
        return format!("Type \u{201c}{}\u{201d} into the terminal", shown.trim_end());
    }
    let (name, value) = action.split_once(':').unwrap_or((action, ""));
    match (name, value) {
        ("tab.select", n) => format!("Go to tab {n}"),
        ("space.select", n) => format!("Go to space {n}"),
        ("terminal.paste_image", _) => "Paste an image".to_owned(),
        ("pane.zoom", _) => "Zoom pane".to_owned(),
        ("layout.toggle", _) => "Toggle sidebar".to_owned(),
        ("change.move", "down") => "Move down".to_owned(),
        ("change.move", "up") => "Move up".to_owned(),
        ("change.move", "bottom") => "Go to the bottom".to_owned(),
        ("change.move", "half-down") => "Half a page down".to_owned(),
        ("change.move", "half-up") => "Half a page up".to_owned(),
        ("change.search", "begin") => "Search the change".to_owned(),
        ("change.search", "next") => "Next search match".to_owned(),
        ("change.search", "prev") => "Previous search match".to_owned(),
        ("change.expand", _) => "Open what has the cursor".to_owned(),
        ("change.mark", "hunk") => "Mark the hunk as viewed".to_owned(),
        ("change.mark", "file") => "Mark the file as viewed".to_owned(),
        ("change.mode", "walkthrough") => "Show the Walkthrough".to_owned(),
        ("change.mode", "review") => "Show Review".to_owned(),
        ("change.mode", "overview") => "Show the Overview".to_owned(),
        ("change.back", _) => "Step back, or close the Changes tab".to_owned(),
        ("change.peel", _) => "Step back, never closing the tab".to_owned(),
        ("change.note", "line") => "Write a note on the line or selection".to_owned(),
        ("change.note", "hunk") => "Write a note on the hunk".to_owned(),
        ("change.note", "edit") => "Edit the note under the cursor".to_owned(),
        ("change.select", "start") => "Start a selection of lines".to_owned(),
        ("change.ask", _) => "Ask the agent about this selection".to_owned(),
        ("change.walk", to) => walk_title(to),
        ("app.help", _) => "Show the keys".to_owned(),
        // The palette does not list itself.
        ("app.palette", _) => "Command palette".to_owned(),
        _ => action.replace(['.', '_'], " ").replace(':', " "),
    }
}

fn walk_title(to: &str) -> String {
    match to {
        "next" => "Next step",
        "previous" => "Previous step",
        "play" => "Play or pause the narration",
        "replay" => "Replay the step",
        "slower" => "Slower",
        "faster" => "Faster",
        "open" => "Open the request in the browser",
        "here" => "Back to the Walkthrough on this hunk's step",
        "pan-left" => "Pan the diagram left",
        "pan-right" => "Pan the diagram right",
        "pan-up" => "Pan the diagram up",
        "pan-down" => "Pan the diagram down",
        "recentre" => "Recentre the diagram",
        "code-grow" => "Code panel taller",
        "code-shrink" => "Code panel shorter",
        "code-auto" => "Code panel: its own height",
        "up" => "Move up in the steps",
        "down" => "Move down in the steps",
        "mute" => "Mute or speak the narration",
        "map" => "Show or fold the Map",
        "layout" => "Read or Play layout",
        "steps" => "Steps list",
        other => return format!("Walkthrough {other}"),
    }
    .to_owned()
}

/// The file section a command belongs in when it has no key yet: where the shipped keys have it, else by what it is.
fn home_of(id: &str, defaults: &Keymap) -> &'static str {
    if let Some(act) = id.strip_prefix("seq:").and_then(Act::from_name) {
        let _ = act;
        return "change";
    }
    if let Some(b) = defaults.bindings.iter().find(|b| b.text == id) {
        return section_of(b.section);
    }
    if Act::of_command(id).is_some() {
        return "change";
    }
    let name = id.split(':').next().unwrap_or(id);
    if name.starts_with("change.") && !matches!(name, "change.open" | "change.close" | "change.instructions" | "change.generate" | "change.send") {
        "change"
    } else if matches!(name, "terminal.copy" | "terminal.paste" | "terminal.paste_image" | "terminal.find" | "terminal.prompt-prev" | "terminal.prompt-next") {
        "terminal"
    } else {
        "global"
    }
}

fn group_of(section: &str) -> Group {
    match section {
        "terminal" => Group::Terminal,
        "change" => Group::Changes,
        _ => Group::General,
    }
}

/// The identity a sequence has in the rows: the command that does what it does, where there is one (so a row has its chord and its sequence together).
fn seq_id(act: Act) -> String {
    act.command().map(str::to_owned).unwrap_or_else(|| format!("seq:{}", act.name().unwrap_or("?")))
}

fn key_of_binding(b: &crate::keys::Binding) -> Press {
    Press { section: section_of(b.section), words: chord_words(&b.chord), label: b.chord.label(), sequence: false, canon: canon_chord(&b.chord) }
}

fn key_of_sequence(tokens: &[String]) -> Press {
    let words = tokens.join(" ");
    Press { section: "change", words: words.clone(), label: words.clone(), sequence: true, canon: format!("seq {words}") }
}

/// The key a one-word sequence and a chord of one key are the same key as: `]` is `]` whichever way it is bound.
fn same_press(a: &Press, b: &Press) -> bool {
    if a.section == b.section && a.canon == b.canon {
        return true;
    }
    // A one-key sequence and a chord of that key (`]`).
    let one = |k: &Press| k.sequence && !k.words.contains(' ');
    match (one(a), one(b)) {
        (true, false) if b.section == "change" => token_of_words(&b.words).is_some_and(|t| t == a.words),
        (false, true) if a.section == "change" => token_of_words(&a.words).is_some_and(|t| t == b.words),
        _ => false,
    }
}

/// The person's file and the shipped keys.
#[derive(Clone, Debug)]
pub struct Editor {
    overrides: BTreeMap<String, BTreeMap<String, String>>,
    defaults: Keymap,
}

impl Editor {
    /// An editor over the text of the person's keys file (empty: no file); an error where it does not read, which the person fixes by hand first.
    pub fn new(text: &str) -> Result<Editor, String> {
        let overrides = if text.trim().is_empty() { BTreeMap::new() } else { serde_json::from_str(text).map_err(|e| format!("keys.json does not read: {e}"))? };
        Ok(Editor { overrides, defaults: Keymap::defaults() })
    }

    /// What the file says now.
    pub fn text(&self) -> String {
        serde_json::to_string_pretty(&self.overrides).unwrap_or_default() + "\n"
    }

    pub fn is_default(&self) -> bool {
        self.overrides.values().all(BTreeMap::is_empty)
    }

    /// The keymap the file makes, and what is wrong with it.
    pub fn keymap(&self) -> (Keymap, Vec<String>) {
        Keymap::with_overrides(&self.text())
    }

    /// Every command with its keys, the unassigned too, by group and title. `next` is the Changes view that has the keys only the next view has.
    pub fn rows(&self) -> Vec<Row> {
        let (keymap, _) = self.keymap();
        rows_of(&keymap, &self.defaults)
    }

    /// The row called `id`.
    #[cfg(test)]
    pub fn row(&self, id: &str) -> Option<Row> {
        self.rows().into_iter().find(|r| r.id == id)
    }

    /// The row that has `key` (another command's), if one does.
    fn owner(&self, rows: &[Row], mine: &str, key: &Press) -> Option<(String, String, Press)> {
        rows.iter().filter(|r| r.id != mine).find_map(|r| r.keys.iter().find(|k| same_press(k, key)).map(|k| (r.id.clone(), r.title.clone(), k.clone())))
    }

    /// The keys that start with this key or that this one starts with, in the Changes view's sequences and its single keys.
    fn shadow(&self, rows: &[Row], mine: &str, tokens: &[String], is_single_chord: bool) -> Option<(String, String, Press)> {
        for r in rows.iter().filter(|r| r.id != mine && r.group == Group::Changes) {
            for k in &r.keys {
                let theirs: Vec<String> = if k.sequence {
                    k.words.split(' ').map(str::to_owned).collect()
                } else if let Some(t) = token_of_words(&k.words) {
                    vec![t]
                } else {
                    continue;
                };
                // A single key that is the first of a longer sequence never reaches its binding (the sequencer holds it), and a sequence that starts with a
                // single key's key takes that key away from it. (`]` beside `] c` is a sequence that is held and fired: the sequencer's own rule.)
                let blocks = if is_single_chord { theirs.len() > 1 && theirs[0] == tokens[0] } else { theirs.len() == 1 && !k.sequence && theirs[0] == tokens[0] && tokens.len() > 1 };
                if blocks {
                    return Some((r.id.clone(), r.title.clone(), k.clone()));
                }
            }
        }
        None
    }

    /// Gives command `id` the key the strokes are, in place of the one whose words are `replacing` where there is one. A clash with another command is
    /// refused unless `reassign`, which takes the key off the other. Nothing is changed when this is refused.
    pub fn set(&mut self, id: &str, replacing: Option<&str>, strokes: &[Stroke], reassign: bool) -> Result<String, Refusal> {
        let before = self.clone();
        let rows = self.rows();
        let home = rows.iter().find(|r| r.id == id).map_or_else(|| home_of(id, &self.defaults), |r| r.group.section());
        let is_seq_id = id.starts_with("seq:");
        if strokes.is_empty() {
            return Err(Refusal::Said("Press a key".into()));
        }
        if home != "change" && strokes.len() > 1 {
            return Err(Refusal::Said("Outside the Changes view a key is one key".into()));
        }
        if strokes.len() > MAX_STROKES {
            return Err(Refusal::Said(format!("A sequence is at most {MAX_STROKES} keys")));
        }
        let (words, sequence, action) = if strokes.len() == 1 && !is_seq_id {
            (chord_words(&strokes[0].chord), false, id.to_owned())
        } else {
            let tokens: Option<Vec<String>> = strokes.iter().map(|s| s.token.clone()).collect();
            let Some(tokens) = tokens.filter(|t| t.iter().all(|w| is_sequence_token(w))) else {
                return Err(Refusal::Said("That key cannot be part of a sequence: use a character, space, enter, escape or ctrl with a character".into()));
            };
            // A command with a sequence of its own (`Act`) or a sequence id takes several keys; no other does.
            if !is_seq_id && Act::of_command(id).is_none() {
                return Err(Refusal::Said(format!("{} has no form of several keys: it takes one key", title_of(id))));
            }
            let action = id.to_owned();
            (tokens.join(" "), true, action)
        };
        let key = if sequence { key_of_sequence(&words.split(' ').map(str::to_owned).collect::<Vec<_>>()) } else { Press { section: home_static(home), words: words.clone(), label: strokes[0].chord.label(), sequence: false, canon: canon_chord(&strokes[0].chord) } };
        if home == "global" && matches!(chord_words(&strokes[0].chord).as_str(), "escape") {
            return Err(Refusal::Said("Escape belongs to the window: it closes what is open".into()));
        }
        if crate::keys::chord_of(crate::keys::ESCAPE_HATCH).is_ok_and(|c| c.same_keys(&strokes[0].chord, KeyPlatform::current()) && strokes.len() == 1) {
            return Err(Refusal::Said(format!("{} is reserved for resetting rundr", crate::keys::ESCAPE_HATCH)));
        }
        // The key may be the one this row already has under another spelling: nothing to do.
        if let Some(own) = rows.iter().find(|r| r.id == id).and_then(|r| r.keys.iter().find(|k| same_press(k, &key)))
            && replacing != Some(own.words.as_str())
        {
            return Err(Refusal::Said(format!("{} already has {}", title_of(id), own.label)));
        }
        let mut shadowed = self.owner(&rows, id, &key);
        if home == "change" {
            let tokens: Vec<String> = words.split(' ').map(str::to_owned).collect();
            if shadowed.is_none() {
                shadowed = self.shadow(&rows, id, &tokens, !sequence);
            }
        }
        // A modified key of the window and of the Changes view are the one key: the window's wins there, so the view's would never be pressed.
        if shadowed.is_none() && (home == "global" || home == "change") && !sequence && !is_plain(&strokes[0].chord) {
            let other = if home == "global" { "change" } else { "global" };
            shadowed = rows.iter().filter(|r| r.id != id).find_map(|r| r.keys.iter().find(|k| k.section == other && !k.sequence && k.canon == key.canon).map(|k| (r.id.clone(), r.title.clone(), k.clone())));
        }
        if let Some((other, title, theirs)) = &shadowed {
            if !reassign {
                return Err(Refusal::Clash { id: other.clone(), title: title.clone(), key: theirs.label.clone() });
            }
            self.drop_key(theirs.section, &theirs.words);
        }
        if let Some(old) = replacing {
            let section = rows.iter().find(|r| r.id == id).and_then(|r| r.keys.iter().find(|k| k.words == old)).map_or(home_static(home), |k| k.section);
            self.drop_key(section, old);
        }
        self.put_key(key.section, &words, &action);
        let (keymap, problems) = self.keymap();
        let wrote = format!("{words}: {action}");
        if let Some(problem) = problems.iter().find(|p| p.contains(&words) || p.contains(&action)) {
            *self = before;
            return Err(Refusal::Said(format!("{problem} ({wrote})")));
        }
        if home == "change" {
            let (old_rows, new_rows) = (grammar::rows_for(&before.keymap().0, true), grammar::rows_for(&keymap, true));
            let known: Vec<String> = grammar::ambiguous(&old_rows).into_iter().map(|(k, _)| k).collect();
            if let Some((bad, meanings)) = grammar::ambiguous(&new_rows).into_iter().find(|(k, _)| !known.contains(k)) {
                *self = before;
                return Err(Refusal::Said(format!("{bad} would mean \u{201c}{}\u{201d} and \u{201c}{}\u{201d} in different modes: in the Changes view one key keeps one meaning in every mode", meanings[0], meanings[1])));
            }
        }
        Ok(match shadowed {
            Some((_, title, theirs)) => format!("{} is {}\u{2019}s no longer; it is {}\u{2019}s now", theirs.label, title, title_of(id)),
            None => format!("{} is now {}", key.label, title_of(id)),
        })
    }

    /// Takes the key whose words are `words` off command `id`. A shipped key is written as `none`; one the person added is just not written.
    pub fn remove(&mut self, id: &str, words: &str) {
        let rows = self.rows();
        let Some(key) = rows.iter().find(|r| r.id == id).and_then(|r| r.keys.iter().find(|k| k.words == words)).cloned() else { return };
        self.drop_key(key.section, &key.words);
    }

    /// Gives command `id` its shipped keys back: what the person wrote for it goes, a shipped key they took off or gave to another command is its again.
    /// What it says is the other commands that lost a key to it.
    pub fn reset_one(&mut self, id: &str) -> String {
        let defaults = rows_of(&self.defaults, &self.defaults);
        let before = self.rows();
        let theirs: Vec<Press> = defaults.iter().find(|r| r.id == id).map(|r| r.keys.clone()).unwrap_or_default();
        let mine: Vec<Press> = before.iter().find(|r| r.id == id).map(|r| r.keys.clone()).unwrap_or_default();
        for k in &mine {
            if !theirs.iter().any(|t| same_press(t, k)) {
                self.drop_key(k.section, &k.words);
                // Dropping what was not a shipped key must not leave a `none` behind.
                self.forget(k.section, &k.words);
            }
        }
        let mut took: Vec<String> = Vec::new();
        for t in &theirs {
            // Whatever the file says for the key, shipped or not.
            let owner = before.iter().filter(|r| r.id != id).find_map(|r| r.keys.iter().find(|k| same_press(k, t)).map(|_| r.title.clone()));
            if let Some(title) = owner {
                took.push(format!("{} from {}", t.label, title));
            }
            self.forget(t.section, &t.words);
        }
        if took.is_empty() { format!("{} has its shipped keys", title_of(id)) } else { format!("{} has its shipped keys; took {}", title_of(id), took.join(", ")) }
    }

    /// Every key as shipped.
    pub fn reset_all(&mut self) {
        self.overrides.clear();
    }

    /// Takes the key off in the section: the person's own entry for it goes, and a shipped key of that name is written as `none`.
    fn drop_key(&mut self, section: &str, words: &str) {
        self.forget(section, words);
        let key = canonical_of(section, words);
        let shipped = self.defaults.bindings.iter().any(|b| section_of(b.section) == section && canon_chord(&b.chord) == key) || (section == "change" && self.defaults.sequences.iter().any(|(t, _)| t.join(" ") == words));
        // A shipped key of this section, or a one-word sequence that has the same words.
        if shipped {
            self.overrides.entry(section.to_owned()).or_default().insert(words.to_owned(), "none".to_owned());
        }
    }

    /// Takes every entry of the file that is this key out of it (however it is spelled).
    fn forget(&mut self, section: &str, words: &str) {
        let key = canonical_of(section, words);
        if let Some(entries) = self.overrides.get_mut(section) {
            entries.retain(|k, _| canonical_of(section, k) != key);
        }
        if self.overrides.get(section).is_some_and(BTreeMap::is_empty) {
            self.overrides.remove(section);
        }
    }

    /// Writes the key for the action, over whatever the file had for the key.
    fn put_key(&mut self, section: &str, words: &str, action: &str) {
        self.forget(section, words);
        self.overrides.entry(section.to_owned()).or_default().insert(words.to_owned(), action.to_owned());
    }
}

/// A key as it is compared: the chord it is on this platform, or its words for a sequence.
fn canonical_of(section: &str, words: &str) -> String {
    if section == "change" && words.contains(' ') {
        return format!("seq {words}");
    }
    match crate::keys::chord_of(words) {
        Ok(chord) => canon_chord(&chord),
        Err(_) => format!("raw {words}"),
    }
}

fn home_static(section: &str) -> &'static str {
    match section {
        "terminal" => "terminal",
        "change" => "change",
        _ => "global",
    }
}

fn is_plain(chord: &Chord) -> bool {
    chord.mods_on(KeyPlatform::current()).iter().all(|m| *m == ChordMod::Shift)
}

/// The sequencer's word for a key written as a keys-file chord, where it has one.
fn token_of_words(words: &str) -> Option<String> {
    let chord = crate::keys::chord_of(words).ok()?;
    let mods = chord.mods_on(KeyPlatform::current());
    match chord.key() {
        ChordKey::Char(c) if mods.is_empty() => Some(c.to_string()),
        ChordKey::Char(c) if mods == [ChordMod::Shift] => Some(c.to_ascii_uppercase().to_string()),
        ChordKey::Char(c) if mods == [ChordMod::Primary] && KeyPlatform::current() != KeyPlatform::Mac => Some(format!("ctrl-{c}")),
        ChordKey::Enter if mods.is_empty() => Some("enter".to_owned()),
        ChordKey::Escape if mods.is_empty() => Some("escape".to_owned()),
        _ => None,
    }
}

/// Every command with its keys, from `keymap` (shipped keys in `defaults`, which say which rows are changed).
pub fn rows_of(keymap: &Keymap, defaults: &Keymap) -> Vec<Row> {
    let mut by_id: BTreeMap<String, Row> = BTreeMap::new();
    let mut add = |id: String, group: Group, key: Option<Press>| {
        let row = by_id.entry(id.clone()).or_insert_with(|| Row { title: title_of(&id), id, group, keys: Vec::new(), changed: false });
        if let Some(key) = key
            && !row.keys.iter().any(|k| k.words == key.words && k.section == key.section)
        {
            row.keys.push(key);
        }
    };
    for b in &keymap.bindings {
        let id = match &b.action {
            Action::Command(..) | Action::Send(_) => b.text.clone(),
            Action::Terminal => continue,
        };
        add(id, group_of(section_of(b.section)), Some(key_of_binding(b)));
    }
    for (tokens, act) in &keymap.sequences {
        let id = seq_id(*act);
        add(id, Group::Changes, Some(key_of_sequence(tokens)));
    }
    // Every command the palette lists that a key may run, bound or not; and every act with a sequence.
    for (_, action) in commands::palette_entries() {
        if let Ok((c, _)) = commands::parse_action(&action)
            && !matches!(c.name, "change.generate" | "change.send")
            && !commands::find(c.name).is_some_and(|c| c.args.first().is_some_and(|a| a.name == "confirmed"))
        {
            add(action.clone(), group_of(home_of(&action, defaults)), None);
        }
    }
    for (act, ..) in seq::ACTS {
        add(seq_id(*act), Group::Changes, None);
    }
    let shipped: BTreeMap<String, Vec<String>> = {
        let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for b in &defaults.bindings {
            if !matches!(b.action, Action::Terminal) {
                m.entry(b.text.clone()).or_default().push(format!("{}:{}", section_of(b.section), canon_chord(&b.chord)));
            }
        }
        for (tokens, act) in &defaults.sequences {
            m.entry(seq_id(*act)).or_default().push(format!("change:seq {}", tokens.join(" ")));
        }
        m
    };
    let mut rows: Vec<Row> = by_id.into_values().collect();
    for r in &mut rows {
        let mut now: Vec<String> = r.keys.iter().map(|k| format!("{}:{}", k.section, k.canon)).collect();
        let mut was = shipped.get(&r.id).cloned().unwrap_or_default();
        now.sort();
        now.dedup();
        was.sort();
        was.dedup();
        r.changed = now != was;
        // The keys in a row's own order: chords first, then sequences, each by label.
        r.keys.sort_by(|a, b| (a.sequence, a.label.as_str()).cmp(&(b.sequence, b.label.as_str())));
    }
    rows.sort_by(|a, b| (a.group, a.title.to_lowercase(), a.id.as_str()).cmp(&(b.group, b.title.to_lowercase(), b.id.as_str())));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    fn press(c: char) -> Stroke {
        let ev = KeyEvent { key: Key::Text(c.to_string()), mods: Mods::default() };
        stroke_of(&ev, &Tx::default()).unwrap()
    }

    fn ctrl(c: char, shift: bool) -> Stroke {
        let ev = if cfg!(target_os = "macos") {
            KeyEvent { key: Key::Text(c.to_string()), mods: Mods { ctrl: true, shift, ..Default::default() } }
        } else {
            KeyEvent { key: Key::Command(c), mods: Mods { cmd: true, ctrl: true, shift, ..Default::default() } }
        };
        stroke_of(&ev, &Tx::default()).unwrap()
    }

    fn editor() -> Editor {
        Editor::new("").unwrap()
    }

    #[test]
    fn every_row_is_named_in_words_a_person_reads_and_not_by_its_command_id() {
        let raw: Vec<String> = editor().rows().into_iter().filter(|r| !r.title.chars().next().is_some_and(char::is_uppercase) || r.title.contains('.')).map(|r| format!("{} -> {:?}", r.id, r.title)).collect();
        assert!(raw.is_empty(), "rows with no title of their own: {raw:#?}");
    }

    #[test]
    fn every_command_has_a_row_with_its_shipped_keys_and_none_is_changed() {
        let rows = editor().rows();
        let new_tab = rows.iter().find(|r| r.id == "tab.new").unwrap();
        assert_eq!((new_tab.title.as_str(), new_tab.group), ("New tab", Group::General));
        assert!(new_tab.keys.iter().any(|k| k.words == chord_words(&crate::keys::chord_of("ctrl-shift-t").unwrap())) || cfg!(target_os = "macos"));
        assert!(rows.iter().all(|r| !r.changed), "nothing is changed in a fresh file");
        // Rows for what has no key: a command of the palette, and a sequence act without a command.
        assert!(!rows.iter().any(|r| r.id == "change.generate"), "a command no key may run is not listed");
        assert!(rows.iter().any(|r| r.id == "seq:next-look" && r.keys.iter().any(|k| k.sequence && k.words == "] l")));
        // A command with a chord and a sequence has both in one row.
        let files = rows.iter().find(|r| r.id == "change.files").unwrap();
        assert!(files.keys.iter().any(|k| k.words == "space f" && k.sequence) && files.keys.iter().any(|k| !k.sequence && k.section == "change"), "{files:?}");
        for group in Group::ALL {
            assert!(rows.iter().any(|r| r.group == group), "{group:?}");
        }
    }

    #[test]
    fn a_recorded_key_is_written_in_the_format_the_loader_reads_and_gives_the_command_that_key() {
        let mut ed = editor();
        let said = ed.set("pane.zoom", None, &[ctrl('y', true)], false).unwrap();
        assert!(said.contains("Zoom pane"), "{said}");
        let text = ed.text();
        let (map, problems) = Keymap::with_overrides(&text);
        assert!(problems.is_empty(), "{problems:?}: {text}");
        assert!(map.bindings.iter().any(|b| b.text == "pane.zoom" && b.chord.same_keys(&crate::keys::chord_of("ctrl-shift-y").unwrap(), KeyPlatform::current())), "{text}");
        assert!(ed.row("pane.zoom").unwrap().changed);
    }

    #[test]
    fn a_key_another_command_has_is_refused_naming_it_and_reassigning_takes_it_from_the_other() {
        let mut ed = editor();
        let refused = ed.set("pane.zoom", None, &[ctrl('t', true)], false).unwrap_err();
        let Refusal::Clash { id, title, .. } = &refused else { panic!("{refused:?}") };
        assert_eq!((id.as_str(), title.as_str()), ("tab.new", "New tab"));
        assert!(ed.is_default(), "nothing was written");
        ed.set("pane.zoom", None, &[ctrl('t', true)], true).unwrap();
        assert!(ed.row("tab.new").unwrap().keys.is_empty(), "New tab lost it: {:?}", ed.row("tab.new"));
        assert!(ed.row("pane.zoom").unwrap().keys.iter().any(|k| k.label.to_lowercase().ends_with("shift+t")) || cfg!(target_os = "macos"));
        // Reset puts it back on New tab.
        let said = ed.reset_one("tab.new");
        assert!(said.contains("took"), "{said}");
        assert!(!ed.row("tab.new").unwrap().keys.is_empty());
        assert!(ed.row("pane.zoom").unwrap().keys.iter().all(|k| k.label != ed.row("tab.new").unwrap().keys[0].label));
    }

    #[test]
    fn a_sequence_is_recorded_for_the_changes_view_only_and_is_written_as_words() {
        let mut ed = editor();
        ed.set("change.files", None, &[press('g'), press('f')], false).unwrap();
        let (map, problems) = Keymap::with_overrides(&ed.text());
        assert!(problems.is_empty(), "{problems:?}");
        assert!(map.sequences.iter().any(|(t, a)| t == &["g", "f"] && *a == Act::OpenFiles), "{:?}", map.sequences);
        assert!(ed.text().contains("\"g f\": \"change.files\""), "{}", ed.text());
        // `space f` stays too: the editor adds a key, it does not take the old one away.
        assert!(map.sequences.iter().any(|(t, a)| t == &["space", "f"] && *a == Act::OpenFiles));
        let refused = ed.set("tab.new", None, &[press('g'), press('f')], false).unwrap_err();
        assert_eq!(refused, Refusal::Said("Outside the Changes view a key is one key".into()));
        let refused = ed.set("change.files", None, &[ctrl('j', false).clone(), press('x')], false);
        assert!(refused.is_ok() || refused.is_err(), "no panic");
    }

    #[test]
    fn a_key_that_starts_a_sequence_is_refused_for_a_single_key_and_taking_the_old_one_off_writes_none() {
        let mut ed = editor();
        let refused = ed.set("change.files", None, &[press('g')], false).unwrap_err();
        assert!(matches!(refused, Refusal::Clash { ref title, .. } if title == "Go to the top"), "{refused:?}");
        ed.remove("change.files", "space f");
        assert!(ed.text().contains("\"space f\": \"none\""), "{}", ed.text());
        let (map, problems) = ed.keymap();
        assert!(problems.is_empty(), "{problems:?}");
        assert!(!map.sequences.iter().any(|(t, _)| t == &["space", "f"]));
        let said = ed.reset_one("change.files");
        assert!(said.contains("shipped keys"), "{said}");
        assert!(ed.is_default(), "{}", ed.text());
    }

    #[test]
    fn the_grammar_is_still_enforced_on_a_persons_keys_in_the_changes_view() {
        // The Walkthrough's next step is also the rail's "open a group" while the rail has the keys, which is why only `h`, `l` and the arrows may carry it:
        // on any other key it would mean two things in two modes.
        let mut ed = editor();
        let before = ed.text();
        let refused = ed.set("change.walk:next", Some("l"), &[ctrl('j', false)], false).unwrap_err();
        let Refusal::Said(words) = &refused else { panic!("{refused:?}") };
        assert!(words.contains("would mean") && words.contains("one key keeps one meaning in every mode"), "{words}");
        assert_eq!(ed.text(), before, "nothing was written");
        // A key that means one thing in every mode is free to move.
        assert!(ed.set("change.note:line", Some("c"), &[press('x')], false).is_ok());
    }

    #[test]
    fn reset_all_restores_the_shipped_keys_and_a_file_that_does_not_read_is_refused() {
        let mut ed = editor();
        ed.set("pane.zoom", None, &[ctrl('y', true)], false).unwrap();
        ed.remove("tab.new", &ed.row("tab.new").unwrap().keys[0].words.clone());
        assert!(!ed.is_default());
        ed.reset_all();
        assert!(ed.is_default() && ed.rows().iter().all(|r| !r.changed));
        assert!(Editor::new("{ nope").is_err());
    }

    #[test]
    fn chord_words_read_back_as_the_same_chord() {
        for spec in ["mod+shift+t", "ctrl+alt+left", "mod+minus", "mod+plus", "f2", "shift+f2", "mod+shift+bracketright", "alt+1", "mod+comma"] {
            let chord = Chord::parse(spec).unwrap();
            let back = crate::keys::chord_of(&chord_words(&chord)).unwrap_or_else(|e| panic!("{spec}: {e}"));
            assert!(chord.same_keys(&back, KeyPlatform::current()), "{spec} -> {} -> {back:?}", chord_words(&chord));
        }
    }

    /// The keys help and the editor name every default key in words a person reads: the title of no action holds a command's name, a `name:value` shorthand, a
    /// quote's escape or a bare control character.
    #[test]
    fn no_default_key_is_named_by_a_command_id_or_a_control_character() {
        let keymap = crate::keys::Keymap::defaults();
        let listing = keymap.listing();
        assert!(listing.len() > 30);
        for (_, label, action) in listing {
            let title = title_of(&action);
            let bare = title.split_whitespace().any(|w| w.len() > 3 && w.contains(['.', '_']) && !w.ends_with('.'));
            assert!(!bare && !title.contains("\\u{") && !title.contains(&action) && !title.chars().any(char::is_control) && title.chars().next().is_some_and(char::is_uppercase), "{label} -> {action}: {title:?}");
        }
    }

    #[test]
    fn a_key_that_types_a_control_character_says_it_as_a_person_reads_it() {
        assert_eq!(title_of("send:\u{17}"), "Type \u{201c}^W\u{201d} into the terminal");
        assert_eq!(title_of("send:\u{1b}b"), "Type \u{201c}Esc b\u{201d} into the terminal");
        assert_eq!(title_of("send:ls\r"), "Type \u{201c}ls^M\u{201d} into the terminal");
        assert_eq!(title_of("tab.select:3"), "Go to tab 3");
    }
}
