import { useBindings } from './keys';
import { Review } from './review';
import { CommandLine } from './shell/CommandLine';
import { ConfirmDialog } from './shell/ConfirmDialog';
import { GenerateOverlay } from './shell/GenerateOverlay';
import { HelpOverlay } from './shell/HelpOverlay';
import { StartScreen } from './shell/StartScreen';
import { StatusLine } from './shell/StatusLine';
import { Toasts } from './shell/Toasts';
import { TopBar } from './shell/TopBar';
import { useStore } from './state/store';
import { Walkthrough } from './walkthrough';

/**
 * The frame: top bar, the current mode, status line, and the shell's overlays on top.
 *
 * Once a session is open both modes stay mounted and the inactive one is `hidden`, so each
 * keeps its cursor and scroll position across a switch. While an overlay is open the rest is
 * `inert`: the overlay holds the only focusable elements and Tab stays inside it natively.
 * Review renders its own overlays (notes, fuzzy, grep, search, composer) inside its tree, so
 * the mode area is made inert only for the shell's four.
 */
export function App() {
  const mode = useStore((s) => s.mode);
  const overlay = useStore((s) => s.overlay);
  const sessionId = useStore((s) => s.data?.id ?? null);
  const setMode = useStore((s) => s.setMode);
  const openOverlay = useStore((s) => s.openOverlay);

  useBindings('global', {
    '1': () => setMode('walkthrough'),
    '2': () => setMode('review'),
    ':': () => openOverlay('command'),
    '?': () => openOverlay('help'),
  });

  const shellOverlay = overlay === 'help' || overlay === 'command' || overlay === 'confirm' || overlay === 'generate';

  return (
    <div className="frame" data-mode={mode} data-overlay={overlay ?? ''}>
      <TopBar inert={overlay !== null} />
      <main className="frame-main" inert={shellOverlay}>
        {mode === 'start' && <StartScreen />}
        {sessionId !== null && (
          <>
            <section className="mode" hidden={mode !== 'walkthrough'} aria-label="Walkthrough" data-testid="mode-walkthrough">
              <Walkthrough key={sessionId} />
            </section>
            <section className="mode" hidden={mode !== 'review'} aria-label="Review" data-testid="mode-review">
              <Review key={sessionId} />
            </section>
          </>
        )}
      </main>
      <StatusLine />
      {overlay === 'help' && <HelpOverlay />}
      {overlay === 'command' && <CommandLine />}
      {overlay === 'confirm' && <ConfirmDialog />}
      {overlay === 'generate' && <GenerateOverlay />}
      <Toasts />
    </div>
  );
}
