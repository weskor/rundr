//! What Review's own tests keep beside a Change view in place of the window's: the code view's documents and nothing else (`rundr_change::Views`, [`ReviewViews`]).

use crate::ReviewViews;
use rundr_change::Change;

#[derive(Default)]
pub struct Views {
    review: crate::codeview::State,
}

impl rundr_change::Views for Views {
    fn wpm(&self) -> f64 {
        rundr_change::walk::BASE_WPM
    }

    fn forget_walkthrough(&mut self) {}
}

impl ReviewViews for Views {
    fn review(&self) -> &crate::codeview::State {
        &self.review
    }

    fn review_mut(&mut self) -> &mut crate::codeview::State {
        &mut self.review
    }

    fn seams_allowed(&self) -> bool {
        true
    }

    fn overview_has_cursor(&self) -> bool {
        false
    }

    fn clear_overview_cursor(&mut self) {}
}

pub type ChangeView = Change<Views>;

thread_local! {
    static HOMES: std::cell::RefCell<std::collections::HashMap<String, rundr_testkit::tmp::Tmp>> = std::cell::RefCell::new(Default::default());
}

/// The folder of the view `name` of this test: made empty on first use, and the same one after.
pub fn home(name: &str) -> std::path::PathBuf {
    HOMES.with(|homes| homes.borrow_mut().entry(name.to_owned()).or_insert_with(|| rundr_testkit::tmp::Tmp::new(&format!("change-{name}"))).to_path_buf())
}
