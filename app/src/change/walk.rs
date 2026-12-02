//! The Walkthrough player's state and clock, pure. A narration becomes words with start and end times ([`schedule`]); one
//! [`Walk`] holds the current step, whether it plays, how it was arrived at and the position inside it; the window's side
//! ([`super::playback`]) feeds it the app clock (`Tx::clock`, which a headless run steps virtually) and draws it
//! ([`super::player`]). Port of `tools/explain-mr/src/renderer/walkthrough/` (`schedule.ts`, `clock.ts`, `arrival.ts`),
//! with the times in seconds.
//!
//! - **Schedule**: a word of five letters lasts one beat (`60 / wpm`); shorter and longer words scale with their letters,
//!   inside a floor and a ceiling, and a word that ends a sentence or a clause is followed by a pause.
//! - **Clock**: playback adds the time between two polls (at most [`MAX_FRAME`], so a stalled window does not jump)
//!   times the speed; at the end of a step it rests [`STEP_HOLD`] seconds, then moves on to the next step as an
//!   [`Arrival::Auto`] arrival and goes on playing, and the last step simply stops.
//! - **Voice**: where the system speaks the narration ([`crate::speech`]) the clock is the voice's: it says which word it is on
//!   ([`Walk::heard`]) and when it is done ([`Walk::heard_end`]), and the clock only fills in between, never ahead of the next word
//!   (see [`Walk::voiced`]). Without a voice (muted, unavailable) the schedule's own clock runs the step as before.
//! - **Arrival and coverage**: a step's changed lines count as seen (`via.walkthrough`) only when it was arrived at
//!   [`Arrival::Manual`]ly and has been shown for the dwell with the window active and the mode in front. `Auto` and
//!   `Initial` arrivals never count.

use rundr_explain::model::Step;
use std::ops::Range;

/// Words per minute at speed 1x.
pub const BASE_WPM: f64 = 170.0;
/// The speeds the player offers.
pub const SPEEDS: [f64; 4] = [1.0, 1.25, 1.5, 2.0];
/// How long a finished step rests before playback moves on, in seconds.
pub const STEP_HOLD: f64 = 0.6;
/// A longer gap between two polls (a stalled or hidden window) counts as this much, in seconds.
pub const MAX_FRAME: f64 = 0.1;
/// How long a started voice may say no word before the clock takes the step back from it, in seconds (a long clause with its pause is well
/// under it; a voice that reports no words at all is the case it is for).
pub const VOICE_SILENCE: f64 = 2.0;
/// How long a manually arrived step must be shown before its lines count as seen, in seconds.
pub const STEP_DWELL: f64 = 1.5;

/// The narration's speed: [`BASE_WPM`], or `RUNDR_EXPLAIN_WPM` where it is a positive number. A test seam: read only where
/// [`crate::scenes::seam`] allows it.
pub fn wpm() -> f64 {
    wpm_from(crate::scenes::seam("RUNDR_EXPLAIN_WPM").as_deref())
}

pub(crate) fn wpm_from(text: Option<&str>) -> f64 {
    text.and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(BASE_WPM)
}

/// The step dwell: [`STEP_DWELL`], or `RUNDR_EXPLAIN_DWELL_STEP_MS` (milliseconds) where it is a number. A test seam, like [`wpm`].
pub fn dwell_secs() -> f64 {
    dwell_from(crate::scenes::seam("RUNDR_EXPLAIN_DWELL_STEP_MS").as_deref())
}

pub(crate) fn dwell_from(ms: Option<&str>) -> f64 {
    ms.and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v >= 0.0).map_or(STEP_DWELL, |v| v / 1000.0)
}

// ---- the schedule ---------------------------------------------------------------------------------------------------

/// One word of a narration: where it is in the text (bytes) and when it is spoken, in seconds at 1x.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub range: Range<usize>,
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Schedule {
    pub words: Vec<Word>,
    /// The end of the last word plus the pause after it.
    pub total: f64,
}

const BEAT_FLOOR: f64 = 0.5;
const BEAT_PER_LETTER: f64 = 0.1;
const MAX_LETTERS: usize = 12;
const SENTENCE_PAUSE: f64 = 0.8;
const CLAUSE_PAUSE: f64 = 0.4;

/// The pause after `word`, in beats: a sentence end (`. ! ?`) or a clause end (`, ; :`), closing quotes and brackets allowed after it.
fn pause_after(word: &str) -> f64 {
    let core = word.trim_end_matches(['"', '\'', '\u{2019}', '\u{201d}', ')', ']']);
    match core.chars().next_back() {
        Some('.' | '!' | '?') => SENTENCE_PAUSE,
        Some(',' | ';' | ':') => CLAUSE_PAUSE,
        _ => 0.0,
    }
}

/// Times every word of `narration` at `wpm` words per minute.
pub fn schedule(narration: &str, wpm: f64) -> Schedule {
    let beat = 60.0 / if wpm.is_finite() && wpm > 0.0 { wpm } else { BASE_WPM };
    let mut words = Vec::new();
    let mut t = 0.0;
    let mut start: Option<usize> = None;
    // Every character, then one past the end as a space, so a word at the end of the text is closed too.
    for (i, space) in narration.char_indices().map(|(i, c)| (i, c.is_whitespace())).chain(std::iter::once((narration.len(), true))) {
        match (start, space) {
            (None, false) => start = Some(i),
            (Some(from), true) => {
                start = None;
                let text = &narration[from..i];
                let letters = text.chars().filter(|c| c.is_alphanumeric()).count().clamp(1, MAX_LETTERS);
                let end = t + beat * (BEAT_FLOOR + BEAT_PER_LETTER * letters as f64);
                words.push(Word { range: from..i, start: t, end });
                t = end + beat * pause_after(text);
            }
            _ => {}
        }
    }
    Schedule { words, total: t }
}

/// The index of the word being spoken at `t` (seconds at 1x): -1 before the start, the number of words once the narration
/// is over. A word stays current through the pause that follows it.
pub fn word_at(s: &Schedule, t: f64) -> isize {
    if t < 0.0 {
        return -1;
    }
    if t >= s.total {
        return s.words.len() as isize;
    }
    (s.words.partition_point(|w| w.start <= t) as isize - 1).max(0)
}

// ---- the clock --------------------------------------------------------------------------------------------------------

/// Where playback is inside a step: seconds into the narration at 1x, and wall seconds rested at its end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Playhead {
    pub t: f64,
    pub hold: f64,
}

/// One frame of playback: `dt` seconds of wall time at `speed` over a narration `total` long. True once the narration is
/// over and has rested [`STEP_HOLD`].
pub fn advance(head: &mut Playhead, dt: f64, speed: f64, total: f64) -> bool {
    let dt = dt.clamp(0.0, MAX_FRAME);
    if head.t < total {
        head.t = (head.t + dt * speed).min(total);
        head.hold = 0.0;
        return false;
    }
    head.t = total;
    head.hold += dt;
    head.hold >= STEP_HOLD
}

// ---- arrival and the step dwell ---------------------------------------------------------------------------------------

/// How the current step was reached.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Arrival {
    /// The step shown when the mode opened.
    #[default]
    Initial,
    /// Next, previous, a press in the rail, replay, `w` in Review, or play pressed on an `Initial` step.
    Manual,
    /// The player moved on by itself.
    Auto,
}

/// Whether a step's lines are due to count as seen: only a manual arrival does, once it has been shown for `dwell` seconds with the
/// window active and the mode in front (`active`).
pub fn should_mark(arrival: Arrival, active: bool, elapsed: f64, dwell: f64) -> bool {
    arrival == Arrival::Manual && active && elapsed >= dwell
}

/// What a poll found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    No,
    /// The step rested and playback moved on to the next one (an `Auto` arrival).
    Step,
    /// The last step ended: playback stopped.
    Stopped,
}

/// What is drawn of the player at a moment: a frame is built again only when this changes.
pub type Sig = (usize, bool, isize, u32, i64);

#[derive(Clone, Debug, Default)]
pub struct Walk {
    pub step: usize,
    pub playing: bool,
    /// The closing card ("The rest") is showing, after the last step: no step plays, nothing is counted as seen, and `step` is still the last one.
    pub closing: bool,
    pub arrival: Arrival,
    /// Index into [`SPEEDS`].
    pub speed: usize,
    pub head: Playhead,
    /// How far the code panel is scrolled, in points (what `j` and `k` move).
    pub code_y: f32,
    /// Bumped whenever the narration starts again from its first word (a step arrived at, a replay, play at the very end): the voice then
    /// starts again too, and does not go on from where it was.
    pub epoch: u64,
    /// A voice is speaking this step (see [`crate::speech`]): the clock does not carry the position past the word being spoken, the voice does.
    pub voiced: bool,
    /// Seconds since the voice last said it was on a word (or started), counted while the step plays; `None` until the voice has started.
    pub voice_quiet: Option<f64>,
    /// The voice has said no word for [`VOICE_SILENCE`] seconds: the clock runs the rest of this utterance (some voices never report words).
    pub voice_released: bool,
    /// The Read layout is showing: a step that has been spoken to its end stops there, and the page stays (nothing moves on by itself).
    pub stay: bool,
    schedules: Vec<Schedule>,
    /// For each step, whether it is outdated (every excerpt stale, see `Step::is_outdated`): next, previous and the player's own move on skip it; a
    /// step picked directly (the rail, the scrubber) is shown all the same.
    outdated: Vec<bool>,
    /// The clock reading of the last time `head` was brought up to date, while playing.
    last: Option<f64>,
    /// Since when the step has been shown with the dwell running, and whether its lines have been marked.
    since: Option<f64>,
    marked: bool,
    /// What was last drawn (see [`Sig`]).
    shown: Option<Sig>,
}

impl Walk {
    /// A player on the first step of `steps` that is not outdated (the first step when all are), at `wpm`, not playing.
    pub fn new(steps: &[Step], wpm: f64) -> Walk {
        let outdated: Vec<bool> = steps.iter().map(Step::is_outdated).collect();
        let step = outdated.iter().position(|o| !o).unwrap_or(0);
        Walk { step, schedules: steps.iter().map(|s| schedule(&s.narration, wpm)).collect(), outdated, ..Walk::default() }
    }

    fn live(&self, i: usize) -> bool {
        !self.outdated.get(i).copied().unwrap_or(false)
    }

    /// The next step after the current one that is not outdated.
    pub fn next_live(&self) -> Option<usize> {
        (self.step + 1..self.len()).find(|i| self.live(*i))
    }

    /// The last step before the current one that is not outdated.
    pub fn previous_live(&self) -> Option<usize> {
        (0..self.step.min(self.len())).rev().find(|i| self.live(*i))
    }

    pub fn len(&self) -> usize {
        self.schedules.len()
    }

    pub fn is_empty(&self) -> bool {
        self.schedules.is_empty()
    }

    /// The speed as a factor.
    pub fn factor(&self) -> f64 {
        SPEEDS[self.speed.min(SPEEDS.len() - 1)]
    }

    /// The current step's schedule.
    pub fn schedule(&self) -> Option<&Schedule> {
        self.schedules.get(self.step)
    }

    fn total(&self) -> f64 {
        self.schedule().map_or(0.0, |s| s.total)
    }

    /// Brings the position up to the clock reading `now`: playing adds the time since the last poll, a rested step moves on.
    pub fn update(&mut self, now: f64) -> Moved {
        let Some(last) = self.last.filter(|_| self.playing) else { return Moved::No };
        self.last = Some(now);
        let (factor, total) = (self.factor(), self.total());
        let done = if self.voiced && !self.voice_released && self.head.t < total {
            // A voice that has started and then says no word for too long is not reporting them: the clock has the rest of the utterance.
            if let Some(quiet) = self.voice_quiet.as_mut() {
                *quiet += (now - last).clamp(0.0, MAX_FRAME);
                if *quiet >= VOICE_SILENCE {
                    self.voice_released = true;
                }
            }
            // Between two words the voice reports, the clock moves on, but not into the next word: the voice is what says when that is.
            let cap = self.voice_cap();
            advance(&mut self.head, now - last, factor, total);
            self.head.t = self.head.t.min(cap.max(0.0));
            self.head.hold = 0.0;
            false
        } else {
            advance(&mut self.head, now - last, factor, total)
        };
        if done {
            if let Some(next) = self.next_live().filter(|_| !self.stay) {
                self.goto(next, Arrival::Auto, now);
                return Moved::Step;
            }
            self.playing = false;
            self.last = None;
            self.head.hold = 0.0;
            return Moved::Stopped;
        }
        Moved::No
    }

    /// Shows step `i` from its first word, as `arrival` says; playing goes on.
    pub fn goto(&mut self, i: usize, arrival: Arrival, now: f64) {
        self.closing = false;
        self.step = i.min(self.len().saturating_sub(1));
        self.head = Playhead::default();
        self.epoch += 1;
        self.arrival = arrival;
        self.since = None;
        self.marked = false;
        self.code_y = 0.0;
        self.last = self.playing.then_some(now);
    }

    /// Starts playing. Play at the very end of the last step starts that step again; play on an `Initial` step makes it a manual arrival.
    pub fn play(&mut self, now: f64) {
        if self.playing || self.is_empty() || self.closing {
            return;
        }
        if self.next_live().is_none() && self.head.t >= self.total() {
            self.head = Playhead::default();
            self.epoch += 1;
        }
        if self.arrival == Arrival::Initial {
            self.arrival = Arrival::Manual;
            self.since = None;
            self.marked = false;
        }
        self.playing = true;
        self.last = Some(now);
    }

    /// Stops, keeping the position.
    pub fn pause(&mut self, now: f64) {
        self.update(now);
        self.playing = false;
        self.last = None;
    }

    pub fn toggle(&mut self, now: f64) {
        if self.playing {
            self.pause(now);
        } else {
            self.play(now);
        }
    }

    /// The next step, as a manual arrival. At the last one there is nothing to arrive at, so nothing changes (a walkthrough with a rest goes on to
    /// [`Walk::close`], which the player asks for).
    pub fn next(&mut self, now: f64) {
        if let Some(next) = self.next_live().filter(|_| !self.closing) {
            self.goto(next, Arrival::Manual, now);
        }
    }

    /// The closing card: no narration is spoken and nothing is playing; the step it came from stays the current one.
    pub fn close(&mut self) {
        self.playing = false;
        self.last = None;
        self.head.hold = 0.0;
        self.closing = true;
        self.since = None;
        self.epoch += 1;
    }

    /// The previous step, as a manual arrival; from the closing card, the last step again.
    pub fn previous(&mut self, now: f64) {
        if self.closing {
            self.goto(self.step, Arrival::Manual, now);
        } else if let Some(previous) = self.previous_live() {
            self.goto(previous, Arrival::Manual, now);
        }
    }

    /// The current step again from its first word, playing.
    pub fn replay(&mut self, now: f64) {
        if self.is_empty() {
            return;
        }
        self.goto(self.step, Arrival::Manual, now);
        self.play(now);
    }

    /// The next speed (`faster`) or the previous one, held at the ends.
    pub fn speed_step(&mut self, faster: bool) {
        self.speed = if faster { (self.speed + 1).min(SPEEDS.len() - 1) } else { self.speed.saturating_sub(1) };
    }

    /// The speed button: the next speed, wrapping round.
    pub fn speed_cycle(&mut self) {
        self.speed = (self.speed + 1) % SPEEDS.len();
    }

    // ---- the voice ---------------------------------------------------------------------------------------------------

    /// The latest the position may be while the voice is on the current word: just before the next word starts (the end of the narration
    /// for the last word).
    fn voice_cap(&self) -> f64 {
        const EDGE: f64 = 1e-6;
        let Some(s) = self.schedule() else { return 0.0 };
        let next = usize::try_from(word_at(s, self.head.t)).ok().and_then(|i| s.words.get(i + 1));
        next.map_or(s.total, |w| w.start) - EDGE
    }

    /// The voice is on word `i` of the step: the position moves to its start when that is further on than where the clock has got to. A
    /// word the position is already in or past (a voice that says a word in two goes) changes nothing.
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    pub fn heard(&mut self, i: usize) {
        self.voice_quiet = Some(0.0);
        let Some(start) = self.schedule().and_then(|s| s.words.get(i)).map(|w| w.start) else { return };
        if self.head.t < start {
            self.head.t = start;
            self.head.hold = 0.0;
        }
    }

    /// The position is at the end of the narration.
    pub fn at_end(&self) -> bool {
        self.schedule().is_some_and(|s| self.head.t >= s.total)
    }

    /// The voice started speaking: from now on it is expected to report words.
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    pub fn voice_started(&mut self) {
        self.voice_quiet.get_or_insert(0.0);
    }

    /// A new utterance is asked for: nothing is known of it yet.
    pub fn voice_reset(&mut self) {
        self.voice_quiet = None;
        self.voice_released = false;
    }

    /// The voice finished the step's narration: the position is its end, and the rest before moving on is the clock's.
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    pub fn heard_end(&mut self) {
        let total = self.total();
        if self.head.t < total {
            self.head.t = total;
            self.head.hold = 0.0;
        }
    }

    // ---- the dwell ---------------------------------------------------------------------------------------------------

    /// Looks at the step at `now`: `active` says the window is active and the mode in front. The step whose lines are due to
    /// count as seen, once; the time starts again whenever the step is not being watched.
    pub fn watch(&mut self, active: bool, now: f64, dwell: f64) -> Option<usize> {
        if !active || self.arrival != Arrival::Manual || self.marked || self.is_empty() || self.closing {
            self.since = None;
            return None;
        }
        let since = *self.since.get_or_insert(now);
        if should_mark(self.arrival, active, now - since, dwell) {
            self.marked = true;
            self.since = None;
            return Some(self.step);
        }
        None
    }

    /// When the dwell of the step being watched ends, on the clock `watch` was given.
    pub fn next_due(&self, dwell: f64) -> Option<f64> {
        self.since.map(|s| s + dwell)
    }

    /// Stops the dwell (the mode or the view was left): coming back starts it afresh, and it is not a new arrival.
    pub fn unwatch(&mut self) {
        self.since = None;
    }

    // ---- what is drawn -----------------------------------------------------------------------------------------------

    /// The lit word of the narration: none at rest at the start of a step, where nothing has been said.
    pub fn word(&self) -> isize {
        match self.schedule() {
            Some(s) if !self.closing && (self.playing || self.head.t > 0.0) => word_at(s, self.head.t),
            _ => -1,
        }
    }

    /// The share of the step's narration that has played, 0 to 1.
    pub fn progress(&self) -> f64 {
        let total = self.total();
        if total > 0.0 { (self.head.t / total).clamp(0.0, 1.0) } else { 0.0 }
    }

    /// What the frame shows: step, playing, lit word, the scrubber to 1/200 and, while one of the step's `edges` is
    /// drawing in, the clock to a frame.
    pub fn sig(&self, drawing: bool) -> Sig {
        (self.step, self.playing, self.word(), (self.progress() * 200.0) as u32, if drawing { (self.head.t * 60.0) as i64 } else { -1 })
    }

    /// Whether the frame differs from the one last shown (and remembers it).
    pub fn changed(&mut self, drawing: bool) -> bool {
        let now = self.sig(drawing);
        self.shown.replace(now) != Some(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(narrations: &[&str]) -> Vec<Step> {
        let mut w = crate::change::fixture::walkthrough();
        let proto = w.steps.remove(0);
        narrations.iter().enumerate().map(|(i, n)| Step { id: format!("s{i}"), narration: (*n).to_owned(), ..proto.clone() }).collect()
    }

    /// A walk over `count` steps of six words each, at 60 wpm (a beat is a second).
    fn walk(count: usize) -> Walk {
        let one = "one two three four five six";
        Walk::new(&steps(&vec![one; count]), 60.0)
    }

    // ---- schedule ------------------------------------------------------------------------------------------------------

    #[test]
    fn a_five_letter_word_lasts_one_beat_and_shorter_and_longer_words_scale_inside_a_floor_and_a_ceiling() {
        let s = schedule("hello a abcdefghijklmnopqrstuvwxyz", 60.0);
        let dur: Vec<f64> = s.words.iter().map(|w| w.end - w.start).collect();
        assert!((dur[0] - 1.0).abs() < 1e-9, "five letters: one beat, {dur:?}");
        assert!((dur[1] - 0.6).abs() < 1e-9, "one letter: the floor and one letter, {dur:?}");
        assert!((dur[2] - 1.7).abs() < 1e-9, "twelve letters at most, {dur:?}");
        let fast = schedule("hello", 120.0);
        assert!((fast.words[0].end - 0.5).abs() < 1e-9, "twice the wpm, half the time");
    }

    #[test]
    fn words_follow_one_another_in_order_cover_the_text_and_the_total_is_the_end_of_the_last_plus_its_pause() {
        let text = "Start here, then go on. Done!";
        let s = schedule(text, 170.0);
        assert_eq!(s.words.iter().map(|w| &text[w.range.clone()]).collect::<Vec<_>>(), ["Start", "here,", "then", "go", "on.", "Done!"]);
        assert!(s.words.windows(2).all(|p| p[0].end <= p[1].start && p[0].start < p[0].end), "monotonic and never overlapping");
        let beat = 60.0 / 170.0;
        let last = s.words.last().unwrap();
        assert!((s.total - (last.end + 0.8 * beat)).abs() < 1e-9, "the last word's sentence pause is in the total");
        assert_eq!(schedule("", 170.0), Schedule::default());
        assert_eq!(schedule("   \n\t ", 170.0).words.len(), 0);
    }

    #[test]
    fn a_pause_follows_a_sentence_end_and_a_clause_end_and_closing_marks_do_not_hide_it() {
        let beat = 1.0;
        let gap = |text: &str| {
            let s = schedule(&format!("{text} next"), 60.0);
            s.words[1].start - s.words[0].end
        };
        assert!((gap("end.") - 0.8 * beat).abs() < 1e-9);
        assert!((gap("what?") - 0.8 * beat).abs() < 1e-9);
        assert!((gap("wow!") - 0.8 * beat).abs() < 1e-9);
        assert!((gap("and,") - 0.4 * beat).abs() < 1e-9);
        assert!((gap("this;") - 0.4 * beat).abs() < 1e-9);
        assert!((gap("so:") - 0.4 * beat).abs() < 1e-9);
        assert!((gap("(done.)") - 0.8 * beat).abs() < 1e-9, "a closing bracket after the mark");
        assert!((gap("\"quoted,\u{201d}") - 0.4 * beat).abs() < 1e-9);
        assert_eq!(gap("plain"), 0.0);
        assert_eq!(gap("a.b"), 0.0, "a dot inside a word is not a sentence end");
    }

    #[test]
    fn word_at_is_before_the_start_negative_a_word_stays_current_through_its_pause_and_past_the_end_it_is_the_word_count() {
        let s = schedule("one, two three.", 60.0);
        let [a, b, c] = [&s.words[0], &s.words[1], &s.words[2]];
        assert_eq!(word_at(&s, -0.001), -1);
        assert_eq!(word_at(&s, 0.0), 0, "the first word starts at 0");
        assert_eq!(word_at(&s, a.end), 0, "still the first word through its pause");
        assert_eq!(word_at(&s, b.start - 1e-9), 0);
        assert_eq!(word_at(&s, b.start), 1, "exactly at a boundary: the new word");
        assert_eq!(word_at(&s, c.start), 2);
        assert_eq!(word_at(&s, s.total - 1e-9), 2, "the last word through the pause after it");
        assert_eq!(word_at(&s, s.total), 3, "at the total the narration is over");
        assert_eq!(word_at(&s, s.total + 100.0), 3);
        assert_eq!(word_at(&Schedule::default(), 0.0), 0, "no words: over at once");
    }

    #[test]
    fn the_environment_sets_the_speed_and_the_dwell_when_it_says_a_number() {
        assert_eq!(wpm_from(None), 170.0);
        assert_eq!(wpm_from(Some(" 6000 ")), 6000.0);
        assert_eq!(wpm_from(Some("0")), 170.0);
        assert_eq!(wpm_from(Some("fast")), 170.0);
        assert_eq!(dwell_from(None), 1.5);
        assert_eq!(dwell_from(Some("250")), 0.25);
        assert_eq!(dwell_from(Some("-1")), 1.5);
    }

    // ---- clock ---------------------------------------------------------------------------------------------------------

    #[test]
    fn playback_adds_the_time_between_polls_times_the_speed_and_a_stalled_window_does_not_jump() {
        let mut p = Playhead::default();
        assert!(!advance(&mut p, 0.05, 1.0, 10.0));
        assert!((p.t - 0.05).abs() < 1e-12);
        advance(&mut p, 0.05, 2.0, 10.0);
        assert!((p.t - 0.15).abs() < 1e-12, "two times as fast");
        advance(&mut p, 30.0, 1.0, 10.0);
        assert!((p.t - 0.25).abs() < 1e-12, "a long gap counts as one frame of MAX_FRAME");
        advance(&mut p, -5.0, 1.0, 10.0);
        assert!((p.t - 0.25).abs() < 1e-12, "time does not run backwards");
    }

    #[test]
    fn a_step_rests_after_its_narration_and_only_then_says_it_has_ended() {
        let mut p = Playhead { t: 9.95, hold: 0.0 };
        assert!(!advance(&mut p, 0.1, 1.0, 10.0));
        assert_eq!((p.t, p.hold), (10.0, 0.0), "the narration ends exactly at its total");
        let mut ended_after = 0.0;
        for i in 1..=10 {
            if advance(&mut p, 0.1, 1.0, 10.0) {
                ended_after = i as f64 * 0.1;
                break;
            }
        }
        assert!((ended_after - STEP_HOLD).abs() < 1e-9, "600 ms of rest, then on: {ended_after}");
    }

    #[test]
    fn pausing_keeps_the_position_and_playing_again_goes_on_from_it_without_the_pause_counting() {
        let mut w = walk(2);
        w.play(0.0);
        w.update(0.1);
        w.update(0.2);
        w.pause(0.2);
        let t = w.head.t;
        assert!((t - 0.2).abs() < 1e-9 && !w.playing);
        assert_eq!(w.update(50.0), Moved::No, "paused: nothing moves, whatever the clock says");
        assert_eq!(w.head.t, t);
        w.play(50.0);
        w.update(50.05);
        assert!((w.head.t - (t + 0.05)).abs() < 1e-9, "the time spent paused is not played");
    }

    /// Plays `w` in 1/60 s frames from `from` until `until`, returning the clock readings at which a poll moved on.
    fn run(w: &mut Walk, from: f64, until: f64) -> Vec<(f64, Moved)> {
        let mut out = Vec::new();
        let mut now = from;
        while now < until {
            now += 1.0 / 60.0;
            match w.update(now) {
                Moved::No => {}
                moved => out.push((now, moved)),
            }
        }
        out
    }

    #[test]
    fn at_the_end_of_a_step_it_rests_600_ms_then_the_next_step_arrives_by_itself_and_playing_goes_on() {
        let mut w = walk(3);
        let total = w.schedule().unwrap().total;
        w.play(0.0);
        let moves = run(&mut w, 0.0, 2.0 * (total + STEP_HOLD) + 0.5);
        let (at, moved) = moves[0];
        assert_eq!(moved, Moved::Step);
        assert!((at - (total + STEP_HOLD)).abs() < 2.0 / 60.0, "{at} against {}", total + STEP_HOLD);
        assert_eq!(moves[1].1, Moved::Step, "and on into the third");
        assert_eq!((w.step, w.arrival, w.playing), (2, Arrival::Auto, true));
        assert!(w.head.t < w.schedule().unwrap().total, "the new step starts from its first word");
    }

    #[test]
    fn the_last_step_ends_by_stopping_and_play_on_it_starts_it_over() {
        let mut w = walk(1);
        let total = w.schedule().unwrap().total;
        w.play(0.0);
        let moves = run(&mut w, 0.0, total + 2.0);
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].1, Moved::Stopped);
        assert!(!w.playing && w.step == 0 && (w.head.t - total).abs() < 1e-9, "stopped at the end of the last step");
        assert_eq!(w.word(), w.schedule().unwrap().words.len() as isize, "every word spoken");
        w.play(100.0);
        assert!(w.playing && w.head.t == 0.0, "play at the end of the last step: from its start");
    }

    #[test]
    fn speed_scales_the_time_and_the_buttons_hold_at_the_ends_or_wrap() {
        let mut w = walk(1);
        for _ in 0..9 {
            w.speed_step(true);
        }
        assert_eq!(w.factor(), 2.0);
        for _ in 0..9 {
            w.speed_step(false);
        }
        assert_eq!(w.factor(), 1.0);
        w.speed_cycle();
        assert_eq!(w.factor(), 1.25);
        for _ in 0..3 {
            w.speed_cycle();
        }
        assert_eq!(w.factor(), 1.0, "the speed button wraps");
        w.speed_step(true);
        w.speed_step(true);
        w.play(0.0);
        w.update(0.05);
        assert!((w.head.t - 0.075).abs() < 1e-9, "1.5x");
    }

    #[test]
    fn next_previous_and_replay_are_manual_arrivals_from_the_first_word_and_the_ends_change_nothing() {
        let mut w = walk(3);
        w.previous(0.0);
        assert_eq!((w.step, w.arrival), (0, Arrival::Initial), "nothing before the first step: not even the arrival changes");
        w.next(0.0);
        assert_eq!((w.step, w.arrival, w.head.t), (1, Arrival::Manual, 0.0));
        w.next(0.0);
        w.next(0.0);
        assert_eq!((w.step, w.arrival), (2, Arrival::Manual));
        w.arrival = Arrival::Auto;
        w.next(0.0);
        assert_eq!((w.step, w.arrival), (2, Arrival::Auto), "nothing after the last step: the arrival stays");
        w.head.t = 3.0;
        w.replay(5.0);
        assert_eq!((w.step, w.arrival, w.head.t, w.playing), (2, Arrival::Manual, 0.0, true), "replay: the same step from its start, playing");
    }

    #[test]
    fn play_on_the_initial_step_makes_it_manual_and_leaving_a_step_while_playing_keeps_playing() {
        let mut w = walk(3);
        assert_eq!(w.arrival, Arrival::Initial);
        w.play(0.0);
        assert_eq!(w.arrival, Arrival::Manual);
        w.update(0.1);
        w.next(0.1);
        assert!(w.playing, "next while playing goes on playing");
        w.update(0.2);
        assert!((w.head.t - 0.1).abs() < 1e-9, "from the new step's first word");
    }

    #[test]
    fn the_lit_word_is_none_at_rest_at_the_start_and_follows_the_schedule_after() {
        let mut w = walk(1);
        assert_eq!(w.word(), -1, "paused at 0: nothing said yet");
        w.play(0.0);
        assert_eq!(w.word(), 0);
        w.update(0.1);
        for k in 1..=20 {
            w.update(0.1 + k as f64 * 0.1);
        }
        let expected = word_at(w.schedule().unwrap(), w.head.t);
        assert_eq!(w.word(), expected);
        assert!(w.word() >= 2);
        w.pause(2.1);
        let held = w.word();
        w.update(9.0);
        assert_eq!(w.word(), held, "after a pause the word does not move");
    }

    // ---- arrival and the dwell -------------------------------------------------------------------------------------------

    #[test]
    fn only_a_manual_arrival_that_lasted_the_dwell_with_the_window_active_counts() {
        let d = 1.5;
        assert!(should_mark(Arrival::Manual, true, 1.5, d));
        assert!(!should_mark(Arrival::Manual, true, 1.499, d), "before the dwell");
        assert!(!should_mark(Arrival::Auto, true, 99.0, d), "an auto arrival never counts");
        assert!(!should_mark(Arrival::Initial, true, 99.0, d), "nor does the initial one");
        assert!(!should_mark(Arrival::Manual, false, 99.0, d), "the window or the mode is not in front");
    }

    #[test]
    fn a_manual_step_is_due_after_the_dwell_exactly_once_and_inactive_time_does_not_count() {
        let mut w = walk(3);
        w.next(10.0);
        assert_eq!(w.watch(true, 10.0, 1.5), None);
        assert_eq!(w.next_due(1.5), Some(11.5));
        assert_eq!(w.watch(true, 11.499, 1.5), None);
        assert_eq!(w.watch(true, 11.5, 1.5), Some(1), "due exactly at the dwell");
        assert_eq!(w.watch(true, 99.0, 1.5), None, "once per arrival");
        // Not active (the window lost focus, the mode left): the time starts again.
        w.next(20.0);
        assert_eq!(w.watch(true, 20.0, 1.5), None);
        assert_eq!(w.watch(false, 21.0, 1.5), None);
        assert_eq!(w.next_due(1.5), None);
        assert_eq!(w.watch(true, 21.25, 1.5), None);
        assert_eq!(w.watch(true, 22.5, 1.5), None, "only 1.25 s since it was watched again");
        assert_eq!(w.watch(true, 22.75, 1.5), Some(2));
    }

    #[test]
    fn auto_and_initial_arrivals_are_never_due_however_long_they_are_shown() {
        let mut w = walk(3);
        assert_eq!(w.watch(true, 0.0, 1.5), None);
        assert_eq!(w.watch(true, 100.0, 1.5), None, "the step the mode opened on");
        w.goto(1, Arrival::Auto, 100.0);
        assert_eq!(w.watch(true, 100.0, 1.5), None);
        assert_eq!(w.watch(true, 200.0, 1.5), None, "a step the player moved on to by itself");
        assert_eq!(w.next_due(1.5), None);
    }

    #[test]
    fn auto_play_from_the_first_step_into_the_second_leaves_nothing_due_when_the_first_is_left_before_its_dwell() {
        // Play on the initial step is manual; the narration ends well before 1.5 s of dwell at a fast wpm, so the step is left by
        // the clock (an auto arrival) before the dwell and nothing is ever due.
        let mut w = Walk::new(&steps(&["one two three", "four five six"]), 6000.0);
        w.play(0.0);
        let mut due = Vec::new();
        let mut now = 0.0;
        while now < 1.4 {
            now += 1.0 / 60.0;
            w.update(now);
            due.extend(w.watch(true, now, 1.5));
        }
        assert_eq!((w.step, w.arrival), (1, Arrival::Auto), "moved on by itself");
        assert!(due.is_empty(), "{due:?}");
    }

    #[test]
    fn what_is_drawn_changes_with_the_word_the_scrubber_and_while_an_edge_draws_and_not_otherwise() {
        let mut w = walk(1);
        assert!(w.changed(false), "the first frame is a change");
        assert!(!w.changed(false), "and the same frame is not");
        w.play(0.0);
        assert!(w.changed(false), "playing is drawn");
        w.update(0.01);
        assert!(!w.changed(false), "a hundredth of a second moves neither a word nor a pixel of the scrubber");
        w.update(0.1);
        w.update(1.1);
        assert!(w.changed(false), "the scrubber moved");
        assert!(w.changed(true) && !w.changed(true), "while an edge draws every frame is a change");
    }

    #[test]
    fn the_closing_card_stops_the_player_and_counts_and_says_nothing_until_a_step_is_arrived_at_again() {
        let mut w = walk(2);
        w.goto(1, Arrival::Manual, 0.0);
        w.play(0.0);
        w.update(0.1);
        assert!(w.playing && w.word() >= 0);
        w.close();
        assert!(w.closing && !w.playing && w.step == 1, "the last step stays the current one");
        assert_eq!(w.word(), -1, "nothing is lit on the card");
        assert_eq!(w.watch(true, 1.0, 0.0), None, "and nothing is due to count as seen, even with no dwell");
        w.play(2.0);
        assert!(!w.playing, "play does nothing on the card");
        w.next(3.0);
        assert!(w.closing, "nor does next");
        w.previous(4.0);
        assert!(!w.closing && (w.step, w.arrival) == (1, Arrival::Manual), "previous is the last step again, by hand");
        w.close();
        w.goto(0, Arrival::Manual, 5.0);
        assert!(!w.closing && w.step == 0, "arriving at a step leaves the card");
        w.close();
        w.replay(6.0);
        assert!(!w.closing && w.playing, "replay leaves it too");
    }

    /// `count` steps of six words, the ones named in `outdated` having every excerpt stale.
    fn with_outdated(count: usize, outdated: &[usize]) -> Walk {
        let mut list = steps(&vec!["one two three four five six"; count]);
        for &i in outdated {
            let mut stale = list[i].excerpt_at(0).unwrap().to_excerpt();
            stale.stale = true;
            list[i].set_excerpts(vec![stale]);
        }
        Walk::new(&list, 60.0)
    }

    #[test]
    fn next_and_previous_skip_the_steps_that_are_outdated_and_a_step_that_is_picked_is_shown() {
        let mut w = with_outdated(5, &[0, 2, 3]);
        assert_eq!(w.step, 1, "the player opens on the first step that is not outdated");
        assert_eq!((w.previous_live(), w.next_live()), (None, Some(4)));
        w.next(1.0);
        assert_eq!((w.step, w.arrival), (4, Arrival::Manual), "steps three and four are passed over");
        w.next(2.0);
        assert_eq!(w.step, 4, "nothing live after the last live step");
        w.previous(3.0);
        assert_eq!(w.step, 1);
        w.previous(4.0);
        assert_eq!(w.step, 1, "nothing live before the first live step");
        w.goto(2, Arrival::Manual, 5.0);
        assert_eq!(w.step, 2, "picked directly, an outdated step is the current one");
        assert_eq!((w.previous_live(), w.next_live()), (Some(1), Some(4)));
        w.next(6.0);
        assert_eq!(w.step, 4);
    }

    #[test]
    fn the_players_own_move_to_the_next_step_skips_outdated_steps_too_and_stops_after_the_last_live_one() {
        let mut w = with_outdated(4, &[1, 3]);
        let total = w.schedule().unwrap().total;
        w.play(0.0);
        let moves = run(&mut w, 0.0, 2.0 * (total + STEP_HOLD) + 0.5);
        assert_eq!(moves[0].1, Moved::Step);
        assert_eq!((w.step, w.arrival), (2, Arrival::Auto), "from step one to step three, over the outdated second");
        assert_eq!(moves.get(1).map(|m| m.1), Some(Moved::Stopped), "and then nothing live is left: it stops");
        assert!(!w.playing && w.step == 2, "step four is outdated: it stays on step three");
    }

    #[test]
    fn with_every_step_outdated_the_player_opens_on_the_first_and_has_nowhere_to_go() {
        let mut w = with_outdated(3, &[0, 1, 2]);
        assert_eq!(w.step, 0);
        w.next(1.0);
        w.previous(2.0);
        assert_eq!(w.step, 0);
    }
}
