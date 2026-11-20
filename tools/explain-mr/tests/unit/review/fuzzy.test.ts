import { describe, expect, it } from 'vitest';
import { fuzzyFilter, fuzzyPositions, fuzzyScore } from '../../../src/renderer/review/fuzzy';

const score = (query: string, path: string): number => fuzzyScore(query, path) ?? Number.NEGATIVE_INFINITY;

describe('fuzzy scorer', () => {
  it('returns nothing when the query is not a subsequence of the path', () => {
    expect(fuzzyScore('zzz', 'src/app.ts')).toBeNull();
    expect(fuzzyScore('tsa', 'src/app.ts')).toBeNull();
    expect(fuzzyScore('a-very-long-query', 'a.ts')).toBeNull();
    expect(fuzzyPositions('zzz', 'src/app.ts')).toEqual([]);
    expect(fuzzyFilter('zzz', ['src/app.ts', 'README.md'])).toEqual([]);
  });

  it('ranks a basename match above the same letters in the middle of the path', () => {
    const inBasename = 'src/renderer/state/store.ts';
    const midPath = 'src/store/renderer/index.ts';
    expect(score('store', inBasename)).toBeGreaterThan(score('store', midPath));
    expect(fuzzyFilter('store', [midPath, inBasename]).map((result) => result.path)).toEqual([inBasename, midPath]);
  });

  it('ranks letters in a row above the same letters scattered', () => {
    expect(score('abc', 'xx/abc.ts')).toBeGreaterThan(score('abc', 'xx/a_b_c.ts'));
    expect(score('abc', 'xx/a_b_c.ts')).toBeGreaterThan(score('abc', 'xx/axbxc.ts'));
    expect(fuzzyFilter('abc', ['xx/axbxc.ts', 'xx/a_b_c.ts', 'xx/abc.ts']).map((result) => result.path)).toEqual([
      'xx/abc.ts',
      'xx/a_b_c.ts',
      'xx/axbxc.ts',
    ]);
  });

  it('prefers the start of a path segment to the middle of one', () => {
    expect(score('re', 'src/review/a.ts')).toBeGreaterThan(score('re', 'src/store/a.ts'));
  });

  it('counts a camel-case step as the start of a word', () => {
    expect(score('fb', 'src/FileBuffer.tsx')).toBeGreaterThan(score('fb', 'src/fileburner.tsx'));
  });

  it('smart case: lower case matches either case, upper case only itself', () => {
    expect(fuzzyScore('store', 'src/Store.ts')).not.toBeNull();
    expect(fuzzyScore('Store', 'src/Store.ts')).not.toBeNull();
    expect(fuzzyScore('Store', 'src/store.ts')).toBeNull();
  });

  it('reports where the best placement sits', () => {
    expect(fuzzyPositions('abc', 'xx/abc.ts')).toEqual([3, 4, 5]);
    expect(fuzzyPositions('abc', 'xx/a_b_c.ts')).toEqual([3, 5, 7]);
    expect(fuzzyPositions('rst', 'src/renderer/state/store.ts')).toEqual([4, 19, 20]);
    expect(fuzzyPositions('', 'src/app.ts')).toEqual([]);
  });

  it('breaks ties by the shorter path, then by name', () => {
    expect(fuzzyFilter('a', ['b/a.ts', 'c/a.ts', 'a.ts']).map((result) => result.path)).toEqual(['a.ts', 'b/a.ts', 'c/a.ts']);
  });

  it('returns at most the limit, best first, with positions', () => {
    const paths = Array.from({ length: 120 }, (_, i) => `pkg/mod${i}/index.ts`);
    const results = fuzzyFilter('index', [...paths, 'index.ts'], 50);
    expect(results).toHaveLength(50);
    expect(results[0]).toMatchObject({ path: 'index.ts', positions: [0, 1, 2, 3, 4] });
    expect(results.every((result, i) => i === 0 || result.score <= results[i - 1].score)).toBe(true);
  });

  it('returns the first paths as they are for an empty query', () => {
    expect(fuzzyFilter('', ['b.ts', 'a.ts', 'c.ts'], 2)).toEqual([
      { path: 'b.ts', score: 0, positions: [] },
      { path: 'a.ts', score: 0, positions: [] },
    ]);
    expect(fuzzyScore('', 'anything')).toBe(0);
  });
});
