//! Port of `tests/unit/core/args.test.ts`.
use std::path::{Path, PathBuf};

use rundr_explain::args::{ParsedArgs, parse_change_args};
use rundr_explain::model::{ChangeSpec, Target};

const CWD: &str = "/work/here";

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn parse(items: &[&str]) -> Result<ParsedArgs, String> {
    parse_change_args(&argv(items), Path::new(CWD))
}

fn error_of(items: &[&str]) -> String {
    parse(items).expect_err("should be refused")
}

fn spec(repo: &str, target: Target) -> Result<ParsedArgs, String> {
    Ok(ParsedArgs::Spec(ChangeSpec { repo: PathBuf::from(repo), title: None, description: None, target }))
}

#[test]
fn reads_flag_equals_value_for_a_commit() {
    assert_eq!(parse(&["--repo=/r", "--ref=479b583"]), spec("/r", Target::Commit("479b583".into())));
}

#[test]
fn a_ref_with_dots_is_a_range() {
    assert_eq!(parse(&["--repo=/r", "--ref=main..topic"]), spec("/r", Target::Range("main..topic".into())));
    assert_eq!(parse(&["--repo=/r", "--ref=main...topic"]), spec("/r", Target::Range("main...topic".into())));
}

#[test]
fn reads_pr_title_and_description() {
    let got = parse(&["--repo=/r", "--pr=12", "--title=A title", "--description=Two\nlines = fine"]);
    assert_eq!(
        got,
        Ok(ParsedArgs::Spec(ChangeSpec {
            repo: PathBuf::from("/r"),
            title: Some("A title".into()),
            description: Some("Two\nlines = fine".into()),
            target: Target::Pr("12".into()),
        }))
    );
}

#[test]
fn accepts_the_space_separated_form_for_repo_ref_and_pr() {
    assert_eq!(parse(&["--repo", "/r", "--ref", "a..b"]), spec("/r", Target::Range("a..b".into())));
    assert_eq!(parse(&["--repo", "/r", "--pr", "7"]), spec("/r", Target::Pr("7".into())));
}

#[test]
fn does_not_take_a_value_that_starts_with_a_dash_in_the_space_separated_form() {
    assert!(error_of(&["--repo=/r", "--ref", "-x"]).contains("--ref needs a value"));
    assert!(error_of(&["--ref", "--repo=/r"]).contains("--ref needs a value"));
    assert!(error_of(&["--repo=/r", "--pr"]).contains("--pr needs a value"));
}

#[test]
fn wants_title_and_description_written_with_equals() {
    assert!(error_of(&["--repo=/r", "--ref=a", "--title", "T"]).contains("--title needs a value"));
    assert!(error_of(&["--repo=/r", "--ref=a", "--description", "D"]).contains("--description needs a value"));
}

#[test]
fn defaults_the_repository_to_the_working_directory_and_makes_it_absolute() {
    assert_eq!(parse(&["--ref=HEAD"]), spec(CWD, Target::Commit("HEAD".into())));
    assert_eq!(parse(&["--repo=sub/repo", "--ref=HEAD"]), spec("/work/here/sub/repo", Target::Commit("HEAD".into())));
    assert_eq!(parse(&["--repo=../up/./x", "--ref=HEAD"]), spec("/work/up/x", Target::Commit("HEAD".into())));
    let here = std::env::current_dir().expect("cwd");
    assert_eq!(
        parse_change_args(&argv(&["--ref=HEAD"]), &here),
        Ok(ParsedArgs::Spec(ChangeSpec { repo: here, title: None, description: None, target: Target::Commit("HEAD".into()) }))
    );
}

#[test]
fn reads_change_on_its_own() {
    assert_eq!(parse(&["--change=/data/session.json"]), Ok(ParsedArgs::ChangeFile(PathBuf::from("/data/session.json"))));
    assert_eq!(parse(&["--change=rel/session.json"]), Ok(ParsedArgs::ChangeFile(PathBuf::from("/work/here/rel/session.json"))));
}

#[test]
fn refuses_change_together_with_anything_else() {
    for other in ["--repo=/r", "--ref=a", "--pr=1", "--title=t", "--description=d"] {
        assert!(error_of(&["--change=/s.json", other]).contains("--change cannot be combined"), "{other}");
        assert!(error_of(&[other, "--change=/s.json"]).contains("--change cannot be combined"), "{other}");
    }
}

#[test]
fn needs_exactly_one_of_ref_and_pr() {
    assert!(parse(&["--repo=/r"]).is_err());
    assert!(parse(&[]).is_err());
    assert!(error_of(&["--repo=/r", "--ref=a", "--pr=1"]).contains("not both"));
}

#[test]
fn refuses_bad_revision_text() {
    for rev in ["-x", "--upload-pack=touch /tmp/pwned", "a..b..c", "; rm -rf x", "a b", "a..", ""] {
        assert!(parse(&["--repo=/r", &format!("--ref={rev}")]).is_err(), "{rev:?}");
    }
}

#[test]
fn refuses_bad_pr_numbers() {
    for pr in ["12a", "-1", "12;id", "", "1234567890"] {
        assert!(parse(&["--repo=/r", &format!("--pr={pr}")]).is_err(), "{pr:?}");
    }
}

#[test]
fn refuses_a_repeated_flag_an_empty_path_and_anything_it_does_not_know() {
    assert!(error_of(&["--ref=a", "--ref=b"]).contains("more than once"));
    assert!(parse(&["--repo=", "--ref=a"]).is_err());
    assert!(parse(&["--change="]).is_err());
    assert!(error_of(&["--repo=/r", "--ref=a", "--force"]).contains("Unknown argument"));
    assert!(error_of(&["generate", "--repo=/r", "--ref=a"]).contains("Unknown argument"));
}

#[test]
fn reads_only_what_follows_a_bare_double_dash() {
    let a = argv(&["/usr/lib/electron/electron", "/app", "--no-sandbox", "--", "--repo=/r", "--pr=12"]);
    assert_eq!(parse_change_args(&a, Path::new(CWD)), spec("/r", Target::Pr("12".into())));
}
