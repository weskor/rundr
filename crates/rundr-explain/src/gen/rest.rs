//! Full coverage: every changed file of the diff is on the tour (the file of a step's excerpts, or one it lists in `also`) or in a rest group. The model is
//! asked for that, but a file it left out is not a failed answer: [`complete`] appends the missing files, in diff
//! order, as at most two groups after the model's own.
//!
//! - [`NOT_SHOWN_TITLE`]: files the model could not read (lockfile, binary file, type change, deleted file, or a file
//!   whose hunks were all dropped for size), when the model did not place them;
//! - [`NOT_PLACED_TITLE`]: every other file left out.

use std::collections::HashSet;

use rundr_git::model::{DiffFile, DiffIndex};
use crate::model::{RestGroup, Step};

use super::prompt::{RefSet, withheld};

pub const NOT_SHOWN_TITLE: &str = "Not shown to the model";
pub const NOT_PLACED_TITLE: &str = "Not covered by the steps";
pub const NOT_PLACED_NOTE: &str = "The walkthrough did not place these files.";

/// Why a file's lines never reached the model, as a word of the note; `None` when it was shown.
fn kind(file: &DiffFile, included: &RefSet) -> Option<usize> {
    if withheld(file).is_some() {
        // The order of causes is the prompt's own.
        Some(if file.binary {
            1
        } else if file.typechange {
            2
        } else if file.is_lock {
            0
        } else {
            3
        })
    } else if !file.hunks.is_empty() && file.hunks.iter().all(|h| !included.contains(&h.ref_)) {
        Some(4)
    } else {
        None
    }
}

/// Kind words in the fixed order of [`kind`]'s numbers.
const KIND_WORDS: [&str; 5] = ["lockfile", "binary file", "type change", "deleted file", "too large"];

/// `rest` plus the files of `diff` that no step and no rest group names, in the groups described in the module docs.
/// Nothing is appended when every file is placed.
pub fn complete(mut rest: Vec<RestGroup>, steps: &[Step], diff: &DiffIndex, included: &RefSet) -> Vec<RestGroup> {
    let placed: HashSet<&str> = steps.iter().flat_map(Step::paths).chain(rest.iter().flat_map(|g| g.files.iter().map(String::as_str))).collect();
    let mut not_shown: Vec<String> = Vec::new();
    let mut not_placed: Vec<String> = Vec::new();
    let mut kinds = [false; KIND_WORDS.len()];
    for file in diff.files.iter().filter(|f| !placed.contains(f.path.as_str())) {
        match kind(file, included) {
            Some(k) => {
                kinds[k] = true;
                not_shown.push(file.path.clone());
            }
            None => not_placed.push(file.path.clone()),
        }
    }
    if !not_shown.is_empty() {
        let words: Vec<&str> = KIND_WORDS.iter().zip(kinds).filter(|(_, on)| *on).map(|(w, _)| *w).collect();
        rest.push(RestGroup {
            title: NOT_SHOWN_TITLE.to_string(),
            note: format!("The model was not shown the lines of these files ({}).", words.join(", ")),
            files: not_shown,
        });
    }
    if !not_placed.is_empty() {
        rest.push(RestGroup { title: NOT_PLACED_TITLE.to_string(), note: NOT_PLACED_NOTE.to_string(), files: not_placed });
    }
    rest
}
