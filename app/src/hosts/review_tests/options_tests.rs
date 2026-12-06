//! The Diff options as commands over the window (`change.option`): each writes `settings.json` and every view takes it. The rules of the options over a view are `rundr-feature-review`'s own tests.

use rundr_change::Chip;
use rundr_change::fixture_ws::{self, Reading};
use rundr_change::rows::Row;
use crate::state::Rundr;
use crate::change::tests::home;
use rune::Tx;

/// What `settings.json` of the test's home says.
pub(super) fn written() -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(rundr_settings::file("settings.json")).expect("settings.json is written")).unwrap()
}

#[test]
fn each_option_is_a_command_that_writes_settings_json_and_every_view_takes_it() {
    let mut s = crate::change::tests::scene("options-persist", "change-review");
    let root = home("options-persist").join("explain");
    // A second space with a view of its own: the options are the window's, not a view's.
    let sp2 = s.change_view(2, fixture_ws::loaded(&root, Reading::Nothing));
    s.changes.insert("sp2".into(), sp2);
    s.changes.chips.insert("sp2".into(), Chip { look: 3, session: Some(true), figure: None });
    let mut tx = Tx::default();
    let run = |s: &mut Rundr, args: serde_json::Value, tx: &mut Tx| s.run_as("change.option", args, false, tx);
    let both = |s: &Rundr| (s.changes["sp1"].body.hide_ws, s.changes["sp2"].body.hide_ws, s.changes["sp1"].body.wrap, s.changes["sp2"].body.wrap);
    assert_eq!(both(&s), (false, false, true, true), "both views are made from the settings: wrapping is on by default");
    // Whitespace: a toggle by default, "on" and "off" by value.
    assert!(run(&mut s, serde_json::json!({ "name": "whitespace" }), &mut tx).get("error").is_none());
    assert_eq!(written()["change_hide_whitespace"], true);
    assert_eq!(both(&s), (true, true, true, true), "and a toggle of another option leaves it on");
    assert_eq!(s.changes.chips["sp2"].look, u64::MAX, "the chips of the spaces are read again: they were counted the other way");
    assert!(s.changes["sp2"].body.rows.contains(&Row::Ws { f: 0, h: 1 }), "the rows of a view that is not in front are made again too");
    run(&mut s, serde_json::json!({ "name": "whitespace", "value": "on" }), &mut tx);
    assert!(both(&s).0, "on is on, not a toggle");
    run(&mut s, serde_json::json!({ "name": "whitespace", "value": "off" }), &mut tx);
    assert_eq!((written()["change_hide_whitespace"].clone(), both(&s).0, both(&s).1), (serde_json::json!(false), false, false));
    // Wrap.
    run(&mut s, serde_json::json!({ "name": "wrap" }), &mut tx);
    assert_eq!((written()["change_wrap_lines"].clone(), both(&s).2, both(&s).3), (serde_json::json!(false), false, false));
    run(&mut s, serde_json::json!({ "name": "wrap", "value": "toggle" }), &mut tx);
    assert_eq!(written()["change_wrap_lines"], true);
    // What a person could get wrong is said, and nothing changes.
    for args in [serde_json::json!({ "name": "indent" }), serde_json::json!({ "name": "wrap", "value": "sometimes" })] {
        assert!(run(&mut s, args.clone(), &mut tx)["error"].is_string(), "{args}");
    }
    assert_eq!(written()["change_wrap_lines"], true);
    // What the file says is what the next window reads.
    let back = rundr_settings::Settings::load(&rundr_settings::file("settings.json")).unwrap();
    assert_eq!((back.change_hide_whitespace, back.change_wrap_lines), (false, true));
}

