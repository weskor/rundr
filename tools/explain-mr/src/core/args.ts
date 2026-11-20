// The one parser for the flags that name a change. The CLI uses it for `generate` and `open`,
// the main process for `launchSpec()`.

import { resolve } from 'node:path';
import type { ChangeSpec } from '../shared/types';
import { validatePr, validateRev } from './change';

export type ChangeArgs = { spec: ChangeSpec } | { changeFile: string } | { error: string };

type Flag = 'repo' | 'ref' | 'pr' | 'title' | 'description' | 'change';

const FLAG = /^--(repo|ref|pr|title|description|change)(?:=([\s\S]*))?$/;
/** Flags that may also be written as `--flag value`, when the value does not start with `-`. */
const SPACE_FORM: Partial<Record<Flag, true>> = { repo: true, ref: true, pr: true };

/** Everything after the first bare `--` (Electron is started as `electron <appDir> -- --repo=…`), or all of it. */
function ownArgs(argv: string[]): string[] {
  const at = argv.indexOf('--');
  return at === -1 ? argv : argv.slice(at + 1);
}

/** True when `argv` carries at least one of the change flags, so "nothing asked" can be told from a mistake. */
export function hasChangeArgs(argv: string[]): boolean {
  return ownArgs(argv).some((arg) => FLAG.test(arg));
}

/**
 * Reads `--repo= --ref= --pr= --title= --description=` or `--change=` out of `argv`.
 * Strict: any other argument is an error, so the caller removes its own flags first.
 * The checks here need no process: revision text and PR digits are refused before git is involved.
 */
export function parseChangeArgs(argv: string[], cwd: string = process.cwd()): ChangeArgs {
  const args = ownArgs(argv);
  const seen = new Map<Flag, string>();
  for (let i = 0; i < args.length; i += 1) {
    const match = FLAG.exec(args[i]);
    if (match === null) return { error: `Unknown argument ${JSON.stringify(args[i])}.` };
    const flag = match[1] as Flag;
    let value: string | undefined = match[2];
    if (value === undefined) {
      const next: string | undefined = args[i + 1];
      if (SPACE_FORM[flag] !== true || next === undefined || next.startsWith('-')) {
        return { error: `--${flag} needs a value, written as --${flag}=<value>.` };
      }
      value = next;
      i += 1;
    }
    if (seen.has(flag)) return { error: `--${flag} was given more than once.` };
    seen.set(flag, value);
  }

  const changeFile = seen.get('change');
  if (changeFile !== undefined) {
    if (seen.size > 1) return { error: '--change cannot be combined with --repo, --ref, --pr, --title or --description.' };
    if (changeFile === '') return { error: '--change needs the path of a session.json file.' };
    return { changeFile: resolve(cwd, changeFile) };
  }

  const repoArg = seen.get('repo');
  if (repoArg === '') return { error: '--repo needs a path.' };
  const ref = seen.get('ref');
  const pr = seen.get('pr');
  if (ref !== undefined && pr !== undefined) return { error: 'Give either --ref or --pr, not both.' };
  if (ref === undefined && pr === undefined) return { error: 'Give the change as --ref=<commit | a..b | a...b> or --pr=<digits>.' };

  const title = seen.get('title');
  const description = seen.get('description');
  const common = {
    repo: resolve(cwd, repoArg ?? '.'),
    ...(title === undefined ? {} : { title }),
    ...(description === undefined ? {} : { description }),
  };
  if (pr !== undefined) {
    const problem = validatePr(pr);
    return problem === null ? { spec: { ...common, pr } } : { error: problem };
  }
  const rev = ref ?? '';
  const problem = validateRev(rev);
  if (problem !== null) return { error: problem };
  return { spec: rev.includes('..') ? { ...common, range: rev } : { ...common, commit: rev } };
}
