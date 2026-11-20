// A whole file at head, opened from the fuzzy jump or from grep. Same view, motions and search as
// the diff; lines this change added carry a gutter mark. It is mounted only while open, which is
// what makes the `file` key scope replace `review`. Nothing here counts toward coverage.

import { memo, useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import type { FileContent } from '../../shared/ipc';
import type { DiffFile, HunkId } from '../../shared/types';
import { useBindings } from '../keys';
import { emr, errorMessage } from '../state/emr';
import { useStore } from '../state/store';
import { Buffer, type BufferMetrics } from './Buffer';
import { highlightLine, languageFor } from './highlight';
import { markHtml } from './html';
import {
  COLUMN_STEP, columnFor, compileSearch, findInText, halfPageDown, halfPageUp, lineDown, lineUp, numberGutterWidth,
  seekBackward, seekForward, toBottom,
} from './rows';
import { SearchBar, useSearch } from './search';

export interface OpenFile {
  path: string;
  /** 1-based line to start on, or null for the top. */
  line: number | null;
  /** Changes on every opening, so opening the same file again starts a new buffer. */
  key: number;
}

/** A file as the buffer shows it. `html` fills in as rows are first shown. */
export interface LoadedFile {
  lines: string[];
  html: (string | undefined)[];
  language: string | null;
  binary: boolean;
  truncated: boolean;
  longest: number;
}

function loadFile(path: string, content: FileContent): LoadedFile {
  const lines = content.binary ? [] : content.text.split('\n');
  if (lines.length > 1 && lines[lines.length - 1] === '') lines.pop(); // the final newline ends a line, it does not start one
  let longest = 0;
  for (const line of lines) if (line.length > longest) longest = line.length;
  return {
    lines,
    html: new Array<string | undefined>(lines.length),
    language: languageFor(path),
    binary: content.binary,
    truncated: content.truncated,
    longest,
  };
}

interface TextRowProps {
  index: number;
  file: LoadedFile;
  cursor: boolean;
  changed: boolean;
  query: string;
  currentCol: number;
}

const TextRow = memo(function TextRow({ index, file, cursor, changed, query, currentCol }: TextRowProps) {
  const text = file.lines[index];
  let html = file.html[index];
  if (html === undefined) {
    html = highlightLine(text, file.language);
    file.html[index] = html;
  }
  const pattern = compileSearch(query);
  if (pattern) {
    const hits = findInText(text, pattern);
    if (hits.length > 0) html = markHtml(html, hits, currentCol);
  }
  return (
    <div
      className="rv-row rv-line"
      data-testid="file-row"
      data-line={index + 1}
      data-cursor={cursor ? 'true' : undefined}
      data-changed={changed ? 'true' : undefined}
    >
      <span className="rv-marks" aria-hidden="true" />
      <span className="rv-num">{index + 1}</span>
      <span className="rv-sign" aria-hidden="true">
        {changed ? '+' : ''}
      </span>
      <span className="rv-code">
        <span className="rv-text" dangerouslySetInnerHTML={{ __html: html }} />
      </span>
    </div>
  );
});

export interface FileBufferProps {
  sessionId: string;
  file: OpenFile;
  /** The file's entry in the diff, when this change touches it. */
  diffFile: DiffFile | undefined;
  /** Files already read this session, by path. */
  cache: Map<string, LoadedFile>;
  /** Review is the mode on screen. */
  active: boolean;
  searching: boolean;
  onClose: () => void;
  onJumpToDiff: (hunkId: HunkId, lineIdx: number) => void;
  onFuzzy: () => void;
  onGrep: () => void;
  onNotes: () => void;
}

export function FileBuffer({ sessionId, file, diffFile, cache, active, searching, onClose, onJumpToDiff, onFuzzy, onGrep, onNotes }: FileBufferProps) {
  const { path } = file;
  const [loaded, setLoaded] = useState<LoadedFile | null>(() => cache.get(path) ?? null);
  const [error, setError] = useState<string | null>(null);
  const [cursor, setCursor] = useState(file.line !== null ? Math.max(file.line - 1, 0) : 0);
  const [centerKey, setCenterKey] = useState(0);
  const [col, setCol] = useState(0);
  const metrics = useRef<BufferMetrics>({ rows: 30, cols: 120 });

  useEffect(() => {
    if (loaded) return undefined;
    let live = true;
    emr.readFile(sessionId, path, 'head').then(
      (content) => {
        const parsed = loadFile(path, content);
        cache.set(path, parsed);
        if (live) setLoaded(parsed);
      },
      (err: unknown) => {
        if (live) setError(errorMessage(err));
      },
    );
    return () => {
      live = false;
    };
  }, [loaded, sessionId, path, cache]);

  // Opened at a line (from grep): centre it once the rows exist.
  useEffect(() => {
    if (loaded && file.line !== null) setCenterKey(1);
  }, [loaded, file.line]);

  const count = loaded ? loaded.lines.length : 0;
  const at = Math.min(cursor, Math.max(count - 1, 0));
  const numWidth = numberGutterWidth(count);

  /** New-side line numbers this change added, with their place in the diff. */
  const changed = useMemo(() => {
    const byLine = new Map<number, { hunkId: HunkId; lineIdx: number }>();
    for (const hunk of diffFile?.hunks ?? []) {
      hunk.lines.forEach((line, lineIdx) => {
        if (line.marker === '+' && line.newNo !== null) byLine.set(line.newNo, { hunkId: hunk.id, lineIdx });
      });
    }
    return byLine;
  }, [diffFile]);
  const inDiff = changed.get(at + 1);

  const textAt = useCallback((row: number) => loaded?.lines[row] ?? '', [loaded]);
  const search = useSearch({
    count,
    textAt,
    cursor: at,
    moveTo: (match) => {
      setCursor(match.row);
      setCol((current) => columnFor(current, match.col, match.len, metrics.current.cols));
    },
    restore: setCursor,
  });

  const move = (motion: (count: number, cursor: number) => number) => (): void =>
    setCursor((current) => motion(count, Math.min(current, Math.max(count - 1, 0))));
  const startsChange = (row: number): boolean => changed.has(row + 1) && !changed.has(row);
  const maxCol = Math.max(0, (loaded?.longest ?? 0) - COLUMN_STEP);

  useBindings('file', {
    j: move(lineDown),
    k: move(lineUp),
    'g g': move(() => 0),
    G: move(toBottom),
    'Ctrl-d': move((n, c) => halfPageDown(n, c, metrics.current.rows)),
    'Ctrl-u': move((n, c) => halfPageUp(n, c, metrics.current.rows)),
    '] c': move((n, c) => seekForward(n, c, startsChange)),
    '[ c': move((n, c) => seekBackward(n, c, startsChange)),
    '/': search.begin,
    n: () => search.step(1),
    N: () => search.step(-1),
    'z l': () => setCol((current) => Math.min(current + COLUMN_STEP, maxCol)),
    'z h': () => setCol((current) => Math.max(current - COLUMN_STEP, 0)),
    '0': () => setCol(0),
    Enter: () => {
      if (inDiff) onJumpToDiff(inDiff.hunkId, inDiff.lineIdx);
      else useStore.getState().showToast(diffFile ? 'This line is not changed in the diff' : 'This file is not part of the diff');
    },
    Escape: onClose,
    q: onClose,
    'Space f': onFuzzy,
    'Ctrl-p': onFuzzy,
    'Space g': onGrep,
    'Space n': onNotes,
  });

  useEffect(() => {
    if (!active) return;
    useStore.getState().setStatus({
      position: count > 0 ? `${path} · line ${at + 1}/${count}` : path,
      hint: `${inDiff ? 'Enter this line in the diff   ' : ''}]c next change   / search   Esc back to the diff`,
    });
  }, [active, path, at, count, inDiff]);

  let notice: string | null = null;
  if (error !== null) notice = `Could not read this file: ${error}`;
  else if (!loaded) notice = 'Reading the file…';
  else if (loaded.binary) notice = 'This is a binary file. There is no text to show.';

  return (
    <>
      <div
        className="rv-pane"
        style={{ '--rv-num': `${numWidth}px`, '--rv-gutter': `${numWidth}px` } as CSSProperties}
        data-testid="file-buffer"
        data-path={path}
        data-state={error !== null ? 'error' : loaded ? 'ready' : 'loading'}
      >
        <header className="rv-head">
          <span className="rv-head-index eyebrow">Head</span>
          <span className="rv-head-path">
            <span className="truncate">{path}</span>
          </span>
          <span className="rv-meta">
            <span className="rv-tag">{diffFile ? `${changed.size} lines added by this change` : 'not part of this change'}</span>
            {loaded && !loaded.binary && <span className="rv-figure">{count === 1 ? '1 line' : `${count} lines`}</span>}
            <span className="muted">
              <span className="kbd">Esc</span> back to the diff
            </span>
          </span>
        </header>
        {loaded?.truncated && (
          <p className="rv-banner" data-testid="file-truncated">
            This file is larger than 2 MB. Only its first 2 MB are shown.
          </p>
        )}
        {notice !== null ? (
          <p className={error !== null ? 'rv-notice rv-error' : 'rv-notice'} data-testid="file-notice">
            {notice}
          </p>
        ) : (
          <Buffer
            count={count}
            cursor={at}
            centerKey={centerKey}
            col={col}
            gutterPx={32 + numWidth}
            metrics={metrics}
            label={`${path} at head`}
            testId="file-rows"
            renderRow={(index) => (
              <TextRow
                key={index}
                index={index}
                file={loaded as LoadedFile}
                cursor={index === at}
                changed={changed.has(index + 1)}
                query={search.query}
                currentCol={index === at ? search.currentCol : -1}
              />
            )}
          />
        )}
      </div>
      {searching && <SearchBar search={search} scope={path} />}
    </>
  );
}
