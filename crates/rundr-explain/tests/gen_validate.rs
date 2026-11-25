//! Port of `tests/unit/gen/validate.test.ts`: one group per rule, and the JSON extraction.
mod common;

use common::fixtures::*;
use rundr_explain::generator::prompt::{PromptOptions, RefSet, build_prompt, random_token};
use rundr_explain::generator::validate::{Checked, Partial, Rejected, extract_json, validate};
use rundr_explain::model::*;
use serde_json::{Value, json};

// H1, by index: 0 context, 1 removed, 2 added, 3 blank added, 4 blank context, 5 context, 6 context.
fn h1() -> Hunk {
    hunk_of("H1", &[" async function drain() {", "-  await job.run();", "+  await retry(job.run);", "+", " ", "   return done;", " }"])
}
fn h2() -> Hunk {
    hunk_of("H2", &["+export function retry() {", "+  return 1;", "+}"])
}
fn h_lock() -> Hunk {
    hunk_of("H3", &["-  \"version\": 1", "+  \"version\": 2"])
}
fn h_gone() -> Hunk {
    hunk_of("H4", &["-export const legacy = true;"])
}
fn h_omitted() -> Hunk {
    hunk_of("H5", &["+export const big = 1;"])
}
fn h_long() -> Hunk {
    let rows: Vec<String> = (0..45).map(|i| format!("+const v{i} = {i};")).collect();
    hunk_of("H6", &rows_of(&rows))
}
fn h_repeat() -> Hunk {
    hunk_of("H7", &["+a();", "+b();", "+a();", "+b();"])
}

fn diff() -> DiffIndex {
    diff_of(vec![
        file_of("src/queue.ts", vec![h1()]),
        with(file_of("src/retry.ts", vec![h2()]), |f| f.status = FileStatus::Added),
        with(file_of("package-lock.json", vec![h_lock()]), |f| f.is_lock = true),
        with(file_of("src/old.ts", vec![h_gone()]), |f| f.status = FileStatus::Deleted),
        file_of("src/big.ts", vec![h_omitted()]),
        with(file_of("src/long.ts", vec![h_long()]), |f| f.status = FileStatus::Added),
        with(file_of("src/repeat.ts", vec![h_repeat()]), |f| f.status = FileStatus::Added),
    ])
}

/// What the prompt showed: everything except the lockfile, the deleted file and H5 (dropped for size).
fn included() -> RefSet {
    ["H1", "H2", "H6", "H7"].into_iter().collect()
}

fn valid() -> Value {
    json!({
        "title": "Retry failed jobs",
        "summary": "The queue retries a failing job.",
        "nodes": [
            { "id": "queue", "label": "Queue", "kind": "module" },
            { "id": "retry", "label": "Retry helper", "kind": "function", "detail": "Three tries." },
        ],
        "edges": [{ "from": "queue", "to": "retry", "label": "calls" }],
        "steps": [
            { "title": "Call the helper", "narration": NARRATION, "hunk": "H1", "excerpt": "-  await job.run();\n+  await retry(job.run);", "focus": ["queue"], "edges": [["queue", "retry"]] },
            { "title": "The helper", "narration": NARRATION, "hunk": "H2", "excerpt": "+export function retry() {\n+  return 1;\n+}", "focus": ["retry"], "edges": [] },
            { "title": "After the loop", "narration": NARRATION, "hunk": "H1", "excerpt": "   return done;\n }", "focus": ["queue", "retry"] },
        ],
    })
}

/// A valid answer with step 2 (index 1) patched: `Value::Null` removes the field.
fn with_step(patch: Value) -> Value {
    let mut answer = valid();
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

fn run(raw: &Value) -> Result<Checked, Rejected> {
    validate(raw, &diff(), &included())
}

fn reasons_of(raw: &Value) -> Vec<String> {
    run(raw).err().map(|r| r.reasons).unwrap_or_default()
}

fn words(count: usize) -> String {
    (0..count).map(|i| format!("word{i}")).collect::<Vec<_>>().join(" ")
}

fn only(reason: &str) -> Vec<String> {
    vec![reason.to_string()]
}

#[test]
fn a_valid_answer_passes_and_sets_hunk_id_path_lines_and_the_excerpt_from_the_hunk() {
    let checked = run(&valid()).expect("valid answer");
    assert_eq!(checked.title, "Retry failed jobs");
    let v = valid();
    assert_eq!(serde_json::to_value(&checked.nodes).expect("nodes"), v["nodes"]);
    assert_eq!(serde_json::to_value(&checked.edges).expect("edges"), v["edges"]);
    let step = |id: &str, title: &str, hunk: &str, path: &str, range: (u32, u32), excerpt: &str, focus: &[&str], edges: &[(&str, &str)]| Step {
        id: id.into(),
        title: title.into(),
        narration: NARRATION.into(),
        hunk_id: format!("id-{}", hunk.to_lowercase()),
        hunk_ref: hunk.into(),
        path: path.into(),
        line_start: range.0,
        line_end: range.1,
        excerpt: excerpt.into(),
        focus: focus.iter().map(|s| s.to_string()).collect(),
        edges: edges.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
        look: None,
        ..Step::default()
    };
    assert_eq!(
        checked.steps,
        vec![
            step("s1", "Call the helper", "H1", "src/queue.ts", (1, 2), "-  await job.run();\n+  await retry(job.run);", &["queue"], &[("queue", "retry")]),
            step("s2", "The helper", "H2", "src/retry.ts", (0, 2), "+export function retry() {\n+  return 1;\n+}", &["retry"], &[]),
            step("s3", "After the loop", "H1", "src/queue.ts", (5, 6), "   return done;\n }", &["queue", "retry"], &[]),
        ]
    );
}

#[test]
fn refuses_anything_that_is_not_an_object() {
    let not_object = only("the answer is not a JSON object");
    assert_eq!(reasons_of(&json!("a walkthrough")), not_object);
    assert_eq!(reasons_of(&json!([valid()])), not_object);
    assert_eq!(reasons_of(&Value::Null), not_object);
}

// ---- rule 1 ----

fn node_list(count: usize) -> Value {
    Value::Array(
        (0..count)
            .map(|i| {
                let id = match i {
                    0 => "queue".to_string(),
                    1 => "retry".to_string(),
                    _ => format!("n{i}"),
                };
                json!({ "id": id, "label": format!("Node {i}"), "kind": "file" })
            })
            .collect(),
    )
}

#[test]
fn rule_1_passes_with_3_and_with_6_steps_2_and_12_nodes_12_and_120_words() {
    let mut six = valid();
    let steps = six["steps"].as_array().expect("steps").clone();
    six["steps"] = Value::Array([steps.clone(), steps].concat());
    six["nodes"] = node_list(12);
    six["steps"][0]["narration"] = json!(words(12));
    six["steps"][1]["narration"] = json!(words(120));
    assert_eq!(reasons_of(&six), Vec::<String>::new());
    assert_eq!(reasons_of(&valid()), Vec::<String>::new());
}

#[test]
fn rule_1_fails_with_2_steps_and_with_7_steps() {
    let mut two = valid();
    two["steps"].as_array_mut().expect("steps").truncate(2);
    assert_eq!(reasons_of(&two), only("there are 2 steps; 3 to 6 are needed"));
    let mut seven = valid();
    let steps = seven["steps"].as_array().expect("steps").clone();
    seven["steps"] = Value::Array([steps.clone(), steps.clone(), steps[..1].to_vec()].concat());
    assert_eq!(reasons_of(&seven), only("there are 7 steps; 3 to 6 are needed"));
    let mut none = valid();
    none["steps"] = json!("none");
    assert_eq!(reasons_of(&none), only("steps must be a list of 3 to 6 steps"));
}

#[test]
fn rule_1_fails_with_1_node_and_with_13_nodes() {
    let mut one = valid();
    one["nodes"] = json!([{ "id": "queue", "label": "Queue", "kind": "module" }]);
    one["edges"] = json!([]);
    for step in one["steps"].as_array_mut().expect("steps") {
        step["focus"] = json!(["queue"]);
        step["edges"] = json!([]);
    }
    assert_eq!(reasons_of(&one), only("there are 1 nodes; 2 to 12 are needed"));
    let mut thirteen = valid();
    thirteen["nodes"] = node_list(13);
    assert_eq!(reasons_of(&thirteen), only("there are 13 nodes; 2 to 12 are needed"));
}

#[test]
fn rule_1_fails_on_a_node_id_used_twice() {
    let mut answer = valid();
    answer["nodes"].as_array_mut().expect("nodes").push(json!({ "id": "queue", "label": "Again", "kind": "module" }));
    assert_eq!(reasons_of(&answer), only("node 3: id \"queue\" is used by more than one node"));
}

#[test]
fn rule_1_fails_on_a_kind_outside_node_kind_and_passes_on_every_kind_inside_it() {
    let mut bad = valid();
    bad["nodes"] = json!([{ "id": "queue", "label": "Queue", "kind": "service" }, { "id": "retry", "label": "Retry", "kind": "function" }]);
    assert_eq!(reasons_of(&bad), only("node 1: kind \"service\" is not one of file, module, function, type, data, actor, external, test, config"));
    let kinds = ["file", "module", "function", "type", "data", "actor", "external", "test", "config"];
    let mut all = valid();
    all["nodes"] = Value::Array(
        kinds
            .iter()
            .enumerate()
            .map(|(i, kind)| {
                let id = match i {
                    0 => "queue",
                    1 => "retry",
                    _ => kind,
                };
                json!({ "id": id, "label": kind, "kind": kind })
            })
            .collect(),
    );
    assert_eq!(reasons_of(&all), Vec::<String>::new());
}

#[test]
fn rule_1_fails_on_an_empty_title_summary_step_title_or_narration() {
    let mut blank_title = valid();
    blank_title["title"] = json!("  ");
    assert_eq!(reasons_of(&blank_title), only("title is missing or empty"));
    let mut no_summary = valid();
    no_summary.as_object_mut().expect("object").remove("summary");
    assert_eq!(reasons_of(&no_summary), only("summary is missing or empty"));
    assert_eq!(reasons_of(&with_step(json!({ "title": "" }))), only("step 2: title is missing or empty"));
    assert_eq!(reasons_of(&with_step(json!({ "narration": " \n " }))), only("step 2: narration is missing or empty"));
}

#[test]
fn rule_1_fails_on_a_narration_of_11_or_of_121_words() {
    for count in [11, 121] {
        assert_eq!(
            reasons_of(&with_step(json!({ "narration": words(count) }))),
            only(&format!("step 2: narration has {count} words; 12 to 120 are accepted, 20 to 90 asked for"))
        );
    }
}

// ---- rule 2 ----

const NOT_SHOWN: &str = "was not shown (lockfile, binary, deleted or omitted) and cannot be used";

#[test]
fn rule_2_passes_for_a_hunk_that_is_in_the_diff_and_in_the_prompt() {
    assert_eq!(reasons_of(&with_step(json!({ "hunk": "H2" }))), Vec::<String>::new());
}

#[test]
fn rule_2_rejects_an_unknown_hunk() {
    assert_eq!(reasons_of(&with_step(json!({ "hunk": "H99" }))), only("step 2: hunk \"H99\" does not exist in the diff"));
    assert_eq!(reasons_of(&with_step(json!({ "hunk": 7 }))), only("step 2: hunk must be a hunk ref such as \"H1\", not 7"));
}

#[test]
fn rule_2_rejects_a_hunk_from_a_lockfile_or_a_deleted_file_using_what_the_prompt_really_showed() {
    let shown = build_prompt(&change_of(), &diff(), &PromptOptions::default(), &mut random_token).expect("prompt").included_refs;
    assert!(!shown.contains("H3") && !shown.contains("H4"));
    for (hunk, rows) in [("H3", h_lock()), ("H4", h_gone())].map(|(r, h)| (r, h)) {
        let raw = with_step(json!({ "hunk": hunk, "excerpt": excerpt_of(&rows, 0, rows.lines.len() - 1) }));
        let rejected = validate(&raw, &diff(), &shown).expect_err("not shown");
        assert_eq!(rejected.reasons, only(&format!("step 2: hunk {hunk} {NOT_SHOWN}")));
    }
}

#[test]
fn rule_2_rejects_a_hunk_that_was_dropped_from_the_prompt_for_its_size() {
    let raw = with_step(json!({ "hunk": "H5", "excerpt": excerpt_of(&h_omitted(), 0, 0) }));
    assert_eq!(reasons_of(&raw), only(&format!("step 2: hunk H5 {NOT_SHOWN}")));
}

// ---- rule 3 ----

const NOT_A_RUN: &str = "step 2: excerpt is not a run of consecutive lines of H1; copy the lines exactly, in order, with their markers, skipping none";

fn excerpt_on_h1(excerpt: &str) -> Vec<String> {
    reasons_of(&with_step(json!({ "hunk": "H1", "excerpt": excerpt })))
}

#[test]
fn rule_3_passes_for_any_contiguous_run_the_whole_hunk_included() {
    assert!(excerpt_on_h1(&excerpt_of(&h1(), 0, 6)).is_empty());
    assert!(excerpt_on_h1(&excerpt_of(&h1(), 2, 2)).is_empty());
}

#[test]
fn rule_3_an_excerpt_with_its_lines_reordered_is_rejected() {
    assert_eq!(excerpt_on_h1("+  await retry(job.run);\n-  await job.run();"), only(NOT_A_RUN));
}

#[test]
fn rule_3_an_excerpt_that_skips_a_line_is_rejected() {
    // Lines 1 and 5 of H1, both real, with 2, 3 and 4 left out.
    assert_eq!(excerpt_on_h1("-  await job.run();\n   return done;"), only(NOT_A_RUN));
    // Lines 0 and 2, with only line 1 left out.
    assert_eq!(excerpt_on_h1(" async function drain() {\n+  await retry(job.run);"), only(NOT_A_RUN));
}

#[test]
fn rule_3_an_excerpt_with_the_right_text_and_the_wrong_marker_is_rejected() {
    for excerpt in ["+  await job.run();", "   await retry(job.run);", "-  await job.run();\n-  await retry(job.run);"] {
        assert_eq!(excerpt_on_h1(excerpt), only(NOT_A_RUN), "{excerpt:?}");
    }
}

#[test]
fn rule_3_rejects_lines_that_exist_in_the_diff_but_in_another_hunk() {
    assert_eq!(excerpt_on_h1("+export function retry() {"), only(NOT_A_RUN));
}

#[test]
fn rule_3_normalises_nothing_but_a_trailing_carriage_return() {
    assert!(excerpt_on_h1("-  await job.run();\r\n+  await retry(job.run);\r").is_empty());
    for excerpt in ["- await job.run();", "-  await job.run(); ", "-  AWAIT job.run();"] {
        assert_eq!(excerpt_on_h1(excerpt), only(NOT_A_RUN), "{excerpt:?}");
    }
}

#[test]
fn rule_3_rejects_a_line_without_a_marker_an_empty_line_and_a_trailing_newline() {
    let unmarked = |line: usize| only(&format!("step 2: excerpt line {line} does not start with \"+\", \"-\" or a space (an empty unchanged line is one space)"));
    assert_eq!(excerpt_on_h1("await retry(job.run);"), unmarked(1));
    assert_eq!(excerpt_on_h1("+\n\n   return done;"), unmarked(2));
    assert_eq!(excerpt_on_h1("+  await retry(job.run);\n"), unmarked(2));
    assert_eq!(reasons_of(&with_step(json!({ "excerpt": "" }))), unmarked(1));
    assert_eq!(reasons_of(&with_step(json!({ "excerpt": ["+}"] }))), only("step 2: excerpt must be text, not [\"+}\"]"));
}

#[test]
fn rule_3_accepts_40_lines_and_rejects_41() {
    let long = h_long();
    assert!(reasons_of(&with_step(json!({ "hunk": "H6", "excerpt": excerpt_of(&long, 2, 41) }))).is_empty());
    assert_eq!(
        reasons_of(&with_step(json!({ "hunk": "H6", "excerpt": excerpt_of(&long, 2, 42) }))),
        only("step 2: excerpt has 41 lines; 1 to 40 are allowed")
    );
}

#[test]
fn rule_3_takes_the_first_occurrence_when_the_run_occurs_more_than_once() {
    let checked = run(&with_step(json!({ "hunk": "H7", "excerpt": "+a();\n+b();" }))).expect("valid");
    let step = &checked.steps[1];
    assert_eq!((step.hunk_ref.as_str(), step.line_start, step.line_end), ("H7", 0, 1));
}

// ---- rule 4 ----

const BLANK: &str = "step 2: excerpt is blank; at least one line needs text after its marker";

#[test]
fn rule_4_rejects_an_excerpt_of_blank_lines_even_though_they_are_a_real_run_of_the_hunk() {
    // Lines 3 and 4 of H1: a blank added line and a blank context line.
    for excerpt in ["+\n ", "+", " "] {
        assert_eq!(excerpt_on_h1(excerpt), only(BLANK), "{excerpt:?}");
    }
}

#[test]
fn rule_4_passes_when_a_blank_line_comes_with_a_line_of_text() {
    assert!(excerpt_on_h1("+\n \n   return done;").is_empty());
}

// ---- rule 5 ----

#[test]
fn rule_5_passes_when_focus_and_edges_use_node_ids_and_the_edge_is_a_top_level_edge() {
    assert!(reasons_of(&with_step(json!({ "focus": ["retry", "queue"], "edges": [["queue", "retry"]] }))).is_empty());
}

#[test]
fn rule_5_rejects_an_unknown_node_in_focus_and_an_empty_or_missing_focus() {
    assert_eq!(reasons_of(&with_step(json!({ "focus": ["queue", "scheduler"] }))), only("step 2: focus names \"scheduler\", not a node id"));
    assert_eq!(reasons_of(&with_step(json!({ "focus": [] }))), only("step 2: focus needs at least one node id"));
    assert_eq!(reasons_of(&with_step(json!({ "focus": null }))), only("step 2: focus needs at least one node id"));
}

#[test]
fn rule_5_rejects_a_step_edge_with_an_unknown_node_or_one_that_is_not_a_top_level_edge() {
    assert_eq!(
        reasons_of(&with_step(json!({ "edges": [["queue", "scheduler"]] }))),
        only("step 2: edges: [\"queue\", \"scheduler\"] names a node that does not exist")
    );
    // The top-level edge runs queue -> retry; the reverse is not in it.
    assert_eq!(
        reasons_of(&with_step(json!({ "edges": [["retry", "queue"]] }))),
        only("step 2: edges: [\"retry\", \"queue\"] is not in the top-level edges")
    );
    assert_eq!(reasons_of(&with_step(json!({ "edges": ["queue"] }))), only("step 2: edges: an entry is not a [from, to] pair of node ids"));
}

#[test]
fn rule_5_rejects_a_top_level_edge_whose_end_is_not_a_node() {
    let mut answer = valid();
    answer["edges"] = json!([{ "from": "queue", "to": "retry" }, { "from": "queue", "to": "scheduler" }]);
    assert_eq!(reasons_of(&answer), only("edge 2: \"scheduler\" is not a node id"));
}

// ---- reasons and the partial ----

#[test]
fn adds_one_reason_per_failed_rule_each_naming_its_step() {
    let mut answer = valid();
    answer["steps"][0]["narration"] = json!("Too short.");
    answer["steps"][0]["focus"] = json!(["nobody"]);
    answer["steps"][2]["hunk"] = json!("H42");
    answer["steps"][2]["edges"] = json!([["retry", "queue"]]);
    assert_eq!(
        reasons_of(&answer),
        [
            "step 1: narration has 2 words; 12 to 120 are accepted, 20 to 90 asked for",
            "step 1: focus names \"nobody\", not a node id",
            "step 3: hunk \"H42\" does not exist in the diff",
            "step 3: edges: [\"retry\", \"queue\"] is not in the top-level edges",
        ]
    );
}

#[test]
fn returns_the_title_and_summary_that_parsed_for_the_fallback_summary() {
    let both = run(&json!({ "title": "Retry failed jobs", "summary": "It retries.", "steps": [] })).expect_err("rejected");
    assert_eq!(both.partial, Partial { title: Some("Retry failed jobs".into()), summary: Some("It retries.".into()) });
    let only_title = run(&json!({ "title": "Retry failed jobs" })).expect_err("rejected");
    assert_eq!(only_title.partial, Partial { title: Some("Retry failed jobs".into()), summary: None });
    let neither = run(&json!({ "steps": [] })).expect_err("rejected");
    assert_eq!(neither.partial, Partial::default());
}

#[test]
fn clips_what_it_quotes_from_the_answer_and_caps_the_list() {
    let long = "x".repeat(500);
    let reasons = reasons_of(&with_step(json!({ "hunk": long })));
    assert!(reasons[0].chars().count() < 120, "{}", reasons[0]);
    let mut many = valid();
    many["steps"] = Value::Array((0..60).map(|_| json!({ "title": "", "narration": "", "hunk": "H99", "excerpt": "x", "focus": [] })).collect());
    let reasons = reasons_of(&many);
    assert_eq!(reasons.len(), 41);
    assert!(reasons[40].starts_with("and ") && reasons[40].ends_with(" more failed checks"));
}

// ---- extract_json ----

fn object() -> Value {
    json!({ "title": "T", "steps": [{ "excerpt": "+if (a) { b(); }\n+\"}\"" }] })
}

#[test]
fn extract_json_reads_a_bare_json_object() {
    let json = object().to_string();
    assert_eq!(extract_json(&json), Some(object()));
    assert_eq!(extract_json(&format!("\n  {}\n", serde_json::to_string_pretty(&object()).expect("pretty"))), Some(object()));
}

#[test]
fn extract_json_strips_a_code_fence_and_surrounding_prose() {
    let json = object().to_string();
    assert_eq!(extract_json(&format!("```json\n{json}\n```")), Some(object()));
    assert_eq!(extract_json(&format!("Here is the walkthrough:\n\n```\n{json}\n```\nLet me know if it helps.")), Some(object()));
}

#[test]
fn extract_json_matches_the_closing_brace_past_braces_and_quotes_inside_strings() {
    assert_eq!(extract_json(&format!("{} and then {{\"another\": 1}}", object())), Some(object()));
}

#[test]
fn extract_json_moves_on_to_a_later_brace_when_the_first_is_not_json() {
    assert_eq!(extract_json(&format!("I looked at {{the diff}} first. {}", object())), Some(object()));
}

#[test]
fn extract_json_returns_none_when_there_is_no_json_object() {
    for text in ["", "I could not produce a walkthrough.", "{\"title\": \"cut off", "[1, 2, 3]"] {
        assert_eq!(extract_json(text), None, "{text:?}");
    }
}

// ---- look and rest ----

const LOOK: &str = "Callers relied on endless retries.";

fn steps_n(count: usize) -> Value {
    let mut answer = valid();
    let steps = answer["steps"].as_array().expect("steps").clone();
    answer["steps"] = Value::Array((0..count).map(|i| steps[i % steps.len()].clone()).collect());
    answer
}

fn looking(mut answer: Value, which: &[usize]) -> Value {
    for &i in which {
        answer["steps"][i]["look"] = json!({ "reason": LOOK });
    }
    answer
}

fn with_rest(rest: Value) -> Value {
    let mut answer = valid();
    answer["rest"] = rest;
    answer
}

fn group(title: &str, files: &[&str]) -> Value {
    json!({ "title": title, "note": "Nothing to read here.", "files": files })
}

#[test]
fn look_is_optional_and_null_is_none_and_a_good_one_is_kept_trimmed() {
    assert!(run(&valid()).expect("no look").steps.iter().all(|s| s.look.is_none()));
    let mut null = valid();
    null["steps"][1]["look"] = Value::Null;
    assert!(run(&null).expect("null look").steps[1].look.is_none());
    let mut padded = valid();
    padded["steps"][1]["look"] = json!({ "reason": format!("  {LOOK}\n") });
    let checked = run(&padded).expect("look");
    assert_eq!(checked.steps[1].look, Some(Look::new(LOOK)));
    assert!(checked.steps[0].look.is_none());
}

#[test]
fn look_reason_is_10_to_200_characters_counted_after_trimming() {
    for (text, ok) in [("é".repeat(10), true), ("é".repeat(200), true), ("é".repeat(9), false), ("é".repeat(201), false), (format!("  {}  ", "x".repeat(9)), false)] {
        let mut answer = valid();
        answer["steps"][1]["look"] = json!({ "reason": text });
        assert_eq!(run(&answer).is_ok(), ok, "{text:?}");
    }
    let mut short = valid();
    short["steps"][1]["look"] = json!({ "reason": "four" });
    assert_eq!(reasons_of(&short), only("step 2: look.reason has 4 characters; 10 to 200 are needed"));
    let mut long = valid();
    long["steps"][1]["look"] = json!({ "reason": "x".repeat(201) });
    assert_eq!(reasons_of(&long), only("step 2: look.reason has 201 characters; 10 to 200 are needed"));
}

#[test]
fn look_that_is_not_an_object_with_a_string_reason_is_a_reason() {
    for bad in [json!("look here"), json!(true), json!([1]), json!({}), json!({ "reason": 5 }), json!({ "why": LOOK })] {
        let mut answer = valid();
        answer["steps"][1]["look"] = bad.clone();
        assert_eq!(reasons_of(&answer), only("step 2: look must be an object with a reason"), "{bad}");
    }
}

#[test]
fn at_most_half_of_the_steps_rounded_up_may_look() {
    // 3 steps: 2 may; 4 steps: 2 may; 5: 3; 6: 3.
    for (count, most) in [(3, 2), (4, 2), (5, 3), (6, 3)] {
        let all: Vec<usize> = (0..count).collect();
        assert_eq!(reasons_of(&looking(steps_n(count), &all[..most])), Vec::<String>::new(), "{count} steps, {most} look");
        assert_eq!(
            reasons_of(&looking(steps_n(count), &all[..most + 1])),
            only(&format!("{} of {count} steps are marked look; at most {most} may be (a tour where everything is \"look closely\" says nothing)", most + 1)),
            "{count} steps, {} look",
            most + 1
        );
    }
}

#[test]
fn a_null_look_does_not_count_toward_the_half() {
    let mut answer = looking(steps_n(3), &[0, 1]);
    answer["steps"][2]["look"] = Value::Null;
    assert_eq!(reasons_of(&answer), Vec::<String>::new());
}

#[test]
fn rest_is_optional_and_null_is_empty() {
    assert!(run(&valid()).expect("no rest").rest.is_empty());
    assert!(run(&with_rest(Value::Null)).expect("null rest").rest.is_empty());
    assert!(run(&with_rest(json!([]))).expect("empty rest").rest.is_empty());
}

#[test]
fn a_good_rest_is_kept_and_a_file_may_be_in_a_step_and_a_group() {
    let checked = run(&with_rest(json!([group("Lock", &["package-lock.json", "src/old.ts"]), group("Same file", &["src/queue.ts"])]))).expect("rest");
    assert_eq!(
        checked.rest,
        vec![
            RestGroup { title: "Lock".into(), note: "Nothing to read here.".into(), files: vec!["package-lock.json".into(), "src/old.ts".into()] },
            RestGroup { title: "Same file".into(), note: "Nothing to read here.".into(), files: vec!["src/queue.ts".into()] },
        ]
    );
    assert!(checked.steps.iter().any(|s| s.path == "src/queue.ts"));
}

#[test]
fn rest_takes_0_to_6_groups() {
    let paths = ["package-lock.json", "src/old.ts", "src/big.ts", "src/long.ts", "src/repeat.ts", "src/queue.ts", "src/retry.ts"];
    let groups = |n: usize| Value::Array((0..n).map(|i| group(&format!("G{i}"), &[paths[i]])).collect());
    assert_eq!(run(&with_rest(groups(6))).expect("six groups").rest.len(), 6);
    assert_eq!(reasons_of(&with_rest(groups(7))), only("there are 7 rest groups; 0 to 6 are needed"));
    assert_eq!(reasons_of(&with_rest(json!("all of it"))), only("rest must be a list"));
}

#[test]
fn a_rest_group_needs_a_title_a_note_and_files() {
    assert_eq!(reasons_of(&with_rest(json!([group("Lock", &["package-lock.json"]), group("Empty", &[])]))), only("rest group 2: has no files"));
    assert_eq!(reasons_of(&with_rest(json!([{ "title": "T", "note": "n" }]))), only("rest group 1: files must be a list of paths"));
    assert_eq!(reasons_of(&with_rest(json!([{ "title": " ", "note": "n", "files": ["src/old.ts"] }]))), only("rest group 1: title is missing or empty"));
    assert_eq!(reasons_of(&with_rest(json!([{ "title": "T", "files": ["src/old.ts"] }]))), only("rest group 1: note is missing or empty"));
    assert_eq!(reasons_of(&with_rest(json!(["src/old.ts"]))), only("rest group 1 is not an object"));
    assert_eq!(reasons_of(&with_rest(json!([{ "title": "T", "note": "n", "files": [3] }]))), only("rest group 1: files must be a list of paths, not 3"));
}

#[test]
fn a_rest_file_must_be_a_changed_file_by_its_exact_path() {
    assert_eq!(
        reasons_of(&with_rest(json!([group("Lock", &["package-lock.json"]), group("Gone", &["src/nope.ts"])]))),
        only("rest group 2: src/nope.ts is not a changed file of this diff")
    );
    assert_eq!(
        reasons_of(&with_rest(json!([group("Lock", &["./package-lock.json"])]))),
        only("rest group 1: ./package-lock.json is not a changed file of this diff")
    );
}

#[test]
fn a_renamed_file_is_named_by_its_new_path() {
    let renamed = diff_of(vec![with(file_of("src/queue.ts", vec![h1()]), |f| {
        f.status = FileStatus::Renamed;
        f.old_path = Some("src/old-queue.ts".into());
    })]);
    let included: RefSet = ["H1"].into_iter().collect();
    let rest_reasons = |path: &str| -> Vec<String> {
        let answer = with_rest(json!([group("Moved", &[path])]));
        let reasons = validate(&answer, &renamed, &included).err().map(|r| r.reasons).unwrap_or_default();
        reasons.into_iter().filter(|r| r.starts_with("rest group")).collect()
    };
    assert_eq!(rest_reasons("src/queue.ts"), Vec::<String>::new());
    assert_eq!(rest_reasons("src/old-queue.ts"), only("rest group 1: src/old-queue.ts is not a changed file of this diff"));
}

#[test]
fn a_file_in_two_rest_groups_is_a_reason_naming_it_and_the_groups() {
    let answer = with_rest(json!([group("A", &["package-lock.json"]), group("B", &["src/old.ts"]), group("C", &["package-lock.json"])]));
    assert_eq!(reasons_of(&answer), only("package-lock.json is in rest groups 1 and 3; each file goes in one"));
    let thrice = with_rest(json!([group("A", &["src/old.ts"]), group("B", &["src/old.ts"]), group("C", &["src/old.ts"])]));
    assert_eq!(reasons_of(&thrice), only("src/old.ts is in rest groups 1, 2 and 3; each file goes in one"));
    let twice = with_rest(json!([group("A", &["src/old.ts", "src/old.ts"])]));
    assert_eq!(reasons_of(&twice), only("src/old.ts is in rest group 1; each file goes in one"));
}

#[test]
fn a_file_left_out_of_every_step_and_group_is_not_a_failure() {
    let checked = run(&with_rest(json!([group("Lock", &["package-lock.json"])]))).expect("left-out files are the generator's to complete");
    assert_eq!(checked.rest.len(), 1);
}

#[test]
fn look_and_rest_reasons_come_with_the_others() {
    let mut answer = looking(steps_n(3), &[0, 1, 2]);
    answer["rest"] = json!([group("Lock", &["src/nope.ts"])]);
    let reasons = reasons_of(&answer);
    assert_eq!(reasons.len(), 2, "{reasons:?}");
    assert!(reasons[0].starts_with("3 of 3 steps are marked look"));
    assert_eq!(reasons[1], "rest group 1: src/nope.ts is not a changed file of this diff");
}
