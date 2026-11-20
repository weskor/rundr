import { useEffect, useMemo, useRef, useState } from 'react';
import type { Walkthrough } from '../../shared/types';
import { useBindings } from '../keys';
import { emr } from '../state/emr';
import { getHunk, hasFocus, useStore } from '../state/store';
import { seenLevel, shouldMarkStep, stepCoverage, stepLineIdxs } from './arrival';
import { advance, createPlayhead, SPEEDS } from './clock';
import { CodePanel, scrollCode } from './CodePanel';
import { DiagramStage } from './DiagramStage';
import { BASE_WPM, schedule } from './schedule';
import { StepRail } from './StepRail';
import { Transcript } from './Transcript';
import { Transport } from './Transport';

const DWELL_POLL_MS = 50;

/**
 * The lesson player: step rail and narration on the left; diagram, "this step" block,
 * transport and code excerpt on the sheet to the right.
 *
 * The current step, play state and arrival live in the store (`walk`). The position inside
 * the step lives here, in a playhead that one requestAnimationFrame loop moves while playing
 * and the mode is on screen; the transcript, scrubber and diagram paint it into the DOM
 * themselves, so a frame of playback renders no React component.
 */
export function Player({ walkthrough }: { walkthrough: Walkthrough }) {
  const { steps } = walkthrough;
  const active = useStore((s) => s.mode === 'walkthrough');
  const stepIndex = useStore((s) => Math.min(s.walk.step, steps.length - 1));
  const playing = useStore((s) => s.walk.playing);
  const arrival = useStore((s) => s.walk.arrival);
  const dwellMs = useStore((s) => s.data?.dwellMs.step ?? 1500);
  const coverage = useStore((s) => s.coverage);
  const setStatus = useStore((s) => s.setStatus);
  const [speedIndex, setSpeedIndex] = useState(0);
  const [playhead] = useState(createPlayhead);
  const hold = useRef(0); // wall ms rested at the end of the narration, see clock.ts
  const codeBody = useRef<HTMLDivElement>(null);

  const step = steps[stepIndex];
  const speed = SPEEDS[speedIndex];
  const wpm = emr.env.wpm !== null && emr.env.wpm > 0 ? emr.env.wpm : BASE_WPM;
  const timeline = useMemo(() => schedule(step.narration, wpm), [step.narration, wpm]);

  // Every step starts at its first word, however it was reached. The reset happens as the store
  // changes, before React renders the new step, so no painter sees the old position on new words.
  useEffect(
    () =>
      useStore.subscribe((s, prev) => {
        if (s.walk.step === prev.walk.step && s.data?.walkthrough === prev.data?.walkthrough) return;
        playhead.set(0);
        hold.current = 0;
      }),
    [playhead],
  );

  // The clock. Pausing or leaving the mode stops the loop and keeps the position.
  useEffect(() => {
    if (!active || !playing) return;
    let last = performance.now();
    let frame = requestAnimationFrame(function tick() {
      const now = performance.now();
      const next = advance({ t: playhead.get(), hold: hold.current }, now - last, speed, timeline.total);
      last = now;
      hold.current = next.hold;
      playhead.set(next.t);
      if (!next.ended) {
        frame = requestAnimationFrame(tick);
        return;
      }
      // The step is over and has rested: move on by itself, or stop at the end of the last one.
      // Either way this effect runs again for the new state, so the loop ends here.
      hold.current = 0;
      const { gotoStep, setPlaying } = useStore.getState();
      if (stepIndex + 1 < steps.length) gotoStep(stepIndex + 1, 'auto');
      else setPlaying(false);
    });
    return () => cancelAnimationFrame(frame);
  }, [active, playing, playhead, speed, timeline, stepIndex, steps.length]);

  // Read coverage: a step counts once a manual arrival has lasted the dwell with the window
  // focused. Leaving the step or the mode drops the timer; auto and initial arrivals never start it.
  useEffect(() => {
    if (!active || arrival !== 'manual') return;
    let elapsed = 0;
    let last = performance.now();
    const timer = setInterval(() => {
      const now = performance.now();
      const focused = hasFocus();
      if (focused) elapsed += now - last;
      last = now;
      if (!shouldMarkStep({ arrival, mode: 'walkthrough', focused, elapsedMs: elapsed, dwellMs })) return;
      clearInterval(timer);
      useStore.getState().markSeen(step.hunkId, stepLineIdxs(step), 'walkthrough');
    }, DWELL_POLL_MS);
    return () => clearInterval(timer);
  }, [active, arrival, dwellMs, step]);

  useEffect(() => {
    if (!active) return;
    setStatus({
      position: `step ${stepIndex + 1}/${steps.length} · ${speed}x · ${playing ? 'playing' : 'paused'}`,
      hint: `Space ${playing ? 'pause' : 'play'}   n next   p previous   r replay   < > speed   j/k scroll code   Enter open in Review   ? help`,
    });
  }, [active, setStatus, stepIndex, steps.length, speed, playing]);

  /** A manual arrival. Arriving at the step already showing starts it over. */
  const arrive = (index: number): void => {
    if (index === stepIndex) {
      playhead.set(0);
      hold.current = 0;
    }
    useStore.getState().gotoStep(index, 'manual');
  };
  // At either end there is no step to arrive at, so nothing changes, the arrival included.
  const next = (): void => {
    if (stepIndex + 1 < steps.length) arrive(stepIndex + 1);
  };
  const previous = (): void => {
    if (stepIndex > 0) arrive(stepIndex - 1);
  };
  const replay = (): void => {
    arrive(stepIndex);
    useStore.getState().setPlaying(true);
  };
  const toggle = (): void => {
    const { walk, setPlaying } = useStore.getState();
    // Play at the very end of the walkthrough starts the last step again.
    if (!walk.playing && stepIndex === steps.length - 1 && playhead.get() >= timeline.total) {
      playhead.set(0);
      hold.current = 0;
    }
    setPlaying(!walk.playing);
  };
  const openInReview = (): void => useStore.getState().jumpToHunk(step.hunkId, step.lineStart);

  useBindings('walkthrough', {
    Space: toggle,
    l: next,
    ArrowRight: next,
    n: next,
    h: previous,
    ArrowLeft: previous,
    p: previous,
    r: replay,
    '<': () => setSpeedIndex((i) => Math.max(i - 1, 0)),
    '>': () => setSpeedIndex((i) => Math.min(i + 1, SPEEDS.length - 1)),
    Enter: openInReview,
    o: openInReview,
    j: () => scrollCode(codeBody.current, 1, false),
    k: () => scrollCode(codeBody.current, -1, false),
    'Ctrl-d': () => scrollCode(codeBody.current, 1, true),
    'Ctrl-u': () => scrollCode(codeBody.current, -1, true),
  });

  const seen = useMemo(
    () => steps.map((s) => seenLevel(stepCoverage(s, getHunk(s.hunkId), coverage.hunks[s.hunkId]))),
    [steps, coverage],
  );
  const focusLabels = step.focus.map((id) => walkthrough.nodes.find((node) => node.id === id)?.label ?? id);

  return (
    <div className="walk" data-testid="walk-root" data-state="player">
      <aside className="walk-side">
        <header className="walk-intro">
          <div className="eyebrow">Walkthrough</div>
          <h2 className="walk-title">{walkthrough.title}</h2>
          {walkthrough.summary !== '' && (
            <p className="walk-lede muted" title={walkthrough.summary}>
              {walkthrough.summary}
            </p>
          )}
        </header>
        <StepRail steps={steps} current={stepIndex} seen={seen} onSelect={arrive} />
        <Transcript timeline={timeline} playhead={playhead} playing={playing} />
      </aside>
      <div className="walk-sheet">
        <DiagramStage walkthrough={walkthrough} stepIndex={stepIndex} total={timeline.total} playhead={playhead} playing={playing} />
        <div className="walk-block" data-testid="walk-this-step">
          <div className="walk-block-cell">
            <span className="eyebrow">Step</span>
            <span className="walk-block-count">
              <b>{String(stepIndex + 1).padStart(2, '0')}</b>/{String(steps.length).padStart(2, '0')}
            </span>
          </div>
          <div className="walk-block-cell">
            <span className="eyebrow">This step</span>
            <h3 className="truncate" title={step.title} data-testid="walk-step-title">
              {step.title}
            </h3>
          </div>
          <div className="walk-block-cell">
            <span className="eyebrow">In focus</span>
            <span className="walk-block-focus truncate" title={focusLabels.join(', ')}>
              {focusLabels.join(', ')}
            </span>
          </div>
        </div>
        <Transport
          index={stepIndex}
          count={steps.length}
          playing={playing}
          speed={speed}
          total={timeline.total}
          playhead={playhead}
          onPrevious={previous}
          onNext={next}
          onToggle={toggle}
          onSpeed={() => setSpeedIndex((i) => (i + 1) % SPEEDS.length)}
        />
        <CodePanel step={step} onOpen={openInReview} bodyRef={codeBody} />
      </div>
    </div>
  );
}
