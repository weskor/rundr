// The change named on the command line: `electron <appDir> -- --repo=<path> --ref=<…>|--pr=<digits>`.
// Everything after the first `--` goes to the one argument parser the CLI also uses.

import { hasChangeArgs, parseChangeArgs } from '../core/args';
import type { ChangeSpec } from '../shared/types';

export interface LaunchArgs {
  spec: ChangeSpec | null;           // null: nothing was asked for, or it could not be read
  error: string | null;              // why not, for the terminal the app was started from
}

/**
 * `cwd` is the directory the command was typed in. The parser makes the repo path absolute
 * against it, which matters because a second launch hands its spec to the first instance,
 * and that one runs somewhere else.
 */
export function launchSpecFromArgv(argv: readonly string[], cwd: string): LaunchArgs {
  const marker = argv.indexOf('--');
  const args = marker === -1 ? [] : argv.slice(marker + 1);
  // Arguments that name no change (none at all, or only switches a launcher added) ask for nothing.
  if (!hasChangeArgs(args)) return { spec: null, error: null };
  const parsed = parseChangeArgs(args, cwd);
  if ('error' in parsed) return { spec: null, error: parsed.error };
  if ('changeFile' in parsed) {
    return { spec: null, error: '--change is for the generate command. Open a change with --repo and --ref or --pr.' };
  }
  return { spec: parsed.spec, error: null };
}
