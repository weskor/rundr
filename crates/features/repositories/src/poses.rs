//! The poses of the page (`rundr_kernel::poses`): a scene and the input that brings it to a state under the pointer or the keyboard.

use rundr_kernel::poses::{Pose, Step::*};

const TITLE: &str = "repositories-title-:work:webshop:.git-565";
const REVIEW: &str = "repositories-review-:work:webshop:.git-565";
const MINOR: &str = "repositories-minor-:work:webshop:.git";
const MERGED: &str = "repositories-merged-:work:webshop:.git";
const LANDED: &str = "repositories-landed-:work:webshop:.git-566";

pub const POSES: &[Pose] = &[
    Pose::new("repositories", "row-hover", &[Hover(TITLE)]),
    Pose::new("repositories", "review-hover", &[Hover(REVIEW)]),
    // The rows are one Tab stop, and the arrows go through them: a title, its button, the next title.
    Pose::new("repositories", "title-focus", &[Region("page"), Tab(3), Key("Down"), Key("Down"), Expect(TITLE)]),
    Pose::new("repositories", "review-focus", &[Region("page"), Tab(3), Key("Down"), Key("Down"), Key("Down"), Expect(REVIEW)]),
    Pose::new("repositories", "minor-focus", &[Tap(MINOR), Key("Up"), Key("Down"), Expect(MINOR)]),
    Pose::new("repositories", "minor-open", &[Tap(MINOR)]),
    Pose::new("repositories", "merged-open", &[Tap(MERGED)]),
    Pose::new("repositories", "merged-focus", &[Tap(MERGED), Key("Down"), Expect(LANDED)]),
    Pose::new("repositories-merged", "landed-hover", &[Hover(LANDED)]),
    Pose::new("repositories-merged", "summarise-hover", &[Hover("repositories-summarise")]),
    Pose::new("repositories-merged", "summarise-focus", &[Region("page"), Tab(2), Expect("repositories-summarise")]),
    Pose::new("repositories", "back-hover", &[Hover("repositories-back")]),
    Pose::new("repositories", "sidebar-focus", &[Focus("footer-repositories")]),
];
