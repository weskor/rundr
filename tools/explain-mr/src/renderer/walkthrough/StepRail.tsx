import type { Step } from '../../shared/types';
import type { SeenLevel } from './arrival';
import { keepFocus } from './focus';

interface Props {
  steps: readonly Step[];
  current: number;
  seen: readonly SeenLevel[];        // per step, from read coverage of its changed lines
  onSelect(index: number): void;     // a click is a manual arrival
}

const SEEN_TEXT: Record<SeenLevel, string> = { none: 'not seen', part: 'partly seen', full: 'seen' };

/** The numbered steps: title, file, and a mark once the step's changed lines are seen. */
export function StepRail({ steps, current, seen, onSelect }: Props) {
  const seenCount = seen.filter((level) => level === 'full').length;
  return (
    <nav className="walk-rail" aria-label="Steps">
      <div className="walk-section-head">
        <span className="eyebrow">Steps</span>
        <span className="eyebrow faint" data-testid="walk-seen-count">
          {seenCount}/{steps.length} seen
        </span>
      </div>
      <ol className="walk-steps">
        {steps.map((step, i) => (
          <li key={i}>
            <button
              type="button"
              className="walk-step"
              title={`${step.title} (${step.path})`}
              aria-current={i === current ? 'step' : undefined}
              onMouseDown={keepFocus}
              onClick={() => onSelect(i)}
              data-testid="walk-step"
              data-index={i}
              data-current={i === current}
              data-seen={seen[i] === 'full'}
            >
              <span className="walk-step-no">{String(i + 1).padStart(2, '0')}</span>
              <span className="walk-step-title truncate">{step.title}</span>
              <span className="walk-step-file truncate">{step.path.slice(step.path.lastIndexOf('/') + 1)}</span>
              <span className="walk-step-seen" data-level={seen[i]} role="img" aria-label={SEEN_TEXT[seen[i] ?? 'none']} />
            </button>
          </li>
        ))}
      </ol>
    </nav>
  );
}
