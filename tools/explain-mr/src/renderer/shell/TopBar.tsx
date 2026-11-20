import type { MouseEvent } from 'react';
import { useCoverageSummary, useStore, type Mode } from '../state/store';

// Mouse presses do not move focus onto top bar buttons: a later Enter or Space must never
// re-press one by accident. Tab still reaches them.
const keepFocus = (e: MouseEvent) => e.preventDefault();

function ModeTab({ mode, hotkey, label }: { mode: Mode; hotkey: string; label: string }) {
  const current = useStore((s) => s.mode);
  const hasSession = useStore((s) => s.data !== null);
  const setMode = useStore((s) => s.setMode);
  return (
    <button
      type="button"
      role="tab"
      className="tab"
      aria-selected={current === mode}
      disabled={!hasSession}
      onMouseDown={keepFocus}
      onClick={() => setMode(mode)}
    >
      <span className="kbd">{hotkey}</span>
      {label}
    </button>
  );
}

function CoverageMeter() {
  const summary = useCoverageSummary();
  const total = summary?.total ?? { linesSeen: 0, linesTotal: 0, hunksRead: 0, hunksTotal: 0 };
  const fraction = total.linesTotal === 0 ? 0 : total.linesSeen / total.linesTotal;
  return (
    <div
      className="meter"
      role="meter"
      aria-label="Lines read"
      aria-valuemin={0}
      aria-valuemax={total.linesTotal}
      aria-valuenow={total.linesSeen}
      data-testid="coverage-meter"
    >
      <span className="eyebrow">Read</span>
      <span className="meter-track">
        <span className="meter-fill" style={{ width: `${fraction * 100}%` }} />
      </span>
      <span className="mono meter-lines" data-testid="coverage-lines">
        {total.linesSeen}/{total.linesTotal} lines
      </span>
      <span className="mono faint" data-testid="coverage-hunks">
        {total.hunksRead}/{total.hunksTotal} hunks
      </span>
    </div>
  );
}

function GenerateButton() {
  const hasSession = useStore((s) => s.data !== null);
  const hasWalkthrough = useStore((s) => s.data?.walkthrough != null);
  const generating = useStore((s) => s.generating !== null);
  const requestGenerate = useStore((s) => s.requestGenerate);
  const inWalkthrough = useStore((s) => s.mode === 'walkthrough');
  // The accent is spent on this button only while there is nothing to walk through yet. In
  // Walkthrough mode the empty and summary states carry their own Generate button, and the
  // player its Play button: one accent button on screen at a time.
  const primary = hasSession && !hasWalkthrough && !generating && !inWalkthrough;
  return (
    <button
      type="button"
      className={primary ? 'btn btn-primary' : 'btn'}
      disabled={!hasSession}
      onMouseDown={keepFocus}
      onClick={() => void requestGenerate()}
      data-testid="generate-button"
    >
      {generating ? 'Generating…' : 'Generate walkthrough'}
    </button>
  );
}

export function TopBar({ inert }: { inert: boolean }) {
  const label = useStore((s) => s.data?.change.label ?? null);
  const title = useStore((s) => s.data?.change.title ?? null);
  return (
    <header className="topbar" inert={inert}>
      <div className="topbar-label eyebrow truncate" data-testid="change-label">
        {label ?? 'explain-mr'}
      </div>
      <div className={title === null ? 'topbar-title truncate muted' : 'topbar-title truncate'} data-testid="change-title">
        {title ?? 'No change open'}
      </div>
      <div className="tabs" role="tablist" aria-label="Mode">
        <ModeTab mode="walkthrough" hotkey="1" label="Walkthrough" />
        <ModeTab mode="review" hotkey="2" label="Review" />
      </div>
      <CoverageMeter />
      <div className="topbar-action">
        <GenerateButton />
      </div>
    </header>
  );
}
