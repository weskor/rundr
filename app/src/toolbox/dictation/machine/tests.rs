use super::*;

fn words(attempt: u64, text: &str) -> Event {
    Event::Heard { attempt, heard: Heard::Words(text.to_owned()) }
}

#[test]
fn a_held_key_is_push_to_talk_and_its_release_stops_it() {
    let mut m = Machine::default();
    assert_eq!(m.step(Event::Press { now: 1.0, held: true }), [Effect::Start(1)]);
    assert!(m.holding() && m.listening());
    m.step(Event::Heard { attempt: 1, heard: Heard::Ready });
    assert_eq!(m.phase, Phase::Listening { attempt: 1, ready: true, hold: Some(1.0) });
    assert_eq!(m.step(Event::Release { now: 1.5 }), [Effect::Stop]);
    assert_eq!(m.phase, Phase::Transcribing { attempt: 1, stopped: 1.5 });
    assert_eq!(m.step(words(1, "hello")), [Effect::Insert("hello".into())]);
    assert_eq!(m.phase, Phase::Inserting { attempt: 1 });
    assert!(m.step(Event::Inserted(None)).is_empty());
    assert_eq!(m.phase, Phase::Idle);
}

#[test]
fn a_short_press_listens_on_until_the_next_press() {
    let mut m = Machine::default();
    m.step(Event::Press { now: 1.0, held: true });
    assert!(m.step(Event::Release { now: 1.1 }).is_empty(), "a tap is not a hold");
    assert!(m.listening() && !m.holding());
    assert_eq!(m.step(Event::Press { now: 4.0, held: true }), [Effect::Stop]);
    assert!(matches!(m.phase, Phase::Transcribing { .. }));
    assert!(m.step(Event::Press { now: 4.1, held: true }).is_empty(), "a press while the words come waits for them");
}

#[test]
fn escape_throws_a_recording_away_and_its_late_words_are_dropped() {
    let mut m = Machine::default();
    m.step(Event::Press { now: 0.0, held: false });
    assert_eq!(m.step(Event::Escape), [Effect::Cancel]);
    assert_eq!(m.phase, Phase::Idle);
    assert!(m.step(words(1, "too late")).is_empty());
    assert_eq!(m.phase, Phase::Idle);
    // The next recording is another attempt: the old one's answer is not its.
    m.step(Event::Press { now: 1.0, held: false });
    assert!(m.step(words(1, "old")).is_empty());
    assert!(m.listening());
}

#[test]
fn what_goes_wrong_is_failed_until_the_next_press() {
    let mut m = Machine::default();
    m.step(Event::Press { now: 0.0, held: false });
    m.step(Event::Heard { attempt: 1, heard: Heard::Failed(Problem::of(super::super::hex::NOT_RUNNING)) });
    let Phase::Failed(p) = &m.phase else { panic!("{:?}", m.phase) };
    assert_eq!(p.fix, Some(super::super::Fix::OpenHex));
    assert_eq!(m.step(Event::Press { now: 2.0, held: false }), [Effect::Start(2)]);
    // A words that cannot be put in fail it too.
    m.step(Event::Heard { attempt: 2, heard: Heard::Ready });
    m.step(Event::Press { now: 3.0, held: false });
    m.step(words(2, "x"));
    m.step(Event::Inserted(Some(Problem::says("nowhere"))));
    assert_eq!(m.phase, Phase::Failed(Problem::says("nowhere")));
}

#[test]
fn words_that_never_come_are_given_up_on_after_the_limit() {
    let mut m = Machine::default();
    m.step(Event::Press { now: 0.0, held: false });
    m.step(Event::Press { now: 1.0, held: false });
    assert!(!m.tick_due(30.9));
    assert!(m.tick_due(31.0));
    assert_eq!(m.step(Event::Tick { now: 31.0 }), [Effect::Cancel]);
    assert!(matches!(m.phase, Phase::Failed(_)));
}
