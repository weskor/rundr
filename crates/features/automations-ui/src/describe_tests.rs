//! What an agent is asked: the person's words as one bounded line after a fixed instruction, and nothing a run printed.

use super::describe::{WISH_MAX, fix, request};

#[test]
fn a_request_is_one_line_of_plain_text_with_the_persons_words_last_and_an_empty_one_is_none() {
    assert_eq!(request("rundr", " \n\t "), None);
    let made = request("rundr", "Summarise PRs\nevery\u{1b}[31m weekday").unwrap();
    assert!(!made.chars().any(char::is_control), "one line, nothing a terminal acts on: {made:?}");
    assert!(made.ends_with("What I want: Summarise PRs every weekday") && made.contains("rundr automation create"), "{made}");
    let long = request("rundr", &"x".repeat(WISH_MAX * 3)).unwrap();
    assert!(long.chars().count() < WISH_MAX + 400, "bounded: {}", long.chars().count());
}

#[test]
fn a_fix_names_the_automation_by_id_and_a_name_cannot_break_out_of_its_line() {
    let asked = fix("rundr", "aut_1", "Nightly\r\nrm -rf ~");
    assert!(asked.contains("aut_1") && !asked.chars().any(char::is_control), "{asked:?}");
}
