//! The file tree follows the diff in the commit the report of the rows in view asks for: after a scroll into another file and no frame after it (an idle window draws none), the tree's highlight is
//! the file in view.

use crate::change::tests::reading;
use rundr_change::rows::Row;
use rundr_feature_review::traits::*;

#[test]
fn a_scroll_into_another_file_selects_it_in_the_tree_with_no_poll_after_it() {
    let mut s = reading("tree-follow");
    s.changes.get_mut("sp1").unwrap().browse.tree.card_w = 1200.0;
    let at = s.changes["sp1"].body.rows.iter().rposition(|r| matches!(r, Row::File(_))).expect("a file's header");
    assert!(s.change_visible("sp1", at..at + 8), "the file in view is another, so the view runs again");
    let v = &s.changes["sp1"];
    let path = v.body.diff.files()[v.body.rows[at].file()].path().to_owned();
    assert_eq!(v.followed_path().as_deref(), Some(path.as_str()));
    assert_eq!(v.browse.tree.followed.as_deref(), Some(path.as_str()), "the tree follows the file in view");
    assert!(v.browse.tree.model.is_selected(&path), "its highlight is on it");
    assert!(v.browse.tree.model.visible_row(&path).is_some(), "its folders are open");
    assert!(!s.change_tree_follow("sp1"), "the poll after finds nothing left to do: no second commit");
}
