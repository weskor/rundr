//! The Settings page, in the window: what follows a change of the settings, and which page is in front. The page, its sections and the shortcut editor are the feature's
//! (`crates/features/settings`).

use rundr_feature_review::traits::*;
use rundr_feature_walkthrough::traits::*;
use crate::state::Rundr;
use opencode_ui::popup::Menu;
use rundr_core::machine_state::Reach;
use rundr_feature_settings::machines::Machine;
use crate::settings_page::AppPage;
use rundr_feature_settings::{Entry, Later, Page, PageHost, PageView, Pick};
use rundr_settings::keys::Keymap;
use rune::Tx;

impl Rundr {
    /// Draws the windows' text as Appearance › Text rendering says (`rundr_settings::rendering`: the default is the text without font smoothing on a Mac).
    pub fn text_rendering_poll(&mut self, tx: &mut Tx) {
        for effect in rundr_settings::rendering::apply(&mut self.oc.rendering, self.settings.text_renderer, tx) {
            match effect {
                rundr_settings::rendering::Effect::Announce(name) => rundr_kernel::host::ShellHost::toast(self, &format!("Text rendering: {name}"), "", false),
                rundr_settings::rendering::Effect::Log(line) => eprintln!("{line}"),
            }
        }
    }

    /// Whether a full page (Settings, Automations or Repositories) is in front of the panes.
    pub fn page_front(&self) -> bool {
        self.page.open || self.autos.is_open() || self.toolbox.repositories.is_open()
    }

    /// What follows a change to `self.settings` made on the page: it is put in range, written, and applied to the window as a reload of the file would.
    pub fn settings_changed(&mut self) {
        self.settings = self.settings.clone().clamped();
        crate::look::apply(&self.settings);
        rundr_feature_settings::colours::sync(self);
        self.write_settings();
        self.change_apply_options();
        self.instructions_read_all();
        self.skills_follow();
    }

    /// How a machine (`None`: this computer) is reached, as the sidebar and the lists say it: the core's word, and whether its spaces have come.
    pub fn machine_reach(&self, name: Option<&str>) -> Reach {
        let state = name.and_then(|n| self.link.machines.iter().find(|m| m["name"] == n).and_then(|m| m["state"].as_str())).unwrap_or("connected");
        Reach::of(state, name.is_none() || self.link.documents.get(name.unwrap_or_default()).is_some_and(|sl| sl.layout() == "ready"))
    }

    /// This computer first, then the machines of the layout documents, then the ones core lists that have none.
    pub fn machine_list(&self) -> Vec<Machine> {
    let mut names: Vec<Option<String>> = vec![None];
    names.extend(self.link.documents.keys().filter(|m| !m.is_empty()).map(|m| Some(m.clone())));
    for m in self.link.machines.iter().filter_map(|m| m["name"].as_str()) {
        if !names.iter().any(|n| n.as_deref() == Some(m)) {
            names.push(Some(m.to_owned()));
        }
    }
    names
        .into_iter()
        .map(|name| {
            let key = name.clone().unwrap_or_default();
            let slot = self.link.documents.get(&key);
            let state = name.as_ref().and_then(|n| self.link.machines.iter().find(|m| m["name"] == n.as_str()).and_then(|m| m["state"].as_str())).unwrap_or("connected").to_owned();
            let reach = self.machine_reach(name.as_deref());
            let error = slot.and_then(|sl| sl.error.clone());
            let detail = match &error {
                Some(e) if reach != Reach::Connected => e.clone(),
                _ if reach == Reach::Connecting => "Its spaces are not available yet".to_owned(),
                _ => match self.model.spaces.iter().filter(|sp| sp.machine == name).count() {
                    0 => "No spaces yet".to_owned(),
                    1 => "1 space".to_owned(),
                    n => format!("{n} spaces"),
                },
            };
            Machine { name, state, detail, reach, error }
        })
        .collect()
    }
}

impl PageHost for Rundr {
    type App = AppPage;

    fn page(&self) -> &Page<AppPage> {
        &self.page
    }

    fn page_mut(&mut self) -> &mut Page<AppPage> {
        &mut self.page
    }

    fn leave_other_pages(&mut self) {
        self.show_page(super::Front::Settings);
    }

    fn page_opened(&mut self) {
        self.page.app.sync_edits(&self.settings);
        self.page.app.voices = crate::speech::voices();
        self.page.app.voice_language = crate::speech::narration_language(&crate::speech::system_language());
        self.begin_offer();
        rundr_feature_settings::colours::refresh(self);
    }

    fn forget_walk_plan(&mut self) {
        PlanActs::forget_walk_plan(self);
    }

    fn is_narrow(&self) -> bool {
        crate::narrow::is(self)
    }

    fn headless(&self) -> bool {
        crate::scenes::requested()
    }

    fn show_menu(&mut self, menu: Menu, anchor: &str, tx: &mut Tx, pick: Pick<Rundr>) {
        Rundr::show_menu(self, menu, anchor, tx, move |s: &mut Rundr, id, tx| pick(s, id, tx));
    }

    fn menu_open_at(&self, anchor: &str) -> bool {
        self.oc.popup.open_at(anchor)
    }

    fn post(&self, later: Later<Rundr>) {
        self.host.post(move |s: &mut Rundr, tx: &mut Tx| later(s, tx));
    }

    fn machines(&self) -> Vec<Machine> {
        self.machine_list()
    }

    fn settings_error(&self) -> Option<&str> {
        self.settings_file.error.as_deref()
    }

    fn keys_problems(&self) -> &[String] {
        &self.keys.problems
    }

    fn set_keys(&mut self, keymap: Keymap, problems: Vec<String>, stamp: Option<std::time::SystemTime>) {
        self.keys.stamp = stamp;
        self.set_keymap(keymap);
        self.keys.problems = problems;
    }

    fn choose_color_theme(&mut self, id: &str) {
        Rundr::choose_color_theme(self, id);
    }

    fn alert_test(&mut self, kind: rundr_settings::alerts::Kind) {
        Rundr::alert_test(self, kind);
    }
}

impl PageView for Rundr {
    fn registry() -> Vec<Entry<Rundr>> {
        crate::settings_page::registry()
    }
}
