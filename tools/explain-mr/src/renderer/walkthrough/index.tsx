// Mode 1, Walkthrough. App.tsx mounts it once a session is open and hides it while Review is
// showing, so everything in here that runs on a timer or a key checks `mode` first.
//
//   schedule.ts   narration timing (pure)          clock.ts    playhead and frame step (pure)
//   diagram.ts    dagre layout (pure)              reveal.ts   what shows at which step (pure)
//   arrival.ts    the read-coverage rule (pure)    highlight.ts  syntax colour per line
//   Player.tsx    clock, keys, coverage, layout    Idle.tsx    no walkthrough yet, or a summary
//   StepRail, Transcript, DiagramStage, Transport, CodePanel: the player's parts

import './walkthrough.css';

import { useStore } from '../state/store';
import { Idle } from './Idle';
import { Player } from './Player';

export function Walkthrough() {
  const walkthrough = useStore((s) => s.data?.walkthrough ?? null);
  if (walkthrough === null || walkthrough.kind === 'summary' || walkthrough.steps.length === 0) {
    return <Idle walkthrough={walkthrough} />;
  }
  return <Player walkthrough={walkthrough} />;
}
