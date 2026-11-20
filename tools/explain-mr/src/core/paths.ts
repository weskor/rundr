// Where sessions live. Nothing is ever written into the reviewed repository.

import { homedir } from 'node:os';
import { join } from 'node:path';
import type { ResolvedChange } from '../shared/types';

/** The three fields a session is keyed by. */
export type ChangeKey = Pick<ResolvedChange, 'repoKey' | 'base' | 'head'>;

const REPO_KEY = /^[\w.-]+$/;
const SHA = /^[0-9a-f]{40}$/;

/**
 * `$EXPLAIN_MR_HOME`, else `~/Library/Application Support/explain-mr` on macOS,
 * else `${XDG_DATA_HOME:-~/.local/share}/explain-mr`. Read at call time.
 */
export function dataHome(env: NodeJS.ProcessEnv = process.env, platform: NodeJS.Platform = process.platform): string {
  if (env.EXPLAIN_MR_HOME) return env.EXPLAIN_MR_HOME;
  if (platform === 'darwin') return join(homedir(), 'Library', 'Application Support', 'explain-mr');
  return join(env.XDG_DATA_HOME || join(homedir(), '.local', 'share'), 'explain-mr');
}

function ids(change: ChangeKey): { repoKey: string; span: string } {
  const { repoKey, base, head } = change;
  // The key becomes a directory name, and a change file can come from outside.
  if (typeof repoKey !== 'string' || !REPO_KEY.test(repoKey) || /^\.+$/.test(repoKey)) throw new Error('Invalid repository key.');
  if (typeof base !== 'string' || typeof head !== 'string' || !SHA.test(base) || !SHA.test(head)) {
    throw new Error('A session needs two full commit ids.');
  }
  return { repoKey, span: `${base.slice(0, 12)}..${head.slice(0, 12)}` };
}

/** `<repoKey>/<base12>..<head12>`: what the renderer sends instead of paths and revisions. */
export function sessionId(change: ChangeKey): string {
  const { repoKey, span } = ids(change);
  return `${repoKey}/${span}`;
}

/** `<dataHome>/sessions/<repoKey>/<base12>..<head12>`. */
export function sessionDir(change: ChangeKey): string {
  const { repoKey, span } = ids(change);
  return join(dataHome(), 'sessions', repoKey, span);
}
