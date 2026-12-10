//! The shortcut editor's model: every command with the keys it has now, and the changes a person makes to them, written to `keys.json` in the format
//! `keys.rs` loads (herdr-app's key words, `none` to take a key off, a `change` key of several words for a sequence, `seq:<name>` for an act that has
//! no command). Nothing here draws or touches the window: an [`Editor`] holds the person's file and the shipped keys, answers what the keys are, and
//! refuses a change that would clash, would break the Changes view's grammar (one key, one meaning, in every mode: `crate::grammar`) or would not load.
//!
//! The recording of a key press is adapted from `anomalyco/opencode-rune@be828df features/settings/src/pages/shortcuts.rs` (MIT): `chord_of` and the
//! rule that a key a sequence starts with, or that starts with it, is refused.

use crate::seq::{self as seq, Act};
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

/// The part of the app a command belongs to, as the palette and the Shortcuts page list it: by what the command's name starts with (`pane.zoom` is the window's), and by where the key works.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Window,
    Terminal,
    Changes,
    Automations,
}

impl Area {
    pub const ALL: [Area; 4] = [Area::Window, Area::Terminal, Area::Changes, Area::Automations];

    pub fn title(self) -> &'static str {
        match self {
            Area::Window => "Window",
            Area::Terminal => "Terminal",
            Area::Changes => "Changes",
            Area::Automations => "Automations",
        }
    }
}

impl Row {
    /// The area this row is listed under.
    pub fn area(&self) -> Area {
        match self.group {
            Group::Terminal => Area::Terminal,
            Group::Changes => Area::Changes,
            Group::General => match self.id.split_once(['.', ':']).map_or(self.id.as_str(), |(head, _)| head) {
                "terminal" => Area::Terminal,
                "change" | "requests" | "request" | "sends" => Area::Changes,
                "automations" | "automation" | "board" | "agent" => Area::Automations,
                _ => Area::Window,
            },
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
    /// The caps it is drawn as: its chord's (`rundr_ui::widgets::chord_caps`), or a sequence's keys.
    pub caps: Vec<String>,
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
                ChordMod::Hyper => "hyper",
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
/// sequence word. `None` for a bare modifier and a key a chord has no name for, and while Linux's `Meta` is held on a bit of its own: Rune never matches a chord then, so a
/// key recorded under it would be saved and never fire. Hyper is not in `KeyEvent::mods`; it is read from `tx` and makes `hyper-` chords (which `keys::find` matches with `matches_tx`), never a sequence word.
pub fn stroke_of(ev: &KeyEvent, tx: &Tx) -> Option<Stroke> {
    let held = tx.key_modifier_state();
    if held.xkb_meta() {
        return None;
    }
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
    if held.hyper() {
        chord = chord.with(ChordMod::Hyper);
    }
    if m.alt {
        chord = chord.with(ChordMod::Alt);
    }
    if m.shift {
        // A shifted letter or symbol is its own key as the sequencer knows it (`G`), and Shift with the unshifted key as a chord.
        chord = chord.with(ChordMod::Shift);
    }
    Some(Stroke { chord, token: crate::seq::token_of(ev).filter(|_| !held.hyper()) })
}

/// What a toast says when `action` did not work, in a person's words: "Split right didn\u{2019}t work"; a command the palette has no title for is "That didn\u{2019}t work".
pub fn failed_words(action: &str) -> String {
    let title = title_of(action);
    if title.is_empty() || title.contains(['.', ':']) { "That didn\u{2019}t work".to_owned() } else { format!("{title} didn\u{2019}t work") }
}

/// The shipped title of a command, in the palette's words; the fallbacks say what a key does when the palette has no entry for it.
pub fn title_of(action: &str) -> String {
    if let Some(act) = action.strip_prefix("seq:").and_then(Act::from_name) {
        return act.title().to_owned();
    }
    if let Some((title, _)) = crate::keys::catalog().palette_entries().into_iter().find(|(_, a)| a == action) {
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
        ("change.mark", "file") => "Mark the file as viewed".to_owned(),
        ("change.mode", "walkthrough") => "Show the Walkthrough".to_owned(),
        ("change.mode", "review") => "Show Review".to_owned(),
        ("change.mode", "overview") => "Show the Overview".to_owned(),
        ("change.back", _) => "Step back, or close the panel".to_owned(),
        ("change.peel", _) => "Step back, never closing the tab".to_owned(),
        ("change.note", "line") => "Write a note on the line or selection".to_owned(),
        ("change.note", "hunk") => "Write a note on the hunk".to_owned(),
        ("change.note", "edit") => "Edit the note under the cursor".to_owned(),
        ("change.select", "start") => "Start a selection of lines".to_owned(),
        ("change.ask", _) => "Ask the agent about this selection".to_owned(),
        ("change.walk", to) => walk_title(to),
        ("app.help", _) => "Keyboard shortcuts".to_owned(),
        #[cfg(feature = "dev")]
        ("app.frame_times", _) => "Developer: frame times".to_owned(),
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
    if name.starts_with("change.") && !matches!(name, "change.open" | "change.close" | "change.instructions" | "change.generate") {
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
    Press { section: section_of(b.section), words: chord_words(&b.chord), label: b.chord.label(), caps: rundr_ui::widgets::chord_caps(b.chord), sequence: false, canon: canon_chord(&b.chord) }
}

fn key_of_sequence(tokens: &[String]) -> Press {
    let words = tokens.join(" ");
    Press { section: "change", words: words.clone(), label: words.clone(), caps: crate::seq::sequence_caps(&words), sequence: true, canon: format!("seq {words}") }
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
        Ok(Editor { overrides, defaults: crate::keys::catalog().defaults() })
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
        crate::keys::catalog().with_overrides(&self.text())
    }

    /// Every command with its keys, the unassigned too, by group and title.
    pub fn rows(&self) -> Vec<Row> {
        let (keymap, _) = self.keymap();
        rows_of(&keymap, &self.defaults)
    }

    /// The row called `id`.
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
        let key = if sequence { key_of_sequence(&words.split(' ').map(str::to_owned).collect::<Vec<_>>()) } else { Press { section: home_static(home), words: words.clone(), label: strokes[0].chord.label(), caps: rundr_ui::widgets::chord_caps(strokes[0].chord), sequence: false, canon: canon_chord(&strokes[0].chord) } };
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
            let (old_rows, new_rows) = (crate::grammar::rows(&before.keymap().0), crate::grammar::rows(&keymap));
            let known: Vec<String> = crate::grammar::ambiguous(&old_rows).into_iter().map(|(k, _)| k).collect();
            if let Some((bad, meanings)) = crate::grammar::ambiguous(&new_rows).into_iter().find(|(k, _)| !known.contains(k)) {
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
    // Every command the palette lists that a key may run, bound or not (`Command::keyable`); and every act with a sequence.
    for (_, action) in crate::keys::catalog().palette_entries() {
        if crate::keys::catalog().keyable(&action) {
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
