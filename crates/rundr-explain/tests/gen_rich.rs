//! Generated `ui` blocks in a walkthrough (see `generator::rich`): the prompt offers them only behind the setting, the checker keeps at most one valid block a step
//! and drops the rest before the file is saved, the block's words are not the narration's, and a walkthrough with no block is as it was. Against the fake `claude`
//! only: no model is called.
mod common;

use std::fs;
use std::time::Duration;

use common::fake::*;
use common::fixtures::*;
use rundr_explain::diff;
use rundr_explain::generator::{GenOpts, Status, generate};
use rundr_explain::model::*;
use serde_json::{Value, json};

const CARD: &str = "```ui\nbox Risks\n  item {risk} Callers relied on endless retries\n  item {done} The loop stops · tested\n```";

/// One run: the fake answers with `answer` and `rich` is the setting. Returns what the fake was asked and the saved walkthrough.
fn run(rich: bool, edit: impl FnOnce(&mut Value)) -> (String, Walkthrough, Status) {
    let repo = gen_repo();
    let (_, diff) = diff::load(&repo.repo.path, &repo.base, &repo.head).expect("diff");
    let mut answer = good_answer(&diff);
    edit(&mut answer);
    let bin = make_bin(&repo.work, Claude::Fake);
    bin.set(&Scenario { calls: vec![answer_call(&answer)], ..Scenario::default() });
    let out = repo.work.path.join("out").join("walkthrough.json");
    let mut opts = GenOpts::new(repo.change.clone());
    opts.out = Some(out.clone());
    opts.timeout = Duration::from_secs(20);
    opts.env = bin.env(&[]);
    opts.home = repo.work.path.join("home");
    opts.tmp = bin.tmp();
    opts.rich_blocks = rich;
    let outcome = generate(opts, &|_| {}).expect("a run");
    let saved: Walkthrough = serde_json::from_slice(&fs::read(&out).expect("saved")).expect("a walkthrough");
    (bin.prints()[0].stdin.clone(), saved, outcome.status)
}

fn answer_call(value: &Value) -> Call {
    answer(&value.to_string())
}

fn narrate(answer: &mut Value, step: usize, text: &str) {
    answer["steps"][step]["narration"] = json!(format!("{NARRATION}\n\n{text}"));
}

#[test]
fn the_prompt_offers_blocks_only_behind_the_setting() {
    let (off, ..) = run(false, |_| {});
    let (on, ..) = run(true, |_| {});
    assert!(!off.contains("Rich blocks (optional)") && !off.contains("```ui"), "off by default: the prompt says nothing of blocks");
    assert!(on.contains("Rich blocks (optional)") && on.contains("```ui"), "on: the addendum is in the prompt");
    assert!(on.contains("At most 12 lines"), "with its limits");
    assert!(!on.contains("\n  phone ") && !on.contains("\n  field "), "and only the parts the Read page can place in prose");
}

#[test]
fn a_valid_block_is_kept_in_the_saved_walkthrough_and_its_words_are_not_counted() {
    let (_, saved, status) = run(true, |a| narrate(a, 0, CARD));
    assert_eq!(status, Status::Walkthrough);
    assert!(saved.steps[0].narration.ends_with(CARD), "{}", saved.steps[0].narration);
    assert_eq!(saved.steps[1].narration, NARRATION, "the other steps are as they were");
}

#[test]
fn an_invalid_block_is_dropped_before_the_file_is_saved_and_the_run_still_succeeds() {
    for bad in ["```ui\nbuton {primary} Ship\n```", "```ui\nbox A\n item {risk} one space\n```", "```ui\nphone Phone\n  field Message\n```", "```ui\nbox Open\n  text never closed"] {
        let (_, saved, status) = run(true, |a| narrate(a, 0, bad));
        assert_eq!(status, Status::Walkthrough, "{bad}");
        assert_eq!(saved.steps[0].narration, NARRATION, "{bad}: dropped, the narration is whole without it");
    }
}

#[test]
fn a_step_keeps_one_block_the_first_valid_one() {
    let second = "```ui\ntext Second\n```";
    let (_, saved, _) = run(true, |a| narrate(a, 0, &format!("```ui\nbuton x\n```\n\n{CARD}\n\n{second}")));
    let text = &saved.steps[0].narration;
    assert_eq!(text.matches("```ui").count(), 1, "{text}");
    assert!(text.contains("box Risks") && !text.contains("Second"));
}

#[test]
fn a_block_is_dropped_even_with_the_setting_off_so_a_stored_walkthrough_never_holds_an_undrawable_one() {
    let (_, saved, _) = run(false, |a| narrate(a, 0, "```ui\nbuton x\n```"));
    assert_eq!(saved.steps[0].narration, NARRATION);
}

#[test]
fn an_answer_with_no_block_is_saved_as_it_was_with_the_setting_either_way() {
    let (_, off, _) = run(false, |_| {});
    let (_, on, _) = run(true, |_| {});
    assert_eq!(off.steps.iter().map(|s| s.narration.as_str()).collect::<Vec<_>>(), on.steps.iter().map(|s| s.narration.as_str()).collect::<Vec<_>>());
    assert!(off.steps.iter().all(|s| s.narration == NARRATION));
}
