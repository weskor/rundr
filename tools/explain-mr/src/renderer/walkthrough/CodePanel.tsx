import { useLayoutEffect, type RefObject } from 'react';
import type { DiffLine, Hunk, Step } from '../../shared/types';
import { getHunk } from '../state/store';
import { keepFocus } from './focus';
import { highlightLine, languageFor } from './highlight';

interface Props {
  step: Step;
  onOpen(): void;                    // open the step's hunk in Review
  bodyRef: RefObject<HTMLDivElement | null>; // the scrolling element, for the player's j/k keys
}

/** Height of one code line, `--row-code` in tokens.css. */
export const CODE_ROW_PX = 20;

/** Scrolls the code panel by lines; half a panel when `half` is set. `dir` is 1 down, -1 up. */
export function scrollCode(body: HTMLDivElement | null, dir: 1 | -1, half: boolean): void {
  if (!body) return;
  const rows = half ? Math.max(1, Math.floor(body.clientHeight / CODE_ROW_PX / 2)) : 1;
  body.scrollTop += dir * rows * CODE_ROW_PX;
}

const MARKER_NAME = { '+': 'add', '-': 'del', ' ': 'ctx' } as const;

/**
 * The step's lines. They come from the hunk, so they carry its old and new line numbers. Should
 * the hunk be missing from the open diff, the excerpt text itself is shown, without numbers.
 */
function excerptLines(step: Step, hunk: Hunk | undefined): DiffLine[] {
  if (hunk) return hunk.lines.slice(step.lineStart, step.lineEnd + 1);
  return step.excerpt.split('\n').map((raw) => {
    const marker = raw.startsWith('+') ? '+' : raw.startsWith('-') ? '-' : ' ';
    return { marker, text: raw.slice(1), oldNo: null, newNo: null };
  });
}

/** The code excerpt of a step: where it is, the lines, and the way to its hunk in Review. */
export function CodePanel({ step, onOpen, bodyRef }: Props) {
  const hunk = getHunk(step.hunkId);
  const lines = excerptLines(step, hunk);
  const language = languageFor(step.path);
  const slash = step.path.lastIndexOf('/') + 1;
  // "@@ -a,b +c,d @@" without the section text that follows it on the header line.
  const range = hunk?.header.match(/^@@[^@]*@@/)?.[0] ?? '';

  // Every step starts at the top of its excerpt.
  useLayoutEffect(() => {
    if (bodyRef.current) bodyRef.current.scrollTop = 0;
  }, [bodyRef, step]);

  return (
    <section className="walk-code" aria-label="Code excerpt" data-testid="walk-code" data-hunk={step.hunkId}>
      <header className="walk-code-head">
        <span className="eyebrow">{step.hunkRef}</span>
        <span className="walk-code-path truncate" title={step.path} data-testid="walk-code-path">
          <span className="muted">{step.path.slice(0, slash)}</span>
          {step.path.slice(slash)}
        </span>
        <span className="walk-code-hunk truncate" title={hunk?.header}>
          <span className="faint">{range}</span> {hunk?.section}
        </span>
        <button type="button" className="btn" onMouseDown={keepFocus} onClick={onOpen} data-testid="walk-open-review">
          Open in Review
          <span className="kbd">Enter</span>
        </button>
      </header>
      <div ref={bodyRef} className="walk-code-body selectable" data-testid="walk-code-body">
        <div className="walk-code-lines">
          {lines.map((line, i) => (
            <div key={i} className="walk-code-line" data-testid="walk-code-line" data-marker={MARKER_NAME[line.marker]}>
              <span className="walk-code-no">{line.oldNo}</span>
              <span className="walk-code-no">{line.newNo}</span>
              <span className="walk-code-mark">{line.marker}</span>
              <code dangerouslySetInnerHTML={{ __html: highlightLine(line.text, language) }} />
            </div>
          ))}
        </div>
      </div>
    </section>
  );
}
