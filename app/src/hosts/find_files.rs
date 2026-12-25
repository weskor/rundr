//! Search in files, in the window: the feature's host (`rundr_feature_find_files::FindFilesHost`) on the state. The dialog, its state, the search and its view are the feature's
//! (`crates/features/find-files`); the overlay stack, the Files pane the matches open in, the editor menu of a right press and the worker threads are the window's.

use crate::overlay::machine::Kind;
use crate::state::{Overlay, Rundr};
use opencode_ui::popup::Menu;
use rundr_feature_find_files::{FindFilesHost, search};
use rundr_feature_open_in::menu::{InPane, Place};
use rundr_ui::post::Work;
use rune::Tx;
use std::path::PathBuf;
use std::sync::Arc;

impl FindFilesHost for Rundr {
    fn find(&self) -> &search::Find {
        &self.toolbox.find
    }

    fn find_mut(&mut self) -> &mut search::Find {
        &mut self.toolbox.find
    }

    fn active_space(&self) -> Option<String> {
        self.model.active.clone()
    }

    fn space_folder(&self, space: &str) -> Result<PathBuf, String> {
        rundr_feature_files::files_folder(self, space)
    }

    fn find_overlay_open(&mut self) {
        self.open_overlay(Overlay::FindFiles);
    }

    fn find_overlay_cancel(&mut self) {
        self.cancel_overlay(Kind::FindFiles);
    }

    fn find_is_open(&self) -> bool {
        self.over.overlays.iter().any(|o| matches!(o, Overlay::FindFiles))
    }

    fn is_narrow(&self) -> bool {
        crate::narrow::is(self)
    }

    fn open_file(&mut self, space: &str, path: &str, line: Option<u32>, tx: &mut Tx) -> Result<(), String> {
        rundr_feature_files::files_open_path(self, space, path, line, false, false, tx)
    }

    /// Open in rundr, and the editor's rows (`open_in::menu`) for the file at its line.
    fn hit_menu(&mut self, hit: usize, at: [f32; 2], tx: &mut Tx) {
        let find = &self.toolbox.find;
        let Some(m) = find.hits.get(hit) else { return };
        let abs = find.root.join(&m.path).to_string_lossy().into_owned();
        let place = Place::file(&abs, Some(m.line), Some(InPane { space: find.space.clone(), path: m.path.clone(), line: Some(m.line) }));
        let mut menu = Menu::new("Open in").min_width(260.0);
        if let Some(shown) = &place.shown {
            menu = menu.group(format!("{} \u{b7} {shown}", m.path.rsplit('/').next().unwrap_or(&m.path)));
        }
        let menu = rundr_feature_open_in::menu::add(self, menu, &place);
        self.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
            if let Some(id) = picked
                && rundr_feature_open_in::menu::pick(s, id, &place, tx)
            {
                search::close(s);
            }
        });
    }

    fn spawn(&self, name: &str, work: Work<dyn FindFilesHost>) {
        self.host.spawn(name, move |host| {
            work(Arc::new(move |then| {
                host.post(move |s: &mut Rundr, tx: &mut Tx| then(s, tx));
            }));
        });
    }
}
