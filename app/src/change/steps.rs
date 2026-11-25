//! The walkthrough's steps as Review shows them: a checklist in a rail beside the diff, and above the diff the step
//! that owns the hunk under the cursor. Pure rules over `rundr_explain`'s model; [`super::view`] draws them. A step has one to four
//! excerpts ([`Step::excerpts`]); each rule here looks at all of them.

use rundr_explain::coverage::{Excluded, step_done};
use rundr_explain::model::{CoverageFile, DiffIndex, ExcerptRef, Hunk, Step, Walkthrough, WalkthroughKind};

/// The steps of a walkthrough Review can list: the session's `walkthrough.json` when it is one (a `summary` has no steps).
pub fn of(walkthrough: Option<&Walkthrough>) -> &[Step] {
    match walkthrough {
        Some(w) if w.kind == WalkthroughKind::Walkthrough => &w.steps,
        _ => &[],
    }
}

/// The lines of `excerpt` that exist: its `line_start..=line_end` held to a hunk of `hunk_lines` lines. `None` when it names none of them. A
/// walkthrough read through the store is already held to the diff (`store::fit_walkthrough`), so this changes nothing for it; whatever
/// expands or counts an excerpt's range goes through here anyway, so a range that is wrong never allocates or overflows.
pub fn span(excerpt: &ExcerptRef, hunk_lines: usize) -> Option<(u32, u32)> {
    let last = u32::try_from(hunk_lines.checked_sub(1)?).unwrap_or(u32::MAX);
    let end = excerpt.line_end.min(last);
    (excerpt.line_start <= end).then_some((excerpt.line_start, end))
}

/// How many lines the hunk `hunk_id` has in the diff, when it is in it.
pub fn hunk_len(index: &Option<DiffIndex>, hunk_id: &str) -> Option<usize> {
    index.as_ref()?.files.iter().flat_map(|f| &f.hunks).find(|h| h.id == hunk_id).map(|h| h.lines.len())
}

/// Whether one of the step's live excerpts is in `hunk_id` and holds `line`. A stale excerpt (see `rundr_explain::lineage`) holds nothing: its
/// lines are not in the change.
pub fn holds(step: &Step, hunk_id: &str, line: u32) -> bool {
    step.live_excerpts().any(|e| e.hunk_id == hunk_id && (e.line_start..=e.line_end).contains(&line))
}

/// The step that owns a place in the diff: the first step with an excerpt on that hunk whose lines hold `line`, else the first step with an
/// excerpt on that hunk (always, for a place with no line: a hunk's header). `None` when no step is on the hunk.
pub fn owner(steps: &[Step], hunk_id: &str, line: Option<u32>) -> Option<usize> {
    let mut first = None;
    for (i, step) in steps.iter().enumerate() {
        if !step.live_excerpts().any(|e| e.hunk_id == hunk_id) {
            continue;
        }
        first.get_or_insert(i);
        if line.is_some_and(|l| holds(step, hunk_id, l)) {
            return Some(i);
        }
    }
    first
}

/// How a step's box in the rail looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// The step is done: it was reached by hand and stayed (or its hunks are marked) and every changed line of its excerpts is seen.
    Done,
    /// Something of it is still to be read.
    Open,
    /// None of its excerpts has a changed line: there is nothing to see, and only marking a hunk finishes it.
    Context,
    /// Every excerpt is stale: the walkthrough was written for another range and none of what this step quotes is in this one. It counts for nothing.
    Outdated,
}

/// The hunk of `excerpt` in `index`.
pub fn hunk_of<'a>(index: &'a DiffIndex, excerpt: &ExcerptRef) -> Option<&'a Hunk> {
    index.files.iter().flat_map(|f| &f.hunks).find(|h| h.id == excerpt.hunk_id)
}

/// Whether the lines of the excerpt hold no `+` or `-` line.
fn context_only(excerpt: &ExcerptRef, hunk: &Hunk) -> bool {
    let end = (excerpt.line_end as usize).min(hunk.lines.len().saturating_sub(1));
    !(excerpt.line_start as usize..=end).any(|i| hunk.lines.get(i).is_some_and(|l| l.is_changed()))
}

pub fn check(step: &Step, index: &DiffIndex, coverage: &CoverageFile, excluded: &Excluded) -> Check {
    if step.is_outdated() {
        Check::Outdated
    } else if step_done(step, index, coverage, excluded) {
        Check::Done
    } else if step.live_excerpts().all(|e| hunk_of(index, &e).is_some_and(|h| context_only(&e, h))) {
        Check::Context
    } else {
        Check::Open
    }
}

/// How many changed lines of the step's excerpts are not seen yet (all of them where their hunks have no coverage), `None` where none of the
/// excerpts' hunks is in the diff. A marked hunk has none to read, and neither does a line that is outside the totals (whitespace only, while
/// those are hidden).
pub fn unread(step: &Step, index: &DiffIndex, coverage: &CoverageFile, excluded: &Excluded) -> Option<usize> {
    let mut found = false;
    let mut count = 0;
    for excerpt in step.live_excerpts() {
        let Some(hunk) = hunk_of(index, &excerpt) else { continue };
        found = true;
        let entry = coverage.hunks.get(&hunk.id);
        if entry.is_some_and(|e| e.marked) {
            continue;
        }
        let end = (excerpt.line_end as usize).min(hunk.lines.len().saturating_sub(1));
        let seen = |i: usize| entry.is_some_and(|e| e.seen.contains(&(i as u32))) || excluded.get(&hunk.id).is_some_and(|set| set.contains(&(i as u32)));
        count += (excerpt.line_start as usize..=end).filter(|&i| hunk.lines.get(i).is_some_and(|l| l.is_changed()) && !seen(i)).count();
    }
    found.then_some(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::fixture;
    use rundr_explain::model::HunkCoverage;

    fn lines(index: &DiffIndex, path: &str, h: usize) -> Vec<u32> {
        let file = index.files.iter().find(|f| f.path == path).unwrap();
        file.hunks[h].lines.iter().enumerate().filter(|(_, l)| l.is_changed()).map(|(i, _)| i as u32).collect()
    }

    fn none() -> Excluded {
        Excluded::new()
    }

    #[test]
    fn the_owner_is_the_first_step_whose_range_holds_the_line_else_the_first_on_the_hunk() {
        let w = fixture::walkthrough();
        let steps = &w.steps;
        let (a, b, c) = (&steps[0], &steps[1], &steps[2]);
        assert_eq!(owner(steps, &a.hunk_id, Some(a.line_start)), Some(0));
        assert_eq!(owner(steps, &a.hunk_id, Some(a.line_end)), Some(0));
        assert_eq!(owner(steps, &b.hunk_id, Some(b.line_start)), Some(1), "the line decides between two steps on one hunk");
        assert_eq!(owner(steps, &b.hunk_id, None), Some(0), "a hunk's header: the first step on it");
        assert_eq!(owner(steps, &c.hunk_id, None), Some(2));
        assert_eq!(owner(steps, &a.hunk_id, Some(a.line_end + 1)), Some(0), "a line no step holds: the first step on its hunk");
        assert_eq!(owner(steps, "000000000000", Some(0)), None, "nothing owns a hunk no step is on");
        assert_eq!(owner(&[], &a.hunk_id, Some(0)), None);
        // Two steps on one hunk: the line decides, and when both hold it the first wins.
        let mut two = vec![a.clone(), a.clone()];
        (two[0].line_start, two[0].line_end, two[1].line_start, two[1].line_end) = (0, 2, 3, 6);
        assert_eq!(owner(&two, &a.hunk_id, Some(5)), Some(1));
        assert_eq!(owner(&two, &a.hunk_id, Some(2)), Some(0));
        two[1].line_start = 1;
        assert_eq!(owner(&two, &a.hunk_id, Some(2)), Some(0), "both hold it: the first");
        assert_eq!(owner(&two, &a.hunk_id, Some(40)), Some(0));
    }

    #[test]
    fn a_summary_has_no_steps_to_list() {
        let mut w = fixture::walkthrough();
        assert_eq!(of(Some(&w)).len(), 3);
        w.kind = WalkthroughKind::Summary;
        assert!(of(Some(&w)).is_empty());
        assert!(of(None).is_empty());
    }

    #[test]
    fn a_step_is_done_once_every_changed_line_of_its_excerpt_is_seen_by_hand_and_not_before() {
        let index = fixture::index();
        let w = fixture::walkthrough();
        let first = &w.steps[0];
        let mut cov = CoverageFile::default();
        assert_eq!(check(first, &index, &cov, &none()), Check::Open);
        let all = lines(&index, fixture::PARSE, 0);
        let entry = |seen: Vec<u32>, marked: bool, by_hand: bool| HunkCoverage { seen, marked, via: rundr_explain::model::Via { review: true, walkthrough: by_hand, commit: false } };
        let inside: Vec<u32> = all.iter().copied().filter(|i| (first.line_start..=first.line_end).contains(i)).collect();
        assert!(inside.len() >= 2, "the step covers changed lines");
        cov.hunks.insert(first.hunk_id.clone(), entry(inside[..inside.len() - 1].to_vec(), false, true));
        assert_eq!(check(first, &index, &cov, &none()), Check::Open, "all but one");
        cov.hunks.insert(first.hunk_id.clone(), entry(inside.clone(), false, false));
        assert_eq!(check(first, &index, &cov, &none()), Check::Open, "every line seen in Review alone: seen, not done");
        cov.hunks.insert(first.hunk_id.clone(), entry(inside.clone(), false, true));
        assert_eq!(check(first, &index, &cov, &none()), Check::Done);
        // Marking the hunk finishes it too.
        cov.hunks.insert(first.hunk_id.clone(), entry(vec![], true, false));
        assert_eq!(check(first, &index, &cov, &none()), Check::Done);
    }

    #[test]
    fn the_unread_count_is_the_changed_lines_of_the_excerpt_not_seen_and_none_where_the_hunk_is_gone() {
        let index = fixture::index();
        let w = fixture::walkthrough();
        let first = &w.steps[0];
        let all = lines(&index, fixture::PARSE, 0);
        let inside: Vec<u32> = all.iter().copied().filter(|i| (first.line_start..=first.line_end).contains(i)).collect();
        let mut cov = CoverageFile::default();
        assert_eq!(unread(first, &index, &cov, &none()), Some(inside.len()), "nothing read: every changed line of it");
        let entry = |seen: Vec<u32>, marked: bool| HunkCoverage { seen, marked, via: Default::default() };
        cov.hunks.insert(first.hunk_id.clone(), entry(vec![inside[0]], false));
        assert_eq!(unread(first, &index, &cov, &none()), Some(inside.len() - 1));
        cov.hunks.insert(first.hunk_id.clone(), entry(vec![], true));
        assert_eq!(unread(first, &index, &cov, &none()), Some(0), "a marked hunk has none to read");
        let mut gone = first.clone();
        gone.hunk_id = "ffffffffffff".into();
        assert_eq!(unread(&gone, &index, &CoverageFile::default(), &none()), None);
    }

    #[test]
    fn a_step_over_context_only_is_a_dash_until_its_hunk_is_marked() {
        let index = fixture::index();
        let w = fixture::walkthrough();
        let context = &w.steps[2];
        let mut cov = CoverageFile::default();
        assert_eq!(check(context, &index, &cov, &none()), Check::Context);
        // Lines seen elsewhere in the hunk do not check it: there is nothing in its excerpt to see.
        let seen = lines(&index, fixture::FOLD, 0);
        cov.hunks.insert(context.hunk_id.clone(), HunkCoverage { seen, marked: false, via: Default::default() });
        assert_eq!(check(context, &index, &cov, &none()), Check::Context);
        cov.hunks.get_mut(&context.hunk_id).unwrap().marked = true;
        assert_eq!(check(context, &index, &cov, &none()), Check::Done, "marked: checked");
    }

    #[test]
    fn a_step_whose_hunk_is_not_in_the_diff_stays_open() {
        let index = fixture::index();
        let mut step = fixture::walkthrough().steps[0].clone();
        step.hunk_id = "ffffffffffff".into();
        assert_eq!(check(&step, &index, &CoverageFile::default(), &none()), Check::Open);
    }

    #[test]
    fn a_step_with_every_excerpt_stale_is_outdated_whatever_was_read_and_a_stale_excerpt_holds_no_line_and_owns_no_hunk() {
        let index = fixture::index();
        let live = fixture::walkthrough().steps[0].clone();
        let mut stale = live.clone();
        let mut excerpt = stale.excerpt_at(0).unwrap().to_excerpt();
        excerpt.stale = true;
        stale.set_excerpts(vec![excerpt]);
        assert!(stale.is_outdated() && !live.is_outdated());
        // The hunk is in the diff and fully marked, and the step is outdated all the same: nothing of what it quotes is the change's.
        let mut cov = CoverageFile::default();
        cov.hunks.insert(live.hunk_id.clone(), HunkCoverage { seen: vec![], marked: true, via: Default::default() });
        assert_eq!(check(&live, &index, &cov, &none()), Check::Done);
        assert_eq!(check(&stale, &index, &cov, &none()), Check::Outdated);
        assert_eq!(unread(&stale, &index, &CoverageFile::default(), &none()), None, "nothing of it is left to read");
        assert!(!holds(&stale, &live.hunk_id, live.line_start));
        assert_eq!(owner(&[stale.clone()], &live.hunk_id, Some(live.line_start)), None);
        assert_eq!(owner(&[stale, live], &live_hunk(), Some(0)), Some(1), "the step that is live owns the hunk");
    }

    fn live_hunk() -> String {
        fixture::walkthrough().steps[0].hunk_id.clone()
    }
}
