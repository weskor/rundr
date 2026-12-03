//! Generated `ui` blocks in a walkthrough (see `generator::rich`): the prompt offers them only behind the setting, the checker keeps at most one valid block a step
//! and drops the rest before the file is saved, the block's words are not the narration's, and a walkthrough with no block is as it was. Against the fake `claude`
//! only: no model is called.
use crate::common;

use std::fs;
use std::time::Duration;

use common::fake::*;
use common::fixtures::*;
use rundr_explain::diff;
use rundr_explain::generator::{GenOpts, Status, generate};
use rundr_explain::model::*;
use serde_json::{Value, json};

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
fn a_block_is_dropped_even_with_the_setting_off_so_a_stored_walkthrough_never_holds_an_undrawable_one() {
    let (_, saved, _) = run(false, |a| narrate(a, 0, "```ui\nbuton x\n```"));
    assert_eq!(saved.steps[0].narration, NARRATION);
}

