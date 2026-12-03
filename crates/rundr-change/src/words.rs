//! Sentences the Changes view says in more than one place, as data.

/// What the empty state says, where `against` is what the change was compared with. Nothing in it suggests something is wrong: a
/// branch that equals its own remote copy, or the default branch fully pushed, has simply nothing to review.
pub fn empty_copy(against: Option<&str>) -> (String, String) {
    match against {
        Some(target) => (format!("Nothing ahead of {target}"), format!("This branch has no changes beyond {target}. Commit some work and it shows here.")),
        None => ("Nothing ahead yet".to_owned(), "There is nothing to compare this branch with yet. Commit some work and it shows here.".to_owned()),
    }
}
