// Fuzzy file matching, pure. The query must appear in the path as a subsequence; among the ways
// to place it the best-scoring one counts. Smart case: a lower-case query letter matches either
// case, an upper-case one only itself.
//
// Score per matched character: a base value, more inside the basename, more at the start of a
// path segment (after `/`) or of a word (after `_ - . space`, or a lower-to-upper step), and
// more when it directly follows the previous matched character. Every skipped character between
// two matches costs one point. So a basename hit beats the same letters mid-path, and letters
// in a row beat the same letters scattered.

const MATCH = 16;
const IN_BASENAME = 8;
const SEGMENT_START = 24;
const WORD_START = 12;
const CONTIGUOUS = 28;
const GAP = 1;
const NONE = -1_000_000_000;

export interface FuzzyResult { path: string; score: number; positions: number[] }

// Two score tables, `query.length` rows by `path.length` columns, reused between calls.
// ending[i][j]: best score with query[i] placed exactly at path[j].
// upTo[i][j]:   best score with query[i] placed at or before path[j], less the gap since then.
let ending = new Int32Array(0);
let upTo = new Int32Array(0);

function bonusAt(path: string, j: number, basenameStart: number): number {
  let bonus = j >= basenameStart ? IN_BASENAME : 0;
  if (j === 0) return bonus + SEGMENT_START;
  const before = path.charCodeAt(j - 1);
  if (before === 47 /* / */) return bonus + SEGMENT_START;
  const here = path.charCodeAt(j);
  const afterSeparator = before === 95 /* _ */ || before === 45 /* - */ || before === 46 /* . */ || before === 32;
  const camelStep = before >= 97 && before <= 122 && here >= 65 && here <= 90;
  if (afterSeparator || camelStep) bonus += WORD_START;
  return bonus;
}

/** Fills the tables and returns the best score, or null when the query is not a subsequence. */
function fill(query: string, path: string, lowerPath: string): number | null {
  const n = query.length;
  const m = path.length;
  if (n > m) return null;
  // Lower-casing can change the length of a few exotic letters; such a path is matched as written.
  const lower = lowerPath.length === m ? lowerPath : path;
  // Cheap rejection first: most paths do not hold the query at all.
  const queryLower = query.toLowerCase();
  let at = 0;
  for (let i = 0; i < n; i++) {
    const exact = query.charCodeAt(i) !== queryLower.charCodeAt(i);
    at = (exact ? path : lower).indexOf(query[i], at) + 1;
    if (at === 0) return null;
  }

  if (ending.length < n * m) {
    ending = new Int32Array(n * m);
    upTo = new Int32Array(n * m);
  }
  const basenameStart = path.lastIndexOf('/') + 1;
  let best = NONE;
  for (let i = 0; i < n; i++) {
    const code = query.charCodeAt(i);
    const source = code !== queryLower.charCodeAt(i) ? path : lower;
    const row = i * m;
    const above = row - m;
    let running = NONE;
    best = NONE;
    for (let j = 0; j < m; j++) {
      let score = NONE;
      if (j >= i && source.charCodeAt(j) === code) {
        if (i === 0) {
          score = MATCH + bonusAt(path, j, basenameStart);
        } else {
          const adjacent = ending[above + j - 1] > NONE ? ending[above + j - 1] + CONTIGUOUS : NONE;
          const from = Math.max(adjacent, upTo[above + j - 1]);
          if (from > NONE) score = from + MATCH + bonusAt(path, j, basenameStart);
        }
      }
      ending[row + j] = score;
      running = Math.max(score, running > NONE ? running - GAP : NONE);
      upTo[row + j] = running;
      if (score > best) best = score;
    }
    if (best === NONE) return null;
  }
  return best;
}

/** The score of the best placement of `query` in `path`, or null when it does not match. */
export function fuzzyScore(query: string, path: string): number | null {
  if (query === '') return 0;
  return fill(query, path, path.toLowerCase());
}

/** The path indices of the best placement, ascending; empty when the query does not match. */
export function fuzzyPositions(query: string, path: string): number[] {
  if (query === '') return [];
  const best = fill(query, path, path.toLowerCase());
  if (best === null) return [];
  const n = query.length;
  const m = path.length;
  const positions = new Array<number>(n);
  let j = ending.subarray((n - 1) * m, n * m).indexOf(best);
  for (let i = n - 1; i > 0; i--) {
    positions[i] = j;
    const above = (i - 1) * m;
    const adjacent = ending[above + j - 1] > NONE ? ending[above + j - 1] + CONTIGUOUS : NONE;
    if (adjacent >= upTo[above + j - 1]) {
      j -= 1;
      continue;
    }
    // The previous character sits further left: walk back to where the carried score began.
    const carried = upTo[above + j - 1];
    let k = j - 1;
    while (k > 0 && ending[above + k] - (j - 1 - k) * GAP !== carried) k -= 1;
    j = k;
  }
  positions[0] = j;
  return positions;
}

const lowered = new WeakMap<readonly string[], string[]>();

/**
 * The `limit` best matches among `paths`, best first; ties go to the shorter path, then by
 * name. An empty query returns the first `limit` paths as they are. The lower-cased copy of a
 * list is kept for as long as the list itself, so typing does not redo it per keystroke.
 */
export function fuzzyFilter(query: string, paths: readonly string[], limit = 50): FuzzyResult[] {
  if (query === '') return paths.slice(0, limit).map((path) => ({ path, score: 0, positions: [] }));
  let lower = lowered.get(paths);
  if (!lower) {
    lower = paths.map((path) => path.toLowerCase());
    lowered.set(paths, lower);
  }
  const scored: { path: string; score: number }[] = [];
  for (let i = 0; i < paths.length; i++) {
    const score = fill(query, paths[i], lower[i]);
    if (score !== null) scored.push({ path: paths[i], score });
  }
  scored.sort((a, b) => b.score - a.score || a.path.length - b.path.length || (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
  return scored.slice(0, limit).map(({ path, score }) => ({ path, score, positions: fuzzyPositions(query, path) }));
}
