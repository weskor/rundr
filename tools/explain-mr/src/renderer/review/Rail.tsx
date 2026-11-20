// The left rail: every file of the diff with its coverage bar and note count, then the
// walkthrough's steps. Rows are buttons, so Tab reaches them and Enter presses the focused one;
// focus is given back afterwards so the next key goes to the buffer again.

import { memo, useEffect, useRef, type MouseEvent } from 'react';
import { isCountable, type CoverageSummary } from '../../shared/coverage';
import type { DiffModel, Step } from '../../shared/types';
import { STATUS_LETTER } from './DiffRows';

export interface RailProps {
  diff: DiffModel;
  summary: CoverageSummary | null;
  noteCounts: ReadonlyMap<string, number>;
  /** Index of the file the cursor is in, or -1. */
  currentFile: number;
  steps: readonly Step[];
  /** Index of the step that owns the place under the cursor, or -1. */
  currentStep: number;
  inert: boolean;
  onFile: (fileIdx: number) => void;
  onStep: (index: number) => void;
}

export const Rail = memo(function Rail({ diff, summary, noteCounts, currentFile, steps, currentStep, inert, onFile, onStep }: RailProps) {
  const root = useRef<HTMLElement>(null);

  useEffect(() => {
    root.current?.querySelector('.rv-rail-file[aria-current="true"]')?.scrollIntoView({ block: 'nearest' });
  }, [currentFile]);

  const press = (act: () => void) => (e: MouseEvent<HTMLButtonElement>): void => {
    e.currentTarget.blur();
    act();
  };

  return (
    <nav ref={root} className="rv-rail" aria-label="Files and steps" inert={inert}>
      <div className="rv-rail-head">
        <span className="eyebrow">
          <span className="faint">01</span> Files
        </span>
        <span className="rv-figure">{diff.files.length}</span>
      </div>
      <ul className="rv-rail-list">
        {diff.files.map((file, fileIdx) => {
          const slash = file.path.lastIndexOf('/');
          const tally = summary?.files[file.path];
          const notes = noteCounts.get(file.path) ?? 0;
          const counted = isCountable(file);
          return (
            <li key={file.path}>
              <button
                type="button"
                className="list-row rv-rail-item rv-rail-file"
                aria-current={fileIdx === currentFile ? 'true' : undefined}
                title={file.path}
                onClick={press(() => onFile(fileIdx))}
                data-testid="rail-file"
                data-path={file.path}
                data-counted={counted ? 'true' : 'false'}
              >
                <span className="rv-status" data-status={file.status}>
                  {STATUS_LETTER[file.status]}
                </span>
                <span className="rv-rail-name">{file.path.slice(slash + 1)}</span>
                <span className="rv-rail-dir truncate">{slash === -1 ? '' : file.path.slice(0, slash)}</span>
                {notes > 0 && (
                  <span className="rv-note-count" data-testid="rail-notes">
                    {notes}
                  </span>
                )}
                {!counted && <span className="rv-tag">not counted</span>}
                {counted && tally && tally.linesTotal > 0 && (
                  <span className="rv-rail-bar" data-testid="rail-bar" data-seen={tally.linesSeen} data-total={tally.linesTotal}>
                    <i style={{ width: `${(tally.linesSeen / tally.linesTotal) * 100}%` }} />
                  </span>
                )}
              </button>
            </li>
          );
        })}
      </ul>
      {steps.length > 0 && (
        <>
          <div className="rv-rail-head">
            <span className="eyebrow">
              <span className="faint">02</span> Walkthrough
            </span>
            <span className="rv-figure">{steps.length}</span>
          </div>
          <ol className="rv-rail-list">
            {steps.map((step, index) => (
              <li key={step.id}>
                <button
                  type="button"
                  className="list-row rv-rail-item rv-rail-step"
                  aria-current={index === currentStep ? 'step' : undefined}
                  title={`${step.title}: open this step in Walkthrough`}
                  onClick={press(() => onStep(index))}
                  data-testid="rail-step"
                  data-step={index}
                >
                  <span className="rv-rail-no">{String(index + 1).padStart(2, '0')}</span>
                  <span className="truncate">{step.title}</span>
                </button>
              </li>
            ))}
          </ol>
        </>
      )}
    </nav>
  );
});
