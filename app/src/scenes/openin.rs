//! The scenes of Open in (`openin-*`): a window over folders and files that are really on the scene's disk (under its `RUNDR_HOME`: "Open in" only offers what
//! exists), so the menus can be read in every state. The editors that count as installed are the run's `RUNDR_TEST_OPEN_IN_APPS` (a scene is given none: the
//! proof scripts and the tests say), and nothing is ever started: a launch is dropped, or written to `RUNDR_TEST_OPEN_IN_LOG`.

use super::*;
use rundr_feature_open_in::{self, Choice, Found, How, Seam, Target};
use std::path::PathBuf;
use std::rc::Rc;

/// A folder of this scene's, made if it is not there.
fn dir(name: &str) -> PathBuf {
    let path = rundr_settings::home_dir().join("openin").join(name);
    let _ = std::fs::create_dir_all(&path);
    path
}

/// Every space that is on this computer is over a folder of the scene's own, and the first terminal of each is working in it.
fn real_folders(s: &mut Rundr) {
    let spaces: Vec<(String, bool)> = s.model.spaces.iter().map(|p| (p.id.clone(), p.machine.as_deref().is_some_and(|m| !m.is_empty()))).collect();
    for (id, remote) in spaces {
        if remote {
            continue;
        }
        let folder = dir(&id).to_string_lossy().into_owned();
        let terminals: Vec<String> = s.model.space(&id).map(|p| p.tabs.iter().flat_map(|t| rundr_core::model::addresses(&t.root)).collect()).unwrap_or_default();
        if let Some(p) = s.model.space_mut(&id) {
            p.folder = folder.clone();
        }
        for t in terminals {
            s.known.cwds.insert(t, folder.clone());
        }
    }
}

/// The sidebar, a space on another machine among them (`space-vps/sp20`), the local ones over real folders.
pub fn sidebar(s: &mut Rundr) {
    super::sidebar(s);
    real_folders(s);
}

/// Two terminals, the first working in a folder that is there: its right-click menu is open, with Open in.
pub fn terminal(s: &mut Rundr) {
    two_panes(s);
    real_folders(s);
    crate::menus::terminal(s, "t1", [400.0, 300.0], None, &mut rune::Tx::default());
}

/// A terminal whose folder is not known: nothing is offered, and its menu is open to show it.
pub fn terminal_unknown(s: &mut Rundr) {
    two_panes(s);
    crate::menus::terminal(s, "t1", [400.0, 300.0], None, &mut rune::Tx::default());
}

/// A space on another machine (it is under `vps`: `space-sp1`, its tab `t-tab1`): its folders are not on this computer, so nothing is offered to open.
pub fn remote(s: &mut Rundr) {
    with_machines(s);
    if let Some(space) = s.model.space_mut("sp1") {
        space.machine = Some("vps".to_owned());
    }
}

/// The Change view's repository is a folder of the scene's holding every file the change did not delete, empty.
fn real_repo(s: &mut Rundr) {
    let root = dir("repo");
    let Some(v) = s.changes.get_mut("sp1") else { return };
    let mut view = Some(v);
    while let Some(v) = view {
        for file in v.body.diff.files() {
            if file.status == rune_kit::diff::FileStatus::Deleted {
                continue;
            }
            let path = root.join(file.path());
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, "// a file of the scene\n");
        }
        if let Some(change) = v.subject.change.as_mut() {
            change.repo_root = root.to_string_lossy().into_owned();
        }
        view = v.parked.as_deref_mut();
    }
}

/// The Change view over a repository on the scene's disk (the lock file and the deleted file of `change-review` included: the lock file is there, the
/// deleted one is not).
pub fn review(s: &mut Rundr) {
    change_review(s);
    real_repo(s);
}

/// A whole file open, at line 10.
pub fn buffer(s: &mut Rundr) {
    review(s);
    s.change_open_file("src/review/parse.rs", Some(10), &mut rune::Tx::default());
}

/// The uncommitted changes as the source (the file on disk is what is read), over the scene's repository.
pub fn worktree(s: &mut Rundr) {
    change_uncommitted(s);
    real_repo(s);
}

/// The Change view of a commit, which is not what is on disk.
pub fn commit(s: &mut Rundr) {
    change_commits(s);
    real_repo(s);
}

/// The Settings page at "Open in", with a command of the person's own that is fine.
pub fn settings(s: &mut Rundr) {
    two_panes(s);
    s.settings.open_in = rundr_feature_open_in::CUSTOM.to_owned();
    s.settings.open_in_custom = "zed --new {path}:{line}".to_owned();
    rundr_feature_settings::open_settings(s, Some("open-in"));
}

/// The same with a command that has no `{path}`, which is chosen: the row says what is wrong.
pub fn settings_bad(s: &mut Rundr) {
    two_panes(s);
    s.settings.open_in = rundr_feature_open_in::CUSTOM.to_owned();
    s.settings.open_in_custom = "zed --new".to_owned();
    rundr_feature_settings::open_settings(s, Some("open-in"));
}

/// The editor the setting names is not installed any more: the chooser keeps it, says so, and Open in uses the first one found.
pub fn settings_gone(s: &mut Rundr) {
    two_panes(s);
    s.settings.open_in = "sublime-text".to_owned();
    rundr_feature_settings::open_settings(s, Some("open-in"));
}

/// An editor that cannot be started: its program is gone. The real launcher is asked, and says why.
pub fn failed(s: &mut Rundr) {
    two_panes(s);
    real_folders(s);
    let gone = Found { id: "zed", how: How::Program(PathBuf::from("/var/tmp/rundr-open-in-gone/zed")) };
    let before = rundr_feature_open_in::set_seam(Some(Seam { launcher: Some(Rc::new(rundr_feature_open_in::System)), installed: Some(vec![gone]) }));
    let folder = dir("sp1").to_string_lossy().into_owned();
    s.open_in_run(Choice::App("zed"), &Target::Folder(folder));
    s.pump_toasts(&mut rune::Tx::default());
    rundr_feature_open_in::set_seam(before);
}
