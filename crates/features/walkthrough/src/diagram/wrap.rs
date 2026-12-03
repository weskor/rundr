//! A node's label on one line or two. A label of at most [`super::LABEL_CHARS`] characters is one line; a longer one is broken
//! at the best place at or before that limit and set on a second, and only what still does not fit in two lines is cut, with an
//! ellipsis at the end of the second (the node then says the whole label in its tooltip).
//!
//! The best place is a separator kept at the end of the first line, in this order of preference: `/`, `::`, `.`, `_`, `-`, and a
//! space (which is not kept: it is the gap between the lines). Among the places of the preferred kind the last one wins. Two wishes
//! come before the kind, each given up when no place grants it: that the second line fits whole (so nothing is cut), and that the
//! first is [`MIN_FIRST`] characters at least (not `panel.` with all the rest below it). A label with no place is broken at the limit,
//! and so is one of two lines or less whose every place would leave more than a line below it: only what really is longer than two
//! lines is ever cut.

/// What a label is drawn as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrapped {
    /// One line, or two.
    pub lines: Vec<String>,
    /// The label was longer than two lines: the second ends in an ellipsis.
    pub cut: bool,
}

/// How much a character is liked as the end of a first line, best first, or `None` for one that is not a separator.
fn rank(chars: &[char], end: usize) -> Option<u8> {
    Some(match chars[end - 1] {
        '/' => 0,
        ':' if end >= 3 && chars[end - 2] == ':' && chars[end - 3] != ':' => 1,
        '.' => 2,
        '_' => 3,
        '-' => 4,
        _ => return None,
    })
}

fn gather(chars: &[char]) -> String {
    chars.iter().collect()
}

/// A place to break a label.
struct Place {
    /// How many characters stay on the first line.
    first: usize,
    /// How many characters the gap between the lines takes (a space is dropped).
    gap: usize,
    /// How much the place is liked, best (0) first.
    rank: u8,
}

/// A first line at least this long is wished for.
const MIN_FIRST: usize = 8;

/// `label` (its words joined by one space each) on lines of at most `limit` characters.
pub fn wrap(label: &str, limit: usize) -> Wrapped {
    let words: Vec<&str> = label.split_whitespace().collect();
    let chars: Vec<char> = words.join(" ").chars().collect();
    if chars.len() <= limit {
        return Wrapped { lines: vec![gather(&chars)], cut: false };
    }
    // Every place to break: how many characters stay on the first line, how many the gap between the lines takes (a space), and
    // how much the place is liked (smaller is better).
    let mut places: Vec<Place> = (1..=limit).filter_map(|end| rank(&chars, end).map(|rank| Place { first: end, gap: 0, rank })).collect();
    places.extend((1..=limit).filter(|i| chars[*i] == ' ').map(|i| Place { first: i, gap: 1, rank: 5 }));
    let total = chars.len();
    // A label that fits two lines is never cut: where no place leaves the second line whole it is broken at the limit.
    let hard = total <= 2 * limit && !places.iter().any(|p| total - p.first - p.gap <= limit);
    let mut pool: Vec<&Place> = places.iter().collect();
    let mut wish = |grants: &dyn Fn(&Place) -> bool| {
        if pool.iter().any(|p| grants(p)) {
            pool.retain(|p| grants(p));
        }
    };
    wish(&|p| total - p.first - p.gap <= limit);
    wish(&|p| p.first >= MIN_FIRST);
    let best = pool.iter().min_by_key(|p| (p.rank, usize::MAX - p.first)).filter(|_| !hard);
    let (first, gap) = best.map_or((limit, 0), |p| (p.first, p.gap));
    let rest = &chars[first + gap..];
    let (second, cut) = if rest.len() <= limit { (gather(rest), false) } else { (gather(&rest[..limit.saturating_sub(1)]) + "\u{2026}", true) };
    Wrapped { lines: vec![gather(&chars[..first]), second], cut }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagram2_a_label_of_two_lines_or_less_is_never_cut_even_where_no_separator_leaves_the_second_line_whole() {
        // The only separators are at 13 and 21: both leave more than 28 for the second line, so it is broken at 28.
        let label = "Walkthrough::install_walkthrough(Option<Walkthrough>)";
        assert_eq!(label.len(), 53);
        let w = wrap(label, 28);
        assert_eq!(w, Wrapped { lines: vec!["Walkthrough::install_walkthr".to_owned(), "ough(Option<Walkthrough>)".to_owned()], cut: false });
        // Every length up to two lines, whatever the separators: never cut.
        for len in 29..=56 {
            let label = format!("a/{}", "b".repeat(len - 2));
            assert!(!wrap(&label, 28).cut, "{len}");
        }
        assert!(wrap(&format!("a/{}", "b".repeat(55)), 28).cut, "57 is cut");
    }

}
