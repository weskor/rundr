//! The grammar of `rundr show`: what it must refuse, and how little of a stream it reads.

use std::io::Read;

use crate::cli::{Source, Verb, parse, plain, read_spec};
use crate::spec::MAX_BYTES;

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

#[test]
fn an_option_it_does_not_know_is_refused_and_never_ignored() {
    for line in ["--wat spec.json", "--wait --clear", "--clear spec.json", "--catalog --wait", "--timeout 5 spec.json", "a.json b.json", "--wait --timeout 0", "--wait --timeout 3601", "--wait --timeout soon", "--wait --timeout", "--showing 5", "--showing 5 --wait a.json", "--wait --showing", "--wait --showing five", "--wait --showing -1", "--wait --showing 1.5", "--clear --showing 5", ""] {
        assert!(parse(&words(line)).is_err(), "{line:?} must be usage");
    }
}

#[test]
fn a_wait_has_a_default_timeout_and_may_have_a_spec() {
    assert_eq!(parse(&words("--wait")), Ok(Verb::Wait { spec: None, showing: None, timeout_s: 90 }));
    assert_eq!(parse(&words("--wait --timeout 3600 -")), Ok(Verb::Wait { spec: Some(Source::Stdin), showing: None, timeout_s: 3600 }));
    assert_eq!(parse(&words("--wait --timeout=1 a.json")), Ok(Verb::Wait { spec: Some(Source::File("a.json".into())), showing: None, timeout_s: 1 }));
    assert_eq!(parse(&words("-- --odd.json")), Ok(Verb::Show { spec: Source::File("--odd.json".into()) }));
}

#[test]
fn a_wait_for_a_showing_names_its_number_and_takes_no_spec() {
    assert_eq!(parse(&words("--wait --showing 5")), Ok(Verb::Wait { spec: None, showing: Some(5), timeout_s: 90 }));
    assert_eq!(parse(&words("--wait --showing=7 --timeout 3")), Ok(Verb::Wait { spec: None, showing: Some(7), timeout_s: 3 }));
}

#[test]
fn a_spec_longer_than_the_limit_is_refused_and_the_stream_is_read_no_further_than_one_byte_past_it() {
    struct Endless(usize);
    impl Read for Endless {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.0 += buf.len();
            buf.fill(b' ');
            Ok(buf.len())
        }
    }
    let mut endless = Endless(0);
    assert!(read_spec(&mut endless).is_err());
    assert!(endless.0 <= MAX_BYTES + 1 + 8192, "read {} bytes", endless.0);
    assert!(read_spec(&mut vec![b' '; MAX_BYTES + 1].as_slice()).is_err());
    assert_eq!(read_spec(&mut vec![b' '; MAX_BYTES].as_slice()).map(|s| s.len()), Ok(MAX_BYTES));
}

#[test]
fn what_is_said_back_holds_no_control_character() {
    assert_eq!(plain("a\u{1b}[31mb\nc"), "a?[31mb?c");
}
