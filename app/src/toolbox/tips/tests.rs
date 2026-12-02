use super::*;
use crate::toolbox::clock::Fake;
use opencode_ui::toast::ToastHost as _;

const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;

fn facts(now: i64) -> Facts {
    Facts { now, enabled: true, shown: true, idle: true, dialog: false, env: Env { classic_changes: true } }
}

fn used(ms: u64) -> History {
    History { used_ms: ms, ..History::default() }
}

#[test]
fn the_first_tip_waits_for_an_hour_of_use_and_the_next_for_a_day() {
    let now = 1_000_000_000_000;
    assert_eq!(select(&used(HOUR - 1), now, &Env::default()), None);
    assert_eq!(select(&used(HOUR), now, &Env::default()), Some(Tip::Keys));
    // Shown, then closed: nothing for a day, then the next in the list.
    let closed = used(2 * HOUR).handled(Tip::Keys, now);
    assert_eq!(select(&closed, now + DAY as i64 - 1, &Env::default()), None);
    assert_eq!(select(&closed, now + DAY as i64, &Env::default()), Some(Tip::SpaceMenu));
}

#[test]
fn a_tip_that_was_shown_and_not_closed_is_the_one_shown_again_whatever_the_day() {
    let now = 5_000_000_000_000;
    let h = History { current: "requests".into(), shown_at: now - 3 * DAY as i64, dismissed: vec!["keys".into()], used_ms: 10 * HOUR, ..History::default() };
    assert_eq!(select(&h, now, &Env::default()), Some(Tip::Requests));
}

#[test]
fn a_tip_is_shown_once_and_one_for_something_not_of_use_is_skipped() {
    let all: Vec<String> = TIPS.iter().map(|t| t.id().to_owned()).collect();
    let done = History { dismissed: all.clone(), dismissed_at: 1, used_ms: 99 * HOUR, ..History::default() };
    assert_eq!(select(&done, 10 * DAY as i64, &Env::default()), None, "every tip handled");
    let h = History { dismissed: all.iter().filter(|id| *id != "next-changes").cloned().collect(), dismissed_at: 1, used_ms: 99 * HOUR, ..History::default() };
    assert_eq!(select(&h, 10 * DAY as i64, &Env { classic_changes: true }), Some(Tip::NextChanges));
    assert_eq!(select(&h, 10 * DAY as i64, &Env { classic_changes: false }), None, "the Next view's tip is for those who have not chosen it");
}

#[test]
fn the_machine_shows_only_while_shown_idle_and_free_of_dialogs_and_hides_over_one() {
    let mut phase = Phase::Idle;
    let mut h = used(HOUR);
    let now = 1_000_000_000_000;
    for (name, f) in [
        ("hidden", Facts { shown: false, ..facts(now) }),
        ("busy", Facts { idle: false, ..facts(now) }),
        ("a dialog", Facts { dialog: true, ..facts(now) }),
        ("tips off", Facts { enabled: false, ..facts(now) }),
    ] {
        assert!(step(&mut phase, &mut h, Event::Tick(f)).is_empty(), "{name}");
    }
    let fx = step(&mut phase, &mut h, Event::Tick(facts(now)));
    let [Effect::Show { tip: Tip::Keys, history: Some(started) }] = fx.as_slice() else { panic!("{fx:?}") };
    assert_eq!((started.current.as_str(), started.shown_at), ("keys", now));
    step(&mut phase, &mut h, Event::Opened { tip: Tip::Keys, toast: 4 });
    assert!(step(&mut phase, &mut h, Event::Tick(facts(now + 1))).is_empty(), "left alone while nothing is in the way");
    // A dialog opens over it: it goes, is not handled, and the same one is shown again when it is closed.
    assert_eq!(step(&mut phase, &mut h, Event::Tick(Facts { dialog: true, ..facts(now + 2) })), [Effect::Hide(4)]);
    assert_eq!(phase, Phase::Idle);
    assert_eq!(h.dismissed, Vec::<String>::new());
    let again = step(&mut phase, &mut h, Event::Tick(facts(now + 3)));
    assert_eq!(again, [Effect::Show { tip: Tip::Keys, history: None }]);
    step(&mut phase, &mut h, Event::Opened { tip: Tip::Keys, toast: 5 });
    // Closed (the cross, its button): handled, and the day starts.
    assert!(step(&mut phase, &mut h, Event::Closed { toast: 4, now: now + 4 }).is_empty(), "another card's closing is not its");
    let fx = step(&mut phase, &mut h, Event::Closed { toast: 5, now: now + 4 });
    assert_eq!(fx, [Effect::Write(h.clone())]);
    assert_eq!((h.dismissed.as_slice(), h.dismissed_at, h.current.as_str()), (["keys".to_owned()].as_slice(), now + 4, ""));
    assert!(step(&mut phase, &mut h, Event::Tick(facts(now + 5))).is_empty(), "not again today");
}

// ---- in a window, on a clock that is moved ----------------------------------------------------------------------------------

fn window(name: &str) -> (Rundr, crate::tmp::Tmp, Fake) {
    let home = crate::tmp::Tmp::new(&format!("tips-{name}"));
    crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
    let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
    let mut s = Rundr::new(crate::state::Host { handle: app.handle() });
    let clock = Fake::at(1_800_000_000_000);
    s.toolbox.tips = Tips::with_clock(Box::new(clock.clone()));
    (s, home, clock)
}

/// `ms` of use, in steps of the check's own period.
fn use_for(s: &mut Rundr, clock: &Fake, ms: u64) -> bool {
    let mut shown = false;
    let mut t = 0;
    while t < ms {
        clock.advance(CHECK_MS);
        t += CHECK_MS;
        shown |= tick(s, &mut Tx::default());
    }
    shown
}

fn cards(s: &Rundr) -> Vec<String> {
    s.toast_titles()
}

#[test]
fn nothing_for_the_first_hour_then_one_card_then_none_until_tomorrow() {
    let (mut s, _home, clock) = window("pace");
    assert!(!use_for(&mut s, &clock, HOUR - 2 * CHECK_MS));
    assert!(cards(&s).is_empty());
    assert!(use_for(&mut s, &clock, 4 * CHECK_MS), "the hour is up");
    assert_eq!(cards(&s), [Tip::Keys.title()]);
    // Its cross: handled.
    let id = s.oc.toast.current().unwrap().id;
    opencode_ui::toast::dismiss_id(&mut s, id);
    assert!(cards(&s).is_empty());
    assert!(!use_for(&mut s, &clock, DAY - 4 * CHECK_MS), "a day has not gone by");
    assert!(use_for(&mut s, &clock, 8 * CHECK_MS));
    assert_eq!(cards(&s), [Tip::SpaceMenu.title()]);
    let written: History = serde_json::from_str(&std::fs::read_to_string(crate::settings::file("tips.json")).unwrap()).unwrap();
    assert_eq!(written.dismissed, ["keys"]);
}

#[test]
fn a_hidden_window_is_not_use_and_a_dialog_keeps_the_card_away() {
    let (mut s, _home, clock) = window("hidden");
    s.toolbox.tips.set_shown(false);
    assert!(!use_for(&mut s, &clock, 3 * HOUR), "hours hidden are not an hour of use");
    s.toolbox.tips.set_shown(true);
    assert!(!use_for(&mut s, &clock, HOUR - 4 * CHECK_MS));
    s.overlays.push(crate::state::Overlay::Help);
    assert!(!use_for(&mut s, &clock, 3 * HOUR), "never over a dialog");
    assert!(cards(&s).is_empty());
    s.overlays.clear();
    assert!(use_for(&mut s, &clock, 2 * CHECK_MS));
    // A dialog opening over it takes it away; closing the dialog brings the same card back.
    s.overlays.push(crate::state::Overlay::Help);
    assert!(use_for(&mut s, &clock, 2 * CHECK_MS));
    assert!(cards(&s).is_empty());
    s.overlays.clear();
    assert!(use_for(&mut s, &clock, 2 * CHECK_MS));
    assert_eq!(cards(&s), [Tip::Keys.title()]);
}

#[test]
fn dont_show_tips_turns_the_setting_off_and_no_card_comes_with_it_off() {
    let (mut s, _home, clock) = window("off");
    assert!(use_for(&mut s, &clock, HOUR + 4 * CHECK_MS));
    let id = s.oc.toast.current().unwrap().id;
    s.on_custom_action(id, ToastAct::TipOff, &mut Tx::default());
    assert!(!s.settings.tips);
    assert!(cards(&s).is_empty());
    assert!(!use_for(&mut s, &clock, 3 * DAY));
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
    let key = s.keymap.label_for("files.search").expect("the shipped key");
    assert!(entry.description.unwrap().starts_with(&key), "the card names the key that is bound: {key}");
    assert!(matches!(&entry.buttons[0].action, ToastAct::TipDo { action, .. } if action == "files.search"));
    // The tips name real features: every command a card runs exists.
    for tip in TIPS {
        if let Some((_, action)) = tip.action() {
            assert!(crate::commands::parse_action(action).is_ok(), "{action}");
        }
    }
}
