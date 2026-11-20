// The three row kinds of the diff buffer and the bar that sticks above them. Each row is a memo
// component over plain values: moving the cursor re-renders two rows, scrolling only the rows
// that enter. Columns line up across kinds: marks 16 px, two number gutters, sign 16 px, text.

import { memo } from 'react';
import { isCountable } from '../../shared/coverage';
import type { DiffFile, DiffLine, FileStatus } from '../../shared/types';
import { highlightDiffLine } from './highlight';
import { escapeHtml, markHtml } from './html';
import { compileSearch, findInText } from './rows';

export const STATUS_LETTER: Record<FileStatus, string> = { added: 'A', modified: 'M', deleted: 'D', renamed: 'R' };

/** Why a file is outside the coverage totals, or null when it counts. */
function exclusionOf(file: DiffFile): string | null {
  if (file.isLock) return 'lockfile';
  if (file.status === 'deleted') return 'deleted';
  if (file.binary) return 'binary';
  return null;
}

const flag = (on: boolean): 'true' | undefined => (on ? 'true' : undefined);

/** Plain text with the search matches in it marked. */
function Marked({ text, query, currentCol }: { text: string; query: string; currentCol: number }) {
  const pattern = compileSearch(query);
  const hits = pattern ? findInText(text, pattern) : [];
  if (hits.length === 0) return <span className="rv-text">{text}</span>;
  return <span className="rv-text" dangerouslySetInnerHTML={{ __html: markHtml(escapeHtml(text), hits, currentCol) }} />;
}

interface FileMetaProps { file: DiffFile; seen: number; lines: number; notes: number }

/** The right-hand figures of a file: notes, +/-, and its coverage bar or why it has none. */
function FileMeta({ file, seen, lines, notes }: FileMetaProps) {
  const excluded = exclusionOf(file);
  return (
    <span className="rv-meta">
      {notes > 0 && <span className="rv-note-count">{notes === 1 ? '1 note' : `${notes} notes`}</span>}
      <span className="rv-stat" data-sign="+">
        +{file.additions}
      </span>
      <span className="rv-stat" data-sign="-">
        −{file.deletions}
      </span>
      {excluded !== null && <span className="rv-tag">{excluded} · not counted</span>}
      {excluded === null && lines === 0 && <span className="rv-tag">no changed lines</span>}
      {excluded === null && lines > 0 && (
        <>
          <span className="rv-bar" aria-hidden="true">
            <i style={{ width: `${(seen / lines) * 100}%` }} />
          </span>
          <span className="rv-cov" data-read={flag(seen === lines)}>
            {seen}/{lines}
          </span>
        </>
      )}
    </span>
  );
}

export interface FileRowProps extends FileMetaProps {
  /** 1-based place of the file in the diff. */
  index: number;
  collapsed: boolean;
  cursor: boolean;
  query: string;
  currentCol: number;
}

export const FileRow = memo(function FileRow({ file, index, collapsed, cursor, seen, lines, notes, query, currentCol }: FileRowProps) {
  return (
    <div
      className="rv-row rv-file"
      data-testid="row"
      data-kind="file"
      data-path={file.path}
      data-status={file.status}
      data-collapsed={flag(collapsed)}
      data-counted={isCountable(file) ? 'true' : 'false'}
      data-cursor={flag(cursor)}
    >
      <span className="rv-marks" aria-hidden="true" />
      <span className="rv-ref">{String(index).padStart(2, '0')}</span>
      <span className="rv-sign" aria-hidden="true">
        {file.hunks.length === 0 ? '' : collapsed ? '▸' : '▾'}
      </span>
      <span className="rv-code">
        <span className="rv-status" data-status={file.status}>
          {STATUS_LETTER[file.status]}
        </span>
        <Marked text={file.path} query={query} currentCol={currentCol} />
        {file.oldPath !== null && file.oldPath !== file.path && <span className="rv-from">from {file.oldPath}</span>}
      </span>
      <FileMeta file={file} seen={seen} lines={lines} notes={notes} />
    </div>
  );
});

export interface HunkRowProps {
  path: string;
  hunkId: string;
  hunkRef: string;
  header: string;
  cursor: boolean;
  /** False for hunks of files outside the coverage totals: no figures are shown. */
  counted: boolean;
  seen: number;
  lines: number;
  marked: boolean;
  noted: boolean;
  query: string;
  currentCol: number;
}

export const HunkRow = memo(function HunkRow(p: HunkRowProps) {
  return (
    <div
      className="rv-row rv-hunk"
      data-testid="row"
      data-kind="hunk"
      data-path={p.path}
      data-hunk={p.hunkId}
      data-hunk-ref={p.hunkRef}
      data-cursor={flag(p.cursor)}
      data-marked={flag(p.marked)}
      data-read={flag(p.counted && p.lines > 0 && p.seen === p.lines)}
      data-noted={flag(p.noted)}
    >
      <span className="rv-marks" aria-hidden="true" />
      <span className="rv-ref">{p.hunkRef}</span>
      <span className="rv-sign" aria-hidden="true" />
      <span className="rv-code">
        <Marked text={p.header} query={p.query} currentCol={p.currentCol} />
      </span>
      {p.counted && p.lines > 0 && (
        <span className="rv-meta">
          {p.marked && <span className="rv-tag">marked read</span>}
          <span className="rv-cov" data-read={flag(p.seen === p.lines)} data-testid="hunk-coverage">
            {p.seen}/{p.lines}
          </span>
        </span>
      )}
    </div>
  );
});

export interface LineRowProps {
  path: string;
  hunkId: string;
  lineIdx: number;
  line: DiffLine;
  language: string | null;
  cursor: boolean;
  seen: boolean;
  noted: boolean;
  /** Inside the excerpt a jump from the walkthrough points at. */
  emphasised: boolean;
  query: string;
  currentCol: number;
}

export const LineRow = memo(function LineRow(p: LineRowProps) {
  let html = highlightDiffLine(p.line, p.language);
  const pattern = compileSearch(p.query);
  if (pattern) {
    const hits = findInText(p.line.text, pattern);
    if (hits.length > 0) html = markHtml(html, hits, p.currentCol);
  }
  return (
    <div
      className="rv-row rv-line"
      data-testid="row"
      data-kind="line"
      data-marker={p.line.marker}
      data-path={p.path}
      data-hunk={p.hunkId}
      data-line-idx={p.lineIdx}
      data-cursor={flag(p.cursor)}
      data-seen={flag(p.seen)}
      data-noted={flag(p.noted)}
      data-emph={flag(p.emphasised)}
    >
      <span className="rv-marks" aria-hidden="true" />
      <span className="rv-num">{p.line.oldNo}</span>
      <span className="rv-num">{p.line.newNo}</span>
      <span className="rv-sign" aria-hidden="true">
        {p.line.marker}
      </span>
      <span className="rv-code">
        <span className="rv-text" dangerouslySetInnerHTML={{ __html: html }} />
        {p.line.noEol && <span className="rv-eol">no newline at end of file</span>}
      </span>
    </div>
  );
});

export interface FileHeaderProps extends FileMetaProps {
  index: number;
  total: number;
}

/** The 32 px bar above the rows: the file the top row belongs to, with its figures. */
export function FileHeader({ file, index, total, seen, lines, notes }: FileHeaderProps) {
  return (
    <header className="rv-head" data-testid="sticky-header" data-path={file.path}>
      <span className="rv-head-index eyebrow">
        {String(index).padStart(2, '0')}/{String(total).padStart(2, '0')}
      </span>
      <span className="rv-head-path">
        <span className="rv-status" data-status={file.status}>
          {STATUS_LETTER[file.status]}
        </span>
        <span className="truncate">{file.path}</span>
        {file.oldPath !== null && file.oldPath !== file.path && <span className="rv-from truncate">from {file.oldPath}</span>}
      </span>
      <FileMeta file={file} seen={seen} lines={lines} notes={notes} />
    </header>
  );
}
