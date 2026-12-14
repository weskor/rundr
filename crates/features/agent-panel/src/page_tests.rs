//! What the page keeps for a showing goes with the showing: the zoom of its diagrams is dropped when another showing replaces it and when the terminal shows nothing any more.

use super::*;
use crate::fixtures::{entry, report};

fn unfolded(page: &Page, terminal: &str) -> bool {
    page.forms.get(terminal).is_some_and(|f| f.diagrams.unfolded("d"))
}

#[test]
fn a_replaced_or_cleared_showing_loses_its_diagrams_state() {
    let mut page = Page::default();
    let first = entry("t1", 1, 0, report());
    start_form(&mut page.forms, &first, None, false, 0);
    page.forms.get_mut("t1").unwrap().diagrams.unfold("d");
    // The same showing seen again (every new snapshot) keeps it.
    start_form(&mut page.forms, &first, None, false, 10);
    assert!(unfolded(&page, "t1"));
    // Another number: a form of its own, with its diagrams as new.
    start_form(&mut page.forms, &entry("t1", 2, 0, report()), None, false, 20);
    assert!(!unfolded(&page, "t1"));
    // Cleared: the terminal is no longer in the snapshot.
    page.forms.get_mut("t1").unwrap().diagrams.unfold("d");
    page.forms.insert("t2".to_owned(), Form::new(1));
    page.forget(&[entry("t2", 1, 0, report())]);
    assert!(!page.forms.contains_key("t1"));
    assert!(page.forms.contains_key("t2"));
}
