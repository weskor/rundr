import { Fragment, memo, useLayoutEffect, useRef } from 'react';
import type { Playhead } from './clock';
import { wordAt, type Schedule } from './schedule';

interface Props {
  timeline: Schedule;
  playhead: Playhead;
  playing: boolean;
}

/** Scrolls the narration so the word being spoken stays inside it. */
function keepInView(scroller: HTMLElement, word: HTMLElement): void {
  const top = word.offsetTop;
  const bottom = top + word.offsetHeight;
  if (top >= scroller.scrollTop && bottom <= scroller.scrollTop + scroller.clientHeight) return;
  scroller.scrollTop = Math.max(top - word.offsetHeight, 0); // one line of what was just said stays above
}

/**
 * The step's narration, one span per word. React renders the words once per step; the
 * playhead then moves `data-state` (past, current, future) on the spans directly, a few per
 * frame, with no render in between.
 */
export const Transcript = memo(function Transcript({ timeline, playhead, playing }: Props) {
  const box = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const scroller = box.current;
    if (!scroller) return;
    const words = scroller.querySelectorAll<HTMLElement>('.walk-word');
    let painted: number | null = null; // null: the spans may hold another step's states, repaint all
    return playhead.subscribe((t) => {
      // At rest at the start of a step nothing has been said yet: no word is lit.
      const current = !playing && t <= 0 ? -1 : wordAt(timeline, t);
      if (current === painted) return;
      const from = painted === null ? 0 : Math.max(Math.min(painted, current), 0);
      const to = painted === null ? words.length - 1 : Math.min(Math.max(painted, current), words.length - 1);
      for (let i = from; i <= to; i++) {
        words[i].dataset.state = i < current ? 'past' : i === current ? 'current' : 'future';
      }
      painted = current;
      if (current >= 0 && current < words.length) keepInView(scroller, words[current]);
      else if (current < 0) scroller.scrollTop = 0;
    });
  }, [timeline, playhead, playing]);

  return (
    <section className="walk-narration" aria-label="Narration">
      <div className="walk-section-head">
        <span className="eyebrow">Narration</span>
        <span className="eyebrow faint">{timeline.words.length} words</span>
      </div>
      <div className="walk-words" ref={box} data-testid="walk-transcript">
        <p>
          {timeline.words.map((word, i) => (
            <Fragment key={i}>
              <span className="walk-word" data-testid="walk-word" data-state="future" data-text={word.text}>
                {word.text}
              </span>{' '}
            </Fragment>
          ))}
        </p>
      </div>
    </section>
  );
});
