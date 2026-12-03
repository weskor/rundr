//! What the app hands the pure screen check: a terminal's cells read through the real VT (`rundr_term::snapshot_of`: faint cells, the alternate screen, bracketed paste), not text written by hand.
//! The screens are the scene agent's (`scenes/agent.rs`), a reconstruction of Claude Code's; the pure table has its own tests of every pattern and every known input line.

use super::screen_of;
use rundr_automations::scene_agent::SceneAgent;
use rundr_automations::screen::{self, Kind, Verdict};
use rundr_term::snapshot_of;

fn verdict_of(paint: &str) -> (Verdict, bool, bool) {
    let screen = screen_of(snapshot_of(paint.as_bytes(), 100, 30));
    (screen::check(&screen), screen.paste, screen.alt)
}

#[test]
fn an_idle_agents_faint_suggestion_is_not_text_and_its_input_line_is_known() {
    let (verdict, paste, alt) = verdict_of(&SceneAgent::idle().paint());
    let Verdict::Input(input) = verdict else { panic!("the input line is seen: {verdict:?}") };
    assert!(input.is_empty(), "the faint placeholder is not what someone typed: {:?}", input.text);
    assert!(paste && !alt, "the agent asked for bracketed paste, and is on the main screen");
}

#[test]
fn a_draft_is_seen_on_the_line_a_dialog_and_a_turn_in_progress_are_refused() {
    let (verdict, ..) = verdict_of(&SceneAgent::with_draft("half a thought").paint());
    assert!(matches!(&verdict, Verdict::Input(input) if input.text == "half a thought"), "{verdict:?}");
    let (verdict, ..) = verdict_of(&SceneAgent::asking().paint());
    assert!(matches!(&verdict, Verdict::Refuse(r) if matches!(r.kind, Kind::Choice | Kind::Confirm)), "{verdict:?}");
    let working = SceneAgent { working: Some("read the thread".to_owned()), ..SceneAgent::idle() };
    let (verdict, ..) = verdict_of(&working.paint());
    assert!(matches!(&verdict, Verdict::Refuse(r) if r.kind == Kind::Busy), "{verdict:?}");
}

#[test]
fn a_line_a_pasted_text_was_typed_on_is_confirmed_and_one_that_did_not_show_it_is_not() {
    let typed = "Look at the failing job and say what you would change.";
    let mut shows = SceneAgent::idle();
    shows.apply(format!("\x1b[200~{typed}\x1b[201~").as_bytes());
    let screen = screen_of(snapshot_of(shows.paint().as_bytes(), 100, 30));
    assert_eq!(screen::landed(&screen, typed, true), screen::Landed::Yes);
    let mut hides = SceneAgent { swallow: true, ..SceneAgent::idle() };
    hides.apply(format!("\x1b[200~{typed}\x1b[201~").as_bytes());
    let screen = screen_of(snapshot_of(hides.paint().as_bytes(), 100, 30));
    assert_eq!(screen::landed(&screen, typed, true), screen::Landed::No);
}
