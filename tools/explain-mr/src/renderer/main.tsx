import './styles/tokens.css';
import './styles/base.css';
import './shell/shell.css';

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { installKeys, resetPending } from './keys';
import { emr } from './state/emr';
import { useStore } from './state/store';

// One keydown listener for the window. The sequencer reads mode and overlay from the store,
// and pending keys are dropped whenever either changes.
installKeys({
  getContext: () => {
    const { mode, overlay } = useStore.getState();
    return { mode, overlay };
  },
});
useStore.subscribe((state, previous) => {
  if (state.mode !== previous.mode || state.overlay !== previous.overlay) resetPending();
});

// Open the change named on the command line, if any. A failed or missing answer (no preload,
// or one that is not wired up yet) leaves the start screen in place.
emr.launchSpec().then(
  (spec) => {
    if (spec) void useStore.getState().openSession(spec);
  },
  () => {},
);

const root = document.getElementById('root');
if (!root) throw new Error('index.html has no #root element');
createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
