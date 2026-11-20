import { useEffect, useRef } from 'react';
import { useBindings } from '../keys';
import { useStore } from '../state/store';

/**
 * Asks before something is replaced. `y` or the named button confirms; `n`, Esc or Cancel
 * backs out. Enter never confirms: focus starts on the dialog itself, and the confirm button
 * ignores Enter even when Tab has put focus on it. Tab is left to the browser.
 */
export function ConfirmDialog() {
  const request = useStore((s) => s.confirm);
  const closeOverlay = useStore((s) => s.closeOverlay);
  const dialog = useRef<HTMLDivElement>(null);

  useEffect(() => dialog.current?.focus(), []);

  function confirm(): void {
    if (!request) return;
    closeOverlay();
    request.run();
  }

  useBindings('overlay:confirm', { y: confirm, n: closeOverlay, Escape: closeOverlay });

  if (!request) return null;
  return (
    <div className="scrim">
      <div
        ref={dialog}
        className="sheet sheet-narrow"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="confirm-title"
        aria-describedby="confirm-body"
        tabIndex={-1}
        data-testid="confirm-dialog"
      >
        <div className="eyebrow">Confirm</div>
        <h2 id="confirm-title">{request.title}</h2>
        <p id="confirm-body" className="muted">
          {request.body}
        </p>
        <hr className="rule" />
        <div className="sheet-actions">
          <span className="muted sheet-note">Enter does not confirm.</span>
          <button type="button" className="btn" onClick={closeOverlay} data-testid="confirm-cancel">
            Cancel <span className="kbd">n</span>
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={confirm}
            onKeyDown={(e) => {
              if (e.key === 'Enter') e.preventDefault();
            }}
            data-testid="confirm-accept"
          >
            {request.action} <span className="kbd">y</span>
          </button>
        </div>
      </div>
    </div>
  );
}
