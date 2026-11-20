// Narration timing, pure. A narration becomes a list of words with start and end times in
// milliseconds at 1x; the playback clock scales the time it feeds in, never the schedule.

export interface TimedWord { text: string; start: number; end: number }
export interface Schedule {
  words: TimedWord[];
  /** End of the last word plus the pause after it. */
  total: number;
}

export const BASE_WPM = 170;

// A word of five letters lasts one beat (60 000 / wpm). Shorter and longer words scale with
// their letters, inside a floor and a ceiling so "a" is still heard and a long identifier does
// not stall the line.
const BEAT_FLOOR = 0.5;
const BEAT_PER_LETTER = 0.1;
const MAX_LETTERS = 12;
// Extra silence after punctuation, in beats. Closing quotes and brackets may follow the mark.
const SENTENCE_END = /[.!?]["'\u2019\u201d)\]]*$/;
const CLAUSE_END = /[,;:]["'\u2019\u201d)\]]*$/;
const SENTENCE_PAUSE = 0.8;
const CLAUSE_PAUSE = 0.4;

function pauseAfter(word: string): number {
  if (SENTENCE_END.test(word)) return SENTENCE_PAUSE;
  if (CLAUSE_END.test(word)) return CLAUSE_PAUSE;
  return 0;
}

/** Times every word of `narration` at `wpm` words per minute. */
export function schedule(narration: string, wpm: number): Schedule {
  const beat = 60_000 / (Number.isFinite(wpm) && wpm > 0 ? wpm : BASE_WPM);
  const words: TimedWord[] = [];
  let t = 0;
  for (const text of narration.split(/\s+/)) {
    if (text === '') continue;
    const letters = Math.min(Math.max(text.replace(/[^\p{L}\p{N}]/gu, '').length, 1), MAX_LETTERS);
    const end = t + beat * (BEAT_FLOOR + BEAT_PER_LETTER * letters);
    words.push({ text, start: t, end });
    t = end + beat * pauseAfter(text);
  }
  return { words, total: t };
}

/**
 * The index of the word being spoken at `t`: -1 before the start, `words.length` once the
 * narration is over. A word stays current through the pause that follows it.
 */
export function wordAt(s: Schedule, t: number): number {
  if (t < 0) return -1;
  if (t >= s.total) return s.words.length;
  let lo = 0;
  let hi = s.words.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (s.words[mid].start <= t) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}
