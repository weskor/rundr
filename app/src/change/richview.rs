//! Generated `ui` blocks in prose: a fenced ```` ```ui ```` block of a walkthrough step's narration or of the Overview's description, drawn as cards (`box`), lists
//! (`item`), facts (`kv`), chips, columns (`row`, `col`) and the other parts of OpenCode (Rune)'s catalog (`rune-parts`, whose parser, checker and drawing are
//! used as they are; the catalog has no table or stats part, so facts and columns are what there is). Where a block is drawn is `mermaid_view::Site::flow`, which
//! cuts diagrams out of a text; this file says what one block comes to.
//!
//! The text is the generator's or the forge's, so what is drawn is held to the checker (`rune_parts::check_outline`, the chat profile) and to caps: a block of
//! more than [`MAX_SOURCE`] bytes is not drawn, nor is any past the first [`MAX_BLOCKS`] of a text. A block the checker refuses (an unknown part, a bad indent, one
//! too big) is the ordinary code block with one muted line over it, "Could not draw this block", and the checker's first message in the line's tooltip. Colour
//! is the kit's: `done` is the success ink and `risk` the danger ink (as the diff's), the other tones are neutral; the warning tokens stay for caveat marks.

use rune::El;
use rune_kit::Kit;
use rune_parts::view::{PartsTheme, Plain, outline};
use rune_parts::{BudgetProfile, check_outline, parse_outline};

/// The most a block's source may be, in bytes, and the most blocks of one text that are drawn.
pub const MAX_SOURCE: usize = 8 * 1024;
pub const MAX_BLOCKS: usize = 4;
/// The line over a block that is not drawn.
pub const COULD_NOT: &str = "Could not draw this block";

/// What draws a text's generated `ui` blocks in the foundation's diagram view (`rundr_ui::mermaid_view::Site::ui`): the Changes view's prose holds them.
pub static BLOCKS: rundr_ui::mermaid_view::UiBlocks = rundr_ui::mermaid_view::UiBlocks { plan, could_not: COULD_NOT };

/// The kit's colours as the parts take them.
pub fn theme(k: &Kit) -> PartsTheme {
    let c = &k.c;
    PartsTheme {
        text: c.text_base,
        muted: c.text_muted,
        faint: c.text_faint,
        ring: c.border_base,
        bg: c.bg_base,
        bubble: c.layer_02,
        done: c.success.fg,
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
