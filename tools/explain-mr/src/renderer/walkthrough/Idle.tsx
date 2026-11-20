import { useEffect } from 'react';
import type { Walkthrough } from '../../shared/types';
import { useStore } from '../state/store';
import { keepFocus } from './focus';

// The generator's phases as the CLI reports them on stderr (ARCHITECTURE.md section 4).
const PHASE_TEXT: Record<string, string> = {
  resolve: 'Resolving the change',
  diff: 'Reading the diff',
  call: 'Asking the model',
  validate: 'Checking the answer',
  retry: 'Retrying with the reasons',
  write: 'Writing the walkthrough',
};

const PARTS: readonly (readonly [string, string])[] = [
  ['Transcript', 'A narration per step that lights up word by word as it plays.'],
  ['Diagram', 'The parts the change touches, building up and connecting step by step.'],
  ['Code', 'The exact lines each step talks about, taken from the diff.'],
  ['Review link', 'Every step opens its hunk in Review, and counts toward read coverage.'],
];

/** The Generate button with its `:generate` hint, and the progress of a run while one is going. */
function GenerateAction() {
  const run = useStore((s) => s.generating);
  const requestGenerate = useStore((s) => s.requestGenerate);
  const latest = run?.progress.at(-1);
  return (
    <div className="walk-idle-action">
      {/* While a run is going, requestGenerate() opens its progress overlay instead of starting another. */}
      <button
        type="button"
        className="btn btn-primary"
        onMouseDown={keepFocus}
        onClick={() => void requestGenerate()}
        data-testid="walk-generate"
        data-generating={run !== null}
      >
        {run ? 'Show progress' : 'Generate walkthrough'}
      </button>
      {run ? (
        <span className="walk-idle-run" role="status" data-testid="walk-generating">
          <span className="eyebrow">{run.cancelling ? 'Stopping…' : 'Generating…'}</span>
          <span className="muted truncate">
            {latest ? (PHASE_TEXT[latest.phase] ?? latest.phase) : 'Starting'}
            {latest?.detail ? `: ${latest.detail}` : ''}
          </span>
        </span>
      ) : (
        <span className="muted">
          or type <span className="kbd">:generate</span>
        </span>
      )}
    </div>
  );
}

/** A sketch of what the stage will hold: three boxes and the lines between them, not yet drawn in. */
function Specimen() {
  return (
    <svg className="walk-specimen" viewBox="0 0 368 96" role="img" aria-label="A diagram that has not been generated yet">
      <defs>
        <pattern id="walk-specimen-grid" width="24" height="24" patternUnits="userSpaceOnUse">
          <rect className="walk-grid-dot" x="12" y="12" width="1" height="1" />
        </pattern>
      </defs>
      {/* The svg is as wide as its column: the dots run past the 368 px the sketch itself needs. */}
      <rect x="-480" width="1328" height="96" fill="url(#walk-specimen-grid)" />
      <path className="walk-specimen-line" d="M112.5 48.5h32M224.5 48.5h32" />
      <rect className="walk-specimen-box" x="24.5" y="28.5" width="88" height="40" rx="4" />
      <rect className="walk-specimen-box" x="144.5" y="28.5" width="80" height="40" rx="4" />
      <rect className="walk-specimen-box" x="256.5" y="28.5" width="88" height="40" rx="4" />
      <rect className="walk-specimen-bar" x="144.5" y="32.5" width="2" height="32" />
    </svg>
  );
}

/**
 * Walkthrough mode with nothing to play: no walkthrough yet, or a plain summary written after
 * the model's answer failed the checks. Both offer the Generate action; no key starts it.
 */
export function Idle({ walkthrough }: { walkthrough: Walkthrough | null }) {
  const active = useStore((s) => s.mode === 'walkthrough');
  const generating = useStore((s) => s.generating !== null);
  const diff = useStore((s) => s.data?.diff ?? null);
  const setStatus = useStore((s) => s.setStatus);

  useEffect(() => {
    if (!active) return;
    setStatus({
      position: generating ? 'generating…' : walkthrough ? 'summary only' : 'no walkthrough',
      hint: ':generate to generate a walkthrough   2 Review   ? help',
    });
  }, [active, setStatus, generating, walkthrough]);

  if (walkthrough === null) {
    const files = diff?.files ?? [];
    const hunks = files.reduce((sum, file) => sum + file.hunks.length, 0);
    const additions = files.reduce((sum, file) => sum + file.additions, 0);
    const deletions = files.reduce((sum, file) => sum + file.deletions, 0);
    return (
      <div className="walk walk-idle" data-testid="walk-root" data-state="empty">
        <section className="walk-idle-main" data-testid="walk-empty">
          <div className="eyebrow">Walkthrough</div>
          <h2>No walkthrough yet</h2>
          <p className="walk-idle-lede">
            Generating one sends this change (its title, description, commit messages and diff) to your local claude
            login and asks for 3 to 6 steps. Each step is tied to real lines of one hunk, and the answer is checked
            against the diff before anything is shown.
          </p>
          <GenerateAction />
          <p className="muted">
            One model call through the subscription login you already have, with its tools off. No API key is used and
            nothing is posted anywhere.
          </p>
          <dl className="walk-block walk-idle-stats">
            <div className="walk-block-cell">
              <dt className="eyebrow">Files</dt>
              <dd className="walk-block-count">{files.length}</dd>
            </div>
            <div className="walk-block-cell">
              <dt className="eyebrow">Hunks</dt>
              <dd className="walk-block-count">{hunks}</dd>
            </div>
            <div className="walk-block-cell">
              <dt className="eyebrow">Lines</dt>
              <dd className="walk-block-count">
                <span className="walk-add">+{additions}</span> <span className="walk-del">-{deletions}</span>
              </dd>
            </div>
          </dl>
        </section>
        <aside className="walk-idle-side">
          <div className="walk-section-head">
            <span className="eyebrow">What you get</span>
          </div>
          <Specimen />
          <ol className="walk-idle-list">
            {PARTS.map(([name, text], i) => (
              <li key={name}>
                <span className="walk-step-no">{String(i + 1).padStart(2, '0')}</span>
                <span className="walk-idle-name">{name}</span>
                <span className="muted">{text}</span>
              </li>
            ))}
          </ol>
        </aside>
      </div>
    );
  }

  const reasons = walkthrough.meta.fallbackReasons ?? [];
  return (
    <div className="walk walk-idle" data-testid="walk-root" data-state="summary">
      <section className="walk-idle-main" data-testid="walk-summary">
        <div className="eyebrow">Plain summary</div>
        <h2>{walkthrough.title}</h2>
        <p className="walk-idle-lede selectable" data-testid="walk-summary-text">
          {walkthrough.summary}
        </p>
        <GenerateAction />
      </section>
      <aside className="walk-idle-side">
        <div className="walk-section-head">
          <span className="eyebrow">Why there are no steps</span>
        </div>
        <p className="muted">
          The answer failed the checks, so only a summary was kept. Generating again makes one new model call
          and, once you confirm, replaces it.
        </p>
        {reasons.length > 0 && (
          <ol className="walk-idle-list walk-idle-reasons" data-testid="walk-summary-reasons">
            {reasons.map((reason, i) => (
              <li key={i}>
                <span className="walk-step-no">{String(i + 1).padStart(2, '0')}</span>
                <span className="muted selectable">{reason}</span>
              </li>
            ))}
          </ol>
        )}
      </aside>
    </div>
  );
}
