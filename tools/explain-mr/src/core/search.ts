// Reading the repository at a commit: the file list, one file, and grep. All through the
// object database; the working tree is never read.

import type { FileContent, GrepMatch, GrepResult } from '../shared/ipc';
import type { Sha } from '../shared/types';
import { GitError, MB, runGit } from './git';

const SHA = /^[0-9a-f]{40}$/;
const BLOB_CAP = 2 * MB;
const GREP_CAP = 8 * MB;
const GREP_TEXT_CAP = 400;
const TREE_CACHE_SIZE = 8;

interface Tree { files: string[]; set: Set<string> }

/** Keyed by repo and commit. A commit's tree never changes, so entries only leave by eviction. */
const trees = new Map<string, Promise<Tree>>();

function requireSha(rev: string): void {
  if (typeof rev !== 'string' || !SHA.test(rev)) throw new Error('A full commit id is needed.');
}

function loadTree(repoRoot: string, rev: Sha): Promise<Tree> {
  const key = `${repoRoot}\0${rev}`;
  const cached = trees.get(key);
  if (cached !== undefined) return cached;
  const loading = runGit(['ls-tree', '-r', '--name-only', '-z', rev, '--'], { cwd: repoRoot, maxBytes: 32 * MB })
    .then(({ stdout }) => {
      const files = stdout.toString('utf8').split('\0').filter((p) => p !== '');
      return { files, set: new Set(files) };
    });
  trees.set(key, loading);
  loading.catch(() => trees.delete(key));
  if (trees.size > TREE_CACHE_SIZE) {
    const oldest = trees.keys().next();
    if (!oldest.done) trees.delete(oldest.value);
  }
  return loading;
}

/** Every file in the repository at `rev`, not just the changed ones. Cached per repo and commit. */
export async function listFiles(repoRoot: string, rev: Sha): Promise<string[]> {
  requireSha(rev);
  return (await loadTree(repoRoot, rev)).files;
}

/**
 * One file at `rev`. `path` must be an entry of `listFiles(repoRoot, rev)`. At most 2 MB is
 * read; a file with a NUL byte near its start is reported as binary with no text.
 */
export async function readFileAt(repoRoot: string, rev: Sha, path: string): Promise<FileContent> {
  requireSha(rev);
  if (typeof path !== 'string' || path === '' || path.startsWith('/') || path.split('/').includes('..')) {
    throw new Error('Not a path inside the repository.');
  }
  const tree = await loadTree(repoRoot, rev);
  if (!tree.set.has(path)) throw new Error(`${path} is not a file at ${rev.slice(0, 7)}.`);
  const { stdout, truncated } = await runGit(['cat-file', 'blob', `${rev}:${path}`], {
    cwd: repoRoot,
    maxBytes: BLOB_CAP,
    overflow: 'truncate',
  });
  if (stdout.subarray(0, 8000).includes(0)) return { text: '', binary: true, truncated };
  return { text: stdout.toString('utf8'), binary: false, truncated };
}

export interface GrepOptions { regex: boolean; ignoreCase: boolean; max?: number }

/**
 * Searches every text file at `head`: a fixed string, or an extended regular expression with
 * `regex`. Stops the child once `max` matches have arrived and says so in `truncated`.
 * A pattern git refuses rejects with a `GitError` whose message is git's own.
 */
export async function grep(repoRoot: string, head: Sha, query: string, opts: GrepOptions): Promise<GrepResult> {
  requireSha(head);
  const max = opts.max ?? 2000;
  if (typeof query !== 'string' || query === '' || query.includes('\0') || max <= 0) return { matches: [], truncated: false };

  const args = ['grep', '--no-color', '-n', '-I', '--column', '-z', '--no-recurse-submodules', opts.regex ? '-E' : '-F'];
  if (opts.ignoreCase) args.push('-i');
  args.push('-e', query, head, '--');

  // One record per line: "<head>:<path> NUL <line> NUL <column> NUL <text> LF".
  let newlines = 0;
  let stdout: Buffer;
  let cut: boolean;
  try {
    ({ stdout, truncated: cut } = await runGit(args, {
      cwd: repoRoot,
      maxBytes: GREP_CAP,
      overflow: 'truncate',
      onData: (chunk) => {
        for (const byte of chunk) if (byte === 10) newlines += 1;
        return newlines > max ? 'stop' : undefined;
      },
    }));
  } catch (err) {
    // Exit 1 with nothing printed is "no match".
    if (err instanceof GitError && err.code === 1 && err.stderr.trim() === '') return { matches: [], truncated: false };
    throw err;
  }

  const prefix = `${head}:`;
  const matches: GrepMatch[] = [];
  let truncated = cut;
  let at = 0;
  while (at < stdout.length) {
    const pathEnd = stdout.indexOf(0, at);
    const lineEnd = pathEnd === -1 ? -1 : stdout.indexOf(0, pathEnd + 1);
    const colEnd = lineEnd === -1 ? -1 : stdout.indexOf(0, lineEnd + 1);
    const textEnd = colEnd === -1 ? -1 : stdout.indexOf(10, colEnd + 1);
    if (textEnd === -1) break; // the record the kill cut in half
    if (matches.length === max) {
      truncated = true;
      break;
    }
    const name = stdout.toString('utf8', at, pathEnd);
    const line = Number(stdout.toString('latin1', pathEnd + 1, lineEnd));
    const col = Number(stdout.toString('latin1', lineEnd + 1, colEnd));
    const text = stdout.toString('utf8', colEnd + 1, textEnd).replace(/\r$/, '');
    at = textEnd + 1;
    if (!Number.isInteger(line) || !Number.isInteger(col)) continue;
    matches.push({
      path: name.startsWith(prefix) ? name.slice(prefix.length) : name,
      line,
      col,
      text: text.length > GREP_TEXT_CAP ? `${text.slice(0, GREP_TEXT_CAP)}…` : text,
    });
  }
  return { matches, truncated };
}
