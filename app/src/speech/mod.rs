//! Speaking a walkthrough's narration. On macOS the system's `AVSpeechSynthesizer` reads the step aloud and *its* progress is the player's
//! clock: the voice reports each word it is about to say, which is the word that lights up ([`word_for_byte`]); when it is done the step
//! rests and moves on as it does without a voice. The schedule ([`crate::change::walk`]) stays the one list of words and times; the voice
//! only replaces who says where the position is, and the schedule's clock fills in between two words, never ahead of the next one.
//!
//! The pieces:
//! - [`Want`]: what the player asks of the voice right now (which step and how it was reached, whether it plays, the speed, the voice, the word
//!   to start from), worked out from the state by [`want_for`].
//! - [`plan`]: from what is being spoken and what is wanted, the one thing to do ([`Cmd`]): speak, pause, resume, stop. Pure.
//! - [`Speech`]: the window's side: the engine ([`Engine`], the system's behind the platform module, a recorder in tests), what is being
//!   spoken, and the events the engine posts back ([`Rundr::speech_event`]).
//!
//! Where there is no voice (muted, no engine, `RUNDR_NO_SOUND`, a scene, a test, or a voice that did not start in [`START_LIMIT`] seconds) the
//! player's own clock runs the step exactly as it always did.

use crate::change::walk::{Walk, Word};
use crate::state::Rundr;
use rune::Tx;
use std::time::Duration;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(not(target_os = "macos"))]
mod none;
#[cfg(target_os = "macos")]
use mac as platform;
#[cfg(not(target_os = "macos"))]
use none as platform;

/// How long a voice has to start speaking (its first event) before the player gives up on it for the session and its own clock takes over, in seconds.
pub const START_LIMIT: f64 = 5.0;

/// Whether this platform has a voice to speak with at all: the mute button is only shown where it has.
pub fn supported() -> bool {
    platform::AVAILABLE
}

/// A voice installed on the computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voice {
    /// What `settings.json`'s `narration_voice` holds.
    pub id: String,
    pub name: String,
    /// A language tag, `en-US`.
    pub language: String,
}

/// The voices installed, the narration's language first, then by name.
pub fn voices() -> Vec<Voice> {
    let language = narration_language(&platform::system_language());
    let mut voices = platform::voices();
    voices.sort_by(|a, b| (a.language != language, !a.language.starts_with("en"), &a.name, &a.id).cmp(&(b.language != language, !b.language.starts_with("en"), &b.name, &b.id)));
    voices
}

/// The system's language as a tag, `en-US` (where there is no engine, `en-US`).
pub fn system_language() -> String {
    platform::system_language()
}

/// The language the narration is spoken in: walkthroughs are written in English, so the system's own language when that is a kind of English
/// (`en-GB`), else `en-US`.
pub fn narration_language(system: &str) -> String {
    let tag = system.replace('_', "-");
    if tag.len() > 2 && tag.starts_with("en-") { tag } else { "en-US".to_owned() }
}

/// What speaks: the system's voice, or in a test a recorder.
pub trait Engine {
    /// Speaks `text` from its start at `rate` in the voice with id `voice` (empty, or one not installed: the default voice for `language`),
    /// instead of what was being said. `serial` names it in the events it posts back.
    fn speak(&mut self, serial: u64, text: &str, rate: f32, voice: &str, language: &str);
    fn pause(&mut self);
    fn resume(&mut self);
    /// Stops at once. What this cancels is not reported.
    fn stop(&mut self);
}

/// What a voice reports about an utterance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// Only the macOS engine (`mac.rs`) reports events and maps their ranges; the other systems build the same pure code, which the tests of every platform run.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub enum Event {
    /// It began to speak.
    Started,
    /// It is about to say the characters `start..start + len` of the text it was given, in UTF-16 units (as `NSRange` counts).
    Word { start: usize, len: usize },
    /// It said all of it.
    Finished,
    /// The system stopped it (not the player: those are not reported).
    Cancelled,
}

// ---- pure: the mappings --------------------------------------------------------------------------------------------------

/// The byte of `text` at UTF-16 unit `unit` (`NSRange`'s unit): the end of the text when it is past it, the start of the character when it is
/// inside one.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub fn utf16_to_byte(text: &str, unit: usize) -> usize {
    let mut seen = 0;
    for (at, c) in text.char_indices() {
        if seen + c.len_utf16() > unit {
            return at;
        }
        seen += c.len_utf16();
    }
    text.len()
}

/// The word the voice is on when it is at byte `byte` of the narration: the one that holds it, the next one when it is on the space between two,
/// the last one past the end. `None` where there are no words.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub fn word_for_byte(words: &[Word], byte: usize) -> Option<usize> {
    if words.is_empty() {
        return None;
    }
    Some(words.partition_point(|w| w.range.end <= byte).min(words.len() - 1))
}

/// How much faster than at the default rate (0.5) `AVSpeechSynthesizer` speaks at a rate, as it was timed (a 36-word narration, 12.3 s at the default):
/// the scale is not linear, so a speed is found on this table, between its points.
const RATES: [(f64, f32); 7] = [(1.0, 0.5), (1.34, 0.55), (1.65, 0.6), (1.89, 0.65), (2.19, 0.7), (2.92, 0.8), (4.24, 1.0)];

/// The utterance rate for speed `factor`: `default` (the system's own, what a person hears as normal) at 1x, rising with the factor as the
/// engine's speed does ([`RATES`]), held inside its scale (`0` to `1`).
pub fn rate_for(factor: f64, default: f32) -> f32 {
    let factor = if factor.is_finite() && factor > 0.0 { factor } else { 1.0 };
    // Below the table the first segment goes on; above it the last rate holds.
    let at = RATES.partition_point(|(f, _)| *f <= factor).clamp(1, RATES.len() - 1);
    let ((f0, r0), (f1, r1)) = (RATES[at - 1], RATES[at]);
    let rate = r0 + ((factor - f0) / (f1 - f0)) as f32 * (r1 - r0);
    (rate + (default - 0.5)).clamp(0.0, 1.0)
}

/// The text to speak when starting from word `from`: where in the narration it begins (a byte) and the text from there.
pub fn text_from<'a>(narration: &'a str, words: &[Word], from: usize) -> (usize, &'a str) {
    let at = words.get(from).map_or(0, |w| w.range.start).min(narration.len());
    (at, &narration[at..])
}

// ---- pure: what is wanted, and what to do about it -----------------------------------------------------------------------------

/// What makes one utterance: another of any of these is a new one, spoken from where the player is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub view: String,
    pub step: usize,
    /// [`Walk::epoch`]: the narration starting over.
    pub epoch: u64,
    /// [`Walk::speed`]: the rate is fixed when an utterance starts.
    pub speed: usize,
    pub voice: String,
}

/// What the player asks of the voice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    pub key: Key,
    pub playing: bool,
    /// The word to speak from when a new utterance starts.
    pub from: usize,
    /// The position is the end of the narration (the step is resting before it moves on): there is nothing left to speak.
    pub at_end: bool,
}

/// What `walk` asks of the voice for view `view`: the step it is on, as it was arrived at, and the word the position is in.
pub fn want_for(walk: &Walk, view: &str, voice: &str) -> Want {
    let from = usize::try_from(walk.word()).unwrap_or(0).min(walk.schedule().map_or(0, |s| s.words.len().saturating_sub(1)));
    Want { key: Key { view: view.to_owned(), step: walk.step, epoch: walk.epoch, speed: walk.speed, voice: voice.to_owned() }, playing: walk.playing, from, at_end: walk.at_end() }
}

/// Where an utterance is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    /// Asked to speak, at this clock reading, and has not said anything yet.
    Starting(f64),
    Speaking,
    Paused,
    /// Said all of it.
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    Done,
    /// The system stopped it: nothing more is asked of it, the clock has the step.
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    Silent,
}

/// What to do to the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Nothing,
    Stop,
    /// Speak a new utterance from this word (it replaces what is being said).
    Speak { from: usize },
    Pause,
    Resume,
}

/// What the transport asks of the voice, given the utterance there is (`active`) and the one wanted (`want`, `None` where nothing is: muted,
/// the view not in front, nothing to play).
///
/// - Another step, a replay, a new speed or voice, mute and back: stop, and speak the new one from its start (or from the word it was on, for a
///   speed) as soon as it plays; while it does not play, only stop.
/// - Pause and play again with nothing else changed: pause and resume the same utterance.
pub fn plan(active: Option<(&Key, Stage)>, want: Option<&Want>) -> Cmd {
    let Some(want) = want else { return if active.is_some() { Cmd::Stop } else { Cmd::Nothing } };
    match active {
        Some((key, stage)) if *key == want.key => match (stage, want.playing) {
            (Stage::Done | Stage::Silent, _) => Cmd::Nothing,
            (Stage::Paused, true) => Cmd::Resume,
            (Stage::Speaking, false) => Cmd::Pause,
            // Not yet speaking: stopped, and begun again from the word the position is in when it plays.
            (Stage::Starting(_), false) => Cmd::Stop,
            _ => Cmd::Nothing,
        },
        // Another speed or voice during the rest after the last word would say that word again and cut it off: nothing is spoken.
        Some(_) if want.playing && want.at_end => Cmd::Nothing,
        Some(_) if want.playing => Cmd::Speak { from: want.from },
        Some(_) => Cmd::Stop,
        None if want.playing && want.at_end => Cmd::Nothing,
        None if want.playing => Cmd::Speak { from: want.from },
        None => Cmd::Nothing,
    }
}

// ---- the window's side -----------------------------------------------------------------------------------------------------------

/// The utterance being spoken.
struct Active {
    key: Key,
    stage: Stage,
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    serial: u64,
    /// Where the text it was given begins in the narration (a byte), so its ranges are the narration's.
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    base: usize,
}

pub struct Speech {
    /// Whether this window may speak at all: the platform has an engine, and nothing silences it (`RUNDR_NO_SOUND`, a scene).
    allowed: bool,
    engine: Option<Box<dyn Engine>>,
    active: Option<Active>,
    serial: u64,
    /// A voice that did not start: no more attempts this session.
    failed: bool,
}

impl Default for Speech {
    fn default() -> Self {
        let silenced = std::env::var_os("RUNDR_NO_SOUND").is_some() || crate::scenes::requested() || cfg!(test);
        Speech { allowed: platform::AVAILABLE && !silenced, engine: None, active: None, serial: 0, failed: false }
    }
}

impl Speech {
    /// Whether narration can be spoken in this window (for the Settings page's rows and the mute button's tooltip).
    pub fn available(&self) -> bool {
        self.allowed && !self.failed
    }

    /// A recorder in place of the system's voice, and speech allowed (tests).
    #[cfg(test)]
    pub fn install(&mut self, engine: Box<dyn Engine>) {
        self.allowed = true;
        self.engine = Some(engine);
    }

    fn stop(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.stop();
        }
        self.active = None;
    }
}

impl Rundr {
    /// What the front view's player asks of the voice, `None` when nothing: speech off or not available, no player in front, nothing to say.
    fn speech_want(&self) -> Option<Want> {
        if !self.settings.speak_narration || !self.speech.available() {
            return None;
        }
        let id = self.change_front()?;
        let v = self.changes.get(id).filter(|v| v.walk_ready())?;
        v.walk.schedule().filter(|s| !s.words.is_empty())?;
        Some(want_for(&v.walk, id, &self.settings.narration_voice))
    }

    /// Brings the voice to what the player asks for now and tells the player whether the voice is its clock. Runs on every poll and after every key
    /// or press of the player.
    pub fn speech_sync(&mut self, tx: &mut Tx) {
        let now = tx.clock();
        let want = self.speech_want();
        let cmd = plan(self.speech.active.as_ref().map(|a| (&a.key, a.stage)), want.as_ref());
        match (cmd, want) {
            (Cmd::Speak { from }, Some(want)) => self.speech_speak(want, from, now),
            (Cmd::Stop, _) => self.speech.stop(),
            (Cmd::Pause, _) => {
                if let Some(engine) = self.speech.engine.as_mut() {
                    engine.pause();
                }
                if let Some(a) = self.speech.active.as_mut() {
                    a.stage = Stage::Paused;
                }
            }
            (Cmd::Resume, _) => {
                if let Some(engine) = self.speech.engine.as_mut() {
                    engine.resume();
                }
                if let Some(a) = self.speech.active.as_mut() {
                    a.stage = Stage::Speaking;
                }
            }
            _ => {}
        }
        // A voice that has not said anything in time is given up on.
        if let Some(Active { stage: Stage::Starting(at), .. }) = self.speech.active {
            if now - at >= START_LIMIT {
                tracing::warn!("narration: the system voice did not start in {START_LIMIT} s; the narration follows the clock");
                self.speech.stop();
                self.speech.failed = true;
                self.toast("Narration", "The system voice did not start, so the narration plays in silence. Restart rundr to try it again.", true, None);
            } else {
                tx.wake_at(at + START_LIMIT);
            }
        }
        // The clock is the voice's while an utterance of the step in front is being said (or held).
        let live = self.speech.active.as_ref().filter(|a| matches!(a.stage, Stage::Starting(_) | Stage::Speaking | Stage::Paused)).map(|a| a.key.clone());
        for (id, v) in self.changes.iter_mut() {
            v.walk.voiced = live.as_ref().is_some_and(|k| k.view == *id && k.step == v.walk.step && k.epoch == v.walk.epoch);
        }
    }

    /// Starts speaking `want`'s step from word `from`.
    fn speech_speak(&mut self, want: Want, from: usize, now: f64) {
        if self.speech.engine.is_none() {
            self.speech.engine = platform::engine(self.host.clone());
        }
        let Some(engine) = self.speech.engine.as_mut() else {
            self.speech.failed = true;
            return;
        };
        let Some(v) = self.changes.get_mut(&want.key.view) else { return };
        v.walk.voice_reset();
        let (Some(step), Some(schedule)) = (v.steps().get(want.key.step), v.walk.schedule()) else { return };
        let (base, text) = text_from(&step.narration, &schedule.words, from);
        self.speech.serial += 1;
        let serial = self.speech.serial;
        let language = narration_language(&platform::system_language());
        engine.speak(serial, text, rate_for(v.walk.factor(), platform::default_rate()), &want.key.voice, &language);
        self.speech.active = Some(Active { key: want.key, stage: Stage::Starting(now), serial, base });
    }

    /// What the engine reported about utterance `serial` (posted from its callbacks). One that is not the utterance being spoken, or is of a step
    /// the player has left, is dropped.
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    pub fn speech_event(&mut self, serial: u64, event: Event, tx: &mut Tx) {
        let Some(active) = self.speech.active.as_mut().filter(|a| a.serial == serial) else { return };
        let Some(v) = self.changes.get_mut(&active.key.view).filter(|v| v.walk.step == active.key.step && v.walk.epoch == active.key.epoch) else { return };
        let before = v.walk.word();
        match event {
            Event::Started => {
                if matches!(active.stage, Stage::Starting(_)) {
                    active.stage = Stage::Speaking;
                }
                v.walk.voice_started();
            }
            Event::Word { start, .. } => {
                if matches!(active.stage, Stage::Starting(_)) {
                    active.stage = Stage::Speaking;
                }
                let (Some(step), Some(schedule)) = (v.steps().get(active.key.step), v.walk.schedule()) else { return };
                let heard = active.base + utf16_to_byte(step.narration.get(active.base..).unwrap_or_default(), start);
                if let Some(i) = word_for_byte(&schedule.words, heard) {
                    v.walk.heard(i);
                }
            }
            Event::Finished => {
                active.stage = Stage::Done;
                v.walk.heard_end();
            }
            Event::Cancelled => {
                active.stage = Stage::Silent;
                v.walk.voiced = false;
            }
        }
        if v.walk.word() != before && v.walk.playing {
            tx.scroll_into_view(crate::change::player::WORD_KEY);
        }
        // A word is a frame, and the end of a step is when its rest begins.
        tx.wake_after(Duration::ZERO);
    }

    /// Stops all speech now (the window is quitting).
    pub fn speech_stop(&mut self) {
        self.speech.stop();
        for v in self.changes.values_mut() {
            v.walk.voiced = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::walk::schedule;

    #[test]
    fn utf16_units_map_to_bytes_through_accents_and_astral_characters_and_stop_at_the_end() {
        let text = "caf\u{e9} \u{1f600} ok";
        // units: c0 a1 f2 é3 space4 😀5-6 space7 o8 k9; bytes: c0 a1 f2 é3-4 space5 😀6-9 space10 o11 k12
        assert_eq!([0, 3, 4, 5, 7, 8, 9, 10].map(|u| utf16_to_byte(text, u)), [0, 3, 5, 6, 10, 11, 12, 13]);
        assert_eq!(utf16_to_byte(text, 6), 6, "inside the pair: the start of the character");
        assert_eq!(utf16_to_byte(text, 1000), text.len());
        assert_eq!(utf16_to_byte("", 3), 0);
    }

    #[test]
    fn the_word_the_voice_is_on_is_the_one_that_holds_its_byte_the_next_one_on_a_space_and_the_last_past_the_end() {
        let text = "Start here, then go";
        let s = schedule(text, 170.0);
        let at = |byte: usize| word_for_byte(&s.words, byte);
        assert_eq!(at(0), Some(0));
        assert_eq!(at(4), Some(0), "the last letter of Start");
        assert_eq!(at(5), Some(1), "the space after Start: the next word");
        assert_eq!(at(6), Some(1));
        assert_eq!(at(10), Some(1), "the comma belongs to here,");
        assert_eq!(at(11), Some(2));
        assert_eq!(at(text.len() - 1), Some(3));
        assert_eq!(at(text.len() + 50), Some(3), "past the end: the last word");
        assert_eq!(word_for_byte(&[], 3), None);
    }

    #[test]
    fn a_voice_started_from_a_word_reports_ranges_that_map_back_to_the_narration() {
        let text = "one two  three four";
        let s = schedule(text, 170.0);
        let (base, rest) = text_from(text, &s.words, 2);
        assert_eq!((base, rest), (9, "three four"));
        // The voice says "four" at unit 6 of what it was given.
        let heard = base + utf16_to_byte(rest, 6);
        assert_eq!(word_for_byte(&s.words, heard), Some(3));
        assert_eq!(text_from(text, &s.words, 0), (0, text));
        assert_eq!(text_from(text, &s.words, 99), (0, text), "a word that is not there starts from the top");
    }

    #[test]
    fn the_rate_is_the_systems_own_at_1x_rises_with_the_speed_and_stays_inside_the_engines_scale() {
        let rates: Vec<f32> = [1.0, 1.25, 1.5, 2.0].iter().map(|f| rate_for(*f, 0.5)).collect();
        assert_eq!(rates[0], 0.5);
        assert!(rates.windows(2).all(|p| p[0] < p[1]), "{rates:?}");
        assert!(rates.iter().all(|r| (0.0..=1.0).contains(r)));
        assert_eq!(rate_for(1000.0, 0.5), 1.0);
        assert_eq!(rate_for(f64::NAN, 0.5), 0.5);
    }

    #[test]
    fn the_narration_is_spoken_in_the_systems_english_and_in_us_english_where_the_system_is_not() {
        assert_eq!(narration_language("en-GB"), "en-GB");
        assert_eq!(narration_language("en_AU"), "en-AU");
        assert_eq!(narration_language("nl-NL"), "en-US");
        assert_eq!(narration_language("en"), "en-US");
        assert_eq!(narration_language(""), "en-US");
    }

    fn key(step: usize, epoch: u64, speed: usize) -> Key {
        Key { view: "sp1".into(), step, epoch, speed, voice: String::new() }
    }

    fn want(step: usize, epoch: u64, speed: usize, playing: bool, from: usize) -> Want {
        Want { key: key(step, epoch, speed), playing, from, at_end: false }
    }

    #[test]
    fn the_transport_maps_to_one_speech_command() {
        let k = key(0, 1, 0);
        let idle = |w: &Want| plan(None, Some(w));
        // Nothing is spoken until it plays.
        assert_eq!(idle(&want(0, 1, 0, false, 0)), Cmd::Nothing);
        assert_eq!(idle(&want(0, 1, 0, true, 0)), Cmd::Speak { from: 0 });
        assert_eq!(plan(None, None), Cmd::Nothing);
        // Pause and play again: the same utterance is paused and resumed.
        assert_eq!(plan(Some((&k, Stage::Speaking)), Some(&want(0, 1, 0, false, 4))), Cmd::Pause);
        assert_eq!(plan(Some((&k, Stage::Paused)), Some(&want(0, 1, 0, true, 4))), Cmd::Resume);
        assert_eq!(plan(Some((&k, Stage::Speaking)), Some(&want(0, 1, 0, true, 4))), Cmd::Nothing);
        assert_eq!(plan(Some((&k, Stage::Paused)), Some(&want(0, 1, 0, false, 4))), Cmd::Nothing);
        // Not yet speaking and paused: stopped (it starts again from the word when it plays).
        assert_eq!(plan(Some((&k, Stage::Starting(0.0))), Some(&want(0, 1, 0, false, 0))), Cmd::Stop);
        assert_eq!(plan(Some((&k, Stage::Starting(0.0))), Some(&want(0, 1, 0, true, 0))), Cmd::Nothing);
        // Next, previous, a press in the rail, replay, the player moving on by itself: another step or another epoch, spoken from its start.
        assert_eq!(plan(Some((&k, Stage::Speaking)), Some(&want(1, 2, 0, true, 0))), Cmd::Speak { from: 0 });
        assert_eq!(plan(Some((&k, Stage::Speaking)), Some(&want(0, 2, 0, true, 0))), Cmd::Speak { from: 0 }, "replay: the same step, a new epoch");
        assert_eq!(plan(Some((&k, Stage::Paused)), Some(&want(1, 2, 0, true, 0))), Cmd::Speak { from: 0 });
        // The same while paused: stop, and wait for play.
        assert_eq!(plan(Some((&k, Stage::Paused)), Some(&want(1, 2, 0, false, 0))), Cmd::Stop);
        assert_eq!(plan(Some((&k, Stage::Speaking)), Some(&want(1, 2, 0, false, 0))), Cmd::Stop);
        // Speed: stop, and speak on from the word the position is in.
        assert_eq!(plan(Some((&k, Stage::Speaking)), Some(&want(0, 1, 2, true, 7))), Cmd::Speak { from: 7 });
        assert_eq!(plan(Some((&k, Stage::Speaking)), Some(&want(0, 1, 2, false, 7))), Cmd::Stop);
        // A voice of another name is another utterance.
        let other = Want { key: Key { voice: "x".into(), ..k.clone() }, playing: true, from: 3, at_end: false };
        assert_eq!(plan(Some((&k, Stage::Speaking)), Some(&other)), Cmd::Speak { from: 3 });
        // Mute, a view that left the front, a mode left: nothing is wanted, and what is spoken stops.
        assert_eq!(plan(Some((&k, Stage::Speaking)), None), Cmd::Stop);
        assert_eq!(plan(Some((&k, Stage::Paused)), None), Cmd::Stop);
        assert_eq!(plan(Some((&k, Stage::Done)), None), Cmd::Stop);
        // A step that was said in full is not said again while it rests, and a voice the system cut off is not asked again.
        assert_eq!(plan(Some((&k, Stage::Done)), Some(&want(0, 1, 0, true, 9))), Cmd::Nothing);
        assert_eq!(plan(Some((&k, Stage::Silent)), Some(&want(0, 1, 0, true, 2))), Cmd::Nothing);
        // At the end of the narration (the rest before the next step) a new speed, voice or an unmute has nothing left to say: not the last word again.
        let rest = |speed: usize| Want { at_end: true, ..want(0, 1, speed, true, 9) };
        assert_eq!(plan(Some((&k, Stage::Done)), Some(&rest(2))), Cmd::Nothing, "speed during the rest");
        assert_eq!(plan(None, Some(&rest(0))), Cmd::Nothing, "unmuted during the rest");
        assert_eq!(plan(Some((&k, Stage::Speaking)), None), Cmd::Stop, "muted during the rest still stops what is said");
    }

    #[test]
    fn what_the_player_wants_follows_its_step_epoch_speed_and_the_word_it_is_in() {
        let mut w = crate::change::fixture::walkthrough();
        let proto = w.steps.remove(0);
        let steps: Vec<_> = ["one two three four five six", "seven eight"].iter().enumerate().map(|(i, n)| rundr_explain::model::Step { id: format!("s{i}"), narration: (*n).to_owned(), ..proto.clone() }).collect();
        let mut walk = Walk::new(&steps, 60.0);
        let at_rest = want_for(&walk, "sp1", "v");
        assert_eq!((at_rest.playing, at_rest.from, at_rest.key.step, at_rest.key.voice.as_str()), (false, 0, 0, "v"));
        walk.play(0.0);
        walk.update(0.0);
        walk.update(0.1);
        walk.head.t = 2.5;
        assert_eq!(want_for(&walk, "sp1", "").from, 2, "the third word at 2.5 s");
        assert!(!want_for(&walk, "sp1", "").at_end);
        walk.head.t = walk.schedule().unwrap().total;
        assert!(want_for(&walk, "sp1", "").at_end, "the end of the narration is where the rest starts");
        walk.head.t = 2.5;
        let epoch = want_for(&walk, "sp1", "").key.epoch;
        walk.replay(3.0);
        let again = want_for(&walk, "sp1", "");
        assert!(again.key.epoch > epoch && again.from == 0 && again.playing);
        walk.next(4.0);
        assert_eq!(want_for(&walk, "sp1", "").key.step, 1);
        walk.speed_cycle();
        assert_eq!(want_for(&walk, "sp1", "").key.speed, 1);
    }
}
