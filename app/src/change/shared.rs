//! One object per session folder, shared by every view of that session in this process.
//!
//! Several spaces can stand on one worktree, so several views can hold the same session. Each of them used to keep its own copy
//! of `coverage.json` and `notes.json` and write the whole file, so the second to write deleted what the first had added. Now the
//! first view to open a session makes its [`Cover`](super::cover::Cover) and [`Notes`](super::notes::Notes) and registers them
//! here by folder; a view that opens the same folder while one is alive gets that one, and what it read from the disk is dropped
//! (the live object is newer). The registry holds them weakly: once no view has one, it is gone and the disk is the truth.
//!
//! The registry is per thread, which is the window's thread: that is where views are made and edited.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

pub struct Registry<T> {
    live: RefCell<HashMap<PathBuf, Weak<RefCell<T>>>>,
}

impl<T> Default for Registry<T> {
    fn default() -> Registry<T> {
        Registry { live: RefCell::new(HashMap::new()) }
    }
}

impl<T> Registry<T> {
    /// The live object of `dir`, or a new one from `make`, which is then the live one.
    pub fn get_or(&self, dir: &Path, make: impl FnOnce() -> T) -> Rc<RefCell<T>> {
        let mut live = self.live.borrow_mut();
        live.retain(|_, w| w.strong_count() > 0);
        if let Some(found) = live.get(dir).and_then(Weak::upgrade) {
            return found;
        }
        let made = Rc::new(RefCell::new(make()));
        live.insert(dir.to_owned(), Rc::downgrade(&made));
        made
    }
}
