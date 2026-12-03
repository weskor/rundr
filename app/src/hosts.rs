//! The window's side of the feature crates: each feature (`crates/features/*`) is handed `&mut dyn <Feature>Host`, and the traits are implemented here on the state
//! (`Rundr`), one file for each feature. What every feature gets, [`ShellHost`], is implemented here too.
//!
//! The window also builds the [`Registry`] the features list their commands and palette entries in (`registry`), once.

mod dialog;
pub(crate) mod open_in;
#[cfg(test)]
mod open_in_ui_tests;
mod worktree;
pub(crate) mod worktree_scene;
#[cfg(test)]
mod worktree_tests;

pub(crate) use worktree::default_git;

use crate::state::{Host, Rundr};
use rundr_kernel::host::{Background, ShellHost};
use rundr_kernel::registry::Registry;
use std::sync::LazyLock;

/// What every feature lists in the window's tables: their commands and palette entries (`commands::all`, `commands::palette_entries`).
pub fn registry() -> &'static Registry {
    static REGISTRY: LazyLock<Registry> = LazyLock::new(|| {
        let mut r = Registry::new();
        crate::open_in::register(&mut r);
        rundr_feature_worktree::register(&mut r);
        r
    });
    &REGISTRY
}

impl Background for Host {
    fn background(&self, name: &str, work: Box<dyn FnOnce() + Send>) {
        self.spawn(name, move |host| {
            work();
            host.post(|_, _| {});
        });
    }
}

impl Background for Rundr {
    fn background(&self, name: &str, work: Box<dyn FnOnce() + Send>) {
        self.host.background(name, work);
    }
}

impl ShellHost for Rundr {
    fn toast(&mut self, title: &str, body: &str, error: bool) {
        Rundr::toast(self, title, body, error, None);
    }

    fn seam(&self, name: &str) -> Option<String> {
        crate::scenes::seam(name)
    }

    fn seams_allowed(&self) -> bool {
        crate::scenes::seams_allowed()
    }
}
