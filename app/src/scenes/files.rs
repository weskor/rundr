//! The scenes of the Files pane that need the window around it (`files-remote-menu`, `files-help`, `files-link`): the pane's own are the feature's (`rundr_feature_files::scenes`).

use super::*;
use rune::Tx;

/// The space menu of that space.
pub fn remote_menu(s: &mut Rundr) {
    rundr_feature_files::scenes::remote(s);
    let mut tx = Tx::default();
    crate::menus::space(s, "sp2", false, [60.0, 160.0], &mut tx);
}

/// The keys of the pane in the help.
pub fn help(s: &mut Rundr) {
    rundr_feature_files::scenes::code(s);
    s.open_overlay(Overlay::Help);
}

/// A web link in a file, asked about before it opens.
pub fn link(s: &mut Rundr) {
    rundr_feature_files::scenes::markdown(s);
    rundr_term::links::set_opener(Some(Box::new(|_| {})));
    let mut tx = Tx::default();
    rundr_feature_files::files_md_link(s, "sp1", "README.md", "https://example.com/rundr", &mut tx);
}
