//! Settings › Files: what the Files pane's tree lists (the files git ignores, the dotfiles), how its code wraps, and whether a press of a file opens it in the
//! preview tab. The pane's tree menu and its keys change the same settings (`files.ignored`, `files.hidden`, `files.wrap`).

use super::rows::switch;
use super::{Entry, Section, always};
use crate::*;
use rune::El;
use rune_kit::Kit;

pub fn entries<H: PageView>() -> Vec<Entry<H>> {
    vec![
    Entry {
        key: "files-show-ignored",
        section: Section::Files,
        group: "Tree",
        title: "Show ignored files",
        detail: "The files git ignores are listed, dimmed, instead of left out",
        fields: &["files_show_ignored"],
        find: "gitignore build target node_modules hidden",
        shown: always,
        build: show_ignored::<H>,
    },
    Entry {
        key: "files-show-hidden",
        section: Section::Files,
        group: "Tree",
        title: "Show dotfiles",
        detail: "Files and folders whose names start with a dot are listed; .git never is",
        fields: &["files_show_hidden"],
        find: "hidden dot env config",
        shown: always,
        build: show_hidden::<H>,
    },
    Entry {
        key: "files-preview-tab",
        section: Section::Files,
        group: "Tabs",
        title: "Open files in a preview tab",
        detail: "A press of a file shows it in an italic tab that the next press replaces; a double press, or using the file, keeps it",
        fields: &["files_preview"],
        find: "tab preview replace italic",
        shown: always,
        build: preview_tab::<H>,
    },
    Entry {
        key: "files-wrap",
        section: Section::Files,
        group: "Code",
        title: "Wrap long lines",
        detail: "Inside the code column, or scroll them sideways",
        fields: &["files_wrap"],
        find: "code lines scroll",
        shown: always,
        build: wrap::<H>,
    },
    ]
}

fn show_ignored<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<H>(k, "files-show-ignored", "Show ignored files", "The files git ignores are listed, dimmed, instead of left out", s.settings().files_show_ignored, |st| st.files_show_ignored = !st.files_show_ignored)]
}

fn show_hidden<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<H>(k, "files-show-hidden", "Show dotfiles", "Files and folders whose names start with a dot are listed; .git never is", s.settings().files_show_hidden, |st| st.files_show_hidden = !st.files_show_hidden)]
}

fn preview_tab<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<H>(k, "files-preview-tab", "Open files in a preview tab", "A press of a file shows it in an italic tab that the next press replaces; a double press, or using the file, keeps it", s.settings().files_preview, |st| st.files_preview = !st.files_preview)]
}

fn wrap<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<H>(k, "files-wrap", "Wrap long lines", "Inside the code column, or scroll them sideways", s.settings().files_wrap, |st| st.files_wrap = !st.files_wrap)]
}
