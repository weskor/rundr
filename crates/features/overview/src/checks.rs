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

/// Every check in the order the page lists them (the index of [`Item::Check`]).
pub fn listed(details: &RequestDetails) -> Vec<Check> {
    order(details).into_iter().map(|i| details.checks[i].clone()).collect()
}

/// Whether the request has checks and every one passed (or was skipped): then the page offers its checks as one summary line. A failing, running or
/// waiting check keeps the list open: that is what the section is for.
pub fn checks_passed(details: &RequestDetails) -> bool {
    !details.checks.is_empty() && details.checks.iter().all(|c| matches!(c.status, CheckStatus::Passing | CheckStatus::Skipped))
}

/// Whether the page shows the checks as their summary line only: they all passed and the person has not opened them.
pub fn checks_collapsed(details: &RequestDetails, opened: bool) -> bool {
    !opened && checks_passed(details)
}

pub fn check_key(i: usize) -> String {
    format!("overview-check-{i}")
}

pub fn commit_key(short: &str) -> String {
    format!("overview-commit-{short}")
}

/// `1m 23s`, `42s`, `1h 2m`: how long a check took.
pub fn took(d: std::time::Duration) -> String {
    let s = d.as_secs();
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m {}s", s / 60, s % 60),
        _ => format!("{}h {}m", s / 3600, s % 3600 / 60),
    }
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
        assert_eq!(listed(&d).len(), 1);
    }
}
