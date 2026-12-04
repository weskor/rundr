//! Speaking a walkthrough's narration. On macOS the system's `AVSpeechSynthesizer` reads the step aloud and *its* progress is the player's
//! clock: the voice reports each word it is about to say, which is the word that lights up ([`word_for_byte`]); when it is done the step
//! rests and moves on as it does without a voice. The schedule ([`rundr_change::walk`]) stays the one list of words and times; the voice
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

use crate::state::Rundr;
use rune::Tx;
use rundr_feature_walkthrough::speech::{Cmd, Engine, Event, Key, START_LIMIT, Stage, Want, plan, rate_for, text_from, utf16_to_byte, want_for, word_for_byte};
pub use rundr_feature_walkthrough::speech::{Voice, narration_language};
use std::time::Duration;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(not(target_os = "macos"))]
mod none;
#[cfg(target_os = "macos")]
use mac as platform;
#[cfg(not(target_os = "macos"))]
use none as platform;

/// Whether this platform has a voice to speak with at all: the mute button is only shown where it has.
pub fn supported() -> bool {
    platform::AVAILABLE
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

// ---- the window's side -----------------------------------------------------------------------------------------------------------

/// The utterance being spoken.
struct Active {
    key: Key,
    stage: Stage,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    serial: u64,
    /// Where the text it was given begins in the narration (a byte), so its ranges are the narration's.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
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
        v.lesson.walk.schedule().filter(|s| !s.words.is_empty())?;
        Some(want_for(&v.lesson.walk, id, &self.settings.narration_voice))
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
            v.lesson.walk.voiced = live.as_ref().is_some_and(|k| k.view == *id && k.step == v.lesson.walk.step && k.epoch == v.lesson.walk.epoch);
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
        v.lesson.walk.voice_reset();
        let (Some(step), Some(schedule)) = (v.steps().get(want.key.step), v.lesson.walk.schedule()) else { return };
        let (base, text) = text_from(&step.narration, &schedule.words, from);
        self.speech.serial += 1;
        let serial = self.speech.serial;
        let language = narration_language(&platform::system_language());
        engine.speak(serial, text, rate_for(v.lesson.walk.factor(), platform::default_rate()), &want.key.voice, &language);
        self.speech.active = Some(Active { key: want.key, stage: Stage::Starting(now), serial, base });
    }

    /// What the engine reported about utterance `serial` (posted from its callbacks). One that is not the utterance being spoken, or is of a step
    /// the player has left, is dropped.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn speech_event(&mut self, serial: u64, event: Event, tx: &mut Tx) {
        let Some(active) = self.speech.active.as_mut().filter(|a| a.serial == serial) else { return };
        let Some(v) = self.changes.get_mut(&active.key.view).filter(|v| v.lesson.walk.step == active.key.step && v.lesson.walk.epoch == active.key.epoch) else { return };
        let before = v.lesson.walk.word();
        match event {
            Event::Started => {
                if matches!(active.stage, Stage::Starting(_)) {
                    active.stage = Stage::Speaking;
                }
                v.lesson.walk.voice_started();
            }
            Event::Word { start, .. } => {
                if matches!(active.stage, Stage::Starting(_)) {
                    active.stage = Stage::Speaking;
                }
                let (Some(step), Some(schedule)) = (v.steps().get(active.key.step), v.lesson.walk.schedule()) else { return };
                let heard = active.base + utf16_to_byte(step.narration.get(active.base..).unwrap_or_default(), start);
                if let Some(i) = word_for_byte(&schedule.words, heard) {
                    v.lesson.walk.heard(i);
                }
            }
            Event::Finished => {
                active.stage = Stage::Done;
                v.lesson.walk.heard_end();
            }
            Event::Cancelled => {
                active.stage = Stage::Silent;
                v.lesson.walk.voiced = false;
            }
        }
        if v.lesson.walk.word() != before && v.lesson.walk.playing {
            tx.scroll_into_view(rundr_feature_walkthrough::play::WORD_KEY);
        }
        // A word is a frame, and the end of a step is when its rest begins.
        tx.wake_after(Duration::ZERO);
    }

    /// Stops all speech now (the window is quitting).
    pub fn speech_stop(&mut self) {
        self.speech.stop();
        for v in self.changes.values_mut() {
            v.lesson.walk.voiced = false;
        }
    }
}
