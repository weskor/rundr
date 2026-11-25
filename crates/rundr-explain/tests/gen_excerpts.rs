//! The richer steps: several excerpts with captions and lettered line notes, look kinds, `also` files and questions. A good answer is built as the
//! model wrote it; each rule of the validator then has the answer that breaks it and the one reason it gives, and the older single-excerpt shape
//! still passes unchanged.
mod common;

use common::fixtures::*;
use rundr_explain::generator::rest;
use rundr_explain::generator::validate::{Checked, Rejected, validate};
use rundr_explain::generator::prompt::{PromptOptions, RefSet, build_prompt, build_retry_prompt, random_token};
use rundr_explain::model::*;
use serde_json::{Value, json};

// H1, by index: 0 context, 1 removed, 2 added, 3 blank added, 4 blank context, 5 context, 6 context.
fn h1() -> Hunk {
    hunk_of("H1", &[" async function drain() {", "-  await job.run();", "+  await retry(job.run);", "+", " ", "   return done;", " }"])
}
fn h2() -> Hunk {
    hunk_of("H2", &["+export function retry() {", "+  return 1;", "+}"])
}
fn h3() -> Hunk {
    hunk_of("H3", &["+log(1);", "+log(2);"])
}
fn h_lock() -> Hunk {
    hunk_of("H4", &["-  \"version\": 1", "+  \"version\": 2"])
}

fn diff() -> DiffIndex {
    diff_of(vec![
        file_of("src/queue.ts", vec![h1()]),
        with(file_of("src/retry.ts", vec![h2()]), |f| f.status = FileStatus::Added),
        with(file_of("src/log.ts", vec![h3()]), |f| f.status = FileStatus::Added),
        with(file_of("package-lock.json", vec![h_lock()]), |f| f.is_lock = true),
    ])
}

fn included() -> RefSet {
    ["H1", "H2", "H3"].into_iter().collect()
}

const LOOK: &str = "Callers relied on endless retries; three may be too few.";

/// The answer the model is asked for: step 2 has two excerpts (a caption on each, a note on each), a look with a kind, an `also` file and two
/// questions; steps 1 and 3 are in the shape that came before.
fn rich() -> Value {
    json!({
        "title": "Retry failed jobs",
        "summary": "The queue retries a failing job.",
        "nodes": [{ "id": "queue", "label": "Queue", "kind": "module" }, { "id": "retry", "label": "Retry helper", "kind": "function" }],
        "edges": [{ "from": "queue", "to": "retry", "label": "calls" }],
        "steps": [
            { "title": "Call the helper", "narration": NARRATION, "hunk": "H1", "excerpt": "-  await job.run();\n+  await retry(job.run);", "focus": ["queue"], "edges": [["queue", "retry"]] },
            {
                "title": "The helper and its caller", "narration": NARRATION, "focus": ["retry"], "edges": [],
                "excerpts": [
                    { "hunk": "H2", "excerpt": "+export function retry() {\n+  return 1;\n+}", "caption": "The helper itself",
                      "notes": [{ "line": 1, "title": "Always one", "body": "It returns 1 whatever the job does." }] },
                    { "hunk": "H1", "excerpt": "-  await job.run();\n+  await retry(job.run);", "caption": "Where it is called",
                      "notes": [{ "line": 0, "title": "The old call", "body": "Nothing retried this." }, { "line": 1, "title": "Wrapped", "body": "The call is wrapped." }] }
                ],
                "look": { "kind": "tradeoff", "reason": LOOK },
                "also": [{ "path": "src/log.ts", "note": "Logs each try." }, { "path": "package-lock.json" }],
                "questions": ["Is one try enough?", "What does the caller see on failure?"]
            },
            { "title": "After the loop", "narration": NARRATION, "hunk": "H1", "excerpt": "   return done;\n }", "focus": ["queue", "retry"] },
        ],
    })
}

/// [`rich`] with step 2 (index 1) patched; `Value::Null` removes a field.
fn with_step(patch: Value) -> Value {
    let mut answer = rich();
    let step = answer["steps"][1].as_object_mut().expect("step object");
    for (key, value) in patch.as_object().expect("patch object") {
        if value.is_null() {
            step.remove(key);
        } else {
            step.insert(key.clone(), value.clone());
        }
    }
    answer
}

/// [`rich`] with excerpt `which` of step 2 patched.
fn with_excerpt(which: usize, patch: Value) -> Value {
    let mut answer = rich();
    let excerpt = answer["steps"][1]["excerpts"][which].as_object_mut().expect("excerpt object");
    for (key, value) in patch.as_object().expect("patch object") {
        if value.is_null() {
            excerpt.remove(key);
        } else {
            excerpt.insert(key.clone(), value.clone());
        }
    }
    answer
}

fn run(raw: &Value) -> Result<Checked, Rejected> {
    validate(raw, &diff(), &included())
}

fn reasons_of(raw: &Value) -> Vec<String> {
    run(raw).err().map(|r| r.reasons).unwrap_or_default()
}

fn only(reason: &str) -> Vec<String> {
    vec![reason.to_string()]
}

#[test]
fn a_rich_answer_passes_and_the_flat_fields_of_the_step_mirror_its_first_excerpt() {
    let checked = run(&rich()).expect("a valid answer");
    let step = &checked.steps[1];
    assert_eq!(step.excerpts.len(), 2);
    let first = &step.excerpts[0];
    assert_eq!((first.hunk_ref.as_str(), first.path.as_str(), first.line_start, first.line_end), ("H2", "src/retry.ts", 0, 2));
    assert_eq!(first.excerpt, "+export function retry() {\n+  return 1;\n+}", "the excerpt as it stands in the hunk");
    assert_eq!(first.caption, "The helper itself");
    assert_eq!(first.notes, vec![ExcerptNote { line: 1, title: "Always one".into(), body: "It returns 1 whatever the job does.".into() }]);
    let second = &step.excerpts[1];
    assert_eq!((second.hunk_ref.as_str(), second.path.as_str(), second.line_start, second.line_end), ("H1", "src/queue.ts", 1, 2));
    // The mirror rule: the flat fields are the first excerpt's.
    assert_eq!((step.hunk_id.as_str(), step.hunk_ref.as_str(), step.path.as_str(), step.line_start, step.line_end), (first.hunk_id.as_str(), "H2", "src/retry.ts", 0, 2));
    assert_eq!(step.excerpt, first.excerpt);
    // The kind, the files it is also about, the questions.
    assert_eq!(step.look, Some(Look { reason: LOOK.into(), kind: Some(LookKind::Tradeoff) }));
    assert_eq!(step.also, vec![AlsoFile { path: "src/log.ts".into(), note: Some("Logs each try.".into()) }, AlsoFile { path: "package-lock.json".into(), note: None }]);
    assert_eq!(step.questions, ["Is one try enough?", "What does the caller see on failure?"]);
    // Notes are lettered in order across the step's excerpts.
    let lettered: Vec<(char, usize, &str)> = step.lettered_notes().into_iter().map(|(letter, at, n)| (letter, at, n.title.as_str())).collect();
    assert_eq!(lettered, [('A', 0, "Always one"), ('B', 1, "The old call"), ('C', 1, "Wrapped")]);
}

#[test]
fn a_step_in_the_older_shape_passes_as_one_excerpt_and_is_stored_the_way_it_always_was() {
    let checked = run(&rich()).expect("a valid answer");
    let step = &checked.steps[0];
    assert!(step.excerpts.is_empty(), "one excerpt with no caption and no notes is not stored twice");
    assert_eq!(step.excerpts().count(), 1);
    assert_eq!((step.hunk_ref.as_str(), step.line_start, step.line_end), ("H1", 1, 2));
    let json = serde_json::to_value(step).expect("step json");
    for absent in ["excerpts", "also", "questions", "look"] {
        assert!(json.get(absent).is_none(), "{absent} is left out");
    }
    // The same excerpt in the new shape with a caption is stored in the list, and still mirrored.
    let mut captioned = rich();
    captioned["steps"][0] = json!({ "title": "Call the helper", "narration": NARRATION, "excerpts": [{ "hunk": "H1", "excerpt": "-  await job.run();\n+  await retry(job.run);", "caption": "The call" }], "focus": ["queue"] });
    let step = &run(&captioned).expect("passes").steps[0];
    assert_eq!(step.excerpts.len(), 1);
    assert_eq!((step.hunk_ref.as_str(), step.line_start, step.excerpt.as_str()), ("H1", 1, "-  await job.run();\n+  await retry(job.run);"));
}

#[test]
fn every_excerpt_passes_the_checks_a_single_one_did() {
    let bad = with_excerpt(1, json!({ "excerpt": "-  await job.run();\n+  await retry(job);" }));
    let reasons = reasons_of(&bad);
    assert_eq!(reasons.len(), 1);
    assert!(reasons[0].starts_with("step 2 excerpt 2: excerpt is not a run of consecutive lines of H1;"), "{reasons:?}");
    assert_eq!(reasons_of(&with_excerpt(0, json!({ "hunk": "H9" }))), only("step 2 excerpt 1: hunk \"H9\" does not exist in the diff"));
    assert_eq!(
        reasons_of(&with_excerpt(0, json!({ "hunk": "H4", "excerpt": "-  \"version\": 1", "notes": null }))),
        only("step 2 excerpt 1: hunk H4 was not shown (lockfile, binary, deleted or omitted) and cannot be used")
    );
    assert_eq!(
        reasons_of(&with_excerpt(1, json!({ "excerpt": " \n \n" }))),
        only("step 2 excerpt 2: excerpt line 3 does not start with \"+\", \"-\" or a space (an empty unchanged line is one space)")
    );
}

#[test]
fn excerpts_must_be_a_list_of_one_to_four() {
    assert_eq!(reasons_of(&with_step(json!({ "excerpts": "H2" }))), only("step 2: excerpts must be a list of 1 to 4 excerpts, not \"H2\""));
    assert_eq!(reasons_of(&with_step(json!({ "excerpts": [] }))), only("step 2: there are 0 excerpts; 1 to 4 are needed"));
    let five: Vec<Value> = [("H1", " async function drain() {"), ("H1", "-  await job.run();"), ("H1", "+  await retry(job.run);"), ("H2", "+export function retry() {"), ("H2", "+  return 1;")]
        .iter()
        .map(|(hunk, line)| json!({ "hunk": hunk, "excerpt": line }))
        .collect();
    assert_eq!(reasons_of(&with_step(json!({ "excerpts": five }))), only("step 2: there are 5 excerpts; 1 to 4 are needed"));
    let four: Vec<Value> = [("H1", " async function drain() {"), ("H1", "-  await job.run();"), ("H1", "+  await retry(job.run);"), ("H2", "+export function retry() {")]
        .iter()
        .map(|(hunk, line)| json!({ "hunk": hunk, "excerpt": line }))
        .collect();
    assert_eq!(run(&with_step(json!({ "excerpts": four }))).expect("four are allowed").steps[1].excerpts.len(), 4);
    assert_eq!(reasons_of(&with_step(json!({ "excerpts": [7] }))), only("step 2 excerpt 1 is not an object"));
}

#[test]
fn two_excerpts_of_one_step_may_not_share_a_line_of_a_hunk_but_may_touch() {
    let overlap = with_step(json!({ "excerpts": [
        { "hunk": "H1", "excerpt": " async function drain() {\n-  await job.run();\n+  await retry(job.run);" },
        { "hunk": "H1", "excerpt": "-  await job.run();\n+  await retry(job.run);" }
    ] }));
    assert_eq!(reasons_of(&overlap), only("step 2: excerpts 1 and 2 overlap in H1; each line may be quoted once"));
    let touching = with_step(json!({ "excerpts": [
        { "hunk": "H1", "excerpt": " async function drain() {\n-  await job.run();" },
        { "hunk": "H1", "excerpt": "+  await retry(job.run);" }
    ] }));
    assert!(run(&touching).is_ok(), "next to each other is not overlapping");
    // The same text in two hunks is two places.
    let apart = with_step(json!({ "excerpts": [{ "hunk": "H2", "excerpt": "+}" }, { "hunk": "H1", "excerpt": " }" }] }));
    assert!(run(&apart).is_ok());
}

#[test]
fn a_caption_is_at_most_120_characters_and_may_be_empty_or_absent() {
    assert_eq!(run(&with_excerpt(0, json!({ "caption": "é".repeat(120) }))).expect("120 is allowed").steps[1].excerpts[0].caption.chars().count(), 120);
    assert_eq!(reasons_of(&with_excerpt(0, json!({ "caption": "é".repeat(121) }))), only("step 2 excerpt 1: caption has 121 characters; at most 120 are allowed"));
    assert_eq!(reasons_of(&with_excerpt(1, json!({ "caption": 5 }))), only("step 2 excerpt 2: caption must be text, not 5"));
    let checked = run(&with_excerpt(0, json!({ "caption": "  " }))).expect("an empty caption is none");
    assert_eq!(checked.steps[1].excerpts[0].caption, "");
    assert!(run(&with_excerpt(0, json!({ "caption": null }))).is_ok());
}

#[test]
fn a_note_has_a_line_inside_its_excerpt_a_title_of_60_and_a_body_of_280_characters_and_an_excerpt_has_at_most_four() {
    // Line: a whole number from 0 to the excerpt's last line.
    let note = |line: Value| with_excerpt(0, json!({ "notes": [{ "line": line, "title": "T", "body": "B" }] }));
    assert!(run(&note(json!(0))).is_ok() && run(&note(json!(2))).is_ok(), "the first and the last line of a three-line excerpt");
    assert_eq!(reasons_of(&note(json!(3))), only("step 2 excerpt 1, note 1: line 3 is outside the excerpt, which has 3 lines (0 to 2)"));
    assert_eq!(reasons_of(&note(json!(1_000_000))), only("step 2 excerpt 1, note 1: line 1000000 is outside the excerpt, which has 3 lines (0 to 2)"));
    assert_eq!(reasons_of(&note(json!(-1))), only("step 2 excerpt 1, note 1: line must be a whole number (the excerpt's line, counted from 0), not -1"));
    assert_eq!(reasons_of(&note(json!("1"))), only("step 2 excerpt 1, note 1: line must be a whole number (the excerpt's line, counted from 0), not \"1\""));
    assert_eq!(reasons_of(&note(json!(1.5))), only("step 2 excerpt 1, note 1: line must be a whole number (the excerpt's line, counted from 0), not 1.5"));
    // Title and body.
    let words = |title: String, body: String| with_excerpt(0, json!({ "notes": [{ "line": 0, "title": title, "body": body }] }));
    assert!(run(&words("t".repeat(60), "b".repeat(280))).is_ok());
    assert_eq!(reasons_of(&words("t".repeat(61), "b".into())), only("step 2 excerpt 1, note 1: title has 61 characters; at most 60 are allowed"));
    assert_eq!(reasons_of(&words("t".into(), "b".repeat(281))), only("step 2 excerpt 1, note 1: body has 281 characters; at most 280 are allowed"));
    assert_eq!(reasons_of(&words(" ".into(), "b".into())), only("step 2 excerpt 1, note 1: title is missing or empty"));
    assert_eq!(reasons_of(&words("t".into(), "".into())), only("step 2 excerpt 1, note 1: body is missing or empty"));
    // Count.
    let many = |n: usize| with_excerpt(0, json!({ "notes": (0..n).map(|i| json!({ "line": i % 3, "title": format!("n{i}"), "body": "b" })).collect::<Vec<_>>() }));
    assert!(run(&many(4)).is_ok());
    assert_eq!(reasons_of(&many(5)), only("step 2 excerpt 1: there are 5 notes; 0 to 4 are allowed per excerpt"));
    assert_eq!(reasons_of(&with_excerpt(0, json!({ "notes": "no" }))), only("step 2 excerpt 1: notes must be a list of { \"line\", \"title\", \"body\" } objects"));
    // A note on a context line is allowed (the excerpt has changed lines as well).
    let context = with_step(json!({ "excerpts": [{ "hunk": "H1", "excerpt": " async function drain() {\n-  await job.run();", "notes": [{ "line": 0, "title": "Context", "body": "Unchanged." }] }] }));
    assert!(run(&context).is_ok());
}

#[test]
fn a_look_kind_is_one_of_five_words_and_absent_means_nothing_is_stored() {
    for kind in ["tradeoff", "contract", "product", "risk", "accessibility"] {
        let checked = run(&with_step(json!({ "look": { "kind": kind, "reason": LOOK } }))).expect(kind);
        assert_eq!(checked.steps[1].look.as_ref().and_then(|l| l.kind).map(LookKind::as_str), Some(kind));
    }
    assert_eq!(
        reasons_of(&with_step(json!({ "look": { "kind": "scary", "reason": LOOK } }))),
        only("step 2: look.kind \"scary\" is not one of tradeoff, contract, product, risk, accessibility")
    );
    assert_eq!(reasons_of(&with_step(json!({ "look": { "kind": 3, "reason": LOOK } }))), only("step 2: look.kind 3 is not one of tradeoff, contract, product, risk, accessibility"));
    // No kind: stored as none, and the kind it has is a risk.
    let checked = run(&with_step(json!({ "look": { "reason": LOOK } }))).expect("no kind");
    let look = checked.steps[1].look.as_ref().expect("look");
    assert_eq!((look.kind, look.kind()), (None, LookKind::Risk));
    assert!(serde_json::to_value(look).expect("json").get("kind").is_none());
    let null = run(&with_step(json!({ "look": { "kind": null, "reason": LOOK } }))).expect("null kind");
    assert_eq!(null.steps[1].look.as_ref().map(|l| l.kind), Some(None));
    assert_eq!(
        LookKind::ALL.iter().map(|k| k.label()).collect::<Vec<_>>(),
        ["A tradeoff to weigh", "A contract to check", "A product call", "A risk to judge", "An accessibility call"]
    );
}

#[test]
fn also_lists_up_to_eight_files_of_the_diff_each_with_a_note_of_at_most_120_characters() {
    assert_eq!(reasons_of(&with_step(json!({ "also": [{ "path": "src/none.ts" }] }))), only("step 2: also path \"src/none.ts\" is not a changed file of this diff"));
    assert_eq!(reasons_of(&with_step(json!({ "also": [{ "path": "src/log.ts", "note": "n".repeat(121) }] }))), only("step 2: also note for src/log.ts has 121 characters; at most 120 are allowed"));
    assert!(run(&with_step(json!({ "also": [{ "path": "src/log.ts", "note": "n".repeat(120) }] }))).is_ok());
    assert_eq!(reasons_of(&with_step(json!({ "also": [{ "path": "src/log.ts", "note": 4 }] }))), only("step 2: also note for src/log.ts must be text, not 4"));
    let nine: Vec<Value> = (0..9).map(|_| json!({ "path": "src/log.ts" })).collect();
    assert_eq!(reasons_of(&with_step(json!({ "also": nine }))), only("step 2: also has 9 files; 0 to 8 are allowed"));
    let eight: Vec<Value> = (0..8).map(|_| json!({ "path": "src/log.ts" })).collect();
    assert_eq!(run(&with_step(json!({ "also": eight }))).expect("eight are allowed").steps[1].also.len(), 1, "a path listed twice is kept once");
    assert_eq!(reasons_of(&with_step(json!({ "also": "src/log.ts" }))), only("step 2: also must be a list of { \"path\", \"note\" } objects"));
    assert_eq!(reasons_of(&with_step(json!({ "also": ["src/log.ts"] }))), only("step 2: also 1 must be an object with a path, not \"src/log.ts\""));
    assert_eq!(reasons_of(&with_step(json!({ "also": [{ "note": "x" }] }))), only("step 2: also 1 has no path"));
    assert!(run(&with_step(json!({ "also": null }))).expect("null is none").steps[1].also.is_empty());
}

#[test]
fn questions_are_at_most_three_of_160_characters_each() {
    assert_eq!(run(&with_step(json!({ "questions": ["q".repeat(160)] }))).expect("160").steps[1].questions[0].chars().count(), 160);
    assert_eq!(reasons_of(&with_step(json!({ "questions": ["q".repeat(161)] }))), only("step 2: question 1 has 161 characters; at most 160 are allowed"));
    assert_eq!(reasons_of(&with_step(json!({ "questions": ["a", "b", "c", "d"] }))), only("step 2: there are 4 questions; 0 to 3 are allowed"));
    assert_eq!(reasons_of(&with_step(json!({ "questions": ["a", 5] }))), only("step 2: question 2 must be text, not 5"));
    assert_eq!(reasons_of(&with_step(json!({ "questions": ["  "] }))), only("step 2: question 1 must be text, not \"  \""));
    assert_eq!(reasons_of(&with_step(json!({ "questions": "why" }))), only("step 2: questions must be a list of texts"));
}

#[test]
fn the_step_count_stays_three_to_six_and_the_rule_about_half_of_them_asking_for_a_look_stays() {
    let mut two = rich();
    two["steps"].as_array_mut().expect("steps").pop();
    assert_eq!(reasons_of(&two), only("there are 2 steps; 3 to 6 are needed"));
    let mut looks = rich();
    for i in [0, 2] {
        looks["steps"][i]["look"] = json!({ "reason": LOOK });
    }
    assert_eq!(
        reasons_of(&looks),
        only("3 of 3 steps are marked look; at most 2 may be (a tour where everything is \"look closely\" says nothing)")
    );
}

#[test]
fn a_file_in_a_steps_also_is_placed_and_a_file_in_also_and_in_a_rest_group_is_allowed() {
    let diff = diff();
    let checked = run(&rich()).expect("valid");
    // src/log.ts and package-lock.json are only in step 2's `also`: nothing is appended for them.
    let rest = rest::complete(Vec::new(), &checked.steps, &diff, &included());
    assert!(rest.is_empty(), "{rest:?}");
    // Without the `also`, the two files are left over and the generator completes the list.
    let mut plain = checked.steps.clone();
    plain[1].also.clear();
    let completed = rest::complete(Vec::new(), &plain, &diff, &included());
    let files: Vec<&str> = completed.iter().flat_map(|g| g.files.iter().map(String::as_str)).collect();
    assert_eq!(files, ["package-lock.json", "src/log.ts"]);
    // `also` and `rest` for the same file: valid, and the file is still in the rest group (which wins for grouping).
    let mut both = rich();
    both["rest"] = json!([{ "title": "Logging", "note": "Nothing to read here.", "files": ["src/log.ts"] }]);
    let checked = run(&both).expect("also and rest may name one file");
    assert_eq!(checked.rest[0].files, ["src/log.ts"]);
    assert!(checked.steps[1].also.iter().any(|a| a.path == "src/log.ts"));
    // A file placed in a step's excerpts only is placed too.
    assert!(rest::complete(Vec::new(), &checked.steps, &diff, &included()).iter().all(|g| !g.files.contains(&"src/queue.ts".to_string())));
}

#[test]
fn the_reasons_of_the_new_rules_reach_the_retry_prompt_with_the_answer_that_failed() {
    let first = build_prompt(&change_of(), &diff(), &PromptOptions::default(), &mut random_token).expect("prompt");
    let mut bad = with_excerpt(0, json!({ "notes": [{ "line": 9, "title": "T", "body": "B" }] }));
    bad["steps"][1]["look"] = json!({ "kind": "scary", "reason": LOOK });
    bad["steps"][1]["also"] = json!([{ "path": "src/none.ts" }]);
    let reasons = reasons_of(&bad);
    assert_eq!(reasons.len(), 3, "{reasons:?}");
    let text = build_retry_prompt(&first, &bad.to_string(), &reasons, &mut random_token).expect("retry prompt");
    for reason in &reasons {
        assert!(text.contains(&format!("- {reason}")), "{reason}");
    }
    assert!(text.contains("is outside the excerpt") && text.contains("look.kind \"scary\"") && text.contains("is not a changed file of this diff"));
    assert!(text.contains("This is your second and last attempt."));
}
