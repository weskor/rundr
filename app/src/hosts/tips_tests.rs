use crate::change::host::ToastAct;
use crate::state::Rundr;
use rundr_feature_tips::{TIPS, Tip, Tips, force};
use rundr_testkit::clock::Fake;

// ---- in a window, on a clock that is moved ----------------------------------------------------------------------------------

fn window(name: &str) -> (Rundr, rundr_testkit::tmp::Tmp, Fake) {
    let home = rundr_testkit::tmp::Tmp::new(&format!("tips-{name}"));
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
    let mut s = Rundr::new(crate::state::Host { handle: app.handle() });
    let clock = Fake::at(1_800_000_000_000);
    s.toolbox.tips = Tips::with_clock(Box::new(clock.clone()));
    (s, home, clock)
}

#[test]
fn a_card_has_its_words_its_button_and_dont_show_tips_and_its_button_runs_the_command() {
    let (mut s, _home, _clock) = window("card");
    assert!(force(&mut s, Tip::SearchFiles));
    let entry = s.oc.toast.current().unwrap().clone();
    assert_eq!(entry.title, "Search in files");
    assert!(entry.persistent, "it stays until closed");
    let labels: Vec<&str> = entry.buttons.iter().map(|b| b.label.as_str()).collect();
    assert_eq!(labels, ["Search", "Don't show tips"]);
    // The card says the key that is bound as caps, never in its words.
    let caps = s.keys.map.caps_for("files.search").expect("the shipped key");
    assert_eq!(entry.keys, caps, "the card shows the key that is bound");
    assert!(!entry.description.unwrap().contains("Ctrl"), "and its words carry no key");
    assert!(matches!(&entry.buttons[0].action, ToastAct::TipDo { action, .. } if action == "files.search"));
    // The tips name real features: every command a card runs exists.
    for tip in TIPS {
        if let Some((_, action)) = tip.action() {
            assert!(crate::commands::parse_action(action).is_ok(), "{action}");
        }
    }
}
