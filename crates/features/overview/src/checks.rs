//! What the page lists, as data: the checks of the request grouped the way the page draws them (a workflow or stage, the groups with a failing check first), whether they are collapsed to their summary, and the keys of the rows.

use rundr_explain::forge::{Check, CheckStatus, RequestDetails};


/// The checks as the page lists them: by workflow or stage in the order the forge gave them, the groups with a failing check first, and in a
/// group failing first, then what is running or waiting, and passing last. A check with no group is listed under none while there are no groups
/// at all, else under "Other". Nothing is copied: the answer is the index into `details.checks` of each row, in the page's order (the index of
/// [`crate::Item::Check`] is a place in it), and the group a row stands under is [`group_of`] its check.
pub fn order(details: &RequestDetails) -> Vec<usize> {
    let any_named = details.checks.iter().any(|c| c.group.is_some());
    let mut names: Vec<Option<&str>> = Vec::new();
    let mut members: Vec<Vec<usize>> = Vec::new();
    for (i, check) in details.checks.iter().enumerate() {
        let name = group_of(check, any_named);
        match names.iter().position(|n| *n == name) {
            Some(g) => members[g].push(i),
            None => {
                names.push(name);
                members.push(vec![i]);
            }
        }
    }
    for group in &mut members {
        group.sort_by_key(|&i| details.checks[i].status.rank());
    }
    let mut groups: Vec<usize> = (0..members.len()).collect();
    groups.sort_by_key(|&g| !members[g].iter().any(|&i| details.checks[i].status == CheckStatus::Failing));
    groups.into_iter().flat_map(|g| members[g].iter().copied()).collect()
}

/// The heading a check is listed under: its group; "Other" for one with none while another has one; none where no check has a group.
pub fn group_of(check: &Check, any_named: bool) -> Option<&str> {
    match (&check.group, any_named) {
        (Some(g), _) => Some(g.as_str()),
        (None, true) => Some("Other"),
        (None, false) => None,
    }
}

/// A check that needs nobody: it passed or was skipped. The page lists the others first, and the rest behind "Show all".
pub fn is_quiet(status: CheckStatus) -> bool {
    matches!(status, CheckStatus::Passing | CheckStatus::Skipped)
}

/// Up to this many checks the page lists every one and has no summary row over them: the rows say it (a summary of five rows is the rows again).
pub const LISTED_WHOLE: usize = 5;

/// Whether the page lists every check: the person pressed "Show all", or there are so few that the list is the summary.
pub fn whole(details: &RequestDetails, all: bool) -> bool {
    all || details.checks.len() <= LISTED_WHOLE
}

/// The checks the page lists, as indexes into `details.checks` in the page's order: every one when [`whole`] (the person pressed "Show all", or there are few), else the ones that are not
/// quiet. A row's cursor (`Item::Check(i)`) is a place in this list.
pub fn visible(details: &RequestDetails, all: bool) -> Vec<usize> {
    let all = whole(details, all);
    order(details).into_iter().filter(|&i| all || !is_quiet(details.checks[i].status)).collect()
}

/// The checks the page lists ([`visible`]), copied.
pub fn listed(details: &RequestDetails, all: bool) -> Vec<Check> {
    visible(details, all).into_iter().map(|i| details.checks[i].clone()).collect()
}

/// The summary row's words, in the order a person acts on them: `1 failing`, `2 running`, `1 pending`, `5 passing`, and what is left (cancelled, unknown, skipped) as its own word where it is
/// one kind and as `N other` where it is several; the ones that are none are left out.
pub fn summary(c: &rundr_explain::forge::CheckCounts) -> Vec<String> {
    let mut out: Vec<String> = [(c.failing, "failing"), (c.running, "running"), (c.pending, "pending"), (c.passing, "passing")].into_iter().filter(|(n, _)| *n > 0).map(|(n, word)| format!("{n} {word}")).collect();
    let rest: Vec<(usize, &str)> = [(c.cancelled, "cancelled"), (c.unknown, "unknown"), (c.skipped, "skipped")].into_iter().filter(|(n, _)| *n > 0).collect();
    match rest.as_slice() {
        [] => {}
        [(n, word)] => out.push(format!("{n} {word}")),
        many => out.push(format!("{} other", many.iter().map(|(n, _)| n).sum::<usize>())),
    }
    out
}

pub fn check_key(i: usize) -> String {
    format!("overview-check-{i}")
}

pub fn commit_key(short: &str) -> String {
    format!("overview-commit-{short}")
}

/// `1 min 23 s`, `42 s`, `1 h 2 min`: how long a check took (`rundr_ui::when::duration`).
pub fn took(d: std::time::Duration) -> String {
    rundr_ui::when::duration(d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_are_grouped_in_the_forges_order_with_failing_groups_first_and_those_with_no_group_last_of_their_kind() {
        let mut d = rundr_change::fixture_overview::details(0);
        d.checks.clear();
        let c = |name: &str, status: CheckStatus, group: Option<&str>| rundr_explain::forge::Check { name: name.into(), status, url: None, external_url: None, duration: None, group: group.map(str::to_owned) };
        d.checks = vec![c("a", CheckStatus::Passing, Some("one")), c("b", CheckStatus::Failing, Some("two")), c("c", CheckStatus::Unknown, None), c("d", CheckStatus::Running, Some("one")), c("e", CheckStatus::Passing, Some("two"))];
        let any_named = d.checks.iter().any(|c| c.group.is_some());
        let page: Vec<(Option<&str>, &str)> = order(&d).into_iter().map(|i| (group_of(&d.checks[i], any_named), d.checks[i].name.as_str())).collect();
        assert_eq!(page, [(Some("two"), "b"), (Some("two"), "e"), (Some("one"), "d"), (Some("one"), "a"), (Some("Other"), "c")]);
        d.checks.retain(|c| c.group.is_none());
        let any_named = d.checks.iter().any(|c| c.group.is_some());
        assert_eq!(order(&d).into_iter().map(|i| group_of(&d.checks[i], any_named)).collect::<Vec<_>>(), [None], "no group names at all: one group with no heading");
        assert_eq!(listed(&d, false).len(), 1, "an unknown check needs somebody");
        d.checks[0].status = CheckStatus::Passing;
        assert_eq!(listed(&d, false).len(), 1, "a few checks are listed whole: the rows are the summary");
        d.checks = vec![d.checks[0].clone(); LISTED_WHOLE + 1];
        assert_eq!(listed(&d, false).len(), 0, "with many, a check that passed is not listed until all are asked for");
        assert_eq!(listed(&d, true).len(), LISTED_WHOLE + 1);
    }

    #[test]
    fn the_page_lists_what_needs_a_person_and_the_summary_says_it_in_that_order() {
        let mut d = rundr_change::fixture_overview::details(0);
        let all = visible(&d, true);
        assert_eq!(all.len(), d.checks.len());
        let quiet: Vec<&str> = visible(&d, false).into_iter().map(|i| d.checks[i].name.as_str()).collect();
        assert_eq!(quiet.first(), Some(&"unit"), "the failing one is first");
        assert!(visible(&d, false).iter().all(|&i| !is_quiet(d.checks[i].status)));
        assert_eq!(summary(&d.counts()), ["1 failing", "1 running", "1 pending", "3 passing", "2 other"]);
        for c in &mut d.checks {
            c.status = CheckStatus::Passing;
        }
        assert!(visible(&d, false).is_empty());
        assert_eq!(summary(&d.counts()), ["8 passing"]);
    }
}
