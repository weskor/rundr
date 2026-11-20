import { useState, type KeyboardEvent } from 'react';
import { useBindings } from '../keys';
import { useStore } from '../state/store';
import { COMMANDS, completions, runCommandLine, splitCommandLine } from './commands';

/**
 * The `:` line, docked above the status line. Candidates narrow as you type; Enter on an
 * unfinished word completes it to the chosen candidate, Enter on a full command runs it.
 */
export function CommandLine() {
  const closeOverlay = useStore((s) => s.closeOverlay);
  const [text, setText] = useState('');
  const [choice, setChoice] = useState(0);
  const [error, setError] = useState<string | null>(null);

  useBindings('overlay:command', { Escape: closeOverlay });

  const candidates = completions(text);
  const chosen = candidates[Math.min(choice, candidates.length - 1)];

  function submit(): void {
    const { word } = splitCommandLine(text);
    if (word === '') {
      closeOverlay();
      return;
    }
    if (COMMANDS.some((command) => command.name === word)) {
      // Close first: the command may open an overlay of its own.
      closeOverlay();
      const refusal = runCommandLine(text);
      if (refusal !== null) useStore.getState().showToast(refusal, 'error');
      return;
    }
    if (chosen) {
      setText(chosen.args ? `${chosen.name} ` : chosen.name);
      setChoice(0);
      return;
    }
    setError(`Not a command: ${word}`);
  }

  function onKeyDown(e: KeyboardEvent<HTMLInputElement>): void {
    if (e.key === 'Enter') {
      e.preventDefault();
      submit();
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (candidates.length === 0) return;
      const step = e.key === 'ArrowDown' ? 1 : -1;
      setChoice((Math.min(choice, candidates.length - 1) + step + candidates.length) % candidates.length);
    } else if (e.key === 'Backspace' && text === '') {
      e.preventDefault();
      closeOverlay();
    }
  }

  return (
    <div className="cmdline" role="dialog" aria-label="Command line" data-testid="command-line">
      <ul className="cmdline-list" role="listbox" aria-label="Commands">
        {candidates.map((command) => (
          <li key={command.name} className="list-row" role="option" aria-selected={command === chosen}>
            <span className="mono cmdline-name">
              :{command.name}
              {command.args && <span className="faint"> {command.args}</span>}
            </span>
            <span className="truncate">{command.summary}</span>
          </li>
        ))}
        {candidates.length === 0 && (
          <li className="list-row" data-testid="command-error">
            {error ?? 'No command starts with that'}
          </li>
        )}
      </ul>
      <label className="cmdline-input">
        <span className="mono cmdline-prompt" aria-hidden="true">
          :
        </span>
        <input
          className="mono"
          aria-label="Command"
          autoFocus
          spellCheck={false}
          autoComplete="off"
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setChoice(0);
            setError(null);
          }}
          onKeyDown={onKeyDown}
          data-testid="command-input"
        />
      </label>
    </div>
  );
}
