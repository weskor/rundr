//! Generated `ui` blocks in prose: which blocks are drawn and which are refused (and why), that they are cut out of a Change view's prose only, and what a Read page
//! shows for each case: a card, the code block under one muted line, the cap, and no change at all for a text with no block.

use super::mermaid::{Run, split, split_with};
use super::richview::{self, COULD_NOT, MAX_BLOCKS, MAX_SOURCE};
use super::tests::{runtime, scene};
use crate::settings::Settings;
use rune::Runtime;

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
    assert!(split(&text).is_none(), "the diagram split knows no ui block: the Files pane's prose keeps it as code");
    assert!(split_with(&text, false).is_none());
    let runs = split_with(&text, true).expect("cut");
    let fences: Vec<_> = runs.iter().filter_map(|r| if let Run::Fence(f) = r { Some(f) } else { None }).collect();
    assert_eq!((fences.len(), fences[0].ui, fences[0].source.as_str()), (1, true, CARD));
    let nested = format!("- item\n\n  ```ui\n  {}```\n", CARD.replace('\n', "\n  "));
    assert!(split_with(&nested, true).is_none(), "a block in a list item is the kit's, as a diagram is");
    let plain = "Plain words with `code` and\n\n```rust\nfn main() {}\n```\n";
    assert!(split_with(plain, true).is_none(), "a text with no block is not cut");
}

fn shown(name: &str, sc: &str) -> Runtime<crate::state::Rundr> {
    let mut rt = runtime(scene(name, sc), (1280.0, 800.0));
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

/// How many blocks of each kind the page holds: (drawn, notes saying one could not be, code blocks of those).
fn blocks(rt: &Runtime<crate::state::Rundr>) -> (usize, usize, usize) {
    let els = rt.elements();
    let key = |e: &rune::ElementInfo| e.key.clone().unwrap_or_default();
    let blocks = els.iter().filter(|e| key(e).starts_with("ui-block-") && !key(e).ends_with("-note") && !key(e).ends_with("-source"));
    let drawn = blocks.filter(|e| e.role == "group" && e.label.as_deref() == Some("Generated block")).count();
    let notes = els.iter().filter(|e| key(e).starts_with("ui-block-") && key(e).ends_with("-note")).count();
    let sources = els.iter().filter(|e| key(e).starts_with("ui-block-") && key(e).ends_with("-source")).count();
    (drawn, notes, sources)
}

#[test]
fn a_read_page_draws_each_block_as_a_card_and_a_walkthrough_without_blocks_is_unchanged() {
    let rt = shown("rich-card", "read-rich-card");
    assert_eq!(blocks(&rt), (2, 0, 0), "a card of risks and a before and after");
    let rt = shown("rich-facts", "read-rich-facts");
    assert_eq!(blocks(&rt), (1, 0, 0));
    for plain in ["change-read", "change-read-diagram"] {
        let rt = shown("rich-plain", plain);
        assert_eq!(blocks(&rt), (0, 0, 0), "{plain}: no block, so none of this");
    }
}

#[test]
fn a_block_the_checker_refuses_is_its_source_as_code_under_one_muted_line_and_the_rest_are_drawn() {
    let rt = shown("rich-bad", "read-rich-bad");
    assert_eq!(blocks(&rt), (1, 2, 2), "two refused (note and code each), one drawn");
    let notes: Vec<_> = rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.ends_with("-note"))).collect();
    assert!(notes.iter().all(|e| e.text.as_deref() == Some(COULD_NOT)), "{:?}", notes.iter().map(|e| &e.text).collect::<Vec<_>>());
}

#[test]
fn only_the_first_four_blocks_of_a_text_are_drawn() {
    let rt = shown("rich-many", "read-rich-many");
    assert_eq!(blocks(&rt), (MAX_BLOCKS, 1, 1), "the fifth is code with the line");
}

#[test]
fn the_overviews_description_draws_a_block_too() {
    let rt = shown("rich-overview", "overview-rich");
    assert_eq!(blocks(&rt), (1, 0, 0));
}

#[test]
fn the_setting_is_off_by_default_and_a_settings_file_without_it_loads() {
    assert!(!Settings::default().walk_rich_blocks);
    assert!(!Settings::parse("{}").unwrap().walk_rich_blocks);
    assert!(Settings::parse(r#"{"walk_rich_blocks": true}"#).unwrap().walk_rich_blocks);
    assert!(Settings { walk_rich_blocks: true, ..Default::default() }.text().contains(r#""walk_rich_blocks": true"#));
}
