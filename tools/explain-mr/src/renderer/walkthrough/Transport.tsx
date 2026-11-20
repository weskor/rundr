import { useLayoutEffect, useRef } from 'react';
import type { Playhead } from './clock';
import { keepFocus } from './focus';

interface Props {
  index: number;                     // current step, 0-based
  count: number;
  playing: boolean;
  speed: number;
  total: number;                     // length of the current step's narration, schedule ms
  playhead: Playhead;
  onPrevious(): void;
  onNext(): void;
  onToggle(): void;
  onSpeed(): void;                   // next speed, wrapping
}

/**
 * Previous, play or pause, next; a scrubber with one segment per step, the current one
 * filling with the position inside the step; "step N / M"; speed.
 */
export function Transport({ index, count, playing, speed, total, playhead, onPrevious, onNext, onToggle, onSpeed }: Props) {
  const fill = useRef<HTMLSpanElement>(null);

  useLayoutEffect(() => {
    const el = fill.current;
    if (!el) return;
    const unsubscribe = playhead.subscribe((t) => {
      el.style.transform = `scaleX(${total > 0 ? Math.min(t / total, 1) : 0})`;
    });
    return () => {
      unsubscribe();
      el.style.transform = ''; // the segment goes back to what its state says: full or empty
    };
  }, [playhead, total, index]);

  return (
    <div className="walk-transport" role="group" aria-label="Playback">
      <button
        type="button"
        className="btn"
        disabled={index === 0}
        aria-label="Previous step"
        onMouseDown={keepFocus}
        onClick={onPrevious}
        data-testid="walk-prev"
      >
        <svg className="walk-icon" viewBox="0 0 12 12" aria-hidden="true">
          <path d="M2 2h1.5v8H2zM10 2v8L4.5 6z" />
        </svg>
        <span className="kbd">p</span>
      </button>
      <button
        type="button"
        className="btn btn-primary walk-play"
        aria-label={playing ? 'Pause' : 'Play'}
        onMouseDown={keepFocus}
        onClick={onToggle}
        data-testid="walk-play"
        data-playing={playing}
      >
        <svg className="walk-icon" viewBox="0 0 12 12" aria-hidden="true">
          {playing ? <path d="M2.5 2h2.5v8H2.5zM7 2h2.5v8H7z" /> : <path d="M3 1.5v9L10.5 6z" />}
        </svg>
        <span className="walk-play-label">{playing ? 'Pause' : 'Play'}</span>
        <span className="kbd">Space</span>
      </button>
      <button
        type="button"
        className="btn"
        disabled={index >= count - 1}
        aria-label="Next step"
        onMouseDown={keepFocus}
        onClick={onNext}
        data-testid="walk-next"
      >
        <svg className="walk-icon" viewBox="0 0 12 12" aria-hidden="true">
          <path d="M8.5 2H10v8H8.5zM2 2v8l5.5-4z" />
        </svg>
        <span className="kbd">n</span>
      </button>
      <div
        className="walk-scrub"
        role="progressbar"
        aria-label="Step"
        aria-valuemin={1}
        aria-valuemax={count}
        aria-valuenow={index + 1}
        data-testid="walk-scrub"
      >
        {Array.from({ length: count }, (_, i) => (
          <span key={i} className="walk-seg" data-state={i < index ? 'past' : i === index ? 'current' : 'future'}>
            <span className="walk-seg-fill" ref={i === index ? fill : undefined} />
          </span>
        ))}
      </div>
      <span className="walk-position">
        <span className="eyebrow">Step</span>
        <span data-testid="walk-position">
          {index + 1} / {count}
        </span>
      </span>
      <button
        type="button"
        className="btn walk-speed"
        aria-label={`Speed ${speed}x`}
        onMouseDown={keepFocus}
        onClick={onSpeed}
        data-testid="walk-speed"
      >
        {speed}x
        <span className="kbd">&lt;</span>
        <span className="kbd">&gt;</span>
      </button>
    </div>
  );
}
