import { usePendingKeys } from '../keys';
import { useStore, type Mode, type Overlay } from '../state/store';

const MODE_HINT: Record<Mode, string> = {
  start: 'j/k move   Enter open   o new change   : command   ? help',
  walkthrough: 'Space pause   n next   p previous   Enter open in Review   ? help',
  review: 'j/k move   ]c next hunk   m mark read   c note   ? help',
};

const OVERLAY_HINT: Record<Exclude<Overlay, null>, string> = {
  help: 'j/k scroll   Esc close',
  command: 'Enter run   ↑/↓ choose   Esc close',
  confirm: 'y confirm   n or Esc cancel',
  generate: 'Esc hide   :cancel stops the run',
  notes: 'j/k move   Enter jump   e edit   dd delete   Esc close',
  fuzzy: 'type to filter   ↑/↓ or Ctrl-n/Ctrl-p choose   Enter open   Esc close',
  grep: 'Enter search, then open   ↑/↓ or Ctrl-n/Ctrl-p choose   Esc close',
  search: 'Enter keep the match   Esc back to where you were   then n/N next, previous',
  composer: 'Enter save   Shift+Enter new line   Esc cancel',
};

export function StatusLine() {
  const mode = useStore((s) => s.mode);
  const overlay = useStore((s) => s.overlay);
  const status = useStore((s) => s.status);
  const generating = useStore((s) => s.generating !== null);
  const pending = usePendingKeys();
  const hint = overlay !== null ? OVERLAY_HINT[overlay] : status.hint || MODE_HINT[mode];
  return (
    <footer className="statusline" data-testid="status-line">
      <span className="status-mode" data-testid="status-mode">
        {mode}
      </span>
      <span className="status-pending" data-testid="status-pending">
        {pending}
      </span>
      <span className="status-position" data-testid="status-position">
        {status.position}
      </span>
      {generating && <span className="status-run">Generating…</span>}
      <span className="status-hint truncate" data-testid="status-hint">
        {hint}
      </span>
    </footer>
  );
}
