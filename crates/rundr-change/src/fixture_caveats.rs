//! Fixed data for the caveat marks' scenes (`change-caveats`, `change-caveats-review`, `change-caveats-overview`): a walkthrough whose meta says
//! what the model did not see and what the generator appended, and the repository files a search and a buffer cut short need. No git.

use super::blobs::Blobs;
use super::fixture;
use rundr_explain::generator::rest::{NOT_PLACED_NOTE, NOT_PLACED_TITLE};
use rundr_explain::model::{RestGroup, Walkthrough};

/// The path of the file the review scene opens as a buffer that was cut at its cap, and of the one the search runs over.
pub const CUT_FILE: &str = "docs/log.txt";
/// The matches the scene's search stops at (git's own limit is 2000: a scene has no file that long).
pub const GREP_MAX: usize = 3;

/// [`fixture::walkthrough_look`] over the fixture change, and the meta of a run that left things out: the second hunk of `parse.rs` and the
/// hunk of `fold.rs` were not in the model's prompt, the first hunk of `parse.rs` was cut short, and the rest has the group the generator filled
/// with `legacy.rs`, which the model did not place (after a group of its own: the lockfile).
pub fn walkthrough() -> Walkthrough {
    let mut w = fixture::walkthrough_look();
    let index = fixture::index();
    let hunk_ref = |path: &str, h: usize| index.files.iter().find(|f| f.path == path).map(|f| f.hunks[h].ref_.clone()).expect("a hunk of the fixture");
    w.meta.omitted_hunks = Some(vec![hunk_ref(fixture::PARSE, 1), hunk_ref(fixture::FOLD, 0)]);
    w.meta.cut_hunks = Some(vec![hunk_ref(fixture::PARSE, 0)]);
    w.meta.appended_files = Some(vec![fixture::LEGACY.to_owned()]);
    w.rest = vec![
        RestGroup { title: "Lockfile".to_owned(), note: "Cargo.lock is regenerated, so it needs no close reading.".to_owned(), files: vec![fixture::LOCK.to_owned()] },
        RestGroup { title: NOT_PLACED_TITLE.to_owned(), note: NOT_PLACED_NOTE.to_owned(), files: vec![fixture::LEGACY.to_owned()] },
    ];
    w
}

/// `blobs` with the files the review scene's caveats need: `docs/log.txt`, which the buffer reads as only the start of a longer file, and
/// four lines of `needle` in it, which the search finds and stops at [`GREP_MAX`] of.
pub fn blobs(blobs: &mut Blobs) {
    if let Blobs::Fixed(f) = blobs {
        f.others.push((CUT_FILE.to_owned(), "needle one\nneedle two\nneedle three\nneedle four\n".to_owned()));
        f.cut.push(CUT_FILE.to_owned());
        f.grep_max = Some(GREP_MAX);
    }
}
