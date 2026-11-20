import { useEffect, useRef, useState } from 'react';
import { useBindings } from '../keys';
import { useStore } from '../state/store';

// The generator's phases in the order they happen. `retry` only shows when it occurred.
const PHASES: readonly { phase: string; label: string }[] = [
  { phase: 'resolve', label: 'Resolve the change' },
  { phase: 'diff', label: 'Read the diff' },
  { phase: 'call', label: 'Ask the model' },
  { phase: 'validate', label: 'Check the answer' },
  { phase: 'retry', label: 'Retry with the reasons' },
  { phase: 'write', label: 'Write the walkthrough' },
];

/**
 * Progress of a generator run. Esc hides the overlay and the run goes on; the Cancel button
 * and `:cancel` stop the run. Reopen it from the Generate button in the top bar.
 */
export function GenerateOverlay() {
  const run = useStore((s) => s.generating);
  const closeOverlay = useStore((s) => s.closeOverlay);
  const cancelGenerate = useStore((s) => s.cancelGenerate);
  const dialog = useRef<HTMLDivElement>(null);
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => dialog.current?.focus(), []);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);

  useBindings('overlay:generate', { Escape: closeOverlay });

  if (!run) return null;

  const seen = run.progress.map((line) => line.phase);
  const latest = run.progress.at(-1);
  // A phase is done once a later one has reported. Before the first line, nothing is running yet.
  const latestIndex = latest ? PHASES.findIndex((p) => p.phase === latest.phase) : -1;
  const rows = PHASES.filter((p) => p.phase !== 'retry' || seen.includes('retry'));
  const seconds = Math.max(0, Math.round((now - run.startedAt) / 1000));

  return (
    <div className="scrim">
      <div
        ref={dialog}
        className="sheet sheet-narrow"
        role="dialog"
        aria-modal="true"
        aria-labelledby="generate-title"
        tabIndex={-1}
        data-testid="generate-overlay"
      >
        <div className="sheet-head">
          <span className="eyebrow">{run.force ? 'Replacing walkthrough' : 'Generating'}</span>
          <span className="mono faint" data-testid="generate-elapsed">
            {seconds} s
          </span>
        </div>
        <h2 id="generate-title">Generate walkthrough</h2>
        <ol className="phases">
          {rows.map((row, i) => {
            const index = PHASES.indexOf(row);
            const state = index === latestIndex ? 'running' : index < latestIndex ? 'done' : 'waiting';
            return (
              <li key={row.phase} className="list-row phase" data-state={state} aria-current={state === 'running'}>
                <span className="mono faint">{String(i + 1).padStart(2, '0')}</span>
                <span className="phase-label">{row.label}</span>
                {state === 'running' && latest?.detail && <span className="truncate muted">{latest.detail}</span>}
                <span className="eyebrow phase-state">
                  {state === 'running' ? (run.cancelling ? 'Stopping…' : 'Running…') : state === 'done' ? 'Done' : ''}
                </span>
              </li>
            );
          })}
        </ol>
        <hr className="rule" />
        <div className="sheet-actions">
          <span className="muted sheet-note">
            <span className="kbd">Esc</span> hides this. The run goes on.
          </span>
          <button
            type="button"
            className="btn"
            disabled={run.cancelling}
            onClick={() => void cancelGenerate()}
            data-testid="generate-cancel"
          >
            Cancel generation
          </button>
        </div>
      </div>
    </div>
  );
}
