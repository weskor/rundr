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

    fn lines(label: &str) -> Vec<String> {
        wrap(label, 28).lines
    }

    #[test]
    fn diagram2_a_label_of_28_characters_is_one_line_and_29_wraps() {
        let l28 = "a".repeat(28);
        assert_eq!(wrap(&l28, 28), Wrapped { lines: vec![l28.clone()], cut: false });
        let l29 = "a".repeat(29);
        assert_eq!(wrap(&l29, 28), Wrapped { lines: vec!["a".repeat(28), "a".to_owned()], cut: false }, "no break point: at the limit");
        assert_eq!(lines("short"), ["short"]);
    }

    #[test]
    fn diagram2_a_path_breaks_after_its_last_slash_that_fits_and_keeps_it_on_the_first_line() {
        let path = "crates/rundr-explain/src/gen/validate.rs";
        assert_eq!(path.len(), 40);
        // `gen/` would end at 29 characters: one too many.
        assert_eq!(lines(path), ["crates/rundr-explain/src/", "gen/validate.rs"]);
    }

    #[test]
    fn diagram2_a_symbol_breaks_after_the_path_separator_rather_than_an_underscore() {
        let symbol = "Keymap::find_with_focus_and_section";
        assert_eq!(symbol.len(), 35);
        assert_eq!(lines(symbol), ["Keymap::", "find_with_focus_and_section"]);
        // Where only underscores are there, the last that fits.
        assert_eq!(lines("find_with_focus_and_section_too"), ["find_with_focus_and_section_", "too"]);
    }

    /// `head` padded with letters to `len` characters.
    fn padded(head: &str, len: usize) -> String {
        format!("{head}{}", "z".repeat(len - head.chars().count()))
    }

    #[test]
    fn diagram2_the_kinds_of_separator_rank_slash_colons_dot_underscore_hyphen_space() {
        // Each of these has several kinds in reach and leaves the second line whole at the first of them: the better kind wins
        // where the worse comes later.
        let check = |head: &str, first: &str| {
            let label = padded(head, 31);
            let w = wrap(&label, 28);
            assert!(!w.cut, "{label}: {w:?}");
            assert_eq!(w.lines[0], first, "{label}");
            assert_eq!(format!("{}{}", w.lines[0], w.lines[1]).replace(' ', ""), label.replace(' ', ""), "{label}: nothing is lost");
        };
        check("sources/a.b_c-d e_", "sources/");
        check("abcdef::b.c_d-e f_", "abcdef::");
        check("abcdefg.d_e-f g_", "abcdefg.");
        check("abcdefg_d-e fg", "abcdefg_");
        check("abcdefg-c dd", "abcdefg-");
        // A space is the gap between the lines, not kept.
        assert_eq!(lines("Remove deletes only untouched copies"), ["Remove deletes only", "untouched copies"]);
        // A single colon is not a path separator.
        assert_eq!(lines("key:value_with_a_longer_tail_here"), ["key:value_with_a_longer_", "tail_here"]);
    }

    #[test]
    fn diagram2_a_first_line_of_a_few_characters_is_given_up_for_a_better_balanced_break() {
        // `panel.` (6) is the best kind but leaves the rest below a stub: the space after `every` is the break.
        assert_eq!(lines("panel.json record of every layout"), ["panel.json record of every", "layout"]);
        assert_eq!(lines("a/bcdefg_hijklmnopqrstuvwxyz12"), ["a/bcdefg_", "hijklmnopqrstuvwxyz12"]);
        // With nothing longer to break at, the stub is what there is.
        let stub = format!("a/{}", "b".repeat(28));
        assert_eq!(lines(&stub), ["a/".to_owned(), "b".repeat(28)]);
    }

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

    #[test]
    fn diagram2_a_break_that_leaves_the_second_line_whole_beats_a_better_one_that_does_not() {
        // 56 characters: the slash at 4 would leave 52 for the second line; the underscore at 28 leaves 28.
        let label = format!("src/{}_{}", "a".repeat(23), "b".repeat(28));
        assert_eq!(label.chars().count(), 56);
        let w = wrap(&label, 28);
        assert!(!w.cut, "{w:?}");
        assert_eq!(w.lines.iter().map(|l| l.chars().count()).collect::<Vec<_>>(), [28, 28]);
    }

    #[test]
    fn diagram2_only_what_does_not_fit_two_lines_is_cut_with_one_ellipsis_at_the_end_of_the_second() {
        let w = wrap(&"x".repeat(56), 28);
        assert_eq!(w, Wrapped { lines: vec!["x".repeat(28), "x".repeat(28)], cut: false }, "56 fits");
        let long = "x".repeat(57);
        let w = wrap(&long, 28);
        assert!(w.cut);
        assert_eq!(w.lines[0], "x".repeat(28));
        assert_eq!(w.lines[1], format!("{}\u{2026}", "x".repeat(27)));
        let words = "the quick brown fox jumps over the lazy dog again and again until it is long";
        let w = wrap(words, 28);
        assert!(w.cut && w.lines.len() == 2 && w.lines.iter().all(|l| l.chars().count() <= 28), "{w:?}");
        assert_eq!(w.lines[1].matches('\u{2026}').count(), 1);
        assert!(w.lines[1].ends_with('\u{2026}') && !w.lines[0].contains('\u{2026}'));
    }

    #[test]
    fn diagram2_whitespace_is_one_space_and_wide_characters_count_as_one_each() {
        assert_eq!(lines("  a   b  "), ["a b"]);
        assert_eq!(lines(""), [""]);
        let wide = "\u{e9}".repeat(29);
        assert_eq!(lines(&wide), ["\u{e9}".repeat(28), "\u{e9}".to_owned()]);
    }
}
