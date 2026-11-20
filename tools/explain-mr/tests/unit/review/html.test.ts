import { describe, expect, it } from 'vitest';
import { groupMatches, parseGrepQuery } from '../../../src/renderer/review/grep';
import { escapeHtml, markHtml } from '../../../src/renderer/review/html';

describe('marking search matches in highlighted markup', () => {
  it('escapes text for HTML', () => {
    expect(escapeHtml(`<a href="x">'&'</a>`)).toBe('&lt;a href=&quot;x&quot;&gt;&#x27;&amp;&#x27;&lt;/a&gt;');
  });

  it('counts an entity as one character', () => {
    expect(markHtml('a &lt; b', [{ col: 2, len: 1 }], -1)).toBe('a <mark class="rv-hit">&lt;</mark> b');
  });

  it('closes and reopens the mark around a tag inside the match', () => {
    expect(markHtml('<span class="k">const</span> x', [{ col: 3, len: 4 }], -1)).toBe(
      '<span class="k">con<mark class="rv-hit">st</mark></span><mark class="rv-hit"> x</mark>',
    );
  });

  it('sets the match under the cursor apart', () => {
    expect(markHtml('abcabc', [{ col: 0, len: 1 }, { col: 3, len: 1 }], 3)).toBe(
      '<mark class="rv-hit">a</mark>bc<mark class="rv-hit is-current">a</mark>bc',
    );
  });

  it('closes a mark that runs past the end of a cut line', () => {
    expect(markHtml('abc', [{ col: 1, len: 10 }], -1)).toBe('a<mark class="rv-hit">bc</mark>');
  });

  it('returns the markup untouched when there is nothing to mark', () => {
    expect(markHtml('<b>x</b>', [], -1)).toBe('<b>x</b>');
  });
});

describe('grep query', () => {
  it('reads a fixed string with smart case', () => {
    expect(parseGrepQuery('foo')).toEqual({ query: 'foo', regex: false, ignoreCase: true });
    expect(parseGrepQuery('Foo')).toEqual({ query: 'Foo', regex: false, ignoreCase: false });
  });

  it('switches to a regular expression on the re: prefix', () => {
    expect(parseGrepQuery('re:fo+')).toEqual({ query: 'fo+', regex: true, ignoreCase: true });
    expect(parseGrepQuery('re:Fo+')).toEqual({ query: 'Fo+', regex: true, ignoreCase: false });
  });

  it('does not take the letter of an escape for upper case', () => {
    expect(parseGrepQuery('re:fo+\\S')).toEqual({ query: 'fo+\\S', regex: true, ignoreCase: true });
  });

  it('has nothing to run for an empty query', () => {
    expect(parseGrepQuery('')).toBeNull();
    expect(parseGrepQuery('   ')).toBeNull();
    expect(parseGrepQuery('re:')).toBeNull();
  });

  it('groups matches by file with their place in the flat list', () => {
    const match = (path: string, line: number) => ({ path, line, col: 1, text: '' });
    const groups = groupMatches([match('a.ts', 1), match('a.ts', 9), match('b.ts', 3)]);
    expect(groups.map((group) => [group.path, group.start, group.matches.length])).toEqual([
      ['a.ts', 0, 2],
      ['b.ts', 2, 1],
    ]);
  });
});
