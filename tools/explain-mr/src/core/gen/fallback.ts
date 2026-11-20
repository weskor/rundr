// The plain summary a run falls back to when both answers failed the checks. No model call:
// the model's own title and summary when those parsed, otherwise the change's title,
// description, commit subjects and file stats. Pure apart from the timestamp.

import type { DiffModel, ResolvedChange, Walkthrough } from '../../shared/types';

export interface SummaryMeta {
  /** Model name(s) of the answers the partial text came from. */
  model?: string | null;
  /** Model calls made in the run. */
  attempts?: number;
  now?: Date;
}

const MAX_DESCRIPTION_CHARS = 1_200;
const MAX_COMMITS = 12;
const MAX_FILES = 20;

function describeChange(change: ResolvedChange, diff: DiffModel): string {
  const parts: string[] = [];
  const description = change.description.trim();
  if (description !== '') {
    parts.push(description.length > MAX_DESCRIPTION_CHARS ? `${description.slice(0, MAX_DESCRIPTION_CHARS)}…` : description);
  }

  if (change.commits.length > 0) {
    const rows = change.commits.slice(0, MAX_COMMITS).map((commit) => `- ${commit.subject}`);
    if (change.commits.length > MAX_COMMITS) rows.push(`- and ${change.commits.length - MAX_COMMITS} more`);
    parts.push(`Commits (${change.commits.length}):\n${rows.join('\n')}`);
  }

  let additions = 0;
  let deletions = 0;
  for (const file of diff.files) {
    additions += file.additions;
    deletions += file.deletions;
  }
  const rows = diff.files.slice(0, MAX_FILES).map((file) => {
    const kind = file.binary ? ', binary' : file.isLock ? ', lockfile' : '';
    return `- ${file.status} ${file.path} (+${file.additions} -${file.deletions}${kind})`;
  });
  if (diff.files.length > MAX_FILES) rows.push(`- and ${diff.files.length - MAX_FILES} more`);
  parts.push(`Files changed (${diff.files.length}), +${additions} -${deletions}:\n${rows.join('\n')}`);
  return parts.join('\n\n');
}

/**
 * A `kind: 'summary'` walkthrough: no nodes, edges or steps. `partial` is what parsed of the
 * model's answers; `reasons` are the failed checks, kept in `meta.fallbackReasons`.
 */
export function buildSummary(
  change: ResolvedChange,
  diff: DiffModel,
  partial: { title?: string; summary?: string } | undefined,
  reasons: string[],
  meta: SummaryMeta = {},
): Walkthrough {
  const fromModel = partial?.title !== undefined || partial?.summary !== undefined;
  return {
    version: 1,
    kind: 'summary',
    title: partial?.title ?? (change.title.trim() || change.label),
    summary: partial?.summary ?? describeChange(change, diff),
    nodes: [],
    edges: [],
    steps: [],
    meta: {
      generatedAt: (meta.now ?? new Date()).toISOString(),
      cli: fromModel ? 'claude' : 'none',
      model: fromModel ? meta.model ?? null : null,
      attempts: meta.attempts ?? 2,
      base: change.base,
      head: change.head,
      fallbackReasons: reasons,
    },
  };
}
