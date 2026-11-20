// `/` search over one buffer (the diff or a file at head): the state behind it and the input bar.
// The buffer supplies its rows as text and a way to move its cursor; everything else is here.

import { useMemo, useRef, useState } from 'react';
import { useBindings } from '../keys';
import { useStore } from '../state/store';
import { matchFrom, nextMatch, searchRows, type Match } from './rows';

interface Place { row: number; col: number }

export interface SearchOptions {
  count: number;
  /** The text of a row. Must keep its identity while the rows are the same. */
  textAt: (row: number) => string;
  cursor: number;
  /** Puts the cursor on a match and brings its columns into view. */
  moveTo: (match: Match) => void;
  /** Puts the cursor back on a row, as it was. */
  restore: (row: number) => void;
}

export interface Search {
  /** The query whose matches are marked: the one being typed, else the last one committed. */
  query: string;
  matches: Match[];
  /** Index in `matches` of the match under the cursor, or -1. */
  index: number;
  /** Column of that match, or -1: the row marks it apart from the others. */
  currentCol: number;
  begin(): void;
  preview(text: string): void;
  commit(text: string): void;
  cancel(): void;
  step(dir: 1 | -1): void;
}

export function useSearch({ count, textAt, cursor, moveTo, restore }: SearchOptions): Search {
  const [query, setQuery] = useState('');
  const [at, setAt] = useState<Place | null>(null);
  // Where things stood when `/` was pressed: Escape goes back to it.
  const origin = useRef<{ cursor: number; query: string; at: Place | null }>({ cursor: 0, query: '', at: null });
  const matches = useMemo(() => searchRows(count, textAt, query), [count, textAt, query]);
  const current = at !== null && at.row === cursor ? at : null;
  const { openOverlay, closeOverlay, showToast } = useStore.getState();

  function land(found: readonly Match[], index: number): void {
    const match = found[index];
    setAt({ row: match.row, col: match.col });
    moveTo(match);
  }

  return {
    query,
    matches,
    index: current ? matches.findIndex((match) => match.row === current.row && match.col === current.col) : -1,
    currentCol: current ? current.col : -1,

    begin() {
      origin.current = { cursor, query, at };
      openOverlay('search');
    },

    // Incremental: every keystroke moves to the first match on or after the row `/` started on.
    preview(text) {
      setQuery(text);
      const found = searchRows(count, textAt, text);
      const index = matchFrom(found, origin.current.cursor);
      if (index !== -1) {
        land(found, index);
        return;
      }
      setAt(null);
      restore(origin.current.cursor);
    },

    commit(text) {
      if (text !== '' && matchFrom(searchRows(count, textAt, text), 0) === -1) {
        showToast(`No match for "${text}"`);
        restore(origin.current.cursor);
      }
      setQuery(text);
      closeOverlay();
    },

    cancel() {
      setQuery(origin.current.query);
      setAt(origin.current.at);
      restore(origin.current.cursor);
      closeOverlay();
    },

    step(dir) {
      if (query === '') {
        showToast('Nothing to repeat yet. Press / to search.');
        return;
      }
      const index = nextMatch(matches, current ?? { row: cursor, col: -1 }, dir);
      if (index === -1) showToast(`No match for "${query}"`);
      else land(matches, index);
    },
  };
}

export interface SearchBarProps {
  search: Search;
  /** What is searched, for the label: "diff" or a file path. */
  scope: string;
}

/** The input docked under the buffer while the search overlay is open. */
export function SearchBar({ search, scope }: SearchBarProps) {
  const [text, setText] = useState('');
  useBindings('overlay:search', { Escape: () => search.cancel() });

  let count = '';
  if (text !== '') count = search.matches.length === 0 ? 'no match' : `${search.index + 1}/${search.matches.length}`;

  return (
    <div className="rv-dock rv-search" role="search">
      <span className="rv-prompt" aria-hidden="true">
        /
      </span>
      <input
        aria-label={`Search the ${scope}`}
        autoFocus
        spellCheck={false}
        autoComplete="off"
        placeholder="Search this buffer…"
        value={text}
        onChange={(e) => {
          setText(e.target.value);
          search.preview(e.target.value);
        }}
        onKeyDown={(e) => {
          if (e.key !== 'Enter') return;
          e.preventDefault();
          search.commit(text);
        }}
        data-testid="search-input"
      />
      <span className="rv-search-count" data-testid="search-count">
        {count}
      </span>
      <span className="rv-tag">smart case</span>
    </div>
  );
}
