//! Generated `ui` blocks in a walkthrough ("Rich blocks in walkthroughs", off by default): one fenced ```` ```ui ```` block at most in a step's narration, a card, list
//! or facts that sum the step's risks or findings up, drawn by the app from OpenCode (Rune)'s catalog (`rune-parts`, used here without its `view`: the parser, the
//! checker and the catalog are plain Rust).
//!
//! Two halves, both pure:
//! - [`addendum`] is what the prompt adds when the setting is on: the grammar and the allowed parts (a subset of the catalog: frames, words, lists, facts, chips and a
//!   rule; no phone, chat or controls), the limits, and that the block's words do not count toward the narration's 20 to 90;
//! - [`tidy`] is what the checks do with the model's narration, whatever the setting: every `ui` block is checked ([`rune_parts::check_outline`], the card profile)
//!   and held to the allowed parts, the first valid one is kept and every other one (invalid, unknown, or a second) is dropped before anything is saved, so a stored
//!   walkthrough never holds a block the reader cannot draw. A narration with no `ui` block is returned as it is. [`prose`] is the narration without its blocks:
//!   what is counted and spoken.

use rune_parts::{Block, BudgetProfile, check_outline, parse_note, spec};

/// The parts a generated block may use.
pub const ALLOWED: &[&str] = &["box", "row", "col", "title", "text", "item", "kv", "chips", "rule"];
/// The most blocks one step keeps.
pub const MAX_PER_STEP: usize = 1;

/// What the prompt says when the setting is on.
pub fn addendum() -> String {
    let mut parts = String::new();
    for name in ALLOWED {
        if let Some(s) = spec(name) {
            parts.push_str(&format!("  {:<34} {}\n", s.syntax, s.about));
        }
    }
    format!(
        "Rich blocks (optional). A step's \"narration\" may END with one fenced block, written inside the JSON string with \\n for its line breaks: ```ui, the outline, ```. Use it only to sum up a step as a card, a list or facts (a risk list, what the step checks, before and after); most steps need none, and no step may have two. The block's words do not count toward the narration's 20 to 90 words, and the narration must read well without it. A block is an outline: a part name first on every line, kids indented two spaces. The parts you may use:\n{parts}No sizes or colours: colour comes only from a {{tone}} word before the label (done, risk, proposal, working, accent). At most 12 lines, frames nested at most 2 deep, each line at most 12 words. A block that does not pass the checker is dropped.\nExample, as it appears in a narration: \"...said aloud.\\n\\n```ui\\nbox Risks\\n  item {{risk}} Callers may retry forever · no cap before\\n  item {{done}} Cap of five · tested\\n```\""
    )
}

/// Whether `block` may be kept: a closed fence whose outline passes the checker and uses only the allowed parts.
fn valid(src: &str, open: bool, nodes: &[rune_parts::Node]) -> bool {
    fn allowed(nodes: &[rune_parts::Node]) -> bool {
        nodes.iter().all(|n| ALLOWED.contains(&n.part.name.as_str()) && allowed(&n.kids))
    }
    !open && check_outline(src, &BudgetProfile { depth: 2, nodes: 12, leaf_words: 12, words: None }).is_empty() && allowed(nodes)
}

/// The narration with its `ui` blocks checked: the first valid block is kept where it was, the others are dropped. Returns the text as it was when it has none.
pub fn tidy(narration: &str) -> String {
    let blocks = parse_note(narration, false);
    if !blocks.iter().any(|b| matches!(b, Block::Ui { .. })) {
        return narration.to_owned();
    }
    let (mut out, mut kept) = (String::new(), 0usize);
    for block in blocks {
        match block {
            Block::Prose { text, .. } => out.push_str(&text),
            Block::Ui { src, nodes, open, .. } => {
                if kept < MAX_PER_STEP && valid(&src, open, &nodes) {
                    kept += 1;
                    out.push_str(&format!("```ui\n{}```\n", if src.ends_with('\n') { src } else { format!("{src}\n") }));
                }
            }
            Block::Fence { lang, body, .. } => out.push_str(&format!("```{lang}\n{}```\n", if body.is_empty() || body.ends_with('\n') { body } else { format!("{body}\n") })),
        }
    }
    out.trim().to_owned()
}

/// The narration without its `ui` blocks: the words that are counted and spoken.
pub fn prose(narration: &str) -> String {
    let blocks = parse_note(narration, false);
    if !blocks.iter().any(|b| matches!(b, Block::Ui { .. })) {
        return narration.to_owned();
    }
    blocks.into_iter().filter_map(|b| if let Block::Prose { text, .. } = b { Some(text) } else { None }).collect::<Vec<_>>().join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "box Risks\n  item {risk} Retries may run forever · no cap before\n  item {done} Cap of five · tested\n";

    fn with(src: &str) -> String {
        format!("The cap is read here and the loop stops.\n\n```ui\n{src}```\n")
    }

    #[test]
    fn a_narration_with_no_block_is_returned_untouched() {
        let plain = "Plain words, `code`, and a fence:\n\n```rust\nfn main() {}\n```\n";
        assert_eq!(tidy(plain), plain);
        assert_eq!(prose(plain), plain);
    }

    #[test]
    fn a_valid_block_is_kept_where_it_was_and_its_words_are_not_the_narrations() {
        let text = with(GOOD);
        let tidy = tidy(&text);
        assert!(tidy.starts_with("The cap is read here") && tidy.contains("```ui\nbox Risks\n"), "{tidy}");
        assert_eq!(prose(&text), "The cap is read here and the loop stops.");
    }

    #[test]
    fn an_unknown_part_a_bad_indent_a_part_outside_the_subset_an_open_fence_and_a_big_block_are_dropped() {
        for bad in ["buton Ship\n", "box A\n item {risk} one space\n", "phone iPhone\n  field Message\n", "box A\n  box B\n    box C\n      text too deep\n"] {
            assert_eq!(tidy(&with(bad)), "The cap is read here and the loop stops.", "{bad:?}");
        }
        // The control: the same shapes with nothing wrong are kept.
        assert!(tidy(&with("row\n  text x\n  text y\n")).contains("```ui"));
        let open = "Words.\n\n```ui\nbox A\n  text never closed\n";
        assert_eq!(tidy(open), "Words.");
        let many = (0..13).map(|i| format!("text line {i}\n")).collect::<String>();
        assert_eq!(tidy(&with(&many)), "The cap is read here and the loop stops.", "13 lines are over the 12 a block may have");
        let long = format!("text {}\n", "word ".repeat(13));
        assert_eq!(tidy(&with(&long)), "The cap is read here and the loop stops.");
    }

    #[test]
    fn at_most_one_block_a_step_the_first_valid_one_wins() {
        let text = format!("Words.\n\n```ui\nbuton x\n```\n\n```ui\n{GOOD}```\n\n```ui\ntext second\n```\n");
        let out = tidy(&text);
        assert_eq!(out.matches("```ui").count(), 1, "{out}");
        assert!(out.contains("box Risks"), "the first block was invalid, so the second, valid one is the one kept: {out}");
    }

    #[test]
    fn the_addendum_names_only_the_allowed_parts_and_the_limits() {
        let text = addendum();
        for part in ALLOWED {
            assert!(text.contains(&format!("  {part}")), "{part}");
        }
        for out in ["phone ", "screen ", "toggle ", "field ", "button "] {
            assert!(!text.contains(&format!("\n  {out}")), "{out} is not offered");
        }
        assert!(text.contains("At most 12 lines") && text.contains("most steps need none"));
    }
}
