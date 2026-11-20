import { motion, useReducedMotion } from 'motion/react';
import { memo, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import type { NodeKind, Walkthrough } from '../../shared/types';
import type { Playhead } from './clock';
import { layoutDiagram, type Box } from './diagram';
import { drawProgress, drawWindows, edgeState, nodeState, revealPlan } from './reveal';

interface Props {
  walkthrough: Walkthrough;
  stepIndex: number;
  total: number;                     // length of the current step's narration, schedule ms
  playhead: Playhead;
  playing: boolean;
}

const RISE = 8;                      // px an entering node rises
const INTRO_MS = 480;                // at rest: how long one edge takes to draw in
const INTRO_STAGGER_MS = 120;        // at rest: delay between a step's edges
const GRID_STEP = 24;
const CROP_INSET = 8.5;
const CROP_LEG = 8;
const NO_EDGES: readonly number[] = [];

// One 12 px glyph per node kind, drawn as hairlines.
const GLYPHS: Record<NodeKind, ReactNode> = {
  file: <path d="M2.5 1.5H7l2.5 2.5v6.5h-7zM7 1.5V4h2.5" />,
  module: <path d="M1.5 1.5H5V5H1.5zM7 1.5h3.5V5H7zM1.5 7H5v3.5H1.5zM7 7h3.5v3.5H7z" />,
  function: <path d="M3 1.5l6 9M6 6l-3.2 4.5" />,
  type: <path d="M4.5 2.5L1.5 6l3 3.5M7.5 2.5l3 3.5-3 3.5" />,
  data: <path d="M2 3.5c0-1.1 1.8-2 4-2s4 .9 4 2-1.8 2-4 2-4-.9-4-2zM2 3.5v5c0 1.1 1.8 2 4 2s4-.9 4-2v-5" />,
  actor: <path d="M8 3.5a2 2 0 1 1-4 0 2 2 0 0 1 4 0zM2 10.5C2 8.3 3.8 7 6 7s4 1.3 4 3.5" />,
  external: <path d="M5 2.5H2V10h7.5V7M7 1.5h3.5V5M10.5 1.5l-5 5" />,
  test: <path d="M1.5 6.5l3 3 6-7" />,
  config: (
    <>
      <path d="M1.5 3.5h9M1.5 8.5h9" />
      <circle className="walk-glyph-knob" cx="4" cy="3.5" r="1.5" />
      <circle className="walk-glyph-knob" cx="8" cy="8.5" r="1.5" />
    </>
  ),
};

interface EdgeParts { group: SVGGElement; line: SVGElement; head: SVGElement; label: SVGElement | null }

/**
 * The diagram of the whole walkthrough, laid out once per stage size. A step decides what
 * shows: nodes not yet introduced are invisible, earlier ones dim, the step's focus lit; the
 * step's edges draw in along the narration and earlier edges stay as hairlines.
 */
export const DiagramStage = memo(function DiagramStage({ walkthrough, stepIndex, total, playhead, playing }: Props) {
  const { nodes, edges, steps } = walkthrough;
  const host = useRef<HTMLDivElement>(null);
  const introFor = useRef<number | null>(null); // the step whose at-rest draw-in has been shown
  const [box, setBox] = useState<Box | null>(null);
  const reduced = useReducedMotion() === true;

  useLayoutEffect(() => {
    const el = host.current;
    if (!el) return;
    const observer = new ResizeObserver(([entry]) => {
      const width = Math.round(entry.contentRect.width);
      const height = Math.round(entry.contentRect.height);
      if (width === 0 || height === 0) return; // the mode is hidden: keep the last real size
      setBox((prev) => (prev?.width === width && prev.height === height ? prev : { width, height }));
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const layout = useMemo(() => (box ? layoutDiagram(nodes, edges, box) : null), [nodes, edges, box]);
  const plan = useMemo(() => revealPlan({ nodes, edges, steps }), [nodes, edges, steps]);
  const step = steps[stepIndex];
  const drawn = plan.stepEdges[stepIndex] ?? NO_EDGES;

  // Edge drawing follows the playhead straight into the DOM: no render per frame.
  useLayoutEffect(() => {
    const root = host.current;
    if (!root || !layout) return;
    const parts: EdgeParts[] = [];
    for (const index of drawn) {
      const group = root.querySelector<SVGGElement>(`[data-edge="${index}"]`);
      const line = group?.querySelector<SVGElement>('.walk-edge-line');
      const head = group?.querySelector<SVGElement>('.walk-edge-head');
      if (group && line && head) parts.push({ group, line, head, label: group.querySelector<SVGElement>('.walk-edge-label') });
    }
    const windows = drawWindows(parts.length, total);

    const paint = ({ group, line, head, label }: EdgeParts, raw: number): void => {
      if (reduced) {
        group.style.opacity = raw > 0 ? '1' : '0'; // no drawing motion: the whole edge cross-fades in
        return;
      }
      const drawnSoFar = 1 - (1 - raw) ** 3;
      line.style.opacity = raw > 0 ? '1' : '0';
      line.style.strokeDashoffset = (1 - drawnSoFar).toFixed(3);
      head.style.opacity = Math.max((drawnSoFar - 0.85) / 0.15, 0).toFixed(2);
      if (label) label.style.opacity = Math.max((drawnSoFar - 0.5) / 0.5, 0).toFixed(2);
    };

    let frame = 0;
    const unsubscribe = playhead.subscribe((t) => {
      if (playing || t > 0) {
        cancelAnimationFrame(frame);
        frame = 0;
        introFor.current = null;
        parts.forEach((part, k) => paint(part, drawProgress(windows[k], t)));
        return;
      }
      // At rest at the start of a step: show the step complete, its edges drawn in once.
      if (frame !== 0) return;
      if (reduced || introFor.current === stepIndex) {
        for (const part of parts) paint(part, 1);
        return;
      }
      introFor.current = stepIndex;
      const startedAt = performance.now();
      const run = (): void => {
        const elapsed = performance.now() - startedAt;
        parts.forEach((part, k) => paint(part, Math.min(Math.max((elapsed - k * INTRO_STAGGER_MS) / INTRO_MS, 0), 1)));
        frame = elapsed < INTRO_MS + (parts.length - 1) * INTRO_STAGGER_MS ? requestAnimationFrame(run) : 0;
      };
      run();
    });

    return () => {
      unsubscribe();
      cancelAnimationFrame(frame);
      for (const { group, line, head, label } of parts) {
        group.style.opacity = '';
        line.style.opacity = '';
        line.style.strokeDashoffset = '';
        head.style.opacity = '';
        if (label) label.style.opacity = '';
      }
    };
  }, [layout, drawn, total, playing, reduced, playhead, stepIndex]);

  const right = box ? box.width - CROP_INSET : 0;
  const bottom = box ? box.height - CROP_INSET : 0;

  return (
    <div className="walk-diagram" ref={host} data-testid="walk-diagram" data-rankdir={layout?.rankdir}>
      {box && layout && (
        <svg width={box.width} height={box.height} role="img" aria-label={`Diagram, step ${stepIndex + 1}: ${step.title}`}>
          <defs>
            <pattern id="walk-grid" width={GRID_STEP} height={GRID_STEP} patternUnits="userSpaceOnUse">
              <rect className="walk-grid-dot" x={GRID_STEP / 2} y={GRID_STEP / 2} width="1" height="1" />
            </pattern>
            {layout.nodes.map((node, i) => (
              <clipPath key={node.id} id={`walk-node-clip-${i}`}>
                <rect width={node.width} height={node.height} rx="4" />
              </clipPath>
            ))}
          </defs>
          <rect width={box.width} height={box.height} fill="url(#walk-grid)" />
          <path
            className="walk-crop"
            d={
              `M${CROP_INSET} ${CROP_INSET + CROP_LEG}V${CROP_INSET}h${CROP_LEG}` +
              `M${right - CROP_LEG} ${CROP_INSET}H${right}v${CROP_LEG}` +
              `M${right} ${bottom - CROP_LEG}V${bottom}h${-CROP_LEG}` +
              `M${CROP_INSET + CROP_LEG} ${bottom}H${CROP_INSET}v${-CROP_LEG}`
            }
          />
          <g transform={`translate(${layout.dx} ${layout.dy}) scale(${layout.scale})`}>
            {layout.edges.map((edge) => (
              <g key={edge.index} className="walk-edge" data-edge={edge.index} data-state={edgeState(plan, stepIndex, edge.index)}>
                <path className="walk-edge-line" d={edge.d} pathLength={1} />
                <path className="walk-edge-head" d={edge.head} />
                {edge.labelBox && (
                  <g className="walk-edge-label">
                    <rect {...edge.labelBox} />
                    <text
                      x={edge.labelBox.x + edge.labelBox.width / 2}
                      y={edge.labelBox.y + edge.labelBox.height / 2}
                      textAnchor="middle"
                      dominantBaseline="central"
                    >
                      {edge.label}
                    </text>
                  </g>
                )}
              </g>
            ))}
            {layout.nodes.map((node, i) => {
              const state = nodeState(plan, step, stepIndex, node.id);
              const hidden = state === 'hidden';
              return (
                <g key={node.id} transform={`translate(${node.x} ${node.y})`}>
                  <motion.g
                    className="walk-node"
                    data-testid="walk-node"
                    data-id={node.id}
                    data-kind={node.kind}
                    data-state={state}
                    aria-hidden={hidden}
                    initial={false}
                    animate={{ opacity: hidden ? 0 : 1, y: hidden && !reduced ? RISE : 0 }}
                    transition={{
                      opacity: { duration: 0.16, ease: 'easeOut' },
                      y: reduced ? { duration: 0 } : { type: 'spring', duration: 0.32, bounce: 0.2 },
                    }}
                  >
                    <title>{node.detail === null ? node.label : `${node.label}: ${node.detail}`}</title>
                    <rect className="walk-node-box" x="0.5" y="0.5" width={node.width - 1} height={node.height - 1} rx="4" />
                    <rect className="walk-node-bar" width="2" height={node.height} clipPath={`url(#walk-node-clip-${i})`} />
                    <g className="walk-node-glyph" transform="translate(12 10)">
                      {GLYPHS[node.kind]}
                    </g>
                    <text className="walk-node-kind" x="32" y="20">
                      {node.kind}
                    </text>
                    <text className="walk-node-label" x="12" y="42">
                      {node.text}
                    </text>
                  </motion.g>
                </g>
              );
            })}
          </g>
        </svg>
      )}
    </div>
  );
});
