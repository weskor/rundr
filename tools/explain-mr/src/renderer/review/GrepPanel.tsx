// Repo-wide grep at head (`Space g`). Enter runs the query; with results on screen for that
// query, Enter opens the chosen one. Ctrl-n/Ctrl-p and the arrows move the choice while the
// input has focus; j/k do once focus is on the list (Tab). The state lives in Review, so the
// last query and its results are still there when the panel is opened again.

import { memo, useEffect, useMemo, useRef, type Dispatch, type ReactNode, type SetStateAction } from 'react';
import type { GrepMatch } from '../../shared/ipc';
import { useBindings } from '../keys';
import { emr, errorMessage } from '../state/emr';
import { useStore } from '../state/store';
import { groupMatches, parseGrepQuery } from './grep';
import { compileSearch } from './rows';

/** Characters of a matching line shown in the list. */
const MAX_LINE = 400;

export interface GrepState {
  text: string;
  /** The text the results below were found for, or null before the first run. */
  ran: string | null;
  matches: GrepMatch[];
  truncated: boolean;
  selected: number;
  /** The run in flight (its number), or 0. */
  running: number;
  error: string | null;
}

export const EMPTY_GREP: GrepState = { text: '', ran: null, matches: [], truncated: false, selected: 0, running: 0, error: null };

let runs = 0;

/** A pattern for marking the match in a result line; null when the typed regex is not valid JavaScript. */
function markPattern(ran: string | null): RegExp | null {
  const parsed = ran === null ? null : parseGrepQuery(ran);
  if (!parsed) return null;
  if (!parsed.regex) return compileSearch(parsed.query);
  try {
    return new RegExp(parsed.query, parsed.ignoreCase ? 'i' : '');
  } catch {
    return null; // git's syntax and JavaScript's differ in places: the line is shown unmarked
  }
}

interface GrepRowProps { match: GrepMatch; selected: boolean; pattern: RegExp | null; onOpen: (path: string, line: number) => void }

const GrepRow = memo(function GrepRow({ match, selected, pattern, onOpen }: GrepRowProps) {
  const text = match.text.trimStart().slice(0, MAX_LINE);
  let shown: ReactNode = text;
  if (pattern) {
    pattern.lastIndex = 0;
    const found = pattern.exec(text);
    if (found && found[0] !== '') {
      const end = found.index + found[0].length;
      shown = (
        <>
          {text.slice(0, found.index)}
          <mark className="rv-hit">{text.slice(found.index, end)}</mark>
          {text.slice(end)}
        </>
      );
    }
  }
  return (
    <li
      className="rv-grep-row"
      role="option"
      aria-selected={selected}
      data-testid="grep-item"
      data-path={match.path}
      data-line={match.line}
      onClick={() => onOpen(match.path, match.line)}
    >
      <span className="rv-marks" aria-hidden="true" />
      <span className="rv-num">{match.line}</span>
      <span className="rv-code">{shown}</span>
    </li>
  );
});

export interface GrepPanelProps {
  sessionId: string;
  state: GrepState;
  setState: Dispatch<SetStateAction<GrepState>>;
  onOpen: (path: string, line: number) => void;
}

export function GrepPanel({ sessionId, state, setState, onOpen }: GrepPanelProps) {
  const closeOverlay = useStore((s) => s.closeOverlay);
  const list = useRef<HTMLUListElement>(null);
  const groups = useMemo(() => groupMatches(state.matches), [state.matches]);
  const pattern = useMemo(() => markPattern(state.ran), [state.ran]);
  const fresh = state.ran === state.text && state.matches.length > 0;

  function run(): void {
    const parsed = parseGrepQuery(state.text);
    if (!parsed) return;
    const id = ++runs;
    const text = state.text;
    setState((s) => ({ ...s, running: id, error: null }));
    emr.grep(sessionId, parsed.query, { regex: parsed.regex, ignoreCase: parsed.ignoreCase }).then(
      (result) => {
        setState((s) =>
          s.running !== id ? s : { ...s, ran: text, matches: result.matches, truncated: result.truncated, selected: 0, running: 0 },
        );
      },
      (err: unknown) => {
        setState((s) =>
          s.running !== id ? s : { ...s, ran: text, matches: [], truncated: false, selected: 0, running: 0, error: errorMessage(err) },
        );
      },
    );
  }

  function move(by: number): void {
    const count = state.matches.length;
    if (count > 0) setState((s) => ({ ...s, selected: (Math.min(s.selected, count - 1) + by + count) % count }));
  }

  function openSelected(): void {
    const match = state.matches[state.selected] as GrepMatch | undefined;
    if (match) onOpen(match.path, match.line);
  }

  const down = (): void => move(1);
  const up = (): void => move(-1);
  // These reach the sequencer only while focus is outside the input (on the list, after Tab).
  useBindings('overlay:grep', { Escape: closeOverlay, j: down, k: up, ArrowDown: down, ArrowUp: up, Enter: openSelected });

  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
  }, [state.selected, state.matches]);

  let summary = 'Fixed string, smart case. Start with re: for a regular expression.';
  if (state.running !== 0) summary = 'Searching…';
  else if (state.error !== null) summary = `Grep failed: ${state.error}`;
  else if (state.ran !== null && state.matches.length === 0) summary = `No match for "${state.ran}"`;
  else if (state.ran !== null) {
    const files = groups.length === 1 ? '1 file' : `${groups.length} files`;
    const count = state.matches.length === 1 ? '1 match' : `${state.matches.length} matches`;
    summary = `${count} in ${files}${state.truncated ? ' (the first ones only: narrow the query for the rest)' : ''}`;
  }

  return (
    <div className="scrim">
      <div className="sheet rv-sheet rv-sheet-wide" role="dialog" aria-modal="true" aria-label="Grep the repo" data-testid="grep-panel">
        <div className="sheet-head">
          <span className="eyebrow">Grep the repo at head</span>
          <span className="rv-figure">{fresh ? `${state.selected + 1}/${state.matches.length}` : ''}</span>
        </div>
        <input
          className="input"
          aria-label="Grep query"
          autoFocus
          spellCheck={false}
          autoComplete="off"
          placeholder="Text to find, or re:pattern…"
          value={state.text}
          onChange={(e) => {
            const text = e.target.value;
            setState((s) => ({ ...s, text }));
          }}
          onFocus={(e) => e.currentTarget.select()}
          onKeyDown={(e) => {
            const goDown = e.key === 'ArrowDown' || (e.ctrlKey && e.key === 'n');
            const goUp = e.key === 'ArrowUp' || (e.ctrlKey && e.key === 'p');
            if (!goDown && !goUp && e.key !== 'Enter') return;
            e.preventDefault();
            if (goDown) move(1);
            else if (goUp) move(-1);
            else if (fresh) openSelected();
            else run();
          }}
          data-testid="grep-input"
        />
        <p className={state.error !== null && state.running === 0 ? 'rv-empty rv-error' : 'muted rv-empty'} data-testid="grep-summary">
          {summary}
        </p>
        {state.matches.length > 0 && (
          <ul ref={list} className="rv-results rv-grep" role="listbox" aria-label="Matches" tabIndex={0} data-stale={fresh ? undefined : 'true'}>
            {groups.map((group) => (
              <li key={`${group.start}:${group.path}`} role="presentation">
                <div className="rv-grep-file" data-testid="grep-file" data-path={group.path}>
                  <span className="truncate">{group.path}</span>
                  <span className="rv-figure">{group.matches.length}</span>
                </div>
                <ul role="group" aria-label={group.path}>
                  {group.matches.map((match, i) => (
                    <GrepRow
                      key={`${match.line}:${match.col}:${i}`}
                      match={match}
                      selected={group.start + i === state.selected}
                      pattern={pattern}
                      onOpen={onOpen}
                    />
                  ))}
                </ul>
              </li>
            ))}
          </ul>
        )}
        <div className="rv-sheet-foot muted">
          <span>
            <span className="kbd">Enter</span> {fresh ? 'open the file at that line' : 'search'}
          </span>
          <span>
            <span className="kbd">Ctrl-n</span> <span className="kbd">Ctrl-p</span> move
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
