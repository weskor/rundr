import { describe, expect, it } from 'vitest';
import { schedule, wordAt } from '../../../src/renderer/walkthrough/schedule';

const NARRATION = 'First, the parser reads the diff. Then it numbers each hunk; nothing else changes!';

describe('schedule', () => {
  it('keeps every word of the narration, in order', () => {
    const s = schedule('  one two\n\nthree\tfour  ', 170);
    expect(s.words.map((w) => w.text)).toEqual(['one', 'two', 'three', 'four']);
  });

  it('is monotonic: each word ends after it starts and no word starts before the last one ended', () => {
    const s = schedule(NARRATION, 170);
    expect(s.words[0].start).toBe(0);
    for (const [i, word] of s.words.entries()) {
      expect(word.end).toBeGreaterThan(word.start);
      if (i > 0) expect(word.start).toBeGreaterThanOrEqual(s.words[i - 1].end);
    }
  });

  it('totals the last word plus the pause after it', () => {
    const plain = schedule('alpha beta gamma', 170);
    expect(plain.total).toBe(plain.words[2].end);

    const stopped = schedule('alpha beta gamma.', 170);
    expect(stopped.total).toBeGreaterThan(stopped.words[2].end);
  });

  it('sums to the word durations plus the pauses', () => {
    const s = schedule(NARRATION, 170);
    const spoken = s.words.reduce((sum, w) => sum + (w.end - w.start), 0);
    const pauses = s.words.reduce((sum, w, i) => sum + ((s.words[i + 1]?.start ?? s.total) - w.end), 0);
    expect(spoken + pauses).toBeCloseTo(s.total, 6);
    expect(pauses).toBeGreaterThan(0);
  });

  it('gives a five-letter word one beat and scales with wpm', () => {
    const beat = 60_000 / 120;
    const s = schedule('hello', 120);
    expect(s.words[0].end - s.words[0].start).toBeCloseTo(beat, 6);
    expect(schedule(NARRATION, 340).total).toBeCloseTo(schedule(NARRATION, 170).total / 2, 6);
  });

  it('lets longer words last longer, up to a ceiling', () => {
    const [a, word, long, longer] = schedule('a word identifierNames internationalisations', 170).words.map((w) => w.end - w.start);
    expect(word).toBeGreaterThan(a);
    expect(long).toBeGreaterThan(word);
    expect(longer).toBeCloseTo(long, 6); // both are past the ceiling of twelve letters
  });

  it('pauses after punctuation: longer at the end of a sentence than after a comma, none otherwise', () => {
    const gapAfterFirst = (narration: string): number => {
      const s = schedule(narration, 170);
      return s.words[1].start - s.words[0].end;
    };
    expect(gapAfterFirst('one two')).toBe(0);
    const comma = gapAfterFirst('one, two');
    const stop = gapAfterFirst('one. two');
    expect(comma).toBeGreaterThan(0);
    expect(stop).toBeGreaterThan(comma);
    for (const mark of [';', ':']) expect(gapAfterFirst(`one${mark} two`)).toBeCloseTo(comma, 6);
    for (const mark of ['!', '?']) expect(gapAfterFirst(`one${mark} two`)).toBeCloseTo(stop, 6);
    expect(gapAfterFirst('"one." two')).toBeCloseTo(stop, 6); // a closing quote after the mark
  });

  it('falls back to the base speed for a wpm that is not a positive number', () => {
    expect(schedule(NARRATION, 0).total).toBe(schedule(NARRATION, 170).total);
    expect(schedule(NARRATION, Number.NaN).total).toBe(schedule(NARRATION, 170).total);
  });

  it('is empty for an empty narration', () => {
    expect(schedule('   ', 170)).toEqual({ words: [], total: 0 });
  });
});

describe('wordAt', () => {
  const s = schedule(NARRATION, 170);

  it('is -1 before the start and 0 at the start', () => {
    expect(wordAt(s, -1)).toBe(-1);
    expect(wordAt(s, 0)).toBe(0);
  });

  it('switches exactly at each word start', () => {
    for (const [i, word] of s.words.entries()) {
      expect(wordAt(s, word.start)).toBe(i);
      if (i > 0) expect(wordAt(s, word.start - 0.001)).toBe(i - 1);
    }
  });

  it('keeps a word current through the pause after it', () => {
    const first = s.words[0]; // "First,"
    const pause = s.words[1].start - first.end;
    expect(pause).toBeGreaterThan(0);
    expect(wordAt(s, first.end)).toBe(0);
    expect(wordAt(s, first.end + pause / 2)).toBe(0);
  });

  it('is the word count at the end and past it', () => {
    const last = s.words.length - 1;
    expect(wordAt(s, s.total - 0.001)).toBe(last);
    expect(wordAt(s, s.total)).toBe(s.words.length);
    expect(wordAt(s, s.total + 10_000)).toBe(s.words.length);
  });

  it('handles an empty schedule', () => {
    const empty = schedule('', 170);
    expect(wordAt(empty, -1)).toBe(-1);
    expect(wordAt(empty, 0)).toBe(0);
  });
});
