//! The condition builder generates one thing, the script (and its helpers agree with Rust's data block); the types' JSON schema is checked in and says what the files and the command line
//! accept; OpenCode's own create inputs are valid here (and the ones it refuses are refused).

use std::rc::Rc;

use rundr_automations::conditions::{Condition, script};
use rundr_automations::definition::validate;
use rundr_automations::model::{CodeResult, Event, File, Request};
use rundr_automations::prompt::data_block;
use rundr_automations::script::{self as engine, Input, LIMITS, Space};
use serde_json::{Map, Value, json};

fn event(job: &str, login: &str) -> Event {
    Event { id: "forge/checks.failed/1".into(), server: "forge".into(), event: "checks.failed".into(), time: 1_800_000_000_000, data: json!({ "job": job, "login": login, "request": "!565", "labels": ["urgent"] }) }
}

fn input(event: Event, state: Value, away: Option<u64>) -> Input {
    Input { state, now: 1_800_000_000_000, runs: 0, args: Value::Null, event: Some(event), space: Space { name: "alpha".into(), repo: "r".into(), branch: "b".into(), away_minutes: away }, seed: "s".into() }
}

fn run(code: &str, input: &Input) -> Option<CodeResult> {
    engine::run(code, input, Rc::new(|ns, name, _| Err(format!("no tool {ns}.{name}"))), &LIMITS).unwrap_or_else(|f| panic!("{f:?}\n{code}")).result
}

#[test]
fn the_builder_writes_a_script_whose_prompt_is_the_instruction_and_the_same_data_block_rust_makes() {
    let conditions = [Condition::JobMatches { pattern: "LINT".into() }, Condition::AuthorNotIn { logins: vec!["me".into()] }, Condition::LabelPresent { label: "urgent".into() }];
    let code = script(&conditions, "Fix the lint job.");
    let e = event("eslint-web", "ana");
    let sent = run(&code, &input(e.clone(), Value::Null, None)).and_then(|r| r.send).expect("all hold: it sends").prompt;
    assert_eq!(sent, format!("Fix the lint job.\n\n{}", data_block(&e, &Map::new())), "the helper and the Rust block are one format");
    // Each condition is a way to say nothing.
    assert!(run(&code, &input(event("build", "ana"), Value::Null, None)).is_none(), "the job does not match");
    assert!(run(&code, &input(event("eslint-web", "me"), Value::Null, None)).is_none(), "the author is excluded");
    let mut unlabelled = event("eslint-web", "ana");
    unlabelled.data["labels"] = json!([]);
    assert!(run(&code, &input(unlabelled, Value::Null, None)).is_none(), "no such label");
}

#[test]
fn away_for_and_at_most_per_hour_use_the_state_the_script_keeps() {
    let code = script(&[Condition::AwayFor { minutes: 10 }, Condition::AtMostPerHour { runs: 2 }], "Look.");
    let e = event("x", "ana");
    assert!(run(&code, &input(e.clone(), Value::Null, Some(3))).is_none(), "you typed 3 minutes ago");
    assert!(run(&code, &input(e.clone(), Value::Null, None)).is_none(), "away unknown: not assumed");
    let mut state = Value::Null;
    let mut sent = 0;
    for _ in 0..4 {
        let result = run(&code, &input(e.clone(), state.clone(), Some(30))).expect("a result carries the gate's state");
        state = result.state.clone().unwrap_or(Value::Null);
        sent += usize::from(result.send.is_some());
    }
    assert_eq!(sent, 2, "at most two prompts in the hour");
}

// ---- the schema ----------------------------------------------------------------------------------------------------------------------------------

fn schema() -> String {
    let all = json!({
        "request": schemars::schema_for!(Request),
        "file": schemars::schema_for!(File),
        "codeResult": schemars::schema_for!(CodeResult),
    });
    serde_json::to_string_pretty(&all).expect("a schema") + "\n"
}

#[test]
fn the_checked_in_json_schema_is_what_the_types_say() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("schema").join("automations.schema.json");
    let made = schema();
    if std::env::var_os("UPDATE_SCHEMA").is_some() {
        std::fs::write(&path, &made).expect("write the schema");
    }
    let kept = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e} (UPDATE_SCHEMA=1 cargo test -p rundr-automations --test conditions_schema writes it)", path.display()));
    assert_eq!(kept, made, "the types changed: UPDATE_SCHEMA=1 cargo test -p rundr-automations --test conditions_schema, and look at the diff");
    let v: Value = serde_json::from_str(&kept).unwrap();
    assert!(v["request"]["properties"]["trigger"].is_object() && v["file"]["properties"]["automations"].is_object());
}

// ---- OpenCode's own inputs -----------------------------------------------------------------------------------------------------------------------

#[test]
fn what_opencodes_tests_create_is_valid_here_and_what_it_refuses_is_refused() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("opencode-create-inputs.json");
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert!(doc["license"].as_str().is_some_and(|l| l.contains("MIT")));
    let inputs = doc["inputs"].as_array().unwrap();
    assert!(inputs.len() >= 10);
    for item in inputs {
        let title = item["title"].as_str().unwrap();
        let request: Request = serde_json::from_value(item["request"].clone()).unwrap_or_else(|e| panic!("{title}: {e}"));
        let checked = validate(&request);
        if item["valid"] == true {
            assert!(checked.is_ok(), "{title}: {checked:?}");
            // It also becomes a definition.
            let again: Request = serde_json::from_value(serde_json::to_value(&request).unwrap()).unwrap();
            assert_eq!(again, request, "{title}: round trip");
        } else {
            let why = item["why"].as_str().unwrap();
            assert!(checked.as_ref().is_err_and(|e| e.contains(why)), "{title}: {checked:?}");
        }
    }
}
