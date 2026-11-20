// Turns what the user typed (a commit, a range, a PR number) into two full commit ids.
// User text reaches git only as the operand of `rev-parse --verify --end-of-options`;
// every later command gets the 40-hex ids that came back.

import { createHash } from 'node:crypto';
import { realpath, stat } from 'node:fs/promises';
import { basename, dirname, resolve } from 'node:path';
import type { ChangeSpec, Commit, ResolvedChange, Sha } from '../shared/types';
import { GitError, runGit, runTool } from './git';

/** Anything wrong with the requested change: the CLI exits 1 on it, the app shows the message. */
export class ChangeError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'ChangeError';
  }
}

/** The id git gives the tree with no files: the base of a commit that has no parent. */
export const EMPTY_TREE: Sha = '4b825dc642cb6eb9a060e54bf8d69288fbee4904';

const SHA = /^[0-9a-f]{40}$/;
const PR_NUMBER = /^[0-9]{1,9}$/;
const FORGE_TIMEOUT_MS = 60_000;
const MAX_COMMITS = 1000;

/**
 * Checks the text of `--ref` (one revision, `a..b` or `a...b`) without running anything.
 * Returns what is wrong with it, or null. Whether each side names a commit is `resolveChange`'s job.
 */
export function validateRev(rev: string): string | null {
  if (typeof rev !== 'string' || rev === '') return 'The revision is empty.';
  const shown = JSON.stringify(rev.length > 80 ? `${rev.slice(0, 80)}…` : rev);
  if (rev.length > 1000) return `Revision ${shown} is too long.`;
  if (rev.startsWith('-')) return `Revision ${shown} starts with "-".`;
  if (/\s/.test(rev)) return `Revision ${shown} contains whitespace.`;
  if (/[\u0000-\u001f\u007f]/.test(rev)) return `Revision ${shown} contains a control character.`;
  const separators = rev.match(/\.{2,}/g) ?? [];
  if (separators.length > 1 || (separators.length === 1 && separators[0].length > 3)) {
    return `Revision ${shown} has more than one ".." or "..." separator.`;
  }
  if (separators.length === 1) {
    const at = rev.indexOf(separators[0]);
    const left = rev.slice(0, at);
    const right = rev.slice(at + separators[0].length);
    if (left === '' || right === '') return `Range ${shown} needs a revision on both sides.`;
    if (right.startsWith('-')) return `Revision ${JSON.stringify(right)} starts with "-".`;
  }
  return null;
}

/** Returns what is wrong with a PR or MR number, or null. Digits only, checked before any spawn. */
export function validatePr(pr: string): string | null {
  return typeof pr === 'string' && PR_NUMBER.test(pr) ? null : 'A PR or MR number is 1 to 9 digits and nothing else.';
}

export interface Origin {
  forge: 'github' | 'gitlab';
  /** The value for `-R`: `owner/name`, with the host when it is not the forge's public one. */
  repoArg: string;
}

/** Reads the forge and the repository out of an `origin` URL. Null when it is neither GitHub nor GitLab. Pure. */
export function parseOrigin(url: string): Origin | null {
  const withScheme = /^[a-z][a-z0-9+.-]*:\/\/(?:[^@/]*@)?([^/:]+)(?::\d+)?\/(.+)$/i.exec(url);
  const scpLike = withScheme === null ? /^(?:[^@/:]+@)?([^/:]+):(?!\/)(.+)$/.exec(url) : null;
  const match = withScheme ?? scpLike;
  if (match === null) return null;
  const host = match[1].toLowerCase();
  const slug = match[2].replace(/\/+$/, '').replace(/\.git$/, '');
  if (!/^[\w.-]+$/.test(host) || host.startsWith('-')) return null;
  const segments = slug.split('/');
  if (segments.some((s) => !/^[\w.-]+$/.test(s) || s.startsWith('-'))) return null;
  if (host.includes('github')) {
    if (segments.length !== 2) return null;
    return { forge: 'github', repoArg: host === 'github.com' ? slug : `${host}/${slug}` };
  }
  if (host.includes('gitlab')) {
    if (segments.length < 2) return null;
    return { forge: 'gitlab', repoArg: host === 'gitlab.com' ? slug : `https://${host}/${slug}` };
  }
  return null;
}

async function git(repoRoot: string, args: string[], timeoutMs?: number): Promise<string> {
  const { stdout } = await runGit(args, { cwd: repoRoot, timeoutMs });
  return stdout.toString('utf8');
}

interface Repo { repoRoot: string; repoKey: string; name: string }

async function locateRepo(repo: string): Promise<Repo> {
  if (typeof repo !== 'string' || repo === '') throw new ChangeError('No repository path was given.');
  const given = resolve(repo);
  const isDir = await stat(given).then((s) => s.isDirectory(), () => false);
  if (!isDir) throw new ChangeError(`${given} is not a directory.`);

  let located: string[];
  try {
    located = (await git(given, ['rev-parse', '--git-common-dir', '--is-bare-repository'])).split('\n');
  } catch (err) {
    if (err instanceof GitError && err.code === 'ENOENT') throw new ChangeError(err.message);
    throw new ChangeError(`${given} is not inside a git repository.`);
  }
  const commonDir = await realpath(resolve(given, located[0]));
  const repoRoot = located[1] === 'true'
    ? commonDir
    : (await git(given, ['rev-parse', '--show-toplevel'])).replace(/\n$/, '');

  // Named after the main checkout, so every worktree of one repository shares its sessions.
  const raw = basename(commonDir) === '.git' ? basename(dirname(commonDir)) : basename(commonDir).replace(/\.git$/, '');
  const safe = raw.replace(/[^\w.-]/g, '_');
  const name = /^\.*$/.test(safe) ? 'repo' : safe;
  const repoKey = `${name}-${createHash('sha1').update(commonDir).digest('hex').slice(0, 8)}`;
  return { repoRoot, repoKey, name };
}

/** The one place user text is handed to git. */
async function verifyCommit(repoRoot: string, rev: string): Promise<Sha> {
  let out: string;
  try {
    out = await git(repoRoot, ['rev-parse', '--verify', '--end-of-options', `${rev}^{commit}`]);
  } catch (err) {
    if (err instanceof GitError && typeof err.code !== 'number') throw err;
    throw new ChangeError(`${JSON.stringify(rev)} does not name a commit in ${repoRoot}.`);
  }
  const sha = out.trim();
  if (!SHA.test(sha)) throw new ChangeError(`${JSON.stringify(rev)} does not name a commit in ${repoRoot}.`);
  return sha;
}

async function mergeBase(repoRoot: string, a: Sha, b: Sha): Promise<Sha> {
  let out: string;
  try {
    out = await git(repoRoot, ['merge-base', a, b]);
  } catch (err) {
    if (err instanceof GitError && err.code === 1) {
      throw new ChangeError(`${a.slice(0, 7)} and ${b.slice(0, 7)} have no common ancestor.`);
    }
    throw err;
  }
  const sha = out.trim().split('\n')[0];
  if (!SHA.test(sha)) throw new ChangeError(`Could not find the merge base of ${a.slice(0, 7)} and ${b.slice(0, 7)}.`);
  return sha;
}

async function hasCommit(repoRoot: string, sha: Sha): Promise<boolean> {
  return git(repoRoot, ['cat-file', '-e', `${sha}^{commit}`]).then(() => true, () => false);
}

async function listCommits(repoRoot: string, base: Sha, head: Sha): Promise<Commit[]> {
  const out = await git(repoRoot, [
    'log', '--reverse', '--no-show-signature', `--max-count=${MAX_COMMITS}`,
    '--format=%H%x1f%s%x1f%b%x1e', base === EMPTY_TREE ? head : `${base}..${head}`, '--',
  ]);
  const commits: Commit[] = [];
  for (const record of out.split('\x1e')) {
    const [sha, subject, body] = record.replace(/^\n+/, '').split('\x1f');
    if (sha === undefined || subject === undefined || !SHA.test(sha)) continue;
    commits.push({ sha, subject, body: (body ?? '').trimEnd() });
  }
  return commits;
}

interface ForgeChange { title: string; description: string; baseOid: Sha; headOid: Sha }

function field(source: unknown, key: string): unknown {
  return typeof source === 'object' && source !== null ? (source as Record<string, unknown>)[key] : undefined;
}

async function viewOnForge(repoRoot: string, origin: Origin, pr: string): Promise<ForgeChange> {
  const cmd = origin.forge === 'github' ? 'gh' : 'glab';
  const what = origin.forge === 'github' ? `PR #${pr}` : `MR !${pr}`;
  const args = origin.forge === 'github'
    ? ['pr', 'view', pr, '-R', origin.repoArg, '--json', 'title,body,baseRefOid,headRefOid']
    : ['mr', 'view', pr, '-R', origin.repoArg, '-F', 'json'];
  let text: string;
  try {
    text = (await runTool(cmd, args, { cwd: repoRoot, timeoutMs: FORGE_TIMEOUT_MS })).stdout.toString('utf8');
  } catch (err) {
    if (err instanceof GitError) throw new ChangeError(`Could not read ${what} of ${origin.repoArg}: ${err.message}`);
    throw err;
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    throw new ChangeError(`${cmd} did not print JSON for ${what}.`);
  }
  const refs = field(parsed, 'diff_refs');
  const title = field(parsed, 'title');
  const body = origin.forge === 'github' ? field(parsed, 'body') : field(parsed, 'description');
  const baseOid = origin.forge === 'github' ? field(parsed, 'baseRefOid') : field(refs, 'base_sha');
  const headOid = origin.forge === 'github' ? field(parsed, 'headRefOid') : field(refs, 'head_sha') ?? field(parsed, 'sha');
  if (typeof baseOid !== 'string' || typeof headOid !== 'string' || !SHA.test(baseOid) || !SHA.test(headOid)) {
    throw new ChangeError(`${cmd} did not give the base and head commits of ${what}.`);
  }
  return {
    title: typeof title === 'string' ? title : '',
    description: typeof body === 'string' ? body : '',
    baseOid,
    headOid,
  };
}

/**
 * Brings the PR's commits into the object database when they are not there yet. Nothing else
 * in the reviewed repository changes: no refs, no FETCH_HEAD, no working tree.
 */
async function fetchMissing(repoRoot: string, origin: Origin, pr: string, change: ForgeChange): Promise<void> {
  const present = async (): Promise<boolean> =>
    (await hasCommit(repoRoot, change.headOid)) && (await hasCommit(repoRoot, change.baseOid));
  if (await present()) return;
  const fetch = ['fetch', '--quiet', '--no-tags', '--no-write-fetch-head', '--no-recurse-submodules', '--no-auto-gc', '--refmap=', 'origin'];
  const prRef = origin.forge === 'github' ? `pull/${pr}/head` : `merge-requests/${pr}/head`;
  let failure = '';
  for (const what of [[change.headOid, change.baseOid], [prRef]]) {
    try {
      await git(repoRoot, [...fetch, ...what], FORGE_TIMEOUT_MS);
    } catch (err) {
      if (!(err instanceof GitError)) throw err;
      failure = err.message;
    }
    if (await present()) return;
  }
  throw new ChangeError(
    `The commits of #${pr} are not in ${repoRoot} and could not be fetched from origin${failure === '' ? '' : ` (${failure})`}. Run "git fetch origin" there and try again.`,
  );
}

type Kind = { pr: string } | { range: string } | { commit: string };

/** Everything that can be refused without starting a process. */
function checkSpec(spec: ChangeSpec): Kind {
  if (typeof spec !== 'object' || spec === null) throw new ChangeError('No change was given.');
  if ('pr' in spec) {
    const problem = validatePr(spec.pr);
    if (problem !== null) throw new ChangeError(problem);
    return { pr: spec.pr };
  }
  const rev = 'range' in spec ? spec.range : spec.commit;
  const problem = validateRev(rev);
  if (problem !== null) throw new ChangeError(problem);
  if ('range' in spec) {
    if (!rev.includes('..')) throw new ChangeError(`${JSON.stringify(rev)} is not a range: write it as a..b or a...b.`);
    return { range: rev };
  }
  if (rev.includes('..')) throw new ChangeError(`${JSON.stringify(rev)} is a range, not one commit.`);
  return { commit: rev };
}

async function resolveChecked(spec: ChangeSpec, kind: Kind): Promise<ResolvedChange> {
  const { repoRoot, repoKey, name } = await locateRepo(spec.repo);
  let base: Sha;
  let head: Sha;
  let label: string;
  let pr: number | null = null;
  let forge: ResolvedChange['forge'] = null;
  let forgeChange: ForgeChange | null = null;

  if ('pr' in kind) {
    const url = await git(repoRoot, ['config', '--get', 'remote.origin.url']).then((s) => s.trim(), () => '');
    if (url === '') throw new ChangeError(`${repoRoot} has no "origin" remote, so a PR number cannot be looked up.`);
    const origin = parseOrigin(url);
    if (origin === null) throw new ChangeError('The "origin" remote is not a GitHub or GitLab repository URL.');
    forgeChange = await viewOnForge(repoRoot, origin, kind.pr);
    await fetchMissing(repoRoot, origin, kind.pr, forgeChange);
    head = forgeChange.headOid;
    base = await mergeBase(repoRoot, forgeChange.baseOid, head);
    pr = Number(kind.pr);
    forge = origin.forge;
    label = `${name} #${pr}`;
  } else if ('range' in kind) {
    const separator = kind.range.includes('...') ? '...' : '..';
    const at = kind.range.indexOf(separator);
    const left = await verifyCommit(repoRoot, kind.range.slice(0, at));
    head = await verifyCommit(repoRoot, kind.range.slice(at + separator.length));
    base = separator === '...' ? await mergeBase(repoRoot, left, head) : left;
    label = `${name} ${base.slice(0, 7)}..${head.slice(0, 7)}`;
  } else {
    head = await verifyCommit(repoRoot, kind.commit);
    const parent = (await git(repoRoot, ['rev-list', '--parents', '-n', '1', head, '--'])).trim().split(' ')[1];
    base = parent !== undefined && SHA.test(parent) ? parent : EMPTY_TREE;
    label = `${name} ${head.slice(0, 7)}`;
  }

  const commits = await listCommits(repoRoot, base, head);
  // Without a forge, the change is named after its commit, or after the oldest one of a range.
  const first = commits[0];
  const ownTitle = forgeChange?.title || first?.subject || label;
  const ownDescription = forgeChange?.description ?? (commits.length === 1 ? first.body : '');
  return {
    repoRoot,
    repoKey,
    base,
    head,
    title: typeof spec.title === 'string' && spec.title.trim() !== '' ? spec.title : ownTitle,
    description: typeof spec.description === 'string' ? spec.description : ownDescription,
    commits,
    pr,
    forge,
    label,
  };
}

/**
 * Resolves a change against the repository's object database. Rejects with a `ChangeError`
 * for anything the user can fix: bad revision text, an unknown commit, no forge CLI.
 */
export async function resolveChange(spec: ChangeSpec): Promise<ResolvedChange> {
  const kind = checkSpec(spec);
  try {
    return await resolveChecked(spec, kind);
  } catch (err) {
    if (err instanceof GitError) throw new ChangeError(err.message);
    throw err;
  }
}
