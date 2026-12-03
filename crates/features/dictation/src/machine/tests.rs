//! What the machine promises beyond the table: the stories of a hold.

use super::*;

#[test]
fn a_release_is_the_key_that_went_down_whatever_its_case() {
    assert!(same_key(&Key::Command('m'), &Key::Text("M".into())));
    assert!(same_key(&Key::Text("m".into()), &Key::Command('m')));
    assert!(!same_key(&Key::Command('m'), &Key::Command('n')));
    assert!(same_key(&Key::Enter, &Key::Enter));
}

fn pressed(m: &mut Machine, now: f64, key: Option<Key>) {
    m.step(Event::Press { now, key, place: Some("p".to_owned()) });
}

/// Hold-to-talk end to end: the key goes down, the key repeats while it is held, nothing else's release matters, and its own release ends the recording.
#[test]
fn holding_the_key_records_until_it_comes_up() {
    let mut m = Machine::default();
    pressed(&mut m, 5.0, Some(Key::Command('m')));
    assert!(m.is_recording() && m.holding());
    for _ in 0..20 {
        assert!(m.step(Event::Repeat).is_empty());
    }
    assert!(m.is_recording() && m.attempt() == Some(1), "a repeat neither stops nor restarts it");
    assert!(m.step(Event::Release { key: Key::Enter, now: 7.0 }).is_empty());
    assert!(m.is_recording(), "the release of another key is not the hold's");
    assert_eq!(m.step(Event::Release { key: Key::Text("M".into()), now: 9.0 }), [Effect::Stop]);
    assert!(!m.is_recording() && !m.holding(), "the mic is off after the release");
}

/// A recording left on is ended by the clock whatever happened to the key (its release lost, a window that never heard it).
#[test]
fn a_recording_never_outlives_the_maximum() {
    let mut m = Machine::default();
    pressed(&mut m, 0.0, Some(Key::Command('m')));
    assert!(!m.tick_due(119.0, 120.0));
    assert!(m.tick_due(120.0, 120.0));
    assert_eq!(m.step(Event::Tick { now: 120.0, max: 120.0 }), [Effect::Stop, Effect::Limit(120.0)]);
    assert!(!m.is_recording());
}
