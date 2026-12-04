//! The script engine's limits, each one tried (SPIKE.md claims them; these demonstrate them against the crate's own runner): wall time, the operation budget, memory, stack, output, tool calls,
//! and what a script cannot reach (file, network, process, environment, the clock, randomness), the static scan of `tools.*`, determinism, messages with line numbers, and the result's shape.

use std::rc::Rc;
use std::time::{Duration, Instant};

use rundr_automations::model::Event;
use rundr_automations::script::{self, Failure, Input, LIMITS, Limits, Space, ToolFn};
use serde_json::{Value, json};

fn input() -> Input {
    Input { state: Value::Null, now: 1_800_000_000_000, runs: 0, args: Value::Null, event: None, space: Space { name: "explain-mr".into(), repo: "rundr".into(), branch: "feature".into(), away_minutes: None }, seed: "seed".into() }
}

fn no_tools() -> ToolFn {
    Rc::new(|ns, name, _| Err(format!("no tool {ns}.{name} in this test")))
}

fn run(code: &str) -> Result<script::Ran, Failure> {
    script::run(code, &input(), no_tools(), &LIMITS)
}

fn state_of(code: &str) -> Value {
    run(code).unwrap_or_else(|f| panic!("{code}: {f:?}")).result.and_then(|r| r.state).unwrap_or(Value::Null)
}

#[test]
fn opencodes_own_example_runs_verbatim() {
    // OpenCode's tool description: "Example code string".
    let code = r#"if (runs < 2) return; return { done: true, send: { prompt: "Three checks elapsed. Review the build." } }"#;
    assert_eq!(run(code).unwrap().result, None, "the first run (runs = 0) is quiet");
    let mut third = input();
    third.runs = 2;
    let ran = script::run(code, &third, no_tools(), &LIMITS).unwrap();
    let result = ran.result.unwrap();
    assert_eq!(result.done, Some(true));
    assert_eq!(result.send.unwrap().prompt, "Three checks elapsed. Review the build.");
}

#[test]
fn input_is_an_object_and_also_the_globals() {
    let mut i = input();
    i.state = json!({ "n": 4 });
    i.runs = 7;
    i.args = json!({ "who": "ana" });
    let ran = script::run("return { state: { a: input.runs, b: runs, c: state.n, d: args.who, e: input.args.who, f: now, g: space.branch, h: typeof event } }", &i, no_tools(), &LIMITS).unwrap();
    assert_eq!(ran.result.unwrap().state, Some(json!({ "a": 7, "b": 7, "c": 4, "d": "ana", "e": "ana", "f": 1_800_000_000_000i64, "g": "feature", "h": "undefined" })));
}

#[test]
fn an_event_has_id_timestamp_and_data() {
    let mut i = input();
    i.event = Some(Event { id: "forge/checks.failed/x".into(), server: "forge".into(), event: "checks.failed".into(), time: 1_800_000_000_000, data: json!({ "job": "unit", "jobs": [{ "name": "unit" }] }) });
    let code = "return { state: { id: input.event.id, at: event.timestamp, job: event.data.job, kind: event.kind } }";
    let state = script::run(code, &i, no_tools(), &LIMITS).unwrap().result.unwrap().state.unwrap();
    assert_eq!(state, json!({ "id": "forge/checks.failed/x", "at": "2027-01-15T08:00:00Z", "job": "unit", "kind": "forge.checks.failed" }));
}

#[test]
fn an_infinite_loop_is_stopped_at_the_wall_limit() {
    let started = Instant::now();
    let failure = run("while (true) {}").unwrap_err();
    let took = started.elapsed();
    assert!(matches!(&failure, Failure::Limit { message, .. } if message.starts_with("Timed out after 2000 ms")), "{failure:?}");
    assert!(took >= Duration::from_millis(1900) && took < Duration::from_millis(4000), "{took:?}");
}

#[test]
fn a_catastrophic_regex_is_stopped_too() {
    let started = Instant::now();
    let failure = run("return /^(a+)+$/.test('a'.repeat(40) + '!')").unwrap_err();
    assert!(matches!(&failure, Failure::Limit { message, .. } if message.starts_with("Timed out")), "{failure:?}");
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn the_operation_budget_is_its_own_limit() {
    // A tight budget with a generous wall: the operation count stops it.
    let limits = Limits { polls: 50, wall: Duration::from_secs(30), ..LIMITS };
    let failure = script::run("let n = 0; while (true) { n++ }", &input(), no_tools(), &limits).unwrap_err();
    assert!(matches!(&failure, Failure::Limit { message, .. } if message.starts_with("Exceeded the operation budget")), "{failure:?}");
}

#[test]
fn an_allocation_bomb_hits_the_memory_cap_and_the_process_lives() {
    for code in ["const a = []; while (true) a.push({ k: 'v' })", "return new Array(2 ** 31).fill(0).length", "let s = 'x'; while (true) { s += s }", "return 'x'.repeat(2 ** 30).length"] {
        let failure = run(code).unwrap_err();
        assert!(matches!(&failure, Failure::Limit { .. }), "{code}: {failure:?}");
    }
    // And it can run again afterwards: nothing was left in a bad state.
    assert_eq!(state_of("return { state: 1 + 1 }"), json!(2));
}

#[test]
fn deep_recursion_is_a_limit_not_a_crash() {
    let failure = run("function f() { return f() + 1 } return f()").unwrap_err();
    assert!(matches!(&failure, Failure::Limit { message, .. } if message.starts_with("Call stack too deep")), "{failure:?}");
}

#[test]
fn a_result_over_32_kib_is_a_limit() {
    let failure = run("return { state: 'x'.repeat(40000) }").unwrap_err();
    assert!(matches!(&failure, Failure::Limit { message, .. } if message.contains("32 KiB")), "{failure:?}");
}

#[test]
fn logs_are_kept_and_bounded_and_come_with_a_failure() {
    let ran = run("console.log('one', 2); console.log({ a: 1 }); return").unwrap();
    assert_eq!(ran.logs.as_deref(), Some("one 2\n{\"a\":1}"));
    let failure = run("console.log('before'); throw new Error('bad build')").unwrap_err();
    match failure {
        Failure::Error { message, logs } => {
            assert_eq!(message, "Error: bad build\n    at <program>:1:34");
            assert_eq!(logs.as_deref(), Some("before"));
        }
        other => panic!("{other:?}"),
    }
    let flood = run("for (let i = 0; i < 100000; i++) console.log('x'.repeat(100)); return").unwrap();
    assert!(flood.logs.unwrap().len() <= LIMITS.output);
}

#[test]
fn nothing_outside_the_language_is_reachable() {
    let code = "return { state: [typeof require, typeof process, typeof fetch, typeof Deno, typeof Bun, typeof std, typeof os, typeof XMLHttpRequest, typeof WebAssembly, typeof setTimeout, typeof setInterval, typeof window, typeof navigator, typeof globalThis.process, typeof module, typeof exports, typeof __tool, typeof __log] }";
    let state = state_of(code);
    assert_eq!(state, json!(vec!["undefined"; 18]), "{state}");
    // Dynamic import has no loader: it fails, it does not read a file.
    let failure = run("const m = await import('fs'); return { state: typeof m }").unwrap_err();
    assert!(matches!(failure, Failure::Error { .. }), "{failure:?}");
    let failure = run("const m = await import('/etc/passwd'); return").unwrap_err();
    assert!(matches!(failure, Failure::Error { .. }), "{failure:?}");
    // Reaching for the global object another way finds the same nothing.
    assert_eq!(state_of("return { state: typeof (Function('return this')()).process }"), json!("undefined"));
    assert_eq!(state_of("return { state: typeof (0, eval)('this').process }"), json!("undefined"));
}

#[test]
fn the_clock_is_now_and_randomness_is_seeded() {
    let code = "return { state: [Date.now(), new Date().getTime(), new Date().toISOString(), Math.random(), Math.random()] }";
    let a = state_of(code);
    let b = state_of(code);
    assert_eq!(a, b, "deterministic for a given input");
    assert_eq!(a[0], json!(1_800_000_000_000i64));
    assert_eq!(a[1], json!(1_800_000_000_000i64));
    assert_eq!(a[2], json!("2027-01-15T08:00:00.000Z"));
    assert_ne!(a[3], a[4], "but it is a sequence");
    let mut other = input();
    other.seed = "another event".into();
    let c = script::run(code, &other, no_tools(), &LIMITS).unwrap().result.unwrap().state.unwrap();
    assert_ne!(a[3], c[3], "another event id, another sequence");
}

#[test]
fn errors_say_where() {
    let failure = run("let x = 1;\n\nnull.foo;\nreturn").unwrap_err();
    match failure {
        Failure::Error { message, .. } => assert!(message.contains("cannot read property 'foo' of null") && message.ends_with("at <program>:3:1"), "{message}"),
        other => panic!("{other:?}"),
    }
    let failure = run("let = = 1").unwrap_err();
    assert!(matches!(&failure, Failure::Compile(m) if m.contains("SyntaxError") && m.contains("<program>:1:")), "{failure:?}");
    assert!(script::check("return 1;\nlet = = 2").unwrap_err().contains("<program>:2:"));
    assert!(script::check("return { done: true }").is_ok());
}

#[test]
fn the_result_is_nothing_or_state_done_send_and_nothing_else() {
    let ok = |code: &str| run(code).unwrap().result;
    assert_eq!(ok("return null"), None);
    assert_eq!(ok("return undefined"), None);
    assert_eq!(ok("return {}").map(|r| (r.state, r.done, r.send)), Some((None, None, None)));
    assert_eq!(ok("return { state: null }").and_then(|r| r.state), Some(Value::Null));
    assert_eq!(ok("return { done: true }").and_then(|r| r.done), Some(true));
    assert_eq!(ok("return { send: { prompt: 'ready' } }").unwrap().send.unwrap().prompt, "ready");
    assert_eq!(ok("return { send: { prompt: 'triage', to: { subagent: 'reviewer' } } }").unwrap().send.unwrap().to.unwrap().subagent, "reviewer");
    // OpenCode's `packages/schema/test/automation.test.ts`: unsupported destinations and malformed sends are rejected instead of stripped.
    for send in ["null", "[]", "[{ prompt: 'one' }, { prompt: 'two' }]", "{}", "{ prompt: '' }", "{ prompt: ' \\n ' }", "{ prompt: 'x', session: 'ses_other' }", "{ prompt: 'x', to: {} }", "{ prompt: 'x', to: { session: 'ses_other' } }", "{ prompt: 'x', to: { subagent: 'helper', session: 'ses_other' } }", "{ prompt: 'x', to: { subagent: '' } }", "{ prompt: 'x', to: { newSession: true } }"] {
        let failure = run(&format!("return {{ state: 1, done: true, send: {send} }}")).unwrap_err();
        assert!(matches!(failure, Failure::Malformed { .. }), "{send}: {failure:?}");
    }
    for bad in ["return { done: 'yes', send: { prompt: 'x' } }", "return 'not-a-result'", "return 7", "return [1]", "return { sned: { prompt: 'x' } }"] {
        assert!(matches!(run(bad).unwrap_err(), Failure::Malformed { .. }), "{bad}");
    }
}

fn echo_tools() -> ToolFn {
    Rc::new(|ns, name, args| match (ns, name) {
        ("forge", "request") => Ok(json!({ "number": 565, "echo": args })),
        ("forge", "job_log") => Err("the log is gone".into()),
        _ => Err(format!("no {ns}.{name}")),
    })
}

#[test]
fn tools_are_found_statically_and_only_the_catalogue_exists() {
    assert_eq!(script::scan("const r = await tools.forge.request({ a: 1 }); return { state: r.number }").unwrap(), vec![("forge".to_owned(), "request".to_owned())]);
    assert_eq!(script::scan(r#"await tools["forge"].request({}); // tools.git.nothing()
        const s = "tools.agent.state()"; /* tools.x.y() */"#).unwrap(), vec![("forge".to_owned(), "request".to_owned())], "comments and strings do not count");
    assert_eq!(script::scan("const t = `${await tools.git.status({})}`; return").unwrap(), vec![("git".to_owned(), "status".to_owned())], "a call inside a template literal is seen");
    for dynamic in ["const t = tools; return t.forge.request({})", "const ns = 'forge'; return tools[ns].request({})", "return tools.forge[name]({})", "return globalThis.tools.forge.request({})", "return tools.forge.request", "return Object.keys(tools)"] {
        assert!(script::scan(dynamic).unwrap_err().starts_with("dynamic tool access"), "{dynamic}");
    }
    assert!(script::scan("return tools.shell.run({ command: 'ls' })").unwrap_err().starts_with("unknown tool tools.shell.run"));
    let ran = script::run("const r = await tools.forge.request({ a: 1 }); return { state: r }", &input(), echo_tools(), &LIMITS).unwrap();
    assert_eq!(ran.result.unwrap().state, Some(json!({ "number": 565, "echo": { "a": 1 } })));
    // A tool that fails throws into the program.
    let failure = script::run("await tools.forge.job_log({}); return", &input(), echo_tools(), &LIMITS).unwrap_err();
    assert!(matches!(&failure, Failure::Error { message, .. } if message.starts_with("Error: the log is gone")), "{failure:?}");
}

#[test]
fn twenty_tool_calls_and_no_more() {
    let ok = script::run("let n = 0; for (let i = 0; i < 20; i++) { await tools.forge.request({}); n++ } return { state: n }", &input(), echo_tools(), &LIMITS).unwrap();
    assert_eq!(ok.result.unwrap().state, Some(json!(20)));
    let failure = script::run("for (let i = 0; i < 21; i++) { await tools.forge.request({}) } return", &input(), echo_tools(), &LIMITS).unwrap_err();
    assert!(matches!(&failure, Failure::Limit { message, .. } if message.contains("more than 20 tool calls")), "{failure:?}");
}

#[test]
fn a_tool_answer_over_32_kib_is_refused() {
    let big: ToolFn = Rc::new(|_, _, _| Ok(Value::String("x".repeat(40_000))));
    let failure = script::run("return { state: (await tools.forge.request({})).length }", &input(), big, &LIMITS).unwrap_err();
    assert!(matches!(failure, Failure::Error { .. } | Failure::Limit { .. }), "{failure:?}");
}

#[test]
fn a_program_that_waits_for_something_that_cannot_come_fails_instead_of_hanging() {
    let failure = run("await new Promise(() => {}); return").unwrap_err();
    assert!(matches!(&failure, Failure::Error { message, .. } if message.contains("did not finish")), "{failure:?}");
}

#[test]
fn time_spent_waiting_for_a_person_is_not_the_scripts_time_but_spinning_after_it_still_is() {
    let limits = Limits { wall: Duration::from_millis(300), ..LIMITS };
    let asks: ToolFn = Rc::new(|ns, _, _| if ns == "ui" { std::thread::sleep(Duration::from_millis(700)); Ok(json!("week")) } else { Err("no tool".into()) });
    let ran = script::run("const range = await ui.input({ title: 'x' }); return { state: range }", &input(), asks.clone(), &limits).expect("the wait was the person's");
    assert_eq!(ran.result.and_then(|r| r.state), Some(json!("week")));
    let spins = script::run("await ui.input({ title: 'x' }); while (true) {}", &input(), asks, &limits);
    assert!(matches!(spins, Err(Failure::Limit { .. })), "its own time still counts: {spins:?}");
}
