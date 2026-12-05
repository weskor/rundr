//! The Agents sidebar's unfolding rows, in process: the `agents` scenes drawn by rune's runtime at 1280x800 and read back as elements (keys, rects,
//! text, fills), pressed with the pointer and the keyboard. No GPU and no core. The scenes pin the activity clock, so a time reads the same in every run;
//! a test moves it with `activity_clock.pin`.

use crate::scenes::activity_scenes::NOW;
use rundr_settings::{Theme};
use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Runtime};

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

thread_local! {
    static HOME: rundr_testkit::tmp::Tmp = rundr_testkit::tmp::Tmp::new("activity-test");
}

fn window(scene: &str, dark: bool) -> Runtime<Rundr> {
    let home = HOME.with(|h| h.to_path_buf());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    rundr_settings::set_test_home(home.clone());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, super::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(name, _)| *name == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    s.settings.theme = if dark { Theme::Dark } else { Theme::Light };
    crate::look::apply(&s.settings);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, super::view, (1280.0, 800.0), Env::new(dark, 1.0), text);
    frames(&mut rt, 6);
    rt
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

#[test]
fn the_clock_asks_for_a_frame_only_when_a_time_on_screen_reads_differently() {
    let mut rt = window("agents-open", true);
    let tick = |rt: &mut Runtime<Rundr>, ms: u64| {
        rt.state.activity_clock.pin(ms);
        rt.state.activity_tick()
    };
    // The first look finds what the view has not been told; a time is one unit (`when::short`), so a second on reads the same unless it crosses a unit (the scene's youngest time is 42 s).
    assert!(tick(&mut rt, NOW + 1_000), "the first look finds what the view has not been told");
    assert!(!tick(&mut rt, NOW + 1_500), "half a second on reads the same second");
    // Counting in minutes (an hour and more): every time reads in hours, so a minute asks for nothing; across two hours each of the four times (two lines, two sub-agents) changes its word once or twice.
    assert!(tick(&mut rt, NOW + 3_600_000));
    let seconds = (1..=60).filter(|s| tick(&mut rt, NOW + 3_600_000 + s * 1_000)).count();
    assert_eq!(seconds, 0, "an hour's words do not change in a minute");
    let asked = (1..=120).filter(|m| tick(&mut rt, NOW + 3_600_000 + m * 60_000)).count();
    assert!((1..=8).contains(&asked), "{asked} of 120 minutes asked");
}

#[test]
fn an_open_choice_is_saved_in_ui_json_never_in_the_layout_and_an_old_file_without_it_loads_folded() {
    let mut ui = crate::state::Ui::default();
    assert!(!serde_json::to_string(&ui).unwrap().contains("agents_open"), "nothing open, nothing written");
    ui.agents_open = vec!["t1".into(), "vps/t20".into()];
    let back: crate::state::Ui = serde_json::from_str(&serde_json::to_string(&ui).unwrap()).unwrap();
    assert_eq!(back.agents_open, ["t1", "vps/t20"]);
    let old: crate::state::Ui = serde_json::from_str(r#"{"sidebar_width": 300.0}"#).unwrap();
    assert!(old.agents_open.is_empty());
}

#[test]
fn an_agent_that_ended_is_forgotten_but_one_of_a_machine_not_heard_from_yet_is_kept() {
    use crate::agents::{Kid, forget_ended};
    let kid = |address: &str, live: bool| Kid { address: address.into(), parent: None, live, status: None };
    let mut open: Vec<String> = ["t1", "t2", "vps/t5"].map(String::from).into();
    assert!(forget_ended(&mut open, &[kid("t1", true), kid("t2", false)]));
    assert_eq!(open, ["t1", "vps/t5"], "t2 ended; vps has not listed anything yet");
    assert!(!forget_ended(&mut open, &[kid("t1", true), kid("vps/t5", true)]));
}
