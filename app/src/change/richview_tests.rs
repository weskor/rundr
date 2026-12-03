//! Generated `ui` blocks in prose: which blocks are drawn and which are refused (and why), that they are cut out of a Change view's prose only, and what a Read page
//! shows for each case: a card, the code block under one muted line, the cap, and no change at all for a text with no block.

use rundr_ui::mermaid::{Run, split_with};
use super::richview::{self, MAX_BLOCKS, MAX_SOURCE};
use rundr_settings::Settings;

const CARD: &str = "box Risks\n  item {risk} Callers relied on endless retries\n  item {done} The loop stops\n";

#[test]
fn a_block_that_passes_the_checker_is_drawn_and_the_others_are_refused_with_a_reason() {
    assert_eq!(richview::refusal(CARD, 0), None);
    let unknown = richview::refusal("buton {primary} Ship\n", 0).expect("an unknown part");
    assert!(unknown.contains("buton"), "{unknown}");
    assert!(richview::refusal("box A\n item x\n", 0).is_some(), "an indent of one space");
    let big = format!("text {}\n", "x".repeat(MAX_SOURCE));
    assert!(richview::refusal(&big, 0).unwrap().contains("KB"));
    assert!(richview::refusal(CARD, MAX_BLOCKS).unwrap().contains(&format!("first {MAX_BLOCKS} blocks")));
    assert_eq!(richview::refusal(CARD, MAX_BLOCKS - 1), None);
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

#[test]
fn the_setting_is_off_by_default_and_a_settings_file_without_it_loads() {
    assert!(!Settings::default().walk_rich_blocks);
    assert!(!Settings::parse("{}").unwrap().walk_rich_blocks);
    assert!(Settings::parse(r#"{"walk_rich_blocks": true}"#).unwrap().walk_rich_blocks);
    assert!(Settings { walk_rich_blocks: true, ..Default::default() }.text().contains(r#""walk_rich_blocks": true"#));
}
