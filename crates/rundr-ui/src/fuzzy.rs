//! The fuzzy match every list that is filtered by typing ranks with (the source picker, the file jump, the Files tree's filter, the New worktree dialog's branch list).

/// Case-insensitive subsequence matching, contiguous runs and word starts first: the kit's combobox scoring.
pub fn score(query: &str, value: &str) -> Option<i32> {
    let needle: Vec<char> = query.chars().collect();
    let (mut n, mut score, mut previous, mut boundary) = (0, 0, false, true);
    for c in value.to_lowercase().chars() {
        if n < needle.len() && c == needle[n] {
            score += 10 + if previous { 12 } else { 0 } + if boundary { 8 } else { 0 };
            previous = true;
            n += 1;
        } else {
            previous = false;
            score -= 1;
        }
        boundary = !c.is_alphanumeric();
    }
    (n == needle.len()).then_some(score)
}
