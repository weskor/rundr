//! The window's side of the feature crates: each feature (`crates/features/*`) is handed `&mut dyn <Feature>Host`, and the traits are implemented here on the state
//! (`Rundr`), one file for each feature. What every feature gets, [`ShellHost`], is implemented here too.
//!
//! The window also builds the [`Registry`] the features list their commands and palette entries in (`registry`), once.

mod change;
mod dialog;
mod dictation;
mod ports;
mod repositories;
#[cfg(test)]
mod repositories_tests;
mod automations;
mod agent_panel;
#[cfg(test)]
mod pages_tests;
#[cfg(test)]
mod automations_tests;
#[cfg(test)]
mod focus_return_tests;
#[cfg(test)]
mod agent_panel_tests;
#[cfg(test)]
mod row_estimate_tests;
#[cfg(test)]
mod automations_calls_tests;
mod files;
#[cfg(test)]
mod files_tests;
mod find_files;
#[cfg(test)]
mod keyedit_tests;
#[cfg(test)]
mod find_files_tests;
mod rewind;
#[cfg(test)]
mod rewind_tests;
mod settings;
mod terminal_safety;
#[cfg(test)]
mod dictation_tests;
mod tips;
mod updates;
#[cfg(test)]
mod tips_tests;
pub(crate) mod open_in;
pub(crate) mod overview;
mod review;
#[cfg(test)]
mod review_tests;
mod walkthrough;
#[cfg(test)]
mod walkthrough_tests;
#[cfg(test)]
mod open_in_ui_tests;
mod worktree;
#[cfg(test)]
mod worktree_tests;

pub(crate) use worktree::default_git;

/// The page that takes the main area from the panes: one at a time.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Front { Panes, Settings, Automations, Repositories }

impl Rundr {
    /// The ONE place that says which pages are shut when `front` comes to the front (the panes: all): every way a page opens or the window goes elsewhere calls it.
    pub(crate) fn show_page(&mut self, front: Front) {
        if front != Front::Settings { rundr_feature_settings::close_settings(self) }
        if front != Front::Automations { rundr_feature_automations_ui::close_autos(self) }
        if front != Front::Repositories { rundr_feature_repositories::close(self) }
    }
}

use crate::state::{Host, Rundr};
use rundr_kernel::host::{Background, SceneHost, ShellHost};
use rundr_core::model::Model;
use serde_json::Value;
use rundr_settings::{Settings, SettingsHost};
use std::sync::LazyLock;

/// The registry of the window's state: its commands, scenes, stories and areas.
pub type Registry = rundr_ui::story::Registry<Rundr>;

/// What the features list in the window's tables, with the window's own, built once: the commands (`commands::all`), the palette's entries, the scenes (`scenes::table`),
/// the stories (`stories::all`) and the areas of `look.sh` (`scenes::areas`). The order is the window's own areas that must come first, the features', then the catch-all areas.
pub fn registry() -> &'static Registry {
    static REGISTRY: LazyLock<Registry> = LazyLock::new(|| {
        let mut r = Registry::new();
        crate::scenes::register(&mut r);
        #[cfg(feature = "dev")]
        crate::scenes::perf::register(&mut r);
        crate::scenes::areas::register_first(&mut r);
        crate::stories::register(&mut r);
        rundr_feature_open_in::register(&mut r);
        rundr_feature_settings::register(&mut r);
        rundr_feature_worktree::register(&mut r);
        rundr_feature_spaces::register(&mut r);
        rundr_feature_repositories::register(&mut r);
        rundr_feature_updates::register(&mut r);
        rundr_feature_files::register(&mut r);
        rundr_feature_automations_ui::register(&mut r);
        rundr_feature_agent_panel::register(&mut r);
        rundr_feature_find_files::register(&mut r);
        rundr_feature_rewind::register(&mut r);
        rundr_feature_tips::register(&mut r);
        rundr_feature_dictation::register(&mut r);
        rundr_feature_ports::register(&mut r);
        rundr_feature_overview::register(&mut r);
        rundr_feature_walkthrough::register(&mut r);
        rundr_feature_review::register(&mut r);
        crate::scenes::areas::register_last(&mut r);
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

    fn dark(&self) -> bool {
        Rundr::dark(self)
    }
}

impl SettingsHost for Rundr {
    fn settings(&self) -> &Settings {
        &self.settings
    }

    fn settings_mut(&mut self) -> &mut Settings {
        &mut self.settings
    }

    fn settings_changed(&mut self) {
        Rundr::settings_changed(self);
    }

    fn keymap(&self) -> &rundr_settings::keys::Keymap {
        &self.keys.map
    }
}

impl SceneHost for Rundr {
    fn model_mut(&mut self) -> &mut Model {
        &mut self.model
    }

    fn machines_mut(&mut self) -> &mut Vec<Value> {
        &mut self.link.machines
    }

    fn scene_base(&mut self) {
        crate::scenes::base(self);
    }

    fn scene_listing(&mut self, terminals: Value) {
        crate::scenes::listing(self, terminals);
    }

    fn scene_from(&mut self, name: &str) {
        let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no scene {name:?}"));
        build(self);
    }

    fn scene_screen(&mut self, pane: &str, address: &str, bytes: &str) {
        crate::scenes::screen(self, pane, address, bytes);
    }

    fn scene_focus(&mut self, pane: &str) {
        crate::scenes::focus(self, pane);
    }

    fn scene_repo(&mut self, address: &str, top: &str, main: &str, branch: &str) {
        crate::scenes::repo(self, address, top, main, branch);
    }

    fn scene_cwd(&mut self, address: &str, folder: &str) {
        self.known.cwds.insert(address.to_owned(), folder.to_owned());
    }
}

impl rundr_ui::mermaid_view::DiagramHost for Rundr {
    fn diagram_panes(&mut self, space: &str, home: rundr_ui::mermaid_view::Home) -> Option<&mut rundr_ui::mermaid_view::Panes> {
        match home {
            rundr_ui::mermaid_view::Home::Change => self.changes.get_mut(space).map(|v| &mut v.views.mermaid),
            rundr_ui::mermaid_view::Home::Files(id) => self.files.panes.get_mut(space)?.tabs.list.iter_mut().find(|t| t.id == id).map(|t| &mut t.diagrams),
            rundr_ui::mermaid_view::Home::Agent => rundr_feature_agent_panel::diagram_panes(self, space),
        }
    }
}
