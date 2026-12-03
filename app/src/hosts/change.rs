//! What the window gives the features that draw the Changes view in common (Review, the Walkthrough, the Overview): the Change views and which is in front, where a space is, the facts of the
//! window and of the request watcher as data, the commands, menus and threads a feature starts, and the system's opener. Each is declared once, below the features
//! (`rundr_change::host`, `rundr_change::request`, `rundr_ui::window`, `rundr_kernel::host::Opener`), and implemented once, here.

use crate::change::ChangeView;
use crate::state::Rundr;
use opencode_ui::popup::Menu;
use rundr_change::host::{Around, ChangeHost, Place};
use rundr_change::request::{Facts, RequestFacts, Watch};
use rundr_change::{ChangeUi, Mode};
use rundr_kernel::host::Opener;
use rundr_ui::post::Work;
use rundr_ui::window::{Commands, Effects};
use rune::Tx;
use std::sync::Arc;

impl ChangeHost for Rundr {
    type Views = crate::change::views::Views;

    fn view(&self, space: &str) -> Option<&ChangeView> {
        self.changes.views.get(space)
    }

    fn view_mut(&mut self, space: &str) -> Option<&mut ChangeView> {
        self.changes.views.get_mut(space)
    }

    fn views(&self) -> impl Iterator<Item = (&String, &ChangeView)> {
        self.changes.views.iter()
    }

    fn views_mut(&mut self) -> impl Iterator<Item = (&String, &mut ChangeView)> {
        self.changes.views.iter_mut()
    }

    fn change_front(&self) -> Option<&str> {
        Rundr::change_front(self)
    }

    fn place(&self, space: &str) -> Place {
        if self.model.space(space).is_none() {
            Place::Gone
        } else if Rundr::change_is_remote(self, space) {
            Place::Remote
        } else {
            Place::Here
        }
    }

    fn around(&self) -> Around<'_> {
        Around { scene: crate::scenes::requested(), active: self.window_active, selected: self.model.active.as_deref(), sidebar_taken: Rundr::sidebar_taken(self), tree_width: self.ui.tree_width, walk_split: self.ui.walk_split }
    }

    fn change_ui(&self, space: &str) -> Option<&ChangeUi> {
        self.ui.change.get(space)
    }

    fn change_ui_mut(&mut self, space: &str) -> &mut ChangeUi {
        self.ui.change.entry(space.to_owned()).or_default()
    }

    fn change_mode(&mut self, mode: Mode, tx: &mut Tx) {
        Rundr::change_mode(self, mode, tx);
    }

    fn change_remember(&mut self, tx: &mut Tx) {
        Rundr::change_remember(self, tx);
    }
}

impl RequestFacts for Rundr {
    fn request(&self, space: &str) -> Facts<'_> {
        let detail = Rundr::request_detail(self, space);
        Facts {
            fetch: detail.map(|d| &d.fetch),
            details: detail.and_then(|d| d.details.as_ref()),
            info: Rundr::request_info(self, space),
            event: Rundr::request_event(self, space),
            problem: self.requests.problem(space),
            watch: if self.requests.is_given_up(space) { Watch::GivenUp } else { Watch::Watching },
            origin: self.requests.known_of(space).map(|k| &k.origin),
            top: self.model.space(space).and_then(|sp| self.model.space_info(sp)).map(|info| info.top.as_str()),
        }
    }
}

impl Commands for Rundr {
    fn run(&mut self, command: &str, args: serde_json::Value, tx: &mut Tx) {
        Rundr::run(self, command, args, tx);
    }
}

impl Effects for Rundr {
    fn show_menu(&mut self, menu: Menu, anchor: &str, tx: &mut Tx, pick: impl FnOnce(&mut Rundr, Option<&str>, &mut Tx) + 'static) {
        Rundr::show_menu(self, menu, anchor, tx, pick);
    }

    fn spawn(&self, name: &str, work: Work<Rundr>) {
        self.host.spawn(name, move |host| {
            work(Arc::new(move |then| {
                host.post(move |s: &mut Rundr, tx: &mut Tx| then(s, tx));
            }));
        });
    }

    fn save_ui(&mut self) {
        Rundr::save_ui(self);
    }

    fn write_settings(&mut self) {
        Rundr::write_settings(self);
    }
}

impl Opener for Rundr {
    fn open_url(&mut self, url: &str) {
        super::overview::open_url(url);
    }
}
