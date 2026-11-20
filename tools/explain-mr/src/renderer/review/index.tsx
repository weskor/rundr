// Mode 2, Review: the diff as one keyboard-driven buffer.
//
// Layout: a 288 px rail (files, walkthrough steps) and the main column: the diff buffer, or a
// file at head on top of it; under them the note strip, the search bar or the note composer.
// The notes list, the fuzzy file jump and grep are sheets over the whole window.
//
// State: the buffer is `rows` (rows.ts) plus a cursor index; both live in one state value so a
// fold and the cursor move it causes land together. Every motion is a pure function applied in
// a state updater. Coverage, notes, mode and overlays are the store's.
//
// data-testid: review-root, diff-buffer, sticky-header, row (data-kind, data-path, data-hunk,
// data-line-idx, data-cursor, data-seen), hunk-coverage, rail-file, rail-step, rail-bar,
// rail-notes, search-input, search-count, composer, composer-input, composer-save,
// composer-cancel, notes-list, note-item, fuzzy-picker, fuzzy-input, fuzzy-item, grep-panel,
// grep-input, grep-item, grep-file, grep-summary, file-buffer (data-path), file-row, note-strip.

import './review.css';

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { isCountable } from '../../shared/coverage';
import { anchorText, noteAnchor, noteQuote } from '../../shared/notesExport';
import type { DiffModel, Hunk, HunkId, Note, SessionData, Step } from '../../shared/types';
import { useBindings, type Bindings } from '../keys';
import { useCoverageSummary, useStore, type ReviewTarget } from '../state/store';
import { Buffer, type BufferMetrics } from './Buffer';
import { Composer, type ComposeTarget } from './Composer';
import { FileHeader, FileRow, HunkRow, LineRow } from './DiffRows';
import { seenSet } from './dwell';
import { DwellWatch } from './dwellWatch';
import { FileBuffer, type LoadedFile, type OpenFile } from './FileBuffer';
import { FuzzyPicker, type FilesCache } from './FuzzyPicker';
import { EMPTY_GREP, GrepPanel, type GrepState } from './GrepPanel';
import { languageFor } from './highlight';
import { NotesList } from './NotesList';
import { Rail } from './Rail';
import {
  buildRows, COLUMN_STEP, columnFor, fileRowOf, findRow, halfPageDown, halfPageUp, hunkOffsets, initialCollapsed, lineDown,
  lineUp, locateHunk, maxLineNo, nextFile, nextHunk, numberGutterWidth, ownerStep, positionText, prevFile, prevHunk, rowText,
  toBottom, type Row,
} from './rows';
import { SearchBar, useSearch } from './search';

/** How long the excerpt of a jump from the walkthrough stays emphasised. */
const EMPHASIS_MS = 1600;
const NO_STEPS: readonly Step[] = [];

interface ViewState {
  collapsed: ReadonlySet<string>;
  rows: Row[];
  cursor: number;
  /** Raised to centre the cursor row: a jump, not a motion. */
  centerKey: number;
}

interface Emphasis { hunkId: HunkId; from: number; to: number }

interface HunkNotes { hunk: Note | undefined; lines: Map<number, Note> }
interface NoteIndex { byHunk: Map<HunkId, HunkNotes>; byPath: Map<string, number> }

/** Notes by place. A line or hunk shows its first note; the notes list shows them all. */
function indexNotes(notes: readonly Note[]): NoteIndex {
  const byHunk = new Map<HunkId, HunkNotes>();
  const byPath = new Map<string, number>();
  for (const note of notes) {
    byPath.set(note.path, (byPath.get(note.path) ?? 0) + 1);
    let entry = byHunk.get(note.hunkId);
    if (!entry) {
      entry = { hunk: undefined, lines: new Map() };
      byHunk.set(note.hunkId, entry);
    }
    if (note.scope === 'hunk' || note.lineIdx === null) entry.hunk ??= note;
    else if (!entry.lines.has(note.lineIdx)) entry.lines.set(note.lineIdx, note);
  }
  return { byHunk, byPath };
}

function hintFor(row: Row | undefined, searched: boolean): string {
  const tail = searched ? 'n/N next match   ? help' : '/ search   ? help';
  if (!row) return '? help';
  if (row.kind === 'file') return `Enter fold   ] next file   M mark file read   ${tail}`;
  if (row.kind === 'hunk') return `]c next hunk   m mark read   C note   ${tail}`;
  return `j/k move   ]c next hunk   m mark read   c note   ${tail}`;
}

function NoteStrip({ note, hunk }: { note: Note; hunk: Hunk }) {
  return (
    <aside className="rv-dock rv-note-strip" aria-label="Note here" data-testid="note-strip" data-note-id={note.id}>
      <div className="rv-note-head">
        <span className="eyebrow">Note</span>
        <span className="rv-anchor">{anchorText(noteAnchor(note, hunk))}</span>
        <span className="rv-grow" />
        <span className="muted">
          <span className="kbd">{note.scope === 'line' ? 'c' : 'C'}</span> edit
        </span>
      </div>
      <p className="rv-note-body">{note.body}</p>
    </aside>
  );
}

// A change that is opened again arrives as a new diff object: Review starts over for it.
const diffKeys = new WeakMap<DiffModel, number>();
let diffCount = 0;

export function Review() {
  const data = useStore((s) => s.data);
  if (!data) return null;
  let key = diffKeys.get(data.diff);
  if (key === undefined) {
    key = ++diffCount;
    diffKeys.set(data.diff, key);
  }
  return <ReviewSession key={key} data={data} />;
}

function ReviewSession({ data }: { data: SessionData }) {
  const { diff } = data;
  const steps = data.walkthrough?.steps ?? NO_STEPS;
  const mode = useStore((s) => s.mode);
  const overlay = useStore((s) => s.overlay);
  const coverage = useStore((s) => s.coverage);
  const notes = useStore((s) => s.notes);
  const reviewTarget = useStore((s) => s.reviewTarget);
  const summary = useCoverageSummary();
  const { openOverlay, closeOverlay, showToast } = useStore.getState();

  const [view, setView] = useState<ViewState>(() => {
    const collapsed = initialCollapsed(diff);
    return { collapsed, rows: buildRows(diff, collapsed), cursor: 0, centerKey: 0 };
  });
  const [col, setCol] = useState(0);
  const [emphasis, setEmphasis] = useState<Emphasis | null>(null);
  const [file, setFile] = useState<OpenFile | null>(null);
  const [composing, setComposing] = useState<ComposeTarget | null>(null);
  const [grep, setGrep] = useState<GrepState>(EMPTY_GREP);
  const [fileCache] = useState(() => new Map<string, LoadedFile>());
  const [filesCache] = useState<FilesCache>(() => ({ promise: null }));
  const [watch] = useState(() => new DwellWatch(diff, data.dwellMs.line));
  const metrics = useRef<BufferMetrics>({ rows: 30, cols: 120 });
  const opened = useRef(0);
  const handledTarget = useRef<ReviewTarget | null>(null);

  const { rows, cursor } = view;
  const row = rows[cursor] as Row | undefined;
  const fileOpen = file !== null;

  const languages = useMemo(() => diff.files.map((entry) => languageFor(entry.path)), [diff]);
  const offsets = useMemo(() => hunkOffsets(diff), [diff]);
  const numWidth = useMemo(() => numberGutterWidth(maxLineNo(diff.files)), [diff]);
  const maxCol = useMemo(() => {
    let longest = 0;
    for (const entry of diff.files) {
      for (const hunk of entry.hunks) for (const line of hunk.lines) if (line.text.length > longest) longest = line.text.length;
    }
    return Math.max(0, longest - COLUMN_STEP);
  }, [diff]);
  const noteIndex = useMemo(() => indexNotes(notes.notes), [notes]);

  // -------------------------------------------------------------------------------------------
  // Cursor

  const move = (motion: (rows: readonly Row[], cursor: number) => number) => (): void =>
    setView((v) => {
      const next = motion(v.rows, v.cursor);
      return next === v.cursor ? v : { ...v, cursor: next };
    });

  /** Folds or unfolds the file under the cursor; the cursor ends on its file row. */
  function toggleFold(onFileRowOnly: boolean): void {
    setView((v) => {
      const at = v.rows[v.cursor] as Row | undefined;
      if (!at || (onFileRowOnly && at.kind !== 'file')) return v;
      const { path, hunks } = diff.files[at.fileIdx];
      if (hunks.length === 0) return v;
      const collapsed = new Set(v.collapsed);
      if (!collapsed.delete(path)) collapsed.add(path);
      const next = buildRows(diff, collapsed);
      return { ...v, collapsed, rows: next, cursor: fileRowOf(next, at.fileIdx) };
    });
  }

  /** Puts the cursor on a place in the diff, unfolding its file, and centres it. */
  const reveal = useCallback(
    (hunkId: HunkId, lineIdx: number | null): void => {
      setView((v) => {
        const at = locateHunk(diff, hunkId);
        if (!at) return v;
        const { path } = diff.files[at.fileIdx];
        let { collapsed, rows: next } = v;
        if (collapsed.has(path)) {
          const unfolded = new Set(collapsed);
          unfolded.delete(path);
          collapsed = unfolded;
          next = buildRows(diff, unfolded);
        }
        return { collapsed, rows: next, cursor: Math.max(findRow(next, diff, hunkId, lineIdx), 0), centerKey: v.centerKey + 1 };
      });
    },
    [diff],
  );

  const textAt = useCallback((index: number) => rowText(diff, rows[index]), [diff, rows]);
  const search = useSearch({
    count: rows.length,
    textAt,
    cursor,
    moveTo: (match) => {
      setView((v) => ({ ...v, cursor: Math.min(match.row, Math.max(v.rows.length - 1, 0)) }));
      // File and hunk rows do not scroll sideways: only a match in code can be off screen.
      if (rows[match.row].kind === 'line') setCol((current) => columnFor(current, match.col, match.len, metrics.current.cols));
    },
    restore: (index) => setView((v) => (v.cursor === index ? v : { ...v, cursor: Math.min(index, Math.max(v.rows.length - 1, 0)) })),
  });

  // -------------------------------------------------------------------------------------------
  // Coverage

  useLayoutEffect(() => {
    watch.rows = rows;
    watch.fileOpen = fileOpen;
  });
  useEffect(() => {
    watch.refresh();
  }, [watch, rows, coverage, mode, overlay, fileOpen]);
  useEffect(() => {
    window.addEventListener('focus', watch.refresh);
    window.addEventListener('blur', watch.refresh);
    return () => {
      window.removeEventListener('focus', watch.refresh);
      window.removeEventListener('blur', watch.refresh);
      watch.stop();
    };
  }, [watch]);
  const onViewport = useCallback(
    (first: number, last: number): void => {
      watch.first = first;
      watch.last = last;
      watch.refresh();
    },
    [watch],
  );

  function toggleRead(wholeFile: boolean): void {
    if (!row) return;
    const target = diff.files[row.fileIdx];
    if (!isCountable(target)) {
      showToast(`${target.path} is not counted toward coverage`);
      return;
    }
    const { toggleMarked } = useStore.getState();
    if (wholeFile || row.kind === 'file') toggleMarked(target.hunks.map((hunk) => hunk.id));
    else toggleMarked([target.hunks[row.hunkIdx].id]);
  }

  // -------------------------------------------------------------------------------------------
  // Jumps in: from the walkthrough, from a note, from a file buffer

  useEffect(() => {
    if (!reviewTarget || reviewTarget === handledTarget.current) return;
    handledTarget.current = reviewTarget;
    const { hunkId, lineIdx } = reviewTarget;
    setFile(null);
    reveal(hunkId, lineIdx);
    // The excerpt to point at: the step on screen in Walkthrough when it holds this line, else
    // the step that owns it, else the line alone.
    let range = { from: lineIdx, to: lineIdx };
    for (const index of [useStore.getState().walk.step, ownerStep(steps, hunkId, lineIdx)]) {
      const step = steps[index] as Step | undefined;
      if (!step || step.hunkId !== hunkId || lineIdx < step.lineStart || lineIdx > step.lineEnd) continue;
      range = { from: step.lineStart, to: step.lineEnd };
      break;
    }
    setEmphasis({ hunkId, ...range });
  }, [reviewTarget, reveal, steps]);

  useEffect(() => {
    if (!emphasis) return undefined;
    const timer = setTimeout(() => setEmphasis(null), EMPHASIS_MS);
    return () => clearTimeout(timer);
  }, [emphasis]);

  const openFile = useCallback((path: string, line: number | null): void => {
    opened.current += 1;
    setFile({ path, line, key: opened.current });
    useStore.getState().closeOverlay();
  }, []);
  const openFileAtTop = useCallback((path: string): void => openFile(path, null), [openFile]);
  const closeFile = useCallback((): void => setFile(null), []);
  const jumpToDiff = useCallback(
    (hunkId: HunkId, lineIdx: number | null): void => {
      setFile(null);
      reveal(hunkId, lineIdx);
    },
    [reveal],
  );

  const onRailFile = useCallback((fileIdx: number): void => {
    setFile(null);
    setView((v) => {
      const at = fileRowOf(v.rows, fileIdx);
      return at === -1 || at === v.cursor ? v : { ...v, cursor: at };
    });
  }, []);
  const onRailStep = useCallback((index: number): void => {
    const store = useStore.getState();
    store.gotoStep(index, 'manual');
    store.setMode('walkthrough');
  }, []);

  /** `w`: the walkthrough step that owns the place under the cursor. */
  function backToWalkthrough(): void {
    if (steps.length === 0) {
      showToast('This change has no walkthrough yet');
      return;
    }
    let index = -1;
    if (row && row.kind !== 'file') {
      index = ownerStep(steps, diff.files[row.fileIdx].hunks[row.hunkIdx].id, row.kind === 'line' ? row.lineIdx : null);
    } else if (row) {
      const ids = new Set(diff.files[row.fileIdx].hunks.map((hunk) => hunk.id));
      index = steps.findIndex((step) => ids.has(step.hunkId));
    }
    if (index === -1) showToast('No walkthrough step covers this place');
    else onRailStep(index);
  }

  // -------------------------------------------------------------------------------------------
  // Notes

  /** `c` and `C`: a note on the cursor's line or hunk; an existing one opens for editing. */
  function startNote(scope: 'line' | 'hunk'): void {
    if (!row || row.kind === 'file') {
      showToast('Put the cursor on a line or a hunk to write a note');
      return;
    }
    const { path } = diff.files[row.fileIdx];
    const hunk = diff.files[row.fileIdx].hunks[row.hunkIdx];
    const here = noteIndex.byHunk.get(hunk.id);
    let existing = here?.hunk;
    let draft: NonNullable<ComposeTarget['draft']> = {
      hunkId: hunk.id, path, scope: 'hunk', lineIdx: null, oldNo: null, newNo: null, quote: null,
    };
    if (scope === 'line' && row.kind === 'line') {
      const line = hunk.lines[row.lineIdx];
      existing = here?.lines.get(row.lineIdx);
      draft = {
        hunkId: hunk.id, path, scope: 'line', lineIdx: row.lineIdx, oldNo: line.oldNo, newNo: line.newNo,
        quote: line.marker + line.text,
      };
    }
    setComposing({
      noteId: existing?.id ?? null,
      draft,
      initial: existing?.body ?? '',
      anchor: anchorText(noteAnchor(draft, hunk)),
      quote: noteQuote(draft, hunk),
    });
    openOverlay('composer');
  }

  function editNote(note: Note, hunk: Hunk | undefined): void {
    if (hunk) jumpToDiff(note.hunkId, note.scope === 'line' ? note.lineIdx : null);
    setComposing({ noteId: note.id, draft: null, initial: note.body, anchor: anchorText(noteAnchor(note, hunk)), quote: noteQuote(note, hunk) });
    openOverlay('composer');
  }

  function jumpToNote(note: Note): void {
    closeOverlay();
    jumpToDiff(note.hunkId, note.scope === 'line' ? note.lineIdx : null);
  }

  function saveNote(body: string): void {
    const text = body.trim();
    const store = useStore.getState();
    if (composing && composing.noteId !== null) {
      if (text === '') store.deleteNote(composing.noteId);
      else store.updateNote(composing.noteId, text);
    } else if (composing?.draft && text !== '') {
      store.addNote({ ...composing.draft, body: text });
    }
    setComposing(null);
    closeOverlay();
  }

  function cancelNote(): void {
    setComposing(null);
    closeOverlay();
  }

  // A composer overlay with nothing to compose (its target was dropped) closes itself.
  useEffect(() => {
    if (overlay === 'composer' && composing === null) useStore.getState().closeOverlay();
  }, [overlay, composing]);

  let cursorNote: Note | undefined;
  let cursorHunk: Hunk | undefined;
  if (row && row.kind !== 'file') {
    cursorHunk = diff.files[row.fileIdx].hunks[row.hunkIdx];
    const here = noteIndex.byHunk.get(cursorHunk.id);
    cursorNote = row.kind === 'line' ? here?.lines.get(row.lineIdx) : here?.hunk;
  }

  // -------------------------------------------------------------------------------------------
  // Keys and status

  const keys: Bindings = {
    j: move((all, at) => lineDown(all.length, at)),
    k: move((all, at) => lineUp(all.length, at)),
    'g g': move(() => 0),
    G: move((all) => toBottom(all.length)),
    'Ctrl-d': move((all, at) => halfPageDown(all.length, at, metrics.current.rows)),
    'Ctrl-u': move((all, at) => halfPageUp(all.length, at, metrics.current.rows)),
    '] c': move(nextHunk),
    '[ c': move(prevHunk),
    ']': move(nextFile),
    '[': move(prevFile),
    '/': search.begin,
    n: () => search.step(1),
    N: () => search.step(-1),
    m: () => toggleRead(false),
    M: () => toggleRead(true),
    c: () => startNote('line'),
    C: () => startNote('hunk'),
    Enter: () => toggleFold(true),
    'z a': () => toggleFold(false),
    'z l': () => setCol((current) => Math.min(current + COLUMN_STEP, maxCol)),
    'z h': () => setCol((current) => Math.max(current - COLUMN_STEP, 0)),
    '0': () => setCol(0),
    'Space n': () => openOverlay('notes'),
    'Space f': () => openOverlay('fuzzy'),
    'Ctrl-p': () => openOverlay('fuzzy'),
    'Space g': () => openOverlay('grep'),
    w: backToWalkthrough,
  };
  // The first key that lands in the diff buffer starts the dwell clock for this session.
  for (const [name, handler] of Object.entries(keys)) {
    keys[name] = (e) => {
      if (!watch.started) {
        watch.started = true;
        watch.refresh();
      }
      handler(e);
    };
  }
  useBindings('review', keys);

  const position = positionText(diff, row, offsets);
  const hint = hintFor(row, search.query !== '');
  useEffect(() => {
    // The store clears the status on every mode change; a file buffer writes its own.
    if (mode === 'review' && !fileOpen) useStore.getState().setStatus({ position, hint });
  }, [mode, fileOpen, position, hint]);

  // -------------------------------------------------------------------------------------------
  // Rows

  function renderRow(index: number): ReactNode {
    const at = rows[index];
    const entry = diff.files[at.fileIdx];
    const isCursor = index === cursor;
    const currentCol = isCursor ? search.currentCol : -1;
    if (at.kind === 'file') {
      const tally = summary?.files[entry.path];
      return (
        <FileRow
          key={index}
          file={entry}
          index={at.fileIdx + 1}
          collapsed={view.collapsed.has(entry.path)}
          cursor={isCursor}
          seen={tally?.linesSeen ?? 0}
          lines={tally?.linesTotal ?? 0}
          notes={noteIndex.byPath.get(entry.path) ?? 0}
          query={search.query}
          currentCol={currentCol}
        />
      );
    }
    const hunk = entry.hunks[at.hunkIdx];
    const read = coverage.hunks[hunk.id];
    const here = noteIndex.byHunk.get(hunk.id);
    if (at.kind === 'hunk') {
      const tally = summary?.hunks[hunk.id];
      return (
        <HunkRow
          key={index}
          path={entry.path}
          hunkId={hunk.id}
          hunkRef={hunk.ref}
          header={hunk.header}
          cursor={isCursor}
          counted={tally?.countable ?? false}
          seen={tally?.linesSeen ?? 0}
          lines={tally?.linesTotal ?? 0}
          marked={read?.marked === true}
          noted={here?.hunk !== undefined}
          query={search.query}
          currentCol={currentCol}
        />
      );
    }
    const line = hunk.lines[at.lineIdx];
    return (
      <LineRow
        key={index}
        path={entry.path}
        hunkId={hunk.id}
        lineIdx={at.lineIdx}
        line={line}
        language={languages[at.fileIdx]}
        cursor={isCursor}
        seen={line.marker !== ' ' && (read?.marked === true || seenSet(read).has(at.lineIdx))}
        noted={here?.lines.has(at.lineIdx) ?? false}
        emphasised={emphasis !== null && emphasis.hunkId === hunk.id && at.lineIdx >= emphasis.from && at.lineIdx <= emphasis.to}
        query={search.query}
        currentCol={currentCol}
      />
    );
  }

  function renderHeader(topRow: number): ReactNode {
    const entry = diff.files[rows[topRow].fileIdx];
    const tally = summary?.files[entry.path];
    return (
      <FileHeader
        file={entry}
        index={rows[topRow].fileIdx + 1}
        total={diff.files.length}
        seen={tally?.linesSeen ?? 0}
        lines={tally?.linesTotal ?? 0}
        notes={noteIndex.byPath.get(entry.path) ?? 0}
      />
    );
  }

  const ownOverlay = overlay === 'notes' || overlay === 'fuzzy' || overlay === 'grep' || overlay === 'search' || overlay === 'composer';
  const currentStep = row && row.kind !== 'file' && cursorHunk ? ownerStep(steps, cursorHunk.id, row.kind === 'line' ? row.lineIdx : null) : -1;

  return (
    <div
      className="rv"
      style={{ '--rv-num': `${numWidth}px`, '--rv-gutter': `${numWidth * 2}px` } as CSSProperties}
      data-testid="review-root"
      data-buffer={fileOpen ? 'file' : 'diff'}
    >
      <Rail
        diff={diff}
        summary={summary}
        noteCounts={noteIndex.byPath}
        currentFile={row ? row.fileIdx : -1}
        steps={steps}
        currentStep={currentStep}
        inert={ownOverlay}
        onFile={onRailFile}
        onStep={onRailStep}
      />
      <div className="rv-main">
        <div className="rv-pane" hidden={fileOpen}>
          {rows.length === 0 ? (
            <p className="rv-notice" data-testid="review-empty">
              This change has no files to show.
            </p>
          ) : (
            <Buffer
              count={rows.length}
              cursor={cursor}
              centerKey={view.centerKey}
              col={col}
              gutterPx={32 + numWidth * 2}
              metrics={metrics}
              renderRow={renderRow}
              header={renderHeader}
              onViewport={onViewport}
              label="Diff"
              testId="diff-buffer"
            />
          )}
        </div>
        {file && (
          <FileBuffer
            key={file.key}
            sessionId={data.id}
            file={file}
            diffFile={diff.files.find((entry) => entry.path === file.path && entry.status !== 'deleted')}
            cache={fileCache}
            active={mode === 'review'}
            searching={overlay === 'search'}
            onClose={closeFile}
            onJumpToDiff={jumpToDiff}
            onFuzzy={() => openOverlay('fuzzy')}
            onGrep={() => openOverlay('grep')}
            onNotes={() => openOverlay('notes')}
          />
        )}
        {cursorNote && cursorHunk && !fileOpen && overlay !== 'composer' && <NoteStrip note={cursorNote} hunk={cursorHunk} />}
        {overlay === 'search' && !fileOpen && <SearchBar search={search} scope="diff" />}
        {overlay === 'composer' && composing && <Composer target={composing} onSave={saveNote} onCancel={cancelNote} />}
      </div>
      {overlay === 'notes' && <NotesList diff={diff} notes={notes.notes} onJump={jumpToNote} onEdit={editNote} />}
      {overlay === 'fuzzy' && <FuzzyPicker sessionId={data.id} diff={diff} cache={filesCache} onOpen={openFileAtTop} />}
      {overlay === 'grep' && <GrepPanel sessionId={data.id} state={grep} setState={setGrep} onOpen={openFile} />}
    </div>
  );
}
