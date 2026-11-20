// Fuzzy jump to any file in the repo at head (`Space f`, `Ctrl-p`). The file list is fetched once
// per session and scored in the renderer, so the list follows every keystroke with no IPC.

import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import type { DiffFile, DiffModel } from '../../shared/types';
import { useBindings } from '../keys';
import { emr, errorMessage } from '../state/emr';
import { useStore } from '../state/store';
import { fuzzyFilter } from './fuzzy';

const LIMIT = 50;

/** The session's file list: asked for once, shared by every opening of the picker. */
export interface FilesCache { promise: Promise<string[]> | null }

export interface FuzzyPickerProps {
  sessionId: string;
  diff: DiffModel;
  cache: FilesCache;
  onOpen: (path: string) => void;
}

/** A path with the matched characters set apart. `positions` is ascending. */
function withHits(path: string, positions: readonly number[]): ReactNode {
  if (positions.length === 0) return path;
  const parts: ReactNode[] = [];
  let from = 0;
  for (let i = 0; i < positions.length; ) {
    let end = i;
    while (end + 1 < positions.length && positions[end + 1] === positions[end] + 1) end += 1;
    if (positions[i] > from) parts.push(path.slice(from, positions[i]));
    from = positions[end] + 1;
    parts.push(<b key={positions[i]}>{path.slice(positions[i], from)}</b>);
    i = end + 1;
  }
  if (from < path.length) parts.push(path.slice(from));
  return parts;
}

export function FuzzyPicker({ sessionId, diff, cache, onOpen }: FuzzyPickerProps) {
  const closeOverlay = useStore((s) => s.closeOverlay);
  const list = useRef<HTMLUListElement>(null);
  const [files, setFiles] = useState<string[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [choice, setChoice] = useState(0);

  useBindings('overlay:fuzzy', { Escape: closeOverlay });

  useEffect(() => {
    let live = true;
    cache.promise ??= emr.files(sessionId);
    cache.promise.then(
      (paths) => {
        if (live) setFiles(paths);
      },
      (err: unknown) => {
        cache.promise = null; // a failed listing is asked for again next time
        if (live) setError(errorMessage(err));
      },
    );
    return () => {
      live = false;
    };
  }, [cache, sessionId]);

  const changed = useMemo(() => {
    const byPath = new Map<string, DiffFile>();
    for (const file of diff.files) if (file.status !== 'deleted') byPath.set(file.path, file);
    return byPath;
  }, [diff]);

  // With nothing typed the changed files come first: they are the likeliest place to go.
  const ordered = useMemo(() => {
    if (!files) return [];
    return [...files.filter((path) => changed.has(path)), ...files.filter((path) => !changed.has(path))];
  }, [files, changed]);

  const results = useMemo(() => fuzzyFilter(query.trim(), query.trim() === '' ? ordered : (files ?? []), LIMIT), [query, ordered, files]);
  const selected = Math.min(choice, results.length - 1);

  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
  }, [selected, results]);

  function move(by: number): void {
    if (results.length === 0) return;
    setChoice((selected + by + results.length) % results.length);
  }

  return (
    <div className="scrim">
      <div className="sheet rv-sheet" role="dialog" aria-modal="true" aria-label="Jump to file" data-testid="fuzzy-picker">
        <div className="sheet-head">
          <span className="eyebrow">Jump to file</span>
          <span className="rv-figure">
            {files === null ? '' : `${results.length} of ${files.length}`}
          </span>
        </div>
        <input
          className="input"
          aria-label="File path"
          autoFocus
          spellCheck={false}
          autoComplete="off"
          placeholder="Type part of a path…"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setChoice(0);
          }}
          onKeyDown={(e) => {
            const down = e.key === 'ArrowDown' || (e.ctrlKey && e.key === 'n');
            const up = e.key === 'ArrowUp' || (e.ctrlKey && e.key === 'p');
            if (!down && !up && e.key !== 'Enter') return;
            e.preventDefault();
            if (down) move(1);
            else if (up) move(-1);
            else if (selected >= 0) onOpen(results[selected].path);
          }}
          data-testid="fuzzy-input"
        />
        {error !== null && (
          <p className="rv-empty rv-error" data-testid="fuzzy-error">
            Could not list the files: {error}
          </p>
        )}
        {error === null && files === null && <p className="muted rv-empty">Listing files…</p>}
        {files !== null && results.length === 0 && (
          <p className="muted rv-empty" data-testid="fuzzy-empty">
            No file matches that
          </p>
        )}
        {results.length > 0 && (
          <ul ref={list} className="rv-results" role="listbox" aria-label="Files">
            {results.map(({ path, positions }, index) => {
              const file = changed.get(path);
              return (
                <li
                  key={path}
                  className="list-row rv-pick"
                  role="option"
                  aria-selected={index === selected}
                  data-testid="fuzzy-item"
                  data-path={path}
                  data-changed={file ? 'true' : 'false'}
                  onClick={() => onOpen(path)}
                >
                  <span className="rv-pick-path truncate">{withHits(path, positions)}</span>
                  {file && (
                    <span className="rv-meta">
                      <span className="rv-tag">changed</span>
                      <span className="rv-stat" data-sign="+">
                        +{file.additions}
                      </span>
                      <span className="rv-stat" data-sign="-">
                        −{file.deletions}
                      </span>
                    </span>
                  )}
                </li>
              );
            })}
          </ul>
        )}
        <div className="rv-sheet-foot muted">
          <span>
            <span className="kbd">Ctrl-n</span> <span className="kbd">Ctrl-p</span> move
          </span>
          <span>
            <span className="kbd">Enter</span> open at head
          </span>
          <span className="rv-grow" />
          <span>
            <span className="kbd">Esc</span> close
          </span>
        </div>
      </div>
    </div>
  );
}
