//! Dictation, in the window: the feature's host (`rundr_feature_dictation::DictationHost`) on the state. The machine, Hex's client and the mic are the feature's
//! (`crates/features/dictation`); the text fields and overlays the words may go into, the terminals and their paste guard and the worker threads are the window's.

use crate::state::{Overlay, Rundr};
use rundr_feature_dictation::{Dictation, DictationHost};
use rundr_ui::post::Work;
use rune::{TextEdit, Tx};
use std::sync::Arc;

impl DictationHost for Rundr {
    fn dictation(&self) -> &Dictation {
        &self.toolbox.dictation
    }

    fn dictation_mut(&mut self) -> &mut Dictation {
        &mut self.toolbox.dictation
    }

    fn window_active(&self) -> bool {
        self.look.window_active
    }

    fn keyboard_place(&self) -> Option<String> {
        self.keyboard_key()
    }

    /// The top dialog's field (the palette, a prompt, the keys help's and Search in files'), the Settings search, the Changes view's ask prompt and search.
    fn input_field(&mut self) -> Option<&mut TextEdit> {
        match self.over.overlays.last() {
            Some(Overlay::Palette) => return Some(&mut self.over.palette.edit),
            Some(Overlay::Prompt { .. }) => return Some(&mut self.over.prompt),
            Some(Overlay::HeldEdit) => return self.delivery.held_edit.as_mut().map(|e| &mut e.field),
            Some(Overlay::Help) => return Some(&mut self.over.help_search),
            Some(Overlay::FindFiles) => return Some(&mut self.toolbox.find.query),
            Some(_) => return None,
            None => {}
        }
        if self.page.open && self.page.search.focused {
            return Some(&mut self.page.search);
        }
        if self.changes.review.ask_edit.focused {
            return Some(&mut self.changes.review.ask_edit);
        }
        if self.changes.review.search_edit.focused {
            return Some(&mut self.changes.review.search_edit);
        }
        None
    }

    fn paste_into_terminal(&mut self, words: &str) -> bool {
        match self.keyboard_key() {
            Some(key) if self.panes.terms.contains_key(&key) => {
                rundr_feature_terminal_safety::paste_text(self, &key, words);
                true
            }
            _ => false,
        }
    }

    fn spawn(&self, name: &str, work: Work<dyn DictationHost>) {
        self.host.spawn(name, move |host| {
            work(Arc::new(move |then| {
                host.post(move |s: &mut Rundr, tx: &mut Tx| then(s, tx));
            }));
        });
    }
}
