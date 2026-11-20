// The virtualised view both buffers use (the diff and a file at head). Rows are a fixed 20 px,
// so everything is arithmetic on the scroll offset: only the rows in view plus a little overscan
// are in the DOM, there is no per-row state and no per-row measurement. The cursor is kept in
// view with a margin; a new `centerKey` puts it in the middle instead.

import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { centeredScrollTop, ROW_HEIGHT, scrollTopFor, visibleRange } from './rows';

/** Rows rendered beyond each edge of the view, so a short scroll never shows a gap. */
const OVERSCAN = 12;
const PROBE = '0000000000';

/** What the view can show at its current size; the buffer keeps it up to date. */
export interface BufferMetrics { rows: number; cols: number }

export interface BufferProps {
  count: number;
  cursor: number;
  /** A change of this value centres the cursor row (a jump from elsewhere). */
  centerKey: number;
  /** Horizontal offset of the code, in columns. */
  col: number;
  /** Width in px of everything left of the code, for working out the visible columns. */
  gutterPx: number;
  metrics: { current: BufferMetrics };
  /** One row element, keyed by its index. */
  renderRow: (index: number) => ReactNode;
  /** A bar above the rows that describes the row at the top edge. */
  header?: (topRow: number) => ReactNode;
  /** Called with the rows wholly in view whenever that range changes; `last < first` means none. */
  onViewport?: (first: number, last: number) => void;
  label: string;
  testId: string;
}

export function Buffer({ count, cursor, centerKey, col, gutterPx, metrics, renderRow, header, onViewport, label, testId }: BufferProps) {
  const scroller = useRef<HTMLDivElement>(null);
  const probe = useRef<HTMLSpanElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  // The last height the view had while shown. It starts as a guess and is kept while the view is
  // hidden, so coming back paints a full window at once instead of filling in a frame later.
  const [height, setHeight] = useState(() => window.innerHeight);
  const lastCenterKey = useRef(centerKey);
  const centerWhenShown = useRef(false);
  /** The scroll offset last seen while shown, put back if hiding the view lost it. */
  const shownTop = useRef(0);

  /** Scrolls so the cursor row is in view (or centred). One layout read per call, none per row. */
  function place(center: boolean): void {
    const el = scroller.current;
    if (!el) return;
    const viewHeight = el.clientHeight;
    if (viewHeight === 0) {
      // Hidden (the other mode, or a file buffer on top): done when the view comes back.
      centerWhenShown.current ||= center;
      return;
    }
    const centered = center || centerWhenShown.current;
    centerWhenShown.current = false;
    const top = el.scrollTop;
    const next = centered ? centeredScrollTop(cursor, viewHeight, count) : scrollTopFor(cursor, top, viewHeight, count);
    if (next !== top) el.scrollTop = next;
    shownTop.current = next;
    setScrollTop(next); // render the new window before the next paint, not after the scroll event
  }

  const latestPlace = useRef(place);
  useLayoutEffect(() => {
    latestPlace.current = place;
  });

  useLayoutEffect(() => {
    const center = centerKey !== lastCenterKey.current;
    lastCenterKey.current = centerKey;
    latestPlace.current(center);
  }, [cursor, centerKey, count]);

  useEffect(() => {
    const el = scroller.current;
    if (!el) return undefined;
    let previous = 0;
    const measure = (): void => {
      const viewHeight = el.clientHeight;
      if (viewHeight > 0) {
        setHeight(viewHeight);
        const charWidth = (probe.current?.getBoundingClientRect().width ?? 0) / PROBE.length;
        metrics.current = {
          rows: Math.max(1, Math.floor(viewHeight / ROW_HEIGHT)),
          cols: charWidth > 0 ? Math.max(1, Math.floor((el.clientWidth - gutterPx) / charWidth)) : metrics.current.cols,
        };
        // Shown again, or made shorter (a strip opened below): the cursor may now be outside.
        if (previous === 0 && el.scrollTop !== shownTop.current) el.scrollTop = shownTop.current;
        if (previous === 0 || viewHeight < previous) latestPlace.current(false);
      }
      previous = viewHeight;
    };
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    measure();
    return () => observer.disconnect();
  }, [metrics, gutterPx]);

  const visible = visibleRange(scrollTop, height, count);
  useEffect(() => {
    onViewport?.(visible.first, visible.last);
  }, [onViewport, visible.first, visible.last]);

  const topRow = Math.min(Math.max(count - 1, 0), Math.floor(scrollTop / ROW_HEIGHT));
  const first = Math.max(0, topRow - OVERSCAN);
  const last = Math.min(count - 1, Math.ceil((scrollTop + height) / ROW_HEIGHT) + OVERSCAN);
  const rows: ReactNode[] = [];
  for (let index = first; index <= last; index++) rows.push(renderRow(index));

  return (
    <div className="rv-buffer" style={{ '--rv-col': col } as CSSProperties} data-testid={testId}>
      {header?.(topRow)}
      <div
        ref={scroller}
        className="rv-scroll"
        role="region"
        aria-label={label}
        tabIndex={-1}
        onScroll={(e) => {
          shownTop.current = e.currentTarget.scrollTop;
          setScrollTop(shownTop.current);
        }}
      >
        <div className="rv-spacer" style={{ height: count * ROW_HEIGHT }}>
          <div className="rv-window" style={{ transform: `translateY(${first * ROW_HEIGHT}px)` }}>
            {rows}
          </div>
        </div>
        <span ref={probe} className="rv-probe" aria-hidden="true">
          {PROBE}
        </span>
      </div>
    </div>
  );
}
