//! What reaches a terminal from outside the program: pasted text, a pasted image, files dropped
//! on it. As in herdr-app's `terminal.rs`: paths go in quoted, as a paste (agents read a
//! dropped image that way), and for a terminal on another machine each file is first sent
//! there (`terminal.put`, the API behind `hc put`) and its path *there* is pasted.

use crate::state::Rundr;
use base64::Engine;
use rune::{Key, KeyEvent, Mods, PhysicalKeyCode, Tx};
use serde_json::{Value, json};
use std::path::PathBuf;

/// The core refuses larger files than this (8 MB raw).
const PUT_LIMIT: usize = 8 * 1024 * 1024;
/// How long the core may take to land one file on another machine.
const PUT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Paths as a shell reads them, space-separated with a trailing space: bare when plain, else
/// single-quoted (`'` escaped as the shell wants it).
pub fn quote_paths(paths: impl IntoIterator<Item = String>) -> String {
    let quote = |p: String| {
        if !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+=,:@%~".contains(c)) {
            return p;
        }
        if cfg!(windows) { format!("'{}'", p.replace('\'', "''")) } else { format!("'{}'", p.replace('\'', "'\\''")) }
    };
    let mut out: String = paths.into_iter().map(quote).collect::<Vec<_>>().join(" ");
    out.push(' ');
    out
}

/// A key as the terminal got it: what `terminal_view`'s intercept hands over.
pub struct Pressed {
    pub event: KeyEvent,
    pub physical: Option<PhysicalKeyCode>,
    pub base: Option<char>,
}

impl Pressed {
    /// Ctrl+V, for when the command is run without the key.
    fn ctrl_v() -> Pressed {
        Pressed { event: KeyEvent { key: Key::Text("v".into()), mods: Mods { ctrl: true, ..Mods::default() } }, physical: None, base: Some('v') }
    }
}

/// What goes to a terminal on another machine: bytes the window has (a clipboard image) or a file the worker reads.
enum Put {
    Bytes(Vec<u8>),
    File(PathBuf),
}

impl Rundr {
    /// Types text into the terminal as a paste (bracketed when the program asked for that), and shows its end. What the person pastes goes through
    /// [`Rundr::paste_text`] first (the paste guard); this is what it ends in.
    pub(crate) fn paste_into(&self, key: &str, text: &str) {
        let Some(slot) = self.terms.get(key) else { return };
        let bytes = slot.term.paste_bytes(text);
        slot.term.scroll_to_bottom();
        self.terminal_input(key, &bytes);
    }

    /// `terminal.paste`: the clipboard's text; with no text, an image for a terminal on another
    /// machine (a local program reads the clipboard itself).
    pub fn paste(&mut self, tx: &mut Tx) {
        let Some(key) = self.keyboard_key() else { return };
        tx.read_clipboard(move |s: &mut Rundr, content, tx| {
            if !content.text().is_empty() {
                // A pane that is still starting holds a one-line paste for itself, or says it did not (`starts`): there is no terminal yet to ask the paste rule about.
                if s.starts.get(&key).is_some() {
                    return s.start_paste(&key, content.text(), tx);
                }
                rundr_feature_terminal_safety::paste_text(s, &key, content.text());
            } else if let Some(image) = content.image() {
                s.send_image(&key, image.png());
            }
        });
    }

    /// `terminal.paste_image` (Ctrl+V): the image for a terminal on another machine, as a file
    /// there; otherwise the key goes on to the program. False when the key wasn't taken (it
    /// went on): the terminal that offered it sends it itself.
    pub fn paste_image(&mut self, pressed: Option<Pressed>, tx: &mut Tx) -> bool {
        let Some(key) = self.keyboard_key() else { return false };
        let remote = self.terms.get(&key).is_some_and(|s| s.address.contains('/'));
        if !remote {
            if pressed.is_some() {
                return false;
            }
            self.press(&key, &Pressed::ctrl_v());
            return true;
        }
        let pressed = pressed.unwrap_or_else(Pressed::ctrl_v);
        tx.read_clipboard(move |s: &mut Rundr, content, _| match content.image() {
            Some(image) => s.send_image(&key, image.png()),
            None => s.press(&key, &pressed),
        });
        true
    }

    fn press(&self, key: &str, pressed: &Pressed) {
        let Some(slot) = self.terms.get(key) else { return };
        slot.term.key_down(&pressed.event, pressed.physical, pressed.base);
        let bytes = slot.term.take_outgoing();
        self.terminal_input(key, &bytes);
    }

    /// An image from the clipboard for a terminal on another machine: its agent reads that
    /// machine's clipboard, so the picture goes there as a file and its path is pasted.
    fn send_image(&mut self, key: &str, png: &[u8]) {
        if !self.terms.get(key).is_some_and(|s| s.address.contains('/')) {
            return;
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        self.put_there(key, vec![(format!("rundr-paste-{stamp}.png"), Put::Bytes(png.to_vec()))]);
    }

    /// Files dropped on a terminal: their paths typed in, quoted, as a paste. A terminal on
    /// another machine gets each file copied there first, and its path there.
    pub fn dropped(&mut self, key: &str, paths: &[PathBuf]) {
        let Some(slot) = self.terms.get(key) else { return };
        if !slot.address.contains('/') {
            let text = quote_paths(paths.iter().map(|p| p.to_string_lossy().into_owned()));
            return rundr_feature_terminal_safety::paste_text(self, key, &text);
        }
        let files: Vec<(String, Put)> = paths.iter().filter_map(|p| Some((p.file_name()?.to_string_lossy().into_owned(), Put::File(p.clone())))).collect();
        self.put_there(key, files);
    }

    /// Sends files beside a terminal on another machine and pastes where they landed. A file is read, and its size looked at first, on the worker that sends it: never on the window's thread.
    fn put_there(&mut self, key: &str, files: Vec<(String, Put)>) {
        let (Some(core), Some(slot)) = (self.core.clone(), self.terms.get(key)) else { return };
        let (address, key) = (slot.address.clone(), key.to_owned());
        self.host.spawn("rundr-put", move |host| {
            let asked = files.len();
            let landed: Vec<String> = files
                .into_iter()
                .filter_map(|(name, source)| {
                    let bytes = match source {
                        Put::Bytes(bytes) => bytes,
                        Put::File(path) => std::fs::metadata(&path).ok().filter(|m| m.len() <= PUT_LIMIT as u64).and_then(|_| std::fs::read(&path).ok()).filter(|b| b.len() <= PUT_LIMIT)?,
                    };
                    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
                    let reply = core.call_timeout("terminal.put", json!({ "terminal": address, "name": name, "data": data }), PUT_TIMEOUT);
                    match reply {
                        Ok(v) => v.get("path").and_then(Value::as_str).map(str::to_owned),
                        Err(e) => {
                            tracing::warn!("sending {name} to {address}: {e:#}");
                            None
                        }
                    }
                })
                .collect();
            let short = landed.len() < asked;
            host.post(move |s, _| {
                if short {
                    s.toast("Could not send a file", format!("Files must be readable and at most {} MB to go to another machine.", PUT_LIMIT >> 20), true, None);
                }
                if !landed.is_empty() {
                    rundr_feature_terminal_safety::paste_text(s, &key, &quote_paths(landed));
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(windows))]
    fn dropped_paths_are_typed_as_the_shell_reads_them() {
        let q = |v: &[&str]| quote_paths(v.iter().map(|s| s.to_string()));
        assert_eq!(q(&["/tmp/shot.png"]), "/tmp/shot.png ");
        assert_eq!(q(&["/tmp/my shot.png", "/a/b"]), "'/tmp/my shot.png' /a/b ");
        assert_eq!(q(&["/tmp/it's.png"]), "'/tmp/it'\\''s.png' ");
        assert_eq!(q(&[""]), "'' ");
    }
}
