// The note composer, docked under the buffer. Enter saves, Shift+Enter is a newline, Escape
// cancels. Tab is left to the browser: it goes from the text to Save, then to Cancel.

import { useEffect, useRef, useState } from 'react';
import { useBindings } from '../keys';
import type { NoteDraft } from '../state/store';

/** What the composer is writing: a new note (`draft`) or a change to an existing one (`noteId`). */
export interface ComposeTarget {
  noteId: string | null;
  draft: Omit<NoteDraft, 'body'> | null;
  /** The body to start from: empty for a new note. */
  initial: string;
  /** `path:line` or `path:start-end`, shown above the text. */
  anchor: string;
  /** The diff line or hunk header the note is about. */
  quote: string | null;
}

export interface ComposerProps {
  target: ComposeTarget;
  onSave: (body: string) => void;
  onCancel: () => void;
}

export function Composer({ target, onSave, onCancel }: ComposerProps) {
  const [body, setBody] = useState(target.initial);
  const input = useRef<HTMLTextAreaElement>(null);
  useBindings('overlay:composer', { Escape: onCancel });
  const editing = target.noteId !== null;

  // An existing note opens with the caret after its last character.
  useEffect(() => {
    const el = input.current;
    if (!el) return;
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
  }, []);

  return (
    <form
      className="rv-dock rv-composer"
      aria-label={editing ? 'Edit note' : 'New note'}
      onSubmit={(e) => {
        e.preventDefault();
        onSave(body);
      }}
      data-testid="composer"
    >
      <div className="rv-composer-head">
        <span className="eyebrow">{editing ? 'Edit note' : 'Note'}</span>
        <span className="rv-anchor">{target.anchor}</span>
        {target.quote !== null && <span className="rv-quote truncate">{target.quote}</span>}
      </div>
      <textarea
        ref={input}
        className="rv-textarea"
        aria-label="Note"
        rows={3}
        spellCheck={false}
        placeholder="Write a note. It stays on this machine."
        value={body}
        onChange={(e) => setBody(e.target.value)}
        onKeyDown={(e) => {
          if (e.key !== 'Enter' || e.shiftKey || e.nativeEvent.isComposing) return;
          e.preventDefault();
          onSave(body);
        }}
        data-testid="composer-input"
      />
      <div className="rv-composer-actions">
        <span className="muted rv-grow">
          <span className="kbd">Enter</span> saves, <span className="kbd">Shift+Enter</span> starts a new line.
          {editing && ' Saving it empty deletes the note.'}
        </span>
        <button type="submit" className="btn btn-primary" data-testid="composer-save">
          Save note
        </button>
        <button type="button" className="btn" onClick={onCancel} data-testid="composer-cancel">
          Cancel
        </button>
      </div>
    </form>
  );
}
