// The notes list (`Space n`, `:notes`): every note of this change in reading order.
// j/k move, Enter jumps to the note's line, e edits it, d d deletes it, Escape closes.

import { useEffect, useMemo, useRef, useState } from 'react';
import { anchorText, noteAnchor, noteQuote, orderNotes } from '../../shared/notesExport';
import type { DiffModel, Hunk, Note } from '../../shared/types';
import { useBindings } from '../keys';
import { useStore } from '../state/store';

export interface NotesListProps {
  diff: DiffModel;
  notes: readonly Note[];
  onJump: (note: Note) => void;
  onEdit: (note: Note, hunk: Hunk | undefined) => void;
}

export function NotesList({ diff, notes, onJump, onEdit }: NotesListProps) {
  const closeOverlay = useStore((s) => s.closeOverlay);
  const dialog = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const [choice, setChoice] = useState(0);

  const items = useMemo(() => {
    const { placed, unanchored } = orderNotes(diff, notes);
    return [
      ...placed.map(({ note, hunk }) => ({ note, hunk: hunk as Hunk | undefined })),
      ...unanchored.map((note) => ({ note, hunk: undefined })),
    ];
  }, [diff, notes]);
  const selected = Math.min(choice, items.length - 1);
  const current = items[selected] as (typeof items)[number] | undefined;

  useEffect(() => dialog.current?.focus(), []);
  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
  }, [selected]);

  const move = (by: number) => (): void => setChoice(Math.min(Math.max(selected + by, 0), Math.max(items.length - 1, 0)));
  const down = move(1);
  const up = move(-1);
  useBindings('overlay:notes', {
    j: down,
    ArrowDown: down,
    k: up,
    ArrowUp: up,
    Enter: () => {
      if (!current) return;
      if (current.hunk) onJump(current.note);
      else useStore.getState().showToast('This note has no place in the diff any more');
    },
    e: () => {
      if (current) onEdit(current.note, current.hunk);
    },
    'd d': () => {
      if (current) useStore.getState().deleteNote(current.note.id);
    },
    Escape: closeOverlay,
    q: closeOverlay,
  });

  return (
    <div className="scrim">
      <div
        ref={dialog}
        className="sheet rv-sheet"
        role="dialog"
        aria-modal="true"
        aria-label="Notes"
        tabIndex={-1}
        data-testid="notes-list"
      >
        <div className="sheet-head">
          <span className="eyebrow">Notes</span>
          <span className="rv-figure">{items.length === 0 ? 'none' : `${selected + 1}/${items.length}`}</span>
        </div>
        {items.length === 0 ? (
          <p className="muted rv-empty" data-testid="notes-empty">
            No notes yet. Press <span className="kbd">c</span> on a line or <span className="kbd">C</span> on a hunk to write one.
          </p>
        ) : (
          <ul ref={list} className="rv-results" role="listbox" aria-label="Notes">
            {items.map(({ note, hunk }, index) => {
              const quote = noteQuote(note, hunk);
              return (
                <li
                  key={note.id}
                  className="rv-note"
                  role="option"
                  aria-selected={index === selected}
                  data-testid="note-item"
                  data-note-id={note.id}
                  data-scope={note.scope}
                  data-anchored={hunk ? 'true' : 'false'}
                >
                  <div className="rv-note-head">
                    <span className="rv-anchor">{anchorText(noteAnchor(note, hunk))}</span>
                    <span className="rv-tag">{hunk ? note.scope : 'unanchored'}</span>
                    {quote !== null && <span className="rv-quote truncate">{quote}</span>}
                  </div>
                  <p className="rv-note-body">{note.body}</p>
                </li>
              );
            })}
          </ul>
        )}
        <div className="rv-sheet-foot muted">
          <span>
            <span className="kbd">j</span> <span className="kbd">k</span> move
          </span>
          <span>
            <span className="kbd">Enter</span> jump
          </span>
          <span>
            <span className="kbd">e</span> edit
          </span>
          <span>
            <span className="kbd">d d</span> delete
          </span>
          <span className="rv-grow" />
          <span>
            <span className="kbd">:export</span> writes them to markdown
          </span>
        </div>
      </div>
    </div>
  );
}
