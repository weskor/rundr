// The diff between two commits as a `DiffModel`. Paths and statuses come from `git diff --raw -z`
// (never unquoted from the patch text); hunks come from the patch, matched to the raw entries in order.

import { createHash } from 'node:crypto';
import { isLockfile } from '../shared/lockfiles';
import type { DiffFile, DiffLine, DiffModel, FileStatus, Hunk, Sha } from '../shared/types';
import { MB, runGit } from './git';

interface RawEntry { status: FileStatus; path: string; oldPath: string | null }
interface PatchHunk {
  header: string;
  oldStart: number; oldLines: number; newStart: number; newLines: number; section: string;
  lines: DiffLine[];
  /** The body exactly as printed, `\ No newline at end of file` lines included. */
  body: string[];
}
interface PatchSection { header: string; binary: boolean; hunks: PatchHunk[] }

const HUNK_HEADER = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@(?: (.*))?$/;

function parseRaw(rawZ: string): RawEntry[] {
  const parts = rawZ.split('\0');
  const entries: RawEntry[] = [];
  let i = 0;
  while (i < parts.length) {
    const meta = parts[i];
    if (!meta.startsWith(':')) { i += 1; continue; }
    // ":100644 100644 <old> <new> M" or "... R100"; renames and copies carry two paths.
    const letter = meta.slice(meta.lastIndexOf(' ') + 1).charAt(0);
    const twoPaths = letter === 'R' || letter === 'C';
    const first = parts[i + 1];
    const second = twoPaths ? parts[i + 2] : undefined;
    i += twoPaths ? 3 : 2;
    const path = twoPaths ? second : first;
    if (path === undefined || first === undefined) break;
    if (letter === 'R') entries.push({ status: 'renamed', path, oldPath: first });
    else if (letter === 'A' || letter === 'C') entries.push({ status: 'added', path, oldPath: null });
    else if (letter === 'D') entries.push({ status: 'deleted', path, oldPath: null });
    else entries.push({ status: 'modified', path, oldPath: null });
  }
  return entries;
}

function parsePatch(patchText: string): PatchSection[] {
  const lines = patchText.split('\n');
  const sections: PatchSection[] = [];
  let current: PatchSection | null = null;
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (line.startsWith('diff --git ')) {
      current = { header: line, binary: false, hunks: [] };
      sections.push(current);
      i += 1;
      continue;
    }
    const match = current !== null && line.startsWith('@@ ') ? HUNK_HEADER.exec(line) : null;
    if (current === null || match === null) {
      if (current !== null && (line.startsWith('Binary files ') || line === 'GIT binary patch')) current.binary = true;
      i += 1;
      continue;
    }

    const oldStart = Number(match[1]);
    const oldLines = match[2] === undefined ? 1 : Number(match[2]);
    const newStart = Number(match[3]);
    const newLines = match[4] === undefined ? 1 : Number(match[4]);
    const hunk: PatchHunk = { header: line, oldStart, oldLines, newStart, newLines, section: match[5] ?? '', lines: [], body: [] };
    // The body is read by the counts in the header, so a changed line whose text looks like a
    // header ("-diff --git …", "+@@ …") can never end the hunk early.
    let oldLeft = oldLines;
    let newLeft = newLines;
    let oldNo = oldStart;
    let newNo = newStart;
    i += 1;
    while (i < lines.length) {
      const raw = lines[i];
      const marker = raw.charAt(0);
      if (marker === '\\') {
        const last = hunk.lines[hunk.lines.length - 1];
        if (last !== undefined) last.noEol = true;
      } else if (oldLeft <= 0 && newLeft <= 0) {
        break;
      } else if (marker === '+') {
        hunk.lines.push({ marker: '+', text: raw.slice(1), oldNo: null, newNo });
        newNo += 1;
        newLeft -= 1;
      } else if (marker === '-') {
        hunk.lines.push({ marker: '-', text: raw.slice(1), oldNo, newNo: null });
        oldNo += 1;
        oldLeft -= 1;
      } else if (marker === ' ' || (raw === '' && i < lines.length - 1)) {
        // An empty line is a blank context line printed under diff.suppressBlankEmpty.
        hunk.lines.push({ marker: ' ', text: raw.slice(1), oldNo, newNo });
        oldNo += 1;
        newNo += 1;
        oldLeft -= 1;
        newLeft -= 1;
      } else {
        break;
      }
      hunk.body.push(raw);
      i += 1;
    }
    current.hunks.push(hunk);
  }
  return sections;
}

function hunkId(path: string, header: string, body: string[]): string {
  return createHash('sha1').update(`${path}\n${header}\n${body.join('\n')}`).digest('hex').slice(0, 12);
}

/**
 * Builds the model from the output of the two commands in `loadDiff`. Pure.
 * `patchText` is the unified diff, `rawZ` the `--raw -z` listing of the same comparison.
 */
export function parseDiff(patchText: string, rawZ: string, base: Sha, head: Sha): DiffModel {
  const entries = parseRaw(rawZ);
  const sections = parsePatch(patchText);
  const files: DiffFile[] = [];
  let next = 0;
  let ref = 0;
  for (const entry of entries) {
    // One section per entry, in the same order. A type change (file to symlink) is the one case
    // git prints as two sections, a delete and a create, under the same "diff --git" line.
    const own: PatchSection[] = [];
    if (next < sections.length) {
      own.push(sections[next]);
      next += 1;
      while (next < sections.length && sections[next].header === own[0].header) {
        own.push(sections[next]);
        next += 1;
      }
    }
    const hunks: Hunk[] = [];
    let additions = 0;
    let deletions = 0;
    for (const section of own) {
      for (const h of section.hunks) {
        ref += 1;
        for (const l of h.lines) {
          if (l.marker === '+') additions += 1;
          else if (l.marker === '-') deletions += 1;
        }
        hunks.push({
          id: hunkId(entry.path, h.header, h.body),
          ref: `H${ref}`,
          header: h.header,
          oldStart: h.oldStart, oldLines: h.oldLines, newStart: h.newStart, newLines: h.newLines,
          section: h.section,
          lines: h.lines,
        });
      }
    }
    files.push({
      path: entry.path,
      oldPath: entry.oldPath,
      status: entry.status,
      binary: own.some((s) => s.binary),
      isLock: isLockfile(entry.path),
      additions,
      deletions,
      hunks,
    });
  }
  return { base, head, files };
}

const SHA = /^[0-9a-f]{40}$/;

/** The arguments both `git diff` calls share, so the patch and the raw listing describe the same comparison. */
const DIFF_COMMON: readonly string[] = ['--no-color', '--no-ext-diff', '--no-textconv', '-M'];

export async function loadDiff(repoRoot: string, base: Sha, head: Sha): Promise<DiffModel> {
  if (!SHA.test(base) || !SHA.test(head)) throw new Error('loadDiff needs two full commit ids');
  const [patch, raw] = await Promise.all([
    runGit(
      ['diff', ...DIFF_COMMON, '--unified=3', '--inter-hunk-context=0', '--full-index',
        '--src-prefix=a/', '--dst-prefix=b/', '--no-relative', base, head, '--'],
      { cwd: repoRoot, maxBytes: 64 * MB },
    ),
    runGit(['diff', '--raw', '-z', ...DIFF_COMMON, '--no-relative', base, head, '--'], { cwd: repoRoot, maxBytes: 32 * MB }),
  ]);
  return parseDiff(patch.stdout.toString('utf8'), raw.stdout.toString('utf8'), base, head);
}
