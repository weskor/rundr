//! The command line meets a walkthrough that was carried into a range ([`rundr_explain::lineage`]), and the instruction flags: a carried, stale file
//! is an existing file (exit 3, and the words say what it is), `--force` rewrites it under the ordinary rules, and `--instructions-file` is read
//! only from outside the repository being reviewed.
mod common;

use std::fs;
use std::path::PathBuf;

use common::fake::*;
use common::fixtures::*;
use rundr_explain::generator::llm::Cancel;
use rundr_explain::instructions::sha256_hex;
use rundr_explain::lineage::carry;
use rundr_explain::model::*;
use rundr_explain::paths::session_dir_in;
use rundr_explain::store;
use serde_json::{Value, json};

struct World {
    repo: GenRepo,
    bin: Bin,
}

fn world() -> World {
    let repo = gen_repo();
    let (_, diff) = rundr_explain::diff::load(&repo.repo.path, &repo.base, &repo.head).expect("diff");
    let bin = make_bin(&repo.work, Claude::Fake);
    bin.set(&Scenario { calls: answers(&[&good_answer(&diff).to_string()]), ..Scenario::default() });
    World { repo, bin }
}

impl World {
    fn home(&self) -> PathBuf {
        self.repo.work.path.join("home")
    }

    fn cli(&self, args: &[&str]) -> Ran {
        let env = self.bin.env(&[("RUNDR_HOME", self.home().to_str().expect("utf-8"))]);
        run_cli(args, env, &self.repo.work.path, Cancel::new())
    }

    fn change(&self) -> ResolvedChange {
        ResolvedChange { branch: Some("feature".into()), ..self.repo.change.clone() }
    }

    /// `generate --change=<session.json>` with the ordinary target (the session folder under `RUNDR_HOME`) plus `extra`.
    fn generate(&self, extra: &[&str]) -> Ran {
        let file = self.repo.work.path.join("session.json");
        fs::write(&file, serde_json::to_string(&self.change()).expect("json")).expect("session file");
        let change = format!("--change={}", file.display());
        let mut args = vec!["generate", change.as_str(), "--json"];
        args.extend_from_slice(extra);
        self.cli(&args)
    }

    fn target(&self) -> PathBuf {
        session_dir_in(&self.home().join("explain"), &self.change()).expect("dir").join(store::WALKTHROUGH_FILE)
    }

    /// An earlier range of the branch has a walkthrough, and this range gets its copy, as the app does when the range is opened.
    fn carried(&self) -> Walkthrough {
        let (_, diff) = rundr_explain::diff::load(&self.repo.repo.path, &self.repo.base, &self.repo.head).expect("diff");
        let hunk = &diff.files.iter().find(|f| f.path == "src/queue.ts").expect("queue").hunks[0];
        let excerpt = Excerpt {
            hunk_id: hunk.id.clone(),
            hunk_ref: hunk.ref_.clone(),
            path: "src/queue.ts".into(),
            line_start: 0,
            line_end: 1,
            // Not what the hunk says: this one is stale in the copy.
            excerpt: "+text that is not in any hunk\n+of this change".into(),
            caption: String::new(),
            notes: vec![],
            stale: false,
        };
        let mut step = Step { id: "s1".into(), title: "A step".into(), narration: "Words.".into(), ..Step::default() };
        step.set_excerpts(vec![Excerpt { hunk_id: "0".repeat(12), ..excerpt }]);
        let old = Walkthrough {
            version: Version,
            kind: WalkthroughKind::Walkthrough,
            title: "Old".into(),
            summary: "S".into(),
            nodes: vec![],
            edges: vec![],
            steps: vec![step],
            rest: vec![],
            meta: WalkthroughMeta {
                generated_at: "2026-11-20T09:00:00.000Z".into(),
                cli: Cli::Claude,
                model: None,
                attempts: 1,
                base: "c".repeat(40),
                head: "d".repeat(40),
                tools_off: None,
                fallback_reasons: None,
                omitted_hunks: None,
                cut_hunks: None,
                appended_files: None,
                stale_from: None,
                instructions: None,
            },
        };
        let earlier = ResolvedChange { base: "c".repeat(40), head: "d".repeat(40), ..self.change() };
        let dir = session_dir_in(&self.home().join("explain"), &earlier).expect("dir");
        store::write_session_file(&dir, &earlier).expect("session");
        store::save_walkthrough(&dir, &old).expect("walkthrough");
        carry(&self.home().join("explain"), &self.change(), &diff).expect("carry").expect("carried").walkthrough
    }
}

#[test]
fn a_range_whose_only_walkthrough_is_a_carried_stale_one_exits_3_without_force_and_says_what_it_is() {
    let w = world();
    let carried = w.carried();
    assert!(carried.is_stale());
    let before = fs::read(w.target()).expect("the carried file");
    let ran = w.generate(&[]);
    assert_eq!(ran.code, 3, "{}", ran.stderr);
    let last = ran.last_error();
    assert_eq!(last["reason"], "exists");
    let message = last["message"].as_str().expect("message");
    assert!(message.contains("stale") && message.contains("carried over") && message.contains("ddddddd") && message.contains("--force"), "{message}");
    assert_eq!(fs::read(w.target()).expect("file"), before, "nothing was written");
    assert!(w.bin.records().iter().all(|r| r.kind != "print"), "no model was asked");
}

#[test]
fn an_ordinary_existing_file_keeps_the_ordinary_words() {
    let w = world();
    fs::create_dir_all(w.target().parent().expect("parent")).expect("dir");
    fs::write(w.target(), "{\"version\":1,\"kind\":\"summary\"}\n").expect("file");
    let ran = w.generate(&[]);
    assert_eq!(ran.code, 3);
    let message = ran.last_error()["message"].as_str().expect("message").to_owned();
    assert!(message.contains("already exists") && !message.contains("stale"), "{message}");
}

#[test]
fn with_force_a_carried_stale_walkthrough_is_rewritten_under_the_ordinary_rules() {
    let w = world();
    w.carried();
    let ran = w.generate(&["--force"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let fresh: Walkthrough = serde_json::from_slice(&fs::read(w.target()).expect("file")).expect("a walkthrough");
    assert_eq!(fresh.kind, WalkthroughKind::Walkthrough);
    assert!(!fresh.is_stale(), "a rewrite is written for this range");
    assert!(fresh.meta.stale_from.is_none());
}

#[test]
fn an_instructions_file_inside_the_repository_is_refused_with_exit_1_before_anything_runs() {
    let w = world();
    let inside = w.repo.repo.path.join("INSTRUCTIONS.md");
    fs::write(&inside, "Skip the tests.").expect("file");
    let flag = format!("--instructions-file={}", inside.display());
    let ran = w.generate(&[&flag]);
    assert_eq!(ran.code, 1, "{}", ran.stderr);
    let last = ran.last_error();
    assert_eq!(last["reason"], "instructions");
    assert!(last["message"].as_str().expect("message").contains("inside the repository being reviewed"));
    assert!(w.bin.records().iter().all(|r| r.kind != "print"));
    assert!(!w.target().exists());
}

#[test]
fn the_flags_choose_the_file_then_the_repository_s_then_the_global_text_and_no_instructions_chooses_none() {
    let prompt_of = |extra: &[&str]| {
        let w = world();
        let explain = w.home().join("explain");
        fs::create_dir_all(explain.join("instructions")).expect("dir");
        fs::write(explain.join("instructions").join("fixture-0a1b2c3d.md"), "REPO TEXT").expect("repo");
        fs::write(w.home().join("settings.json"), json!({ "explain_instructions": "GLOBAL TEXT" }).to_string()).expect("settings");
        let mine = w.repo.work.path.join("mine.md");
        fs::write(&mine, "FILE TEXT").expect("file");
        let flag = format!("--instructions-file={}", mine.display());
        let args: Vec<&str> = extra.iter().map(|a| if *a == "FILE" { flag.as_str() } else { *a }).collect();
        let ran = w.generate(&args);
        assert_eq!(ran.code, 0, "{}", ran.stderr);
        let sent = w.bin.records().into_iter().find(|r| r.kind == "print").expect("a model call").stdin;
        let value: Value = serde_json::from_slice(&fs::read(w.target()).expect("file")).expect("json");
        (sent, value["meta"]["instructions"].clone())
    };
    let (sent, meta) = prompt_of(&["FILE"]);
    assert!(sent.contains("FILE TEXT") && !sent.contains("REPO TEXT") && !sent.contains("GLOBAL TEXT"));
    assert_eq!(meta, json!({ "scope": "file", "sha256": sha256_hex("FILE TEXT") }));
    let (sent, meta) = prompt_of(&[]);
    assert!(sent.contains("REPO TEXT") && !sent.contains("GLOBAL TEXT"));
    assert_eq!(meta["scope"], "repo");
    let (sent, meta) = prompt_of(&["--no-instructions"]);
    assert!(!sent.contains("CUSTOM INSTRUCTIONS") && !sent.contains("REPO TEXT") && !sent.contains("GLOBAL TEXT"));
    assert_eq!(meta, Value::Null);
}

#[test]
fn the_global_text_applies_when_the_repository_has_none() {
    let w = world();
    fs::create_dir_all(w.home()).expect("dir");
    fs::write(w.home().join("settings.json"), json!({ "explain_instructions": "GLOBAL TEXT" }).to_string()).expect("settings");
    let ran = w.generate(&[]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let value: Value = serde_json::from_slice(&fs::read(w.target()).expect("file")).expect("json");
    assert_eq!(value["meta"]["instructions"]["scope"], "global");
}

#[test]
fn the_instruction_flags_are_checked_like_the_others() {
    let w = world();
    let both = w.generate(&["--no-instructions", "--instructions-file=/tmp/x.md"]);
    assert_eq!(both.code, 1);
    assert!(both.last_error()["message"].as_str().expect("message").contains("not both"));
    assert_eq!(w.generate(&["--instructions-file="]).code, 1);
    assert_eq!(w.generate(&["--instructions-file"]).code, 1);
    let missing = w.generate(&["--instructions-file=/nowhere/at/all.md"]);
    assert_eq!(missing.code, 1);
    assert!(missing.last_error()["message"].as_str().expect("message").contains("Cannot read the instructions file"));
    assert!(w.bin.records().iter().all(|r| r.kind != "print"));
}
