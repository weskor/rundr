// Repo-wide grep, the pure parts: reading the typed query and grouping the answer by file.

import type { GrepMatch } from '../../shared/ipc';

export interface GrepQuery { query: string; regex: boolean; ignoreCase: boolean }

/**
 * What the grep input means. A leading `re:` makes the rest a regular expression; anything else
 * is a fixed string. Smart case: all lower case ignores case, one upper-case letter makes it
 * exact. In a pattern, letters of an escape (`\S`, `\W`) do not count as upper case.
 * Null for a query with nothing to look for.
 */
export function parseGrepQuery(text: string): GrepQuery | null {
  const regex = text.startsWith('re:');
  const query = regex ? text.slice(3) : text;
  if (query.trim() === '') return null;
  const letters = regex ? query.replace(/\\./g, '') : query;
  return { query, regex, ignoreCase: letters === letters.toLowerCase() };
}

export interface GrepGroup {
  path: string;
  /** Index of this group's first match in the flat list the selection moves over. */
  start: number;
  matches: GrepMatch[];
}

/** Runs of matches in the same file, in the order they came. */
export function groupMatches(matches: readonly GrepMatch[]): GrepGroup[] {
  const groups: GrepGroup[] = [];
  matches.forEach((match, index) => {
    const last = groups[groups.length - 1];
    if (last && last.path === match.path) last.matches.push(match);
    else groups.push({ path: match.path, start: index, matches: [match] });
  });
  return groups;
}
