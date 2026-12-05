//! Generated `ui` blocks in prose: a fenced ```` ```ui ```` block of a walkthrough step's narration or of the Overview's description, drawn as cards (`box`), lists
//! (`item`), facts (`kv`), chips, columns (`row`, `col`) and the other parts of OpenCode (Rune)'s catalog (`rune-parts`, whose parser, checker and drawing are
//! used as they are; the catalog has no table or stats part, so facts and columns are what there is). Where a block is drawn is `mermaid_view::Site::flow`, which
//! cuts diagrams out of a text; this file says what one block comes to.
//!
//! The text is the generator's or the forge's, so what is drawn is held to the checker (`rune_parts::check_outline`, the chat profile) and to caps: a block of
//! more than [`MAX_SOURCE`] bytes is not drawn, nor is any past the first [`MAX_BLOCKS`] of a text. A block the checker refuses (an unknown part, a bad indent, one
//! too big) is the ordinary code block with one caveat line over it, "Shown as text: the model wrote a block rundr cannot draw", and the checker's first message in the line's tooltip. Colour
//! is the kit's: `done` is the success ink and `risk` the danger ink (as the diff's), the other tones are neutral; the warning tokens stay for caveat marks.

use rune::El;
use rune_kit::Kit;
use rune_parts::view::{PartsTheme, Plain, outline};
use rune_parts::{BudgetProfile, check_outline, parse_outline};

/// The most a block's source may be, in bytes, and the most blocks of one text that are drawn.
pub const MAX_SOURCE: usize = 8 * 1024;
pub const MAX_BLOCKS: usize = 4;
/// The line over a block that is not drawn.
pub const COULD_NOT: &str = "Shown as text: the model wrote a block rundr cannot draw";

/// What draws a text's generated `ui` blocks in the foundation's diagram view (`rundr_ui::mermaid_view::Site::ui`): the Changes view's prose holds them.
pub static BLOCKS: crate::mermaid_view::UiBlocks = crate::mermaid_view::UiBlocks { plan, could_not: COULD_NOT };

/// The kit's colours as the parts take them.
pub fn theme(k: &Kit) -> PartsTheme {
    let c = &k.c;
    PartsTheme {
        text: c.text_base,
        muted: c.text_muted,
        faint: crate::tokens::colors(k.dark).dim(crate::tokens::On::LAYER1),
        ring: c.border_base,
        bg: c.bg_base,
        bubble: c.layer_02,
        done: c.text_accent,
        risk: c.danger.fg,
        proposal: c.text_muted,
        working: c.text_base,
        accent: c.text_accent,
    }
}

/// Why a block is not drawn: the cap it is over, or the checker's first message.
pub fn refusal(source: &str, index: usize) -> Option<String> {
    if index >= MAX_BLOCKS {
        return Some(format!("Only the first {MAX_BLOCKS} blocks of a text are drawn"));
    }
    if source.len() > MAX_SOURCE {
        return Some(format!("This block is {} KB; more than {} KB is not drawn", source.len().div_ceil(1024), MAX_SOURCE / 1024));
    }
    check_outline(source, &BudgetProfile::CHAT).into_iter().next().map(|issue| issue.to_string())
}

/// The block `source`, the `index`th of its text, drawn `width` points wide, or why not.
pub fn plan(source: &str, index: usize, k: &Kit, width: f32) -> Result<El, String> {
    if let Some(why) = refusal(source, index) {
        return Err(why);
    }
    Ok(outline(&parse_outline(source), width, &theme(k), &Plain))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mermaid::{Run, split_with};

    const CARD: &str = "box Risks\n  item {risk} Callers relied on endless retries\n  item {done} The loop stops\n";

    #[test]
    fn a_block_that_passes_the_checker_is_drawn_and_the_others_are_refused_with_a_reason() {
        assert_eq!(refusal(CARD, 0), None);
        let unknown = refusal("buton {primary} Ship\n", 0).expect("an unknown part");
        assert!(unknown.contains("buton"), "{unknown}");
        assert!(refusal("box A\n item x\n", 0).is_some(), "an indent of one space");
        let big = format!("text {}\n", "x".repeat(MAX_SOURCE));
        assert!(refusal(&big, 0).unwrap().contains("KB"));
        assert!(refusal(CARD, MAX_BLOCKS).unwrap().contains(&format!("first {MAX_BLOCKS} blocks")));
        assert_eq!(refusal(CARD, MAX_BLOCKS - 1), None);
    }

    #[test]
    fn ui_fences_are_cut_out_of_a_change_views_prose_and_nowhere_else() {
        let text = format!("Words.\n\n```ui\n{CARD}```\n\nMore.");
        assert!(split_with(&text, false).is_none(), "the diagram split knows no ui block: the Files pane's prose keeps it as code");
        assert!(split_with(&text, false).is_none());
        let runs = split_with(&text, true).expect("cut");
        let fences: Vec<_> = runs.iter().filter_map(|r| if let Run::Fence(f) = r { Some(f) } else { None }).collect();
        assert_eq!((fences.len(), fences[0].ui, fences[0].source.as_str()), (1, true, CARD));
        let nested = format!("- item\n\n  ```ui\n  {}```\n", CARD.replace('\n', "\n  "));
        assert!(split_with(&nested, true).is_none(), "a block in a list item is the kit's, as a diagram is");
        let plain = "Plain words with `code` and\n\n```rust\nfn main() {}\n```\n";
        assert!(split_with(plain, true).is_none(), "a text with no block is not cut");
    }
}
