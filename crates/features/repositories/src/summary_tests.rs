//! When a model is asked at all (it costs), and when an old summary is no longer shown.

use crate::model::Read;
use crate::summary::{Summary, behind, due, people, speaks};
use rundr_explain::forge::merged_requests::{Merged, MergedRequest};
use rundr_explain::model::Forge;

fn read(rows: &[(u64, bool)]) -> Read {
    let requests = rows.iter().map(|(number, bot)| MergedRequest { number: *number, title: String::new(), author: String::new(), bot: *bot, at: 1, url: None }).collect();
    Read { merged: Some(Merged { forge: Forge::Github, requests, more: false }), ..Read::default() }
}

fn summary(of: &[u64]) -> Summary {
    Summary { text: "x".into(), of: of.to_vec(), by: String::new(), at: 0 }
}

#[test]
fn a_model_is_asked_only_for_what_no_summary_knows_and_never_for_one_request_or_for_updates() {
    assert!(!due(&Read::default(), None));
    assert!(!due(&read(&[(1, false), (2, true), (3, true)]), None), "one request says itself, and the updates are a program's");
    let two = read(&[(1, false), (2, false), (3, true)]);
    assert!(due(&two, None));
    assert!(!due(&two, Some(&summary(&[1, 2]))));
    assert!(!due(&two, Some(&summary(&[1, 2, 9]))), "one that is too old to be listed changes nothing");
    assert!(due(&two, Some(&summary(&[1]))));
    assert_eq!(behind(&summary(&[1]), &people(&two)), 1);
}

#[test]
fn a_summary_of_nothing_that_is_listed_is_not_shown() {
    let now = read(&[(5, false), (6, false)]);
    assert!(speaks(&summary(&[4, 5]), &people(&now)));
    assert!(!speaks(&summary(&[3, 4]), &people(&now)));
}
